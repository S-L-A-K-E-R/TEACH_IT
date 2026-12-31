//! The main loop, the floating windows, and the Windows side of [`Host`].

use super::events::{self, Event, MouseButton, Phase, Role};
use super::layered::Layered;
use super::screen::{self, Monitor};
use super::{clipboard, files, wide};
use crate::brand;
use crate::class::Clock;
use crate::host::{Host, Job, Target};
use crate::session::{Button, Key, Phase as Stroke, Pointer, Session};
use std::io;
use std::mem::{size_of, zeroed};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use teach_core::color::Color;
use teach_core::geom::{pt, IRect, Point};
use teach_core::image::Image;
use teach_ui::glass::{self, Backdrop, Glass, MARGIN};
use teach_ui::theme::{self, Theme};
use teach_ui::{loupe, panel, tip, toolbar, Action, PanelKind, Tool};
use windows_sys::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS, HWND};
use windows_sys::Win32::Graphics::Dwm::DwmFlush;
use windows_sys::Win32::Graphics::Gdi::{CreateBitmap, DeleteObject};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const TIMER_TOAST: usize = 1;
const TIMER_TIP: usize = 2;
const TIMER_GLASS: usize = 3;
const TIMER_SAVE: usize = 4;
const TIMER_PASTE: usize = 5;

/// Distance from the screen edges, in units.
const EDGE: f32 = 12.0;
/// Shortest time between two frames of the drawing layer.
const FRAME: Duration = Duration::from_millis(6);

/// One glass piece: its icons, what is behind it, and its window.
struct Piece {
    window: Layered,
    front: Option<Image>,
    behind: Option<Image>,
    backdrop: Option<Backdrop>,
    theme: Theme,
    scale: f32,
}

impl Piece {
    fn new(role: Role, owner: HWND) -> Piece {
        Piece {
            window: Layered::new(role, owner),
            front: None,
            behind: None,
            backdrop: None,
            theme: theme::DARK,
            scale: 1.0,
        }
    }

    fn hide(&mut self) {
        self.window.hide();
        self.front = None;
        self.behind = None;
        self.backdrop = None;
    }

    /// Reads the screen behind the glass. Returns true if it changed.
    fn look_behind(&mut self, w: i32, h: i32, allowed: bool) -> bool {
        if !allowed {
            return self.backdrop.take().is_some();
        }
        let (x, y) = (self.window.x, self.window.y);
        let Some(seen) = screen::capture(IRect::new(x, y, x + w, y + h)) else {
            return false;
        };
        let same = self
            .behind
            .as_ref()
            .is_some_and(|b| b.w == w && b.h == h && b.data == seen.data);
        if !same {
            self.backdrop = Some(Backdrop::new(seen.clone(), self.scale));
            self.behind = Some(seen);
        }
        !same
    }

    fn paint(
        &mut self,
        draw: impl Fn(f32, Theme) -> Image,
        glass: Glass,
        redraw: bool,
        see_through: bool,
    ) {
        if redraw || self.front.is_none() {
            self.front = Some(draw(self.scale, self.theme));
        }
        let (w, h) = self.front.as_ref().map_or((0, 0), |f| (f.w, f.h));
        let changed = self.look_behind(w, h, see_through);
        let theme = self
            .backdrop
            .as_ref()
            .map_or(theme::DARK, |b| b.theme(self.theme));
        if theme != self.theme {
            self.theme = theme;
            self.front = Some(draw(self.scale, theme));
        } else if !changed && !redraw && self.window.is_visible() {
            return;
        }
        if let Some(front) = &self.front {
            let backdrop = self.backdrop.as_ref();
            let image = glass::compose(front, backdrop, glass, &self.theme, self.scale);
            self.window.show_image(&image);
        }
    }

    /// Position inside the glass, in units, of a window pixel.
    fn local(&self, at: Point) -> Point {
        at * (1.0 / self.scale) - pt(MARGIN, MARGIN)
    }
}

/// The parts of the system the session can use.
struct Desktop {
    canvas: Layered,
    toolbar: Piece,
    pens: Piece,
    colors: Piece,
    board: Piece,
    summary: Piece,
    tip: Piece,
    toast: Piece,
    picker: Layered,
    loupe: Layered,
    monitors: Vec<Monitor>,
    /// The monitor worked on.
    monitor: usize,
    /// The app that had the keyboard before we took it.
    previous: HWND,
    interactive: bool,
    /// Everything on screen when the color dropper started.
    snapshot: Option<(IRect, Image)>,
    message: Option<String>,
    /// Our own windows are invisible to screen capture.
    excluded: bool,
    quitting: bool,
    /// Work going on in the background.
    job: Option<JoinHandle<io::Result<Vec<PathBuf>>>>,
}

impl Desktop {
    fn pieces(&mut self) -> [&mut Piece; 7] {
        [
            &mut self.toolbar,
            &mut self.pens,
            &mut self.colors,
            &mut self.board,
            &mut self.summary,
            &mut self.tip,
            &mut self.toast,
        ]
    }

    fn monitor(&self) -> Monitor {
        self.monitors[self.monitor.min(self.monitors.len() - 1)].clone()
    }

