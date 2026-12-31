use super::*;
use crate::class::Clock;
use crate::host::Job;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use teach_core::color::rgb;

struct Fake {
    screen: &'static str,
    /// `None` when hidden, otherwise whether it takes the mouse.
    canvas: Option<bool>,
    files: BTreeMap<String, Vec<u8>>,
    clipboard: Option<Image>,
    toasts: Vec<String>,
    pasted: bool,
    picking: bool,
    quit: bool,
    folder: PathBuf,
    clock: Clock,
    given: Vec<PathBuf>,
    job: Option<Job>,
}

impl Drop for Fake {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

impl Fake {
    fn new() -> Fake {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let n = NEXT.fetch_add(1, Relaxed);
        let name = format!("teach-it-session-{}-{n}", std::process::id());
        Fake {
            screen: "A",
            canvas: None,
            files: BTreeMap::new(),
            clipboard: None,
            toasts: Vec::new(),
            pasted: false,
            picking: false,
            quit: false,
            folder: std::env::temp_dir().join(name),
            clock: Clock {
                year: 2027,
                month: 1,
                day: 4,
                hour: 9,
                minute: 5,
                seconds: 1000,
            },
            given: Vec::new(),
            job: None,
        }
    }
}

impl Host for Fake {
    fn target(&mut self) -> Target {
        Target {
            w: 320,
            h: 200,
            key: self.screen.into(),
            scale: 1.0,
        }
    }
    fn capture(&mut self) -> Option<Image> {
        let mut i = Image::new(320, 200);
        i.data.fill(0xFF20_4060);
        Some(i)
    }
    fn show_canvas(&mut self, interactive: bool) {
        self.canvas = Some(interactive);
    }
    fn hide_canvas(&mut self) {
        self.canvas = None;
    }
    fn start_picking(&mut self) {
        self.picking = true;
    }
    fn color_at(&mut self, _: i32, _: i32) -> Option<Color> {
        Some(rgb(1, 2, 3))
    }
    fn copy_picture(&mut self, image: &Image, _: &[u8]) -> bool {
        self.clipboard = Some(image.clone());
        true
    }
    fn copy_files(&mut self, files: &[PathBuf]) -> bool {
        self.given = files.to_vec();
        true
    }
    fn open_folder(&mut self, _: &Path) {}
    fn pictures_folder(&mut self) -> Option<PathBuf> {
        Some(self.folder.clone())
    }
    fn clock(&mut self) -> Clock {
        self.clock
    }
    fn run(&mut self, job: Job) {
        self.job = Some(job);
    }
    fn paste_into_previous_app(&mut self) {
        self.pasted = true;
    }
    fn toast(&mut self, message: &str) {
        self.toasts.push(message.into());
    }
    fn load(&mut self, name: &str) -> Option<Vec<u8>> {
        self.files.get(name).cloned()
    }
    fn store(&mut self, name: &str, data: &[u8]) {
        self.files.insert(name.into(), data.into());
    }
    fn quit(&mut self) {
        self.quit = true;
    }
}

fn start() -> (Session, Fake) {
    let mut h = Fake::new();
    (Session::new(&mut h), h)
}

fn send(s: &mut Session, h: &mut Fake, phase: Phase, button: Button, at: Point, time: f64) {
    let p = Pointer {
        phase,
        button,
        at,
        pressure: None,
        eraser: false,
        shift: false,
        alt: false,
        time,
    };
    s.pointer(h, p);
}

fn drag(s: &mut Session, h: &mut Fake, button: Button, points: &[Point]) {
    let t = s.now;
    send(s, h, Phase::Down, button, points[0], t);
    for (i, p) in points.iter().enumerate() {
        send(s, h, Phase::Move, button, *p, t + 0.02 * i as f64);
    }
    let end = t + 0.02 * points.len() as f64;
    send(s, h, Phase::Up, button, points[points.len() - 1], end);
}

fn line() -> Vec<Point> {
    (0..20).map(|i| pt(60.0 + i as f32 * 10.0, 100.0)).collect()
}

fn items(s: &Session) -> usize {
    s.documents.get(&s.key()).map_or(0, |d| d.items().len())
}

#[test]
fn drawings_stay_while_the_mouse_is_free_again() {
    let (mut s, mut h) = start();
    assert_eq!(h.canvas, None);
    s.act(&mut h, Action::Draw);
    assert_eq!(h.canvas, Some(true));
    drag(&mut s, &mut h, Button::Main, &line());
    assert_eq!(items(&s), 1);
    s.key_down(&mut h, Key::Escape, false, false);
    assert_eq!(s.model.tool, Tool::Pointer);
    assert_eq!(h.canvas, Some(false));
    // Nothing left to show: the layer and its memory go away.
    s.act(&mut h, Action::Clear);
    assert_eq!(h.canvas, None);
    assert!(s.canvas.is_none());
}

#[test]
fn copying_then_pasting_goes_back_to_the_chat() {
    let (mut s, mut h) = start();
    s.act(&mut h, Action::Board);
    s.panel_event(&mut h, PanelKind::Board, PanelEvent::Board(false));
    drag(&mut s, &mut h, Button::Main, &line());
    s.key_down(&mut h, Key::Letter('V'), true, false);
    assert!(!h.pasted, "nothing was copied yet");
    s.key_down(&mut h, Key::Letter('C'), true, false);
    let image = h.clipboard.take().expect("picture");
    assert_eq!(image.color_at(5, 5), Some(Color::WHITE));
    assert_eq!(image.color_at(150, 100), Some(s.model.color));
    s.key_down(&mut h, Key::Letter('V'), true, false);
    assert!(h.pasted);
    assert_eq!(s.model.surface, Surface::Screen);
    assert_eq!(h.canvas, None);
}

#[test]
fn boards_come_back_after_a_restart() {
    let (mut s, mut h) = start();
    s.act(&mut h, Action::ToggleBoard);
    drag(&mut s, &mut h, Button::Main, &line());
    s.autosave(&mut h);
    let mut again = Session::new(&mut h);
    again.act(&mut h, Action::ToggleBoard);
    assert_eq!(items(&again), 1);
}

#[test]
fn zoom_draws_at_the_right_place() {
    let (mut s, mut h) = start();
    s.hover(pt(160.0, 100.0));
    s.act(&mut h, Action::Zoom);
    s.tick(10.0);
    assert!(!s.is_animating());
    assert_eq!(s.view().scale, ZOOM_START);
    drag(&mut s, &mut h, Button::Main, &line());
    let mut out = vec![0; 320 * 200];
    s.compose(&mut out);
    assert_eq!(Color::from_pixel(out[100 * 320 + 150]), s.model.color);
    assert_eq!(Color::from_pixel(out[10 * 320 + 10]), rgb(32, 64, 96));
    // Moving the view moves the ink with the picture.
    let up = [pt(100.0, 100.0), pt(100.0, 80.0)];
    drag(&mut s, &mut h, Button::Pan, &up);
    s.compose(&mut out);
    assert_eq!(Color::from_pixel(out[80 * 320 + 150]), s.model.color);
    assert_eq!(items(&s), 1);
    s.key_down(&mut h, Key::Escape, false, false);
    assert_eq!(h.canvas, None);
}

#[test]
fn resting_the_pen_cleans_up_a_shape() {
    let (mut s, mut h) = start();
    s.act(&mut h, Action::Draw);
    send(
        &mut s,
        &mut h,
        Phase::Down,
        Button::Main,
        pt(220.0, 100.0),
        0.0,
    );
    let mut t = 0.0;
    for i in 1..=60 {
        t = i as f64 * 0.02;
        let a = i as f32 / 60.0 * std::f32::consts::TAU;
        let at = pt(160.0 + 60.0 * a.cos(), 100.0 + 57.0 * a.sin());
        send(&mut s, &mut h, Phase::Move, Button::Main, at, t);
        s.tick(t);
    }
    s.tick(t + 1.0);
    assert!(matches!(s.active, Active::Snapped { .. }));
    send(
        &mut s,
        &mut h,
        Phase::Up,
        Button::Main,
        pt(220.0, 100.0),
        t + 1.1,
    );
    let key = s.key();
    let doc = &s.documents[&key];
    assert!(matches!(doc.items(), [Item::Stroke { curved: false, .. }]));
}

#[test]
fn typing_text_does_not_trigger_shortcuts() {
    let (mut s, mut h) = start();
    s.act(&mut h, Action::Text);
    drag(&mut s, &mut h, Button::Main, &[pt(50.0, 50.0)]);
    assert!(s.is_typing());
    for c in "Été".chars() {
        s.key_down(&mut h, Key::Letter('E'), false, false);
        s.typed(c);
    }
    assert_eq!(s.model.tool, Tool::Text);
    s.key_down(&mut h, Key::Escape, false, false);
    assert_eq!(items(&s), 1);
    // An empty text leaves nothing behind.
    drag(&mut s, &mut h, Button::Main, &[pt(50.0, 90.0)]);
    s.key_down(&mut h, Key::Escape, false, false);
    assert_eq!(items(&s), 1);
}

#[test]
fn each_screen_keeps_its_own_drawings() {
    let (mut s, mut h) = start();
    s.act(&mut h, Action::Draw);
    drag(&mut s, &mut h, Button::Main, &line());
    h.screen = "B";
    s.move_to_target(&mut h);
    assert_eq!(items(&s), 0);
    h.screen = "A";
    s.move_to_target(&mut h);
    assert_eq!(items(&s), 1);
}

#[test]
fn picking_a_color_starts_drawing_with_it() {
    let (mut s, mut h) = start();
    s.act(&mut h, Action::PickColor);
    assert!(h.picking);
    s.picked(&mut h, None);
    assert_eq!(s.model.tool, Tool::Pointer);
    s.picked(&mut h, Some(rgb(10, 200, 30)));
    assert_eq!(s.model.tool, Tool::Draw);
    assert_eq!(s.model.color, rgb(10, 200, 30));
}

#[test]
fn preferences_are_remembered() {
    let (mut s, mut h) = start();
    s.panel_event(&mut h, PanelKind::Pens, PanelEvent::Brush(BrushKind::Brush));
    s.panel_event(&mut h, PanelKind::Pens, PanelEvent::Size(33.0));
    s.panel_event(&mut h, PanelKind::Colors, PanelEvent::Color(rgb(9, 9, 200)));
    s.save_all(&mut h);
    let again = Session::new(&mut h);
    assert_eq!(again.model.brush, BrushKind::Brush);
    assert_eq!(again.model.size, 33.0);
    assert_eq!(again.model.color, rgb(9, 9, 200));
}

#[test]
fn undo_reaches_the_first_stroke_and_no_further() {
    let (mut s, mut h) = start();
    s.act(&mut h, Action::Draw);
    drag(&mut s, &mut h, Button::Main, &line());
    drag(&mut s, &mut h, Button::Main, &line());
    for _ in 0..5 {
        s.act(&mut h, Action::Undo);
    }
    assert_eq!(items(&s), 0);
    assert!(!s.model.can_undo);
    s.act(&mut h, Action::Redo);
    assert_eq!(items(&s), 1);
}

#[test]
fn kept_panels_stay_while_drawing_and_step_aside_after() {
    let (mut s, mut h) = start();
    s.act(&mut h, Action::Colors);
    assert_eq!(s.model.tool, Tool::Draw);
    s.act(&mut h, Action::Draw);
    assert!(s.model.shows(PanelKind::Pens));
    drag(&mut s, &mut h, Button::Main, &line());
    assert!(s.model.shows(PanelKind::Colors));
    assert!(!s.model.shows(PanelKind::Pens));
    s.act(&mut h, Action::Pointer);
    assert!(!s.model.shows(PanelKind::Colors));
    s.act(&mut h, Action::Colors);
    assert!(s.model.shows(PanelKind::Colors));
    s.act(&mut h, Action::Colors);
    assert!(!s.model.shows(PanelKind::Colors));
}

#[test]
fn a_rough_circle_is_cleaned_up_but_undo_gives_it_back() {
    let (mut s, mut h) = start();
    let circle: Vec<Point> = (0..=60)
        .map(|i| {
            let a = i as f32 / 60.0 * std::f32::consts::TAU;
            pt(160.0 + 80.0 * a.cos(), 100.0 + 74.0 * a.sin())
        })
        .collect();
    let curved = |s: &Session| {
        let doc = &s.documents[&s.key()];
        matches!(doc.items(), [Item::Stroke { curved: true, .. }])
    };
    s.act(&mut h, Action::Draw);
    drag(&mut s, &mut h, Button::Main, &circle);
    assert!(!curved(&s));
    s.act(&mut h, Action::Undo);
    assert!(curved(&s));
    s.act(&mut h, Action::Clear);
    s.panel_event(&mut h, PanelKind::Pens, PanelEvent::CleanShapes);
    let mut s2 = s;
    drag(&mut s2, &mut h, Button::Main, &circle);
    assert!(curved(&s2), "the setting turns it off");
}

#[test]
fn closing_takes_two_clicks() {
    let (mut s, mut h) = start();
    s.set_time(100.0);
    s.act(&mut h, Action::Quit);
    s.set_time(120.0);
    s.act(&mut h, Action::Quit);
    assert!(!h.quit);
    s.set_time(121.0);
    s.act(&mut h, Action::Quit);
    assert!(h.quit);
}

#[test]
fn switching_the_board_keeps_writing_and_keeps_it_readable() {
    let (mut s, mut h) = start();
    s.act(&mut h, Action::Board);
    assert!(s.model.shows(PanelKind::Board));
    s.panel_event(&mut h, PanelKind::Board, PanelEvent::Board(false));
    s.set_color(Color::BLACK);
    drag(&mut s, &mut h, Button::Main, &line());
    let mut out = vec![0; 320 * 200];
    let mut look = |s: &mut Session| {
        s.compose(&mut out);
        let at = |x: usize| Color::from_pixel(out[100 * 320 + x]).to_oklch().l;
        (at(150), at(5))
    };
    let (ink, paper) = look(&mut s);
    assert!(ink < 0.2 && paper > 0.9);
    s.panel_event(&mut h, PanelKind::Board, PanelEvent::Board(true));
    let (ink, paper) = look(&mut s);
    assert!(ink > 0.8 && paper < 0.4);
    assert!(s.model.color.to_oklch().l > 0.8, "the pen follows");
    assert_eq!(items(&s), 1);
}

/// Opens the board with one more line on it, so that each picture differs.
fn write_on_board(s: &mut Session, h: &mut Fake) {
    if s.model.surface != Surface::Board {
        s.act(h, Action::ToggleBoard);
    }
    let y = 20.0 + 15.0 * items(s) as f32;
    drag(s, h, Button::Main, &[pt(20.0, y), pt(200.0, y)]);
}

fn summary(s: &mut Session, h: &mut Fake, event: PanelEvent) {
    s.panel_event(h, PanelKind::Summary, event);
    if let Some(job) = h.job.take() {
        s.exported(h, job());
    }
}

fn names(files: &[PathBuf]) -> Vec<String> {
    let name = |p: &PathBuf| p.file_name().unwrap().to_string_lossy().into_owned();
    files.iter().map(name).collect()
}

#[test]
fn a_class_becomes_one_pdf_ready_to_paste() {
    let (mut s, mut h) = start();
    write_on_board(&mut s, &mut h);
    s.key_down(&mut h, Key::Letter('S'), true, false);
    // Copied pictures join by themselves, but the same one only once.
    s.key_down(&mut h, Key::Letter('C'), true, false);
    assert_eq!(s.model.summary.shots.len(), 1);
    for _ in 0..2 {
        write_on_board(&mut s, &mut h);
        s.key_down(&mut h, Key::Letter('C'), true, false);
    }
    assert_eq!(s.model.summary.shots.len(), 3);
    s.act(&mut h, Action::Summary);
    assert!(s.model.summary.shots.iter().all(|p| p.small.is_some()));

    summary(&mut s, &mut h, PanelEvent::Shot(1));
    summary(&mut s, &mut h, PanelEvent::Export(Format::Pdf));
    assert_eq!(names(&h.given), ["Class summary 2027-01-04 09h05.pdf"]);
    let pdf = std::fs::read(&h.given[0]).unwrap();
    assert!(String::from_utf8_lossy(&pdf).contains("/Count 2 "));
    assert!(h.toasts.last().unwrap().starts_with("PDF ready"));
    s.key_down(&mut h, Key::Letter('V'), true, false);
    assert!(h.pasted);

    summary(&mut s, &mut h, PanelEvent::Export(Format::WebP));
    assert_eq!(names(&h.given), ["01 09h05.webp", "03 09h05.webp"]);
    summary(&mut s, &mut h, PanelEvent::Export(Format::Png));
    assert_eq!(names(&h.given), ["01 09h05.png", "03 09h05.png"]);
    assert!(h.given.iter().all(|p| p.is_file()));
}

#[test]
fn a_class_survives_a_crash_and_ends_after_a_long_pause() {
    let (mut s, mut h) = start();
    write_on_board(&mut s, &mut h);
    s.act(&mut h, Action::Save);
    s.act(&mut h, Action::Summary);
    summary(&mut s, &mut h, PanelEvent::Shot(0));
    // No goodbye: the app just stops here.
    let mut s = Session::new(&mut h);
    assert_eq!(s.model.summary.shots.len(), 1);
    assert!(!s.model.summary.shots[0].kept);
    write_on_board(&mut s, &mut h);
    h.clock.seconds += 3600;
    s.act(&mut h, Action::Save);
    assert_eq!(s.model.summary.shots.len(), 2);
    h.clock.seconds += 20 * 3600;
    h.clock.day += 1;
    s.act(&mut h, Action::Save);
    assert_eq!(s.model.summary.shots.len(), 1);
    let folders = std::fs::read_dir(&h.folder).unwrap().count();
    assert_eq!(folders, 2);
}

#[test]
fn a_new_class_started_by_mistake_can_be_taken_back() {
    let (mut s, mut h) = start();
    write_on_board(&mut s, &mut h);
    s.act(&mut h, Action::Save);
    summary(&mut s, &mut h, PanelEvent::NewClass);
    assert!(s.model.summary.shots.is_empty() && s.model.summary.can_go_back);
    summary(&mut s, &mut h, PanelEvent::Export(Format::Pdf));
    assert!(h.given.is_empty(), "nothing to export");
    summary(&mut s, &mut h, PanelEvent::LastClass);
    assert_eq!(s.model.summary.shots.len(), 1);
    // A second class in the same minute gets its own folder.
    summary(&mut s, &mut h, PanelEvent::NewClass);
    s.act(&mut h, Action::Save);
    assert_eq!(std::fs::read_dir(&h.folder).unwrap().count(), 2);
}

#[test]
fn copies_stay_out_of_the_summary_when_asked() {
    let (mut s, mut h) = start();
    summary(&mut s, &mut h, PanelEvent::KeepCopies);
    s.act(&mut h, Action::Copy);
    assert!(h.clipboard.is_some());
    assert!(s.model.summary.shots.is_empty());
    s.save_all(&mut h);
    assert!(!Session::new(&mut h).model.summary.keep_copies);
}
