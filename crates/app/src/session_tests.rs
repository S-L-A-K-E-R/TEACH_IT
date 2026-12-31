use super::*;
use std::collections::BTreeMap;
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
}

impl Fake {
    fn new() -> Fake {
        Fake {
            screen: "A",
            canvas: None,
            files: BTreeMap::new(),
            clipboard: None,
            toasts: Vec::new(),
            pasted: false,
            picking: false,
            quit: false,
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
    fn copy_picture(&mut self, image: &Image) -> bool {
        self.clipboard = Some(image.clone());
        true
    }
    fn save_picture(&mut self, _: &Image) -> Option<String> {
        Some("Pictures".into())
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