    fn set_excluded(&mut self, on: bool) {
        let mut all = true;
        for p in self.pieces() {
            all &= p.window.exclude_from_capture(on);
        }
        self.excluded = on && all;
        // These two are never worth showing to students.
        self.picker.exclude_from_capture(true);
        self.loupe.exclude_from_capture(true);
    }

    fn is_ours(&self, hwnd: HWND) -> bool {
        [
            self.canvas.hwnd,
            self.picker.hwnd,
            self.loupe.hwnd,
            self.toolbar.window.hwnd,
            self.pens.window.hwnd,
            self.colors.window.hwnd,
            self.board.window.hwnd,
            self.summary.window.hwnd,
        ]
        .contains(&hwnd)
    }

    fn take_keyboard(&mut self, hwnd: HWND) {
        unsafe {
            let current = GetForegroundWindow();
            if !current.is_null() && !self.is_ours(current) {
                self.previous = current;
            }
            SetForegroundWindow(hwnd);
            SetFocus(hwnd);
        }
    }

    fn give_keyboard_back(&mut self) {
        unsafe {
            if self.is_ours(GetForegroundWindow()) && IsWindow(self.previous) != 0 {
                SetForegroundWindow(self.previous);
            }
        }
    }

    /// A picture of the desktop without any of our tools.
    fn clean_capture(&mut self, area: IRect) -> Option<Image> {
        if self.excluded {
            return screen::capture(area);
        }
        // Shown to students or on an old Windows: step out of the picture.
        let shown: Vec<HWND> = self
            .pieces()
            .iter()
            .filter(|p| p.window.is_visible())
            .map(|p| p.window.hwnd)
            .collect();
        unsafe {
            for h in &shown {
                ShowWindow(*h, SW_HIDE);
            }
            DwmFlush();
            DwmFlush();
        }
        let picture = screen::capture(area);
        for h in &shown {
            unsafe { ShowWindow(*h, SW_SHOWNOACTIVATE) };
        }
        picture
    }

    fn stop_picking(&mut self) {
        self.picker.hide();
        self.loupe.hide();
        self.snapshot = None;
        if self.interactive {
            unsafe { SetForegroundWindow(self.canvas.hwnd) };
        } else {
            self.give_keyboard_back();
        }
    }

    fn picked_at(&self, (x, y): (i32, i32)) -> Option<Color> {
        let (area, image) = self.snapshot.as_ref()?;
        image.color_at(x - area.x0, y - area.y0)
    }

    fn show_loupe(&mut self, (x, y): (i32, i32)) {
        let Some((area, image)) = &self.snapshot else {
            return;
        };
        let scale = self
            .monitors
            .iter()
            .find(|m| m.area.contains(x, y))
            .map_or(1.0, |m| m.scale);
        let half = loupe::SPAN / 2;
        let mut pixels = Image::new(loupe::SPAN, loupe::SPAN);
        for v in 0..loupe::SPAN {
            for u in 0..loupe::SPAN {
                let c = image.color_at(x - area.x0 + u - half, y - area.y0 + v - half);
                pixels.data[(v * loupe::SPAN + u) as usize] = c.unwrap_or(Color::BLACK).opaque();
            }
        }
        let picture = loupe::render(&pixels, scale);
        let c = (loupe::center() * scale) as i32;
        self.loupe.move_to(x - c, y - c);
        self.loupe.show_image(&picture);
    }
}

impl Host for Desktop {
    fn target(&mut self) -> Target {
        let m = self.monitor();
        Target {
            w: m.area.width(),
            h: m.area.height(),
            key: m.name,
            scale: m.scale,
        }
    }

    fn capture(&mut self) -> Option<Image> {
        let area = self.monitor().area;
        self.clean_capture(area)
    }

    fn show_canvas(&mut self, interactive: bool) {
        let area = self.monitor().area;
        self.canvas.move_to(area.x0, area.y0);
        self.canvas.resize(area.width(), area.height());
        self.canvas.set_click_through(!interactive);
        let was = std::mem::replace(&mut self.interactive, interactive);
        if !interactive {
            if was {
                self.give_keyboard_back();
            }
        } else if self.canvas.is_visible() {
            self.take_keyboard(self.canvas.hwnd);
        }
    }

    fn hide_canvas(&mut self) {
        self.interactive = false;
        self.give_keyboard_back();
        self.canvas.hide();
    }

    fn start_picking(&mut self) {
        let all = self
            .monitors
            .iter()
            .fold(IRect::EMPTY, |r, m| r.union(&m.area));
        let Some(picture) = self.clean_capture(all) else {
            return;
        };
        self.snapshot = Some((all, picture));
        let hwnd = self.picker.hwnd;
        unsafe {
            // A nearly invisible sheet over every screen catches the click.
            SetLayeredWindowAttributes(hwnd, 0, 1, LWA_ALPHA);
            SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                all.x0,
                all.y0,
                all.width(),
                all.height(),
                SWP_NOACTIVATE,
            );
        }
        self.picker.show();
        self.take_keyboard(hwnd);
        let mut p = unsafe { zeroed() };
        unsafe { GetCursorPos(&mut p) };
        self.show_loupe((p.x, p.y));
        self.loupe.raise();
    }

    fn color_at(&mut self, x: i32, y: i32) -> Option<Color> {
        let area = self.monitor().area;
        screen::color_at(area.x0 + x, area.y0 + y)
    }

    fn copy_picture(&mut self, image: &Image, png: &[u8]) -> bool {
        clipboard::copy(self.toolbar.window.hwnd, image, png)
    }

    fn copy_files(&mut self, files: &[PathBuf]) -> bool {
        clipboard::copy_files(self.toolbar.window.hwnd, files)
    }

    fn open_folder(&mut self, folder: &Path) {
        files::open_folder(folder);
    }

    fn pictures_folder(&mut self) -> Option<PathBuf> {
        files::pictures_folder()
    }

    fn clock(&mut self) -> Clock {
        files::clock()
    }

    fn run(&mut self, job: Job) {
        // Window handles are plain numbers for the system, just not for Rust.
        let toolbar = self.toolbar.window.hwnd as isize;
        self.job = Some(std::thread::spawn(move || {
            let result = job();
            unsafe { PostMessageW(toolbar as HWND, events::WM_JOB_DONE, 0, 0) };
            result
        }));
    }

    fn paste_into_previous_app(&mut self) {
        // Give the other app a moment to get the keyboard first.
        unsafe { SetTimer(self.toolbar.window.hwnd, TIMER_PASTE, 120, None) };
    }

    fn toast(&mut self, message: &str) {
        self.message = Some(message.to_string());
    }

    fn load(&mut self, name: &str) -> Option<Vec<u8>> {
        files::load(name)
    }

    fn store(&mut self, name: &str, data: &[u8]) {
        files::store(name, data);
    }

    fn quit(&mut self) {
        self.quitting = true;
    }
}

/// What the mouse button is doing to a floating window.
enum Hold {
    None,
    /// Pressed on something that moves the window once the mouse does.
    Moving {
        role: Role,
        from: (i32, i32),
        origin: (i32, i32),
        moved: bool,
    },
    Button(Action),
    Panel(PanelKind, panel::Grab),
}

struct App {
    session: Session,
    desk: Desktop,
    started: Instant,
    last_frame: Instant,
    /// When the last mouse or pen sample was used, on the session's clock.
    last_sample: f64,
    hold: Hold,
    hover: Option<(Role, Point)>,
    tip_for: Option<Action>,
    redraw: bool,
    calm: u32,
    cursor: HCURSOR,
    cursor_for: (i32, Tool, Color),
}

fn role_of(kind: PanelKind) -> Role {
    match kind {
        PanelKind::Pens => Role::Pens,
        PanelKind::Colors => Role::Colors,
        PanelKind::Board => Role::Board,
        PanelKind::Summary => Role::Summary,
    }
}

fn kind_of(role: Role) -> Option<PanelKind> {
    PanelKind::ALL.into_iter().find(|k| role_of(*k) == role)
}

impl App {
    fn new() -> Option<App> {
        let monitors = screen::monitors();
        if monitors.is_empty() {
            return None;
        }
        let canvas = Layered::new(Role::Canvas, null_mut());
        let owner = canvas.hwnd;
        let mut desk = Desktop {
            toolbar: Piece::new(Role::Toolbar, owner),
            pens: Piece::new(Role::Pens, owner),
            colors: Piece::new(Role::Colors, owner),
            board: Piece::new(Role::Board, owner),
            summary: Piece::new(Role::Summary, owner),
            tip: Piece::new(Role::Tip, owner),
            toast: Piece::new(Role::Toast, owner),
            picker: Layered::new(Role::Picker, owner),
            loupe: Layered::new(Role::Loupe, owner),
            canvas,
            monitors,
            monitor: 0,
            previous: null_mut(),
            interactive: false,
            snapshot: None,
            message: None,
            excluded: false,
            quitting: false,
            job: None,
        };
        unsafe {
            // A full screen layer is not a full screen app: keep the taskbar
            // and notifications as they are.
            SetPropW(desk.canvas.hwnd, wide("NonRudeHWND").as_ptr(), 1 as _);
            // No ripples or press-and-hold delay under a pen.
            let tablet = wide("MicrosoftTabletPenServiceProperty");
            SetPropW(desk.canvas.hwnd, tablet.as_ptr(), 0x0101_0001 as _);
        }
        let mut session = Session::new(&mut desk);
        session.model.screens = desk.monitors.len();
        session.model.screen = session.model.screen.min(desk.monitors.len() - 1);
        desk.monitor = session.model.screen;
        desk.set_excluded(session.model.hidden_from_share);
        let now = Instant::now();
        let mut app = App {
            session,
            desk,
            started: now,
            last_frame: now,
            last_sample: 0.0,
            hold: Hold::None,
            hover: None,
            tip_for: None,
            redraw: true,
            calm: 0,
            cursor: null_mut(),
            cursor_for: (0, Tool::Pointer, Color::BLACK),
        };
        app.place_toolbar(app.session.settings.toolbar);
        app.register_shortcuts();
        app.set_timer(TIMER_GLASS, 100);
        app.set_timer(TIMER_SAVE, 5000);
        Some(app)
    }

    fn now(&self) -> f64 {
        self.started.elapsed().as_secs_f64()
    }

    fn set_timer(&self, id: usize, ms: u32) {
        unsafe { SetTimer(self.desk.toolbar.window.hwnd, id, ms, None) };
    }

    fn stop_timer(&self, id: usize) {
        unsafe { KillTimer(self.desk.toolbar.window.hwnd, id) };
    }

    fn register_shortcuts(&mut self) {
        let mut taken = Vec::new();
        for (i, s) in self.session.settings.shortcuts.iter().enumerate() {
            let vk = s.key.to_ascii_uppercase() as u32;
            let mods = MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT;
            let hwnd = self.desk.toolbar.window.hwnd;
            if unsafe { RegisterHotKey(hwnd, i as i32, mods, vk) } == 0 {
                taken.push(format!("Ctrl+Shift+{}", s.key));
            }
        }
        if !taken.is_empty() {
            let list = taken.join(", ");
            self.desk.toast(&format!("Another app already uses {list}"));
        }
    }

    // ---- floating windows ------------------------------------------------

    fn monitor_at(&self, x: i32, y: i32) -> usize {
        let away = |m: &Monitor| {
            let dx = (m.area.x0 - x).max(x - m.area.x1 + 1).max(0) as i64;
            let dy = (m.area.y0 - y).max(y - m.area.y1 + 1).max(0) as i64;
            dx * dx + dy * dy
        };
        let list = &self.desk.monitors;
        (0..list.len()).min_by_key(|&i| away(&list[i])).unwrap_or(0)
    }

    /// Keeps the glass itself, not its shadow, inside the screen.
    fn fit(&self, m: &Monitor, size: Point, x: i32, y: i32) -> (i32, i32) {
        let px = |v: f32| (v * m.scale) as i32;
        let gap = px(MARGIN) - px(4.0);
        let (w, h) = (px(size.x + 2.0 * MARGIN), px(size.y + 2.0 * MARGIN));
        let clamp = |v: i32, lo: i32, hi: i32| v.min(hi).max(lo);
        (
            clamp(x, m.work.x0 - gap, m.work.x1 + gap - w),
            clamp(y, m.work.y0 - gap, m.work.y1 + gap - h),
        )
    }

    fn toolbar_size(&self) -> Point {
        pt(toolbar::WIDTH, toolbar::height(&self.session.model))
    }

    fn place_toolbar(&mut self, at: Option<(i32, i32)>) {
        let size = self.toolbar_size();
        let index = at.map_or(self.desk.monitor, |(x, y)| self.monitor_at(x + 30, y + 30));
        let m = self.desk.monitors[index].clone();
        let (x, y) = at.unwrap_or((
            m.work.x0 + ((EDGE - MARGIN) * m.scale) as i32,
            (m.work.y0 + m.work.y1) / 2 - (size.y / 2.0 * m.scale) as i32,
        ));
        let (x, y) = self.fit(&m, size, x, y);
        self.desk.toolbar.scale = m.scale;
        self.desk.toolbar.window.move_to(x, y);
        self.redraw = true;
    }

    fn place_panel(&mut self, kind: PanelKind) {
        let pinned = self.session.model.popup != Some(kind);
        let size = panel::size(&self.session.model, kind);
        let kept = self.session.settings.panel_places.get(&kind).copied();
        let (m, x, y) = match kept.filter(|_| pinned) {
            Some((x, y)) => {
                let m = self.desk.monitors[self.monitor_at(x + 60, y + 60)].clone();
                (m, x, y)
            }
            // Photoshop's place for colors: the lower right corner.
            None if pinned => {
                let m = self.desk.monitor();
                let from = |far: i32, len: f32| far - ((len + MARGIN + EDGE) * m.scale) as i32;
                let (x, y) = (from(m.work.x1, size.x), from(m.work.y1, size.y));
                (m, x, y)
            }
            None => {
                let bar = &self.desk.toolbar;
                let m = self.desk.monitors[self.monitor_at(bar.window.x + 30, bar.window.y + 30)]
                    .clone();
                let s = bar.scale;
                let middle = bar.window.x + ((MARGIN + toolbar::WIDTH / 2.0) * s) as i32;
                let gap = 6.0;
                let x = if middle < (m.area.x0 + m.area.x1) / 2 {
                    bar.window.x + ((toolbar::WIDTH + gap) * s) as i32
                } else {
                    bar.window.x - ((size.x + gap) * s) as i32
                };
                let button = match kind {
                    PanelKind::Board => Action::Board,
                    PanelKind::Summary => Action::Summary,
                    _ => Action::Draw,
                };
                let anchor = toolbar::anchor(&self.session.model, button);
                (m, x, bar.window.y + ((anchor - 40.0) * s) as i32)
            }
        };
        let (x, y) = self.fit(&m, size, x, y);
        let piece = self.piece(role_of(kind));
        piece.scale = m.scale;
        piece.window.move_to(x, y);
    }

    fn piece(&mut self, role: Role) -> &mut Piece {
        match role {
            Role::Pens => &mut self.desk.pens,
            Role::Colors => &mut self.desk.colors,
            Role::Board => &mut self.desk.board,
            Role::Summary => &mut self.desk.summary,
            Role::Tip => &mut self.desk.tip,
            Role::Toast => &mut self.desk.toast,
            _ => &mut self.desk.toolbar,
        }
    }

    /// Shows the interface as the session wants it now.
    fn paint_interface(&mut self) {
        let redraw = std::mem::take(&mut self.redraw);
        let clear = self.desk.excluded;
        let hover = self.hover;
        for kind in PanelKind::ALL {
            let role = role_of(kind);
            if !self.session.model.shows(kind) {
                self.piece(role).hide();
                continue;
            }
            if !self.piece(role).window.is_visible() || (redraw && !self.is_moving(role)) {
                self.place_panel(kind);
            }
            let over = hover.filter(|(r, _)| *r == role).map(|(_, p)| p);
            let model = &self.session.model;
            let piece = match kind {
                PanelKind::Pens => &mut self.desk.pens,
                PanelKind::Colors => &mut self.desk.colors,
                PanelKind::Board => &mut self.desk.board,
                PanelKind::Summary => &mut self.desk.summary,
            };
            piece.paint(
                |s, t| panel::render(model, kind, over, s, t),
                panel::glass(over),
                redraw,
                clear,
            );
        }
        let over = hover.filter(|(r, _)| *r == Role::Toolbar).map(|(_, p)| p);
        let model = &self.session.model;
        let hit = over.and_then(|p| toolbar::hit(model, p));
        self.desk.toolbar.paint(
            |s, t| toolbar::render(model, hit, s, t),
            toolbar::glass(over),
            redraw,
            clear,
        );
        self.show_message();
    }

    fn is_moving(&self, which: Role) -> bool {
        matches!(self.hold, Hold::Moving { role, .. } if role == which)
    }

    fn show_message(&mut self) {
        let Some(message) = self.desk.message.take() else {
            return;
        };
        let m = self.desk.monitor();
        let (scale, clear) = (m.scale, self.desk.excluded);
        let toast = &mut self.desk.toast;
        // Start from scratch so that the glass sees the desktop, not itself.
        toast.hide();
        toast.scale = scale;
        let size = tip::render(&message, scale, true, toast.theme);
        toast.window.move_to(
            (m.area.x0 + m.area.x1 - size.w) / 2,
            m.work.y1 - size.h - (28.0 * scale) as i32,
        );
        toast.paint(
            |s, t| tip::render(&message, s, true, t),
            tip::glass(),
            true,
            clear,
        );
        self.set_timer(TIMER_TOAST, 3200);
    }

    fn show_tip(&mut self) {
        self.stop_timer(TIMER_TIP);
        let Some(action) = self.tip_for else { return };
        let bar = &self.desk.toolbar;
        let (s, x, y) = (bar.scale, bar.window.x, bar.window.y);
        let m = self.desk.monitors[self.monitor_at(x + 30, y + 30)].clone();
        let clear = self.desk.excluded;
        let image = tip::render(action.label(), s, false, theme::DARK);
        let left = x + ((toolbar::WIDTH + 4.0) * s) as i32;
        let left = if left + image.w > m.area.x1 {
            x - image.w + ((2.0 * MARGIN - 4.0) * s) as i32
        } else {
            left
        };
        let middle = toolbar::anchor(&self.session.model, action) + MARGIN;
        let top = y + (middle * s) as i32 - image.h / 2;
        let tip = &mut self.desk.tip;
        tip.hide();
        tip.scale = s;
        tip.window.move_to(left, top);
        tip.paint(
            |s, t| tip::render(action.label(), s, false, t),
            tip::glass(),
            true,
            clear,
        );
    }

    fn hide_tip(&mut self) {
        self.tip_for = None;
        self.stop_timer(TIMER_TIP);
        self.desk.tip.hide();
    }

    // ---- input -----------------------------------------------------------

    fn act(&mut self, action: Action) {
        self.hide_tip();
        self.note_pointer();
        self.session.act(&mut self.desk, action);
        self.after_action();
    }

    /// Zoom starts where the mouse is, even if it was over another window.
    fn note_pointer(&mut self) {
        let area = self.desk.monitor().area;
        let mut p = unsafe { zeroed() };
        unsafe { GetCursorPos(&mut p) };
        let bar = &self.desk.toolbar.window;
        let on_bar = (p.x - bar.x).abs() < 120 && self.hover.is_some();
        let at = if area.contains(p.x, p.y) && !on_bar {
            pt((p.x - area.x0) as f32, (p.y - area.y0) as f32)
        } else {
            pt(area.width() as f32 / 2.0, area.height() as f32 / 2.0)
        };
        self.session.hover(at);
        self.session.set_time(self.now());
    }

    fn after_action(&mut self) {
        let model = &self.session.model;
        if model.hidden_from_share != self.desk.excluded {
            let hidden = model.hidden_from_share;
            self.desk.set_excluded(hidden);
        }
        self.redraw = true;
    }

    fn floating_pointer(&mut self, role: Role, phase: Phase, at: Point, screen: (i32, i32)) {
        let local = self.piece(role).local(at);
        match phase {
            Phase::Down(MouseButton::Left) => {
                self.hide_tip();
                self.press_floating(role, local, screen);
            }
            Phase::Down(_) => {}
            Phase::Move => self.move_floating(role, local, screen),
            Phase::Up(_) => self.release_floating(role, local),
            Phase::Cancel => self.hold = Hold::None,
        }
    }

    fn press_floating(&mut self, role: Role, local: Point, screen: (i32, i32)) {
        let window = &self.piece(role).window;
        let moving = Hold::Moving {
            role,
            from: screen,
            origin: (window.x, window.y),
            moved: false,
        };
        if let Some(kind) = kind_of(role) {
            let (event, grab) = panel::press(&self.session.model, kind, local);
            self.hold = match (&event, grab) {
                (_, Some(grab)) => Hold::Panel(kind, grab),
                (None, None) => moving,
                _ => Hold::None,
            };
            if let Some(event) = event {
                self.panel_event(kind, event);
            }
        } else {
            self.hold = match toolbar::hit(&self.session.model, local) {
                Some(toolbar::Hit::Button(a)) => Hold::Button(a),
                Some(toolbar::Hit::Head) => moving,
                None => Hold::None,
            };
        }
    }

    fn panel_event(&mut self, kind: PanelKind, event: panel::Event) {
        self.note_pointer();
        self.session.panel_event(&mut self.desk, kind, event);
        self.after_action();
    }

    fn move_floating(&mut self, role: Role, local: Point, screen: (i32, i32)) {
        match &mut self.hold {
            Hold::Moving {
                role,
                from,
                origin,
                moved,
            } => {
                let (dx, dy) = (screen.0 - from.0, screen.1 - from.1);
                if !*moved && dx.abs().max(dy.abs()) < 4 {
                    return;
                }
                *moved = true;
                let (role, to) = (*role, (origin.0 + dx, origin.1 + dy));
                self.piece(role).window.move_to(to.0, to.1);
                self.redraw = true;
            }
            Hold::Panel(kind, grab) => {
                let kind = *kind;
                if let Some(event) = panel::drag(&self.session.model, grab, local) {
                    self.panel_event(kind, event);
                }
            }
            _ => {
                let old = self.hover.replace((role, local));
                let hit = |h: Option<(Role, Point)>| {
                    h.filter(|(r, _)| *r == Role::Toolbar)
                        .and_then(|(_, p)| toolbar::hit(&self.session.model, p))
                };
                let (before, after) = (hit(old), hit(self.hover));
                if before != after {
                    self.hide_tip();
                    if let Some(toolbar::Hit::Button(a)) = after {
                        self.tip_for = Some(a);
                        self.set_timer(TIMER_TIP, 550);
                    }
                }
                self.redraw = true;
            }
        }
    }

    fn release_floating(&mut self, role: Role, local: Point) {
        match std::mem::replace(&mut self.hold, Hold::None) {
            Hold::Button(action) => {
                // Sliding off a button before letting go cancels it.
                let hit = toolbar::hit(&self.session.model, local);
                if role == Role::Toolbar && hit == Some(toolbar::Hit::Button(action)) {
                    self.act(action);
                }
            }
            Hold::Moving {
                role: Role::Toolbar,
                moved: false,
                ..
            } => {
                self.session.fold();
                let w = &self.desk.toolbar.window;
                self.place_toolbar(Some((w.x, w.y)));
            }
            Hold::Moving {
                role, moved: true, ..
            } => self.dropped(role),
            _ => {}
        }
        self.redraw = true;
    }

    fn dropped(&mut self, role: Role) {
        let w = &self.piece(role).window;
        let at = (w.x, w.y);
        if let Some(kind) = kind_of(role) {
            // Moving a panel is how the user says "keep it".
            self.session.pin(kind);
            self.session.settings.panel_places.insert(kind, at);
            self.place_panel(kind);
            let w = &self.piece(role).window;
            let at = (w.x, w.y);
            self.session.settings.panel_places.insert(kind, at);
            return;
        }
        self.place_toolbar(Some(at));
        let w = &self.desk.toolbar.window;
        let at = (w.x, w.y);
        self.session.settings.toolbar = Some(at);
        // Taking the toolbar to another screen means working there.
        let index = self.monitor_at(at.0 + 30, at.1 + 30);
        if index != self.desk.monitor {
            self.desk.monitor = index;
            self.session.model.screen = index;
            self.session.move_to_target(&mut self.desk);
        }
    }

    fn handle(&mut self, event: Event) {
        let now = self.now();
        self.session.set_time(now);
        match event {
            Event::Pointer {
                role: Role::Canvas,
                phase,
                at,
                pressure,
                eraser,
                shift,
                alt,
                down,
                more,
                ..
            } => {
                // Samples that arrive together were measured one by one:
                // give each its share of the time gone by.
                let since = (now - self.last_sample).clamp(0.0, 0.1);
                let time = now - since * more as f64 / (more + 1) as f64;
                self.last_sample = time;
                let (phase, button) = match phase {
                    Phase::Down(b) => (Stroke::Down, b),
                    Phase::Up(b) => (Stroke::Up, b),
                    Phase::Move if !down => return self.session.hover(at),
                    Phase::Move => (Stroke::Move, MouseButton::Left),
                    Phase::Cancel => (Stroke::Cancel, MouseButton::Left),
                };
                let button = match button {
                    MouseButton::Left => Button::Main,
                    _ => Button::Pan,
                };
                let pointer = Pointer {
                    phase,
                    button,
                    at,
                    pressure,
                    eraser,
                    shift,
                    alt,
                    time,
                };
                self.session.pointer(&mut self.desk, pointer);
                if phase != Stroke::Move {
                    self.redraw = true;
                }
            }
            Event::Pointer {
                role: Role::Picker,
                phase,
                screen,
                ..
            } => match phase {
                Phase::Move => self.desk.show_loupe(screen),
                Phase::Down(b) => {
                    let color = self.desk.picked_at(screen);
                    self.desk.stop_picking();
                    let color = color.filter(|_| b == MouseButton::Left);
                    self.session.picked(&mut self.desk, color);
                    self.redraw = true;
                }
                _ => {}
            },
            Event::Pointer {
                role,
                phase,
                at,
                screen,
                ..
            } => self.floating_pointer(role, phase, at, screen),
            Event::Leave(role) => {
                if self.hover.is_some_and(|(r, _)| r == role) {
                    self.hover = None;
                    self.hide_tip();
                    self.redraw = true;
                }
            }
            Event::Wheel {
                notches,
                ctrl,
                screen: (x, y),
            } => {
                let area = self.desk.monitor().area;
                self.session
                    .hover(pt((x - area.x0) as f32, (y - area.y0) as f32));
                self.session.wheel(&mut self.desk, notches, ctrl);
                self.redraw = true;
            }
            Event::Key {
                vk,
                down,
                ctrl,
                shift,
            } => self.key(vk, down, ctrl, shift),
            Event::Char(c) => self.session.typed(c),
            Event::Hotkey(id) => {
                let shortcut = self.session.settings.shortcuts.get(id as usize);
                if let Some(action) = shortcut.map(|s| s.action) {
                    if self.desk.snapshot.is_none() {
                        self.act(action);
                    }
                }
            }
            Event::Timer(id) => self.timer(id),
            Event::ScreensChanged => self.screens_changed(),
            Event::SessionEnding => {
                self.session.save_all(&mut self.desk);
            }
            Event::JobDone => {
                if let Some(result) = self.desk.job.take().and_then(|j| j.join().ok()) {
                    self.session.exported(&mut self.desk, result);
                    self.redraw = true;
                }
            }
            Event::Wake => {
                self.session.model.collapsed = false;
                self.session.settings.toolbar = None;
                self.place_toolbar(None);
                self.desk.toast(&format!("{} is already open", brand::NAME));
            }
        }
    }

    fn key(&mut self, vk: u16, down: bool, ctrl: bool, shift: bool) {
        if self.desk.snapshot.is_some() {
            if down && vk == VK_ESCAPE {
                self.desk.stop_picking();
            }
            return;
        }
        if vk == VK_SPACE {
            return self.session.space(down);
        }
        if !down {
            return;
        }
        let key = match vk {
            VK_ESCAPE => Key::Escape,
            VK_RETURN => Key::Enter,
            VK_BACK => Key::Backspace,
            VK_DELETE => Key::Delete,
            VK_ADD | VK_OEM_PLUS => Key::Plus,
            VK_SUBTRACT | VK_OEM_MINUS => Key::Minus,
            VK_LEFT => Key::Left,
            VK_RIGHT => Key::Right,
            VK_UP => Key::Up,
            VK_DOWN => Key::Down,
            VK_A..=VK_Z => Key::Letter(vk as u8 as char),
            _ => return,
        };
        self.note_pointer();
        if self.session.key_down(&mut self.desk, key, ctrl, shift) {
            self.after_action();
        }
    }

    fn timer(&mut self, id: usize) {
        match id {
            TIMER_TOAST => {
                self.stop_timer(id);
                self.desk.toast.hide();
            }
            TIMER_TIP => self.show_tip(),
            TIMER_SAVE => self.session.autosave(&mut self.desk),
            TIMER_PASTE => {
                self.stop_timer(id);
                send_paste();
            }
            // The glass follows what happens behind it, painted below.
            _ => {}
        }
    }

    fn screens_changed(&mut self) {
        let monitors = screen::monitors();
        if monitors.is_empty() {
            return;
        }
        let name = self.desk.monitor().name;
        self.desk.monitors = monitors;
        self.desk.monitor = self
            .desk
            .monitors
            .iter()
            .position(|m| m.name == name)
            .unwrap_or(0);
        self.session.model.screens = self.desk.monitors.len();
        self.session.model.screen = self.desk.monitor;
        self.session.move_to_target(&mut self.desk);
        let w = &self.desk.toolbar.window;
        self.place_toolbar(Some((w.x, w.y)));
    }

    // ---- frames ----------------------------------------------------------

    fn update_cursor(&mut self) {
        let model = &self.session.model;
        let size = (self.session.tip_size() * 2.0) as i32;
        let wanted = (size, model.tool, model.color);
        if wanted == self.cursor_for && !self.cursor.is_null() {
            return;
        }
        self.cursor_for = wanted;
        let new = match model.tool {
            Tool::Text => unsafe { LoadCursorW(null_mut(), IDC_IBEAM) },
            tool => {
                let color = (tool == Tool::Draw).then_some(model.color);
                make_cursor(&loupe::pen_cursor(size as f32 / 2.0, color))
            }
        };
        events::set_canvas_cursor(new);
        let old = std::mem::replace(&mut self.cursor, new);
        // Shared system cursors ignore this.
        if !old.is_null() {
            unsafe { DestroyCursor(old) };
        }
    }

    fn paint_canvas(&mut self) {
        let dirty = self.session.compose(self.desk.canvas.pixels());
        if !dirty.is_empty() {
            self.desk.canvas.present(dirty);
        }
        if !self.desk.canvas.is_visible() {
            self.desk.canvas.show();
            if self.desk.interactive {
                self.desk.take_keyboard(self.desk.canvas.hwnd);
            }
        }
        self.last_frame = Instant::now();
    }

    /// Runs until the user closes the app.
    fn run(&mut self) {
        loop {
            let mut glass_due = false;
            unsafe {
                let mut msg: MSG = zeroed();
                while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                    if msg.message == WM_QUIT {
                        return;
                    }
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                    while let Some(event) = events::next() {
                        glass_due |= matches!(event, Event::Timer(TIMER_GLASS));
                        self.handle(event);
                    }
                }
            }
            if self.desk.quitting {
                return;
            }
            self.desk.monitor = self.session.model.screen;
            let now = self.now();
            self.session.tick(now);
            self.last_sample = self.last_sample.max(now);
            self.update_cursor();

            let since = self.last_frame.elapsed();
            let mut wait = u32::MAX;
            if self.session.needs_paint() {
                if since >= FRAME {
                    self.paint_canvas();
                } else {
                    wait = (FRAME - since).as_millis() as u32 + 1;
                }
            }
            if self.redraw || self.desk.message.is_some() {
                self.calm = 0;
                self.paint_interface();
            } else if glass_due && !self.session.is_animating() {
                self.refresh_glass();
            }
            if self.session.is_animating() {
                wait = wait.min(FRAME.as_millis() as u32);
            }
            unsafe {
                MsgWaitForMultipleObjects(0, null(), 0, wait, QS_ALLINPUT);
            }
        }
    }

    /// Looks behind the glass ten times a second while things move, and once
    /// a second when nothing does.
    fn refresh_glass(&mut self) {
        self.calm += 1;
        if self.calm > 20 && !self.calm.is_multiple_of(10) {
            return;
        }
        let before = self.desk.toolbar.behind.as_ref().map(|b| b.data.as_ptr());
        self.paint_interface();
        let after = self.desk.toolbar.behind.as_ref().map(|b| b.data.as_ptr());
        if before != after {
            self.calm = 0;
        }
    }
}

fn make_cursor(image: &Image) -> HCURSOR {
    unsafe {
        let (w, h) = (image.w, image.h);
        let color = CreateBitmap(w, h, 1, 32, image.data.as_ptr().cast());
        // Unused with transparency, but required.
        let blank = vec![0u8; ((w + 15) / 16 * 2 * h) as usize];
        let mask = CreateBitmap(w, h, 1, 1, blank.as_ptr().cast());
        let info = ICONINFO {
            fIcon: 0,
            xHotspot: w as u32 / 2,
            yHotspot: h as u32 / 2,
            hbmMask: mask,
            hbmColor: color,
        };
        let cursor = CreateIconIndirect(&info);
        DeleteObject(color);
        DeleteObject(mask);
        cursor
    }
}

fn send_paste() {
    let key = |vk: VIRTUAL_KEY, up: bool| {
        let mut input: INPUT = unsafe { zeroed() };
        input.r#type = INPUT_KEYBOARD;
        input.Anonymous.ki = KEYBDINPUT {
            wVk: vk,
            wScan: 0,
            dwFlags: if up { KEYEVENTF_KEYUP } else { 0 },
            time: 0,
            dwExtraInfo: 0,
        };
        input
    };
    let keys = [
        key(VK_CONTROL, false),
        key(VK_V, false),
        key(VK_V, true),
        key(VK_CONTROL, true),
    ];
    unsafe {
        SendInput(keys.len() as u32, keys.as_ptr(), size_of::<INPUT>() as i32);
    }
}

/// Leaves a trace of a crash that the user can send.
fn log_crashes() {
    std::panic::set_hook(Box::new(|info| {
        if let Some(folder) = files::data_folder() {
            let text = format!("{} {}\n{info}\n", brand::NAME, env!("CARGO_PKG_VERSION"));
            let _ = std::fs::write(folder.join("crash.txt"), text);
        }
    }));
}

pub fn run() {
    log_crashes();
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let class = wide(events::CLASS);
        // Only one toolbar at a time. The handle lives as long as the process.
        CreateMutexW(null(), 1, wide(&format!("{}Running", brand::ID)).as_ptr());
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let mut other = null_mut();
            loop {
                other = FindWindowExW(null_mut(), other, class.as_ptr(), null());
                if other.is_null() {
                    return;
                }
                if GetWindowLongPtrW(other, GWLP_USERDATA) == Role::Toolbar as isize {
                    PostMessageW(other, events::WM_WAKE, 0, 0);
                    return;
                }
            }
        }
        let info = WNDCLASSW {
            lpfnWndProc: Some(events::window_proc),
            hInstance: GetModuleHandleW(null()),
            lpszClassName: class.as_ptr(),
            ..zeroed()
        };
        RegisterClassW(&info);
    }
    if let Some(mut app) = App::new() {
        app.run();
    }
}
