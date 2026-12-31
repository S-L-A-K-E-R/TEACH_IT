//! Everything the app does, independent of the operating system.

use crate::brand;
use crate::class::{self, Added, Class};
use crate::host::{Host, Target};
use crate::settings::{self, Settings};
use std::collections::HashMap;
use std::io;
use std::path::PathBuf;
use std::rc::Rc;
use teach_core::brush::BrushKind;
use teach_core::canvas::{Background, Canvas};
use teach_core::color::Color;
use teach_core::document::{Document, Item};
use teach_core::geom::{pt, IRect, Point, View};
use teach_core::image::Image;
use teach_core::recognize::recognize;
use teach_core::smoothing::{InkPoint, StrokeBuilder};
use teach_core::text;
use teach_ui::flower::Petal;
use teach_ui::panel::{Event as PanelEvent, BLACKBOARD};
use teach_ui::{Action, Format, Model, PanelKind, Shot, Summary, Surface, Tool};

const ZOOM_START: f32 = 2.0;
const ZOOM_MAX: f32 = 12.0;
const BOARD_ZOOM: (f32, f32) = (0.2, 8.0);
/// How long to rest the pen for a drawing to become a clean shape.
const HOLD_SECONDS: f64 = 0.6;
/// Smallest drawing, in pixels, that is cleaned up by itself. Letters and
/// digits stay below; resting the pen works for smaller shapes too.
const SHAPE_SIZE: f32 = 110.0;
const HELD_SHAPE_SIZE: f32 = 24.0;
/// Time to confirm closing the app.
const QUIT_SECONDS: f64 = 4.0;
const RECENT_COLORS: usize = 28;
/// Room for the pictures of the summary panel, sharp on dense screens.
const SMALL: (i32, i32) = (150, 100);
const BOARD_FILE: &str = "board.json";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Main,
    /// Right or middle button: moves the view.
    Pan,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Down,
    Move,
    Up,
    /// The system took the pointer away; nothing should be kept.
    Cancel,
}

/// A mouse or pen sample in pixels of the drawing layer.
#[derive(Clone, Copy, Debug)]
pub struct Pointer {
    pub phase: Phase,
    pub button: Button,
    pub at: Point,
    /// 0 to 1 for pens, `None` for a mouse.
    pub pressure: Option<f32>,
    /// The eraser end of a pen.
    pub eraser: bool,
    pub shift: bool,
    pub alt: bool,
    /// Seconds, from any fixed origin.
    pub time: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Escape,
    Enter,
    Backspace,
    Delete,
    Plus,
    Minus,
    Left,
    Right,
    Up,
    Down,
    /// Upper case letter as printed on the user's keyboard.
    Letter(char),
}

enum Active {
    None,
    Stroke {
        builder: StrokeBuilder,
        /// `None` is the eraser.
        brush: Option<BrushKind>,
        last: Point,
        rest_since: f64,
        travelled: f32,
        held: bool,
    },
    /// A drawing that became a clean shape, waiting for the pen to lift.
    Snapped {
        drawn: Item,
        clean: Item,
    },
    /// Shift held: a straight line.
    Straight {
        from: Point,
        to: Point,
    },
    Text {
        text: String,
        at: Point,
    },
    Pan {
        last: Point,
    },
}

struct Animation {
    from: View,
    to: View,
    start: f64,
}

pub struct Session {
    pub settings: Settings,
    pub model: Model,
    class: Class,
    canvas: Option<Canvas>,
    target: Option<Target>,
    documents: HashMap<(Surface, String), Document>,
    board_view: View,
    active: Active,
    animation: Option<Animation>,
    pointer: Point,
    now: f64,
    space: bool,
    copied: bool,
    zoom_hint_shown: bool,
    unsaved_board: bool,
    quit_asked: f64,
    saved_settings: Vec<u8>,
    /// Small versions of the pictures shown in the summary panel.
    small: HashMap<PathBuf, Rc<Image>>,
    exporting: Option<Format>,
}

impl Session {
    pub fn new(host: &mut dyn Host) -> Session {
        let settings = Settings::parse(host.load(settings::FILE));
        let start = Petal {
            hue: 0.5,
            depth: 0.5,
            vivid: 1.0,
        };
        let model = Model {
            tool: Tool::Pointer,
            surface: Surface::Screen,
            popup: None,
            pinned: settings.pinned.clone(),
            dark_board: settings.dark_board,
            collapsed: settings.collapsed,
            brush: settings.brush,
            size: settings.size_of(settings.brush),
            smoothing: settings.smoothing,
            clean_shapes: settings.clean_shapes,
            color: settings.color,
            petal: Petal::nearest(settings.color, start),
            recent: settings.recent.clone(),
            can_undo: false,
            hidden_from_share: settings.hidden_from_share,
            can_redo: false,
            screens: 1,
            screen: settings.screen,
            summary: Summary {
                keep_copies: settings.keep_copies,
                ..Summary::default()
            },
        };
        let mut session = Session {
            settings,
            model,
            class: Class::parse(host.load(class::FILE)),
            canvas: None,
            target: None,
            documents: HashMap::new(),
            board_view: View::default(),
            active: Active::None,
            animation: None,
            pointer: pt(0.0, 0.0),
            now: 0.0,
            space: false,
            copied: false,
            zoom_hint_shown: false,
            unsaved_board: false,
            quit_asked: f64::NEG_INFINITY,
            saved_settings: Vec::new(),
            small: HashMap::new(),
            exporting: None,
        };
        session.show_class();
        session
    }

    // ---- what the host shows ---------------------------------------------

    /// Brings the pixels of the drawing layer up to date.
    pub fn compose(&mut self, out: &mut [u32]) -> IRect {
        let key = self.key();
        match &mut self.canvas {
            Some(canvas) => {
                let empty = Document::default();
                let doc = self.documents.get(&key).unwrap_or(&empty);
                canvas.compose(doc, out)
            }
            None => IRect::EMPTY,
        }
    }

    pub fn needs_paint(&self) -> bool {
        self.canvas.as_ref().is_some_and(Canvas::is_dirty)
    }

    /// Redraws everything, for a new or lost window.
    pub fn repaint(&mut self) {
        if let Some(c) = &mut self.canvas {
            c.invalidate_all();
        }
    }

    /// True while something moves by itself and [`tick`](Self::tick) is needed.
    pub fn is_animating(&self) -> bool {
        self.animation.is_some() || matches!(self.active, Active::Stroke { .. })
    }

    /// Diameter in pixels of what the current tool paints, for the cursor.
    pub fn tip_size(&self) -> f32 {
        let size = match self.model.tool {
            Tool::Erase => self.settings.eraser_size,
            _ => self.model.size,
        };
        size * self.dpi()
    }

    pub fn is_typing(&self) -> bool {
        matches!(self.active, Active::Text { .. })
    }

    // ---- actions ---------------------------------------------------------

    pub fn act(&mut self, host: &mut dyn Host, action: Action) {
        if !matches!(action, Action::Copy | Action::Save | Action::Undo) {
            self.commit_text();
        }
        let again = |m: &Model, tool: Tool, panel: PanelKind| {
            // A second press on the current tool closes its panel, and a
            // panel that already floats somewhere does not open twice.
            let open = m.tool == tool && m.popup == Some(panel);
            (!open && !m.pinned.contains(&panel)).then_some(panel)
        };
        match action {
            Action::Pointer => {
                self.model.popup = None;
                self.leave_surface(host);
            }
            Action::Draw => {
                let panel = again(&self.model, Tool::Draw, PanelKind::Pens);
                self.use_tool(host, Tool::Draw);
                self.model.popup = panel;
            }
            Action::Text => self.use_tool(host, Tool::Text),
            Action::Erase => self.use_tool(host, Tool::Erase),
            Action::Colors => {
                // Hidden with the mouse tool, so bring it back rather than
                // close something the user cannot see.
                if self.model.tool == Tool::Pointer {
                    self.pin(PanelKind::Colors);
                    self.use_tool(host, Tool::Draw);
                } else if self.model.pinned.contains(&PanelKind::Colors) {
                    self.close_panel(PanelKind::Colors);
                } else {
                    self.pin(PanelKind::Colors);
                }
            }
            Action::PickColor => {
                self.model.popup = None;
                host.start_picking();
            }
            Action::Zoom => self.toggle_zoom(host),
            Action::Board => {
                let open = self.model.popup == Some(PanelKind::Board);
                if self.model.surface != Surface::Board {
                    self.toggle_board(host);
                }
                self.model.popup = (!open).then_some(PanelKind::Board);
            }
            Action::ToggleBoard => self.toggle_board(host),
            Action::Undo => {
                if self.is_typing() {
                    self.drop_active();
                } else {
                    self.edit(|d| d.undo());
                }
            }
            Action::Redo => self.edit(|d| d.redo()),
            Action::Clear => self.edit(|d| d.clear()),
            Action::Copy => self.copy(host),
            Action::Save => self.keep(host),
            Action::Summary => {
                let open = self.model.shows(PanelKind::Summary);
                self.close_panel(PanelKind::Summary);
                if !open {
                    self.model.popup = Some(PanelKind::Summary);
                    self.show_class();
                }
            }
            Action::ToggleHidden => {
                self.model.hidden_from_share = !self.model.hidden_from_share;
                host.toast(if self.model.hidden_from_share {
                    "Students no longer see the toolbar"
                } else {
                    "Students can now see the toolbar"
                });
            }
            Action::NextScreen => {
                self.model.screen = (self.model.screen + 1) % self.model.screens.max(1);
                self.move_to_target(host);
                host.toast(&format!("Working on screen {}", self.model.screen + 1));
            }
            Action::Quit => {
                // The button sits next to others: one slip must not end it.
                if self.now - self.quit_asked < QUIT_SECONDS {
                    self.save_all(host);
                    host.quit();
                } else {
                    self.quit_asked = self.now;
                    host.toast(&format!("Click again to close {}", brand::NAME));
                }
            }
        }
        self.settle(host);
    }

    pub fn panel_event(&mut self, host: &mut dyn Host, kind: PanelKind, event: PanelEvent) {
        let m = &mut self.model;
        match event {
            PanelEvent::Brush(b) => {
                m.brush = b;
                m.size = self.settings.size_of(b);
            }
            PanelEvent::Size(s) => {
                m.size = s;
                self.settings.sizes.insert(m.brush, s);
            }
            PanelEvent::Board(dark) => self.set_dark_board(dark),
            PanelEvent::Smoothing(s) => m.smoothing = s,
            PanelEvent::CleanShapes => m.clean_shapes = !m.clean_shapes,
            PanelEvent::Petal(p) => {
                m.petal = p;
                m.color = p.color();
                self.refresh_text();
            }
            PanelEvent::Color(c) => self.set_color(c),
            PanelEvent::Close => self.close_panel(kind),
            PanelEvent::Shot(i) => {
                self.class.toggle(i);
                self.class_changed(host);
            }
            PanelEvent::Page(page) => {
                m.summary.page = page;
                self.show_class();
            }
            PanelEvent::KeepCopies => m.summary.keep_copies = !m.summary.keep_copies,
            PanelEvent::Export(format) => self.export(host, format),
            PanelEvent::OpenFolder => {
                if let Some(folder) = self.class.folder() {
                    host.open_folder(folder);
                }
            }
            PanelEvent::NewClass => {
                self.class.start_new();
                self.class_changed(host);
                host.toast("New class. The pictures before stay in their folder");
            }
            PanelEvent::LastClass => {
                self.class.go_back();
                self.class_changed(host);
            }
            PanelEvent::Do(a) => {
                self.model.popup = None;
                self.act(host, a);
            }
        }
    }

    pub fn set_color(&mut self, color: Color) {
        self.model.petal = Petal::nearest(color, self.model.petal);
        self.model.color = color;
        self.refresh_text();
    }

    /// The color dropper found something. `None` when the user gave up.
    pub fn picked(&mut self, host: &mut dyn Host, color: Option<Color>) {
        let Some(color) = color else { return };
        self.set_color(color);
        if matches!(self.model.tool, Tool::Pointer | Tool::Erase) {
            self.use_tool(host, Tool::Draw);
        }
    }

    pub fn fold(&mut self) {
        self.model.collapsed = !self.model.collapsed;
        self.model.popup = None;
    }

    /// Keeps a panel open where the user put it.
    pub fn pin(&mut self, kind: PanelKind) {
        if self.model.popup == Some(kind) {
            self.model.popup = None;
        }
        if !self.model.pinned.contains(&kind) {
            self.model.pinned.push(kind);
        }
    }

    pub fn close_panel(&mut self, kind: PanelKind) {
        self.model.pinned.retain(|k| *k != kind);
        if self.model.popup == Some(kind) {
            self.model.popup = None;
        }
    }

    fn use_tool(&mut self, host: &mut dyn Host, tool: Tool) {
        self.model.popup = None;
        self.model.tool = tool;
        if self.canvas.is_none() {
            self.open(host, Surface::Screen, None);
        } else {
            self.sync_input(host);
        }
    }

    // ---- surfaces --------------------------------------------------------

    fn key(&self) -> (Surface, String) {
        // Boards are the same on every screen; screen drawings are not.
        let screen = match (self.model.surface, &self.target) {
            (Surface::Screen | Surface::Zoom, Some(t)) => t.key.clone(),
            _ => String::new(),
        };
        (self.model.surface, screen)
    }

    fn open(&mut self, host: &mut dyn Host, surface: Surface, picture: Option<Image>) {
        let target = host.target();
        let (w, h) = (target.w, target.h);
        self.model.surface = surface;
        self.target = Some(target);
        let background = match surface {
            Surface::Screen => Background::Clear {
                catch_input: self.model.tool != Tool::Pointer,
            },
            Surface::Board => board_background(self.model.dark_board),
            Surface::Zoom => match picture {
                Some(p) => Background::Picture(p),
                None => Background::Solid(Color::BLACK),
            },
        };
        let mut canvas = Canvas::new(w, h, background);
        if surface == Surface::Board {
            let key = self.key();
            self.documents.entry(key).or_insert_with(|| {
                let items: Option<Vec<Item>> = host
                    .load(BOARD_FILE)
                    .and_then(|d| serde_json::from_slice(&d).ok());
                Document::from_items(items.unwrap_or_default())
            });
            canvas.set_view(self.board_view);
        }
        self.canvas = Some(canvas);
        self.sync_input(host);
    }

    fn sync_input(&mut self, host: &mut dyn Host) {
        let interactive = self.model.tool != Tool::Pointer;
        if let Some(c) = &mut self.canvas {
            if let Background::Clear { catch_input } = c.background() {
                if *catch_input != interactive {
                    c.set_background(Background::Clear {
                        catch_input: interactive,
                    });
                }
            }
            host.show_canvas(interactive);
        }
        self.settle(host);
    }

    /// Releases the drawing layer when there is nothing left to show, which is
    /// what keeps the app tiny between two explanations.
    fn settle(&mut self, host: &mut dyn Host) {
        let doc_empty = self
            .documents
            .get(&self.key())
            .is_none_or(Document::is_empty);
        if self.model.tool == Tool::Pointer
            && self.model.surface == Surface::Screen
            && doc_empty
            && self.canvas.is_some()
        {
            self.canvas = None;
            host.hide_canvas();
        }
        let doc = self.documents.get(&self.key());
        self.model.can_undo = doc.is_some_and(Document::can_undo);
        self.model.can_redo = doc.is_some_and(Document::can_redo);
    }

    /// Back to the live screen with the mouse free. Screen drawings stay.
    fn leave_surface(&mut self, host: &mut dyn Host) {
        self.commit_text();
        self.model.tool = Tool::Pointer;
        if self.model.surface == Surface::Screen {
            self.sync_input(host);
            return;
        }
        self.close_board(host);
        self.show_screen(host);
    }

    /// Shows the live screen again, with what was drawn on it if anything.
    fn show_screen(&mut self, host: &mut dyn Host) {
        self.model.surface = Surface::Screen;
        self.target = Some(host.target());
        self.canvas = None;
        let has_ink = self
            .documents
            .get(&self.key())
            .is_some_and(|d| !d.is_empty());
        if has_ink || self.model.tool != Tool::Pointer {
            self.open(host, Surface::Screen, None);
        } else {
            host.hide_canvas();
        }
        self.settle(host);
    }

    fn close_board(&mut self, host: &mut dyn Host) {
        self.animation = None;
        self.save_board(host);
        if self.model.surface == Surface::Board {
            self.board_view = self.view();
        }
        if self.model.surface == Surface::Zoom {
            let key = self.key();
            self.documents.remove(&key);
        }
    }

    fn toggle_board(&mut self, host: &mut dyn Host) {
        self.model.popup = None;
        if self.model.surface == Surface::Board {
            return self.leave_surface(host);
        }
        self.close_board(host);
        if self.model.tool == Tool::Pointer {
            self.model.tool = Tool::Draw;
        }
        self.open(host, Surface::Board, None);
    }

    /// Same board, other background. Writing stays and stays readable.
    fn set_dark_board(&mut self, dark: bool) {
        self.model.dark_board = dark;
        if self.model.surface == Surface::Board {
            if let Some(c) = &mut self.canvas {
                c.set_background(board_background(dark));
            }
        }
        // The pen shows the color it will really write with.
        let color = self.model.color.readable_on(dark);
        if color != self.model.color {
            self.set_color(color);
        }
        self.refresh_text();
    }

    fn toggle_zoom(&mut self, host: &mut dyn Host) {
        self.model.popup = None;
        match self.model.surface {
            Surface::Zoom => return self.leave_surface(host),
            // A board is zoomed in place.
            Surface::Board => {
                let v = self.view();
                let to = if v.scale == 1.0 {
                    v.zoomed_at(self.pointer, ZOOM_START)
                } else {
                    View::default()
                };
                return self.animate_to(to);
            }
            Surface::Screen => {}
        }
        let Some(picture) = host.capture() else {
            host.toast("Windows did not let me read this screen");
            return;
        };
        if self.model.tool == Tool::Pointer {
            self.model.tool = Tool::Draw;
        }
        let (w, h) = (picture.w as f32, picture.h as f32);
        self.open(host, Surface::Zoom, Some(picture));
        let to = View::default()
            .zoomed_at(self.pointer, ZOOM_START)
            .clamped_to_cover(w, h);
        self.animate_to(to);
        if !self.zoom_hint_shown {
            self.zoom_hint_shown = true;
            host.toast("Scroll to zoom, hold the right button to move, Esc to leave");
        }
    }

    /// Follows the user to another screen.
    pub fn move_to_target(&mut self, host: &mut dyn Host) {
        let target = host.target();
        if self.target.as_ref() == Some(&target) {
            return;
        }
        self.drop_active();
        match self.model.surface {
            // The picture belongs to the old screen.
            Surface::Zoom => self.leave_surface(host),
            Surface::Screen => self.show_screen(host),
            Surface::Board => {
                self.close_board(host);
                self.open(host, Surface::Board, None);
            }
        }
    }

    // ---- pointer ---------------------------------------------------------

    /// Tells the time, in seconds, before anything that depends on it.
    pub fn set_time(&mut self, now: f64) {
        self.now = self.now.max(now);
    }

    /// Where the mouse is, even when it only hovers. Zoom starts from there.
    pub fn hover(&mut self, at: Point) {
        self.pointer = at;
    }

    pub fn pointer(&mut self, host: &mut dyn Host, p: Pointer) {
        self.pointer = p.at;
        self.now = self.now.max(p.time);
        let Some(canvas) = &self.canvas else { return };
        let view = canvas.view();
        let at = view.to_canvas(p.at);
        match p.phase {
            Phase::Down => {
                self.model.popup = None;
                self.press(host, p, at);
            }
            Phase::Move => self.moved(p, at),
            Phase::Up => {
                self.moved(p, at);
                self.release();
            }
            Phase::Cancel => {
                if !self.is_typing() {
                    self.drop_active();
                }
            }
        }
        self.settle(host);
    }

    fn press(&mut self, host: &mut dyn Host, p: Pointer, at: Point) {
        self.commit_text();
        // A second button in the middle of a stroke must not cut it.
        if !matches!(self.active, Active::None) {
            return;
        }
        if p.button == Button::Pan || self.space {
            if self.model.surface != Surface::Screen {
                self.animation = None;
                self.active = Active::Pan { last: p.at };
            }
            return;
        }
        if p.alt {
            if let Some(c) = host.color_at(p.at.x as i32, p.at.y as i32) {
                self.set_color(c);
            }
            return;
        }
        self.finish_animation();
        let at = self
            .canvas
            .as_ref()
            .map_or(at, |c| c.view().to_canvas(p.at));
        let unit = self.unit();
        match self.model.tool {
            Tool::Pointer => {}
            Tool::Draw if p.shift => self.active = Active::Straight { from: at, to: at },
            Tool::Draw | Tool::Erase => {
                let erase = self.model.tool == Tool::Erase || p.eraser;
                let brush = (!erase).then_some(self.model.brush);
                let (spec, size) = match brush {
                    Some(b) => (b.spec(), self.model.size),
                    // No pressure and no taper, as an eraser needs.
                    None => (BrushKind::Highlighter.spec(), self.settings.eraser_size),
                };
                let builder = StrokeBuilder::new(
                    spec,
                    size * self.dpi() * unit,
                    unit,
                    if erase { 0.0 } else { self.model.smoothing },
                    at,
                    p.pressure,
                    p.time,
                );
                self.active = Active::Stroke {
                    builder,
                    brush,
                    last: p.at,
                    rest_since: p.time,
                    travelled: 0.0,
                    held: false,
                };
                self.grow();
            }
            Tool::Text => {
                let half = text::line_height(self.text_size()) / 2.0;
                self.active = Active::Text {
                    text: String::new(),
                    at: at - pt(0.0, half),
                };
                self.refresh_text();
            }
        }
    }

    fn moved(&mut self, p: Pointer, at: Point) {
        match &mut self.active {
            Active::Stroke {
                builder,
                last,
                rest_since,
                travelled,
                held,
                ..
            } => {
                let d = p.at.distance(*last);
                if d > 3.0 {
                    *travelled += d;
                    *last = p.at;
                    *rest_since = p.time;
                    *held = false;
                }
                if builder.push(at, p.pressure, p.time) {
                    self.grow();
                }
            }
            Active::Straight { from, to } => {
                *to = straighten(*from, at);
                if let (Some(item), Some(c)) = (self.straight_item(), &mut self.canvas) {
                    c.replace_wet(&item, None);
                }
            }
            Active::Pan { last } => {
                let by = p.at - *last;
                *last = p.at;
                let mut v = self.view();
                v.offset = v.offset + by;
                self.set_view(v);
            }
            _ => {}
        }
    }

    fn release(&mut self) {
        match std::mem::replace(&mut self.active, Active::None) {
            Active::Stroke { builder, brush, .. } => {
                let points = builder.finish();
                let Some(brush) = brush else {
                    return self.add(Item::Erase { points });
                };
                let clean = self.clean_shape(&points, brush, SHAPE_SIZE);
                self.add(Item::Stroke {
                    brush,
                    color: self.model.color,
                    curved: true,
                    lines: vec![points],
                });
                if let Some(clean) = clean {
                    self.replace_last(clean);
                }
            }
            Active::Snapped { drawn, clean } => {
                self.add(drawn);
                self.replace_last(clean);
            }
            Active::Straight { from, to } => {
                self.active = Active::Straight { from, to };
                let item = self.straight_item();
                self.active = Active::None;
                match item {
                    Some(item) if from.distance(to) > 4.0 * self.unit() => self.add(item),
                    _ => self.drop_active(),
                }
            }
            text @ Active::Text { .. } => self.active = text,
            Active::Pan { .. } | Active::None => {}
        }
    }

    pub fn wheel(&mut self, host: &mut dyn Host, notches: f32, ctrl: bool) {
        if self.model.surface == Surface::Screen || ctrl {
            self.resize_tip(notches);
        } else {
            let base = self.animation.as_ref().map_or(self.view(), |a| a.to);
            let (lo, hi) = self.zoom_range();
            let scale = (base.scale * 1.25f32.powf(notches)).clamp(lo, hi);
            let to = self.clamp_view(base.zoomed_at(self.pointer, scale));
            self.animate_to(to);
        }
        self.settle(host);
    }

    fn resize_tip(&mut self, steps: f32) {
        let k = 1.12f32.powf(steps);
        match self.model.tool {
            Tool::Erase => {
                self.settings.eraser_size = (self.settings.eraser_size * k).clamp(6.0, 200.0);
            }
            Tool::Text => {
                self.settings.text_size = (self.settings.text_size * k).clamp(10.0, 200.0);
                self.refresh_text();
            }
            _ => {
                let (lo, hi) = self.model.brush.spec().sizes;
                self.model.size = (self.model.size * k).clamp(lo, hi);
                self.settings
                    .sizes
                    .insert(self.model.brush, self.model.size);
            }
        }
    }

    // ---- keyboard --------------------------------------------------------

    pub fn space(&mut self, down: bool) {
        self.space = down && !self.is_typing();
    }

    /// Returns true if the key meant something.
    pub fn key_down(&mut self, host: &mut dyn Host, key: Key, ctrl: bool, shift: bool) -> bool {
        if ctrl {
            let action = match key {
                Key::Letter('C') => Action::Copy,
                Key::Letter('S') => Action::Save,
                Key::Letter('Z') if shift => Action::Redo,
                Key::Letter('Z') => Action::Undo,
                Key::Letter('Y') => Action::Redo,
                Key::Letter('V') => {
                    self.paste(host);
                    return true;
                }
                _ => return false,
            };
            self.act(host, action);
            return true;
        }
        if let Active::Text { text, .. } = &mut self.active {
            match key {
                Key::Escape => self.commit_text(),
                Key::Enter => text.push('\n'),
                Key::Backspace => {
                    text.pop();
                }
                _ => return false,
            }
            self.refresh_text();
            self.settle(host);
            return true;
        }
        match key {
            Key::Escape => {
                if self.model.popup.is_some() {
                    self.model.popup = None;
                } else {
                    self.drop_active();
                    self.leave_surface(host);
                }
            }
            Key::Delete | Key::Backspace => self.act(host, Action::Clear),
            Key::Plus => self.resize_tip(1.0),
            Key::Minus => self.resize_tip(-1.0),
            Key::Left => self.nudge(pt(80.0, 0.0)),
            Key::Right => self.nudge(pt(-80.0, 0.0)),
            Key::Up => self.nudge(pt(0.0, 80.0)),
            Key::Down => self.nudge(pt(0.0, -80.0)),
            Key::Letter('P') => self.use_tool(host, Tool::Draw),
            Key::Letter('T') => self.use_tool(host, Tool::Text),
            Key::Letter('E') => self.use_tool(host, Tool::Erase),
            Key::Letter('I') => self.act(host, Action::PickColor),
            _ => return false,
        }
        true
    }

    /// A character typed with the user's own keyboard layout and accents.
    pub fn typed(&mut self, ch: char) {
        if let Active::Text { text, .. } = &mut self.active {
            if !ch.is_control() {
                text.push(ch);
                self.refresh_text();
            }
        }
    }

    // ---- time ------------------------------------------------------------

    pub fn tick(&mut self, now: f64) {
        self.now = self.now.max(now);
        if let Some(a) = &self.animation {
            let t = ((now - a.start) / 0.18).clamp(0.0, 1.0) as f32;
            let k = 1.0 - (1.0 - t).powi(3);
            // Interpolating the inverse scale keeps the motion even.
            let scale = 1.0 / (1.0 / a.from.scale * (1.0 - k) + 1.0 / a.to.scale * k);
            let v = if t >= 1.0 {
                a.to
            } else {
                View {
                    scale,
                    offset: pan_between(a.from, a.to, scale, k),
                }
            };
            if t >= 1.0 {
                self.animation = None;
            }
            self.set_view(v);
        }
        if let Active::Stroke {
            builder,
            brush,
            rest_since,
            travelled,
            held,
            ..
        } = &mut self.active
        {
            let grew = builder.advance(now);
            let rested = now - *rest_since > HOLD_SECONDS;
            if rested && !*held && *travelled > 40.0 {
                *held = true;
                if let Some(brush) = *brush {
                    let points = builder.points().to_vec();
                    if let Some(clean) = self.clean_shape(&points, brush, HELD_SHAPE_SIZE) {
                        if let Some(c) = &mut self.canvas {
                            c.drop_wet();
                            c.replace_wet(&clean, None);
                        }
                        let drawn = Item::Stroke {
                            brush,
                            color: self.model.color,
                            curved: true,
                            lines: vec![points],
                        };
                        self.active = Active::Snapped { drawn, clean };
                        return;
                    }
                }
            }
            if grew {
                self.grow();
            }
        }
    }

    // ---- sharing ---------------------------------------------------------

    /// What students should receive: the screen with the drawings on it, the
    /// zoomed picture, or the board.
    fn picture(&mut self, host: &mut dyn Host) -> Option<Image> {
        self.commit_text();
        self.finish_animation();
        if self.model.surface == Surface::Screen {
            return host.capture();
        }
        let (w, h) = self.canvas.as_ref()?.size();
        let mut image = Image::new(w, h);
        self.repaint();
        self.compose(&mut image.data);
        // The window itself still has to be painted.
        self.repaint();
        Some(image)
    }

    fn copy(&mut self, host: &mut dyn Host) {
        self.model.popup = None;
        let picture = self.picture(host).map(|image| (image.to_png(), image));
        let done = picture
            .as_ref()
            .is_some_and(|(png, image)| host.copy_picture(image, png));
        self.copied = done;
        if let Some((png, image)) = picture.filter(|_| done && self.model.summary.keep_copies) {
            if self.add_to_class(host, &image, &png).is_err() {
                host.toast("Copied, but it could not be kept for the class summary");
                return;
            }
        }
        host.toast(match (done, self.model.tool) {
            (false, _) => "The copy did not work. Please try again",
            (true, Tool::Pointer) => "Copied. Paste it in the chat with Ctrl+V",
            (true, _) => "Copied. Press Ctrl+V to go back to your chat and paste",
        });
    }

    // ---- class summary ---------------------------------------------------

    /// Adds what is displayed to the class summary.
    fn keep(&mut self, host: &mut dyn Host) {
        self.model.popup = None;
        let added = match self.picture(host) {
            Some(image) => self.add_to_class(host, &image, &image.to_png()),
            None => Err(io::ErrorKind::Other.into()),
        };
        let count = match self.class.shots().len() {
            1 => "1 picture".to_string(),
            n => format!("{n} pictures"),
        };
        host.toast(&match added {
            Ok(Added::New) => format!("Kept for the class summary: {count}"),
            Ok(Added::Already) => format!("Already in the class summary: {count}"),
            Err(_) => "The picture could not be saved. Is the disk full?".to_string(),
        });
    }

    fn add_to_class(
        &mut self,
        host: &mut dyn Host,
        image: &Image,
        png: &[u8],
    ) -> io::Result<Added> {
        let root = host.pictures_folder().ok_or(io::ErrorKind::NotFound)?;
        let added = self.class.add(&root, host.clock(), image, png)?;
        // The newest picture is the one to see.
        self.model.summary.page = (self.class.shots().len() - 1) / Summary::PER_PAGE;
        self.class_changed(host);
        Ok(added)
    }

    fn class_changed(&mut self, host: &mut dyn Host) {
        host.store(class::FILE, &self.class.to_json());
        self.show_class();
    }

    /// Brings the summary panel up to date. Small pictures are only read for
    /// the page on display.
    fn show_class(&mut self) {
        let open = self.model.shows(PanelKind::Summary);
        let summary = &mut self.model.summary;
        let names = self.class.shots();
        summary.can_go_back = self.class.can_go_back();
        summary.shots = names
            .iter()
            .map(|s| Shot {
                small: None,
                kept: s.kept,
            })
            .collect();
        summary.page = summary.page.min(summary.pages() - 1);
        if !open {
            self.small.clear();
            return;
        }
        let visible = summary.visible();
        let paths: Vec<(usize, PathBuf)> = visible
            .filter_map(|i| Some((i, self.class.path(i)?)))
            .collect();
        self.small.retain(|p, _| paths.iter().any(|(_, q)| q == p));
        for (i, path) in paths {
            let small = self.small.get(&path).cloned().or_else(|| {
                let image = Image::from_png(&std::fs::read(&path).ok()?)?;
                Some(Rc::new(image.thumbnail(SMALL.0, SMALL.1)))
            });
            if let Some(small) = &small {
                self.small.insert(path, small.clone());
            }
            summary.shots[i].small = small;
        }
    }

    fn export(&mut self, host: &mut dyn Host, format: Format) {
        if self.exporting.is_some() {
            return host.toast("One moment, the last one is not ready yet");
        }
        if !self.class.shots().iter().any(|s| s.kept) {
            return host.toast("Every picture is left out. Click one to take it back");
        }
        self.model.popup = None;
        self.exporting = Some(format);
        host.toast("Preparing the class summary...");
        host.run(Box::new(self.class.export(format)));
    }

    /// The answer to [`Host::run`].
    pub fn exported(&mut self, host: &mut dyn Host, files: io::Result<Vec<PathBuf>>) {
        let Some(format) = self.exporting.take() else {
            return;
        };
        let Some(files) = files.ok().filter(|f| !f.is_empty()) else {
            return host.toast("The summary could not be made. Is the disk full?");
        };
        let what = match (format, files.len()) {
            (Format::Pdf, _) => "PDF ready".to_string(),
            (_, 1) => "1 picture ready".to_string(),
            (_, n) => format!("{n} pictures ready"),
        };
        self.copied = host.copy_files(&files);
        host.toast(&if self.copied {
            format!("{what}. Paste in the chat with Ctrl+V")
        } else {
            format!("{what}, in the class folder")
        });
    }

    /// Ctrl+V while drawing: step aside and paste where the user came from.
    fn paste(&mut self, host: &mut dyn Host) {
        if !self.copied {
            host.toast("Copy a picture first with Ctrl+C");
            return;
        }
        self.leave_surface(host);
        host.paste_into_previous_app();
    }

    // ---- saving ----------------------------------------------------------

    /// Called now and then so that a crash or power cut costs nothing.
    pub fn autosave(&mut self, host: &mut dyn Host) {
        if matches!(self.active, Active::None) {
            self.save_board(host);
        }
        self.save_settings(host);
    }

    fn save_board(&mut self, host: &mut dyn Host) {
        if self.model.surface != Surface::Board {
            return;
        }
        if std::mem::take(&mut self.unsaved_board) {
            if let Some(doc) = self.documents.get(&self.key()) {
                if let Ok(data) = serde_json::to_vec(doc.items()) {
                    host.store(BOARD_FILE, &data);
                }
            }
        }
    }

    /// Saves boards and preferences.
    pub fn save_all(&mut self, host: &mut dyn Host) {
        self.commit_text();
        self.save_board(host);
        self.save_settings(host);
    }

    fn save_settings(&mut self, host: &mut dyn Host) {
        let (m, s) = (&self.model, &mut self.settings);
        s.brush = m.brush;
        s.smoothing = m.smoothing;
        s.clean_shapes = m.clean_shapes;
        s.keep_copies = m.summary.keep_copies;
        s.color = m.color;
        s.recent.clone_from(&m.recent);
        s.hidden_from_share = m.hidden_from_share;
        s.dark_board = m.dark_board;
        s.collapsed = m.collapsed;
        s.pinned.clone_from(&m.pinned);
        s.screen = m.screen;
        let json = s.to_json();
        if json != self.saved_settings {
            host.store(settings::FILE, &json);
            self.saved_settings = json;
        }
    }

    // ---- helpers ---------------------------------------------------------

    fn dpi(&self) -> f32 {
        self.target.as_ref().map_or(1.0, |t| t.scale)
    }

    fn view(&self) -> View {
        self.canvas.as_ref().map_or(View::default(), Canvas::view)
    }

    /// Canvas units per pixel.
    fn unit(&self) -> f32 {
        1.0 / self.view().scale
    }

    fn text_size(&self) -> f32 {
        self.settings.text_size * self.dpi() * self.unit()
    }

    fn zoom_range(&self) -> (f32, f32) {
        match self.model.surface {
            Surface::Zoom => (1.0, ZOOM_MAX),
            _ => BOARD_ZOOM,
        }
    }

    fn clamp_view(&self, v: View) -> View {
        match (&self.canvas, self.model.surface) {
            (Some(c), Surface::Zoom) => {
                let (w, h) = c.size();
                v.clamped_to_cover(w as f32, h as f32)
            }
            _ => v,
        }
    }

    fn set_view(&mut self, v: View) {
        let v = self.clamp_view(v);
        if let Some(c) = &mut self.canvas {
            c.set_view(v);
        }
        self.refresh_text();
    }

    fn nudge(&mut self, by: Point) {
        if self.model.surface != Surface::Screen {
            let mut v = self.animation.as_ref().map_or(self.view(), |a| a.to);
            v.offset = v.offset + by * self.dpi();
            self.animate_to(self.clamp_view(v));
        }
    }

    fn animate_to(&mut self, to: View) {
        self.animation = Some(Animation {
            from: self.view(),
            to,
            start: self.now,
        });
    }

    fn finish_animation(&mut self) {
        if let Some(a) = self.animation.take() {
            self.set_view(a.to);
        }
    }

    /// Paints the newest part of the stroke in progress.
    fn grow(&mut self) {
        if let (Active::Stroke { builder, brush, .. }, Some(c)) = (&self.active, &mut self.canvas) {
            c.grow_wet(*brush, self.model.color, builder.points());
        }
    }

    fn straight_item(&self) -> Option<Item> {
        let Active::Straight { from, to } = self.active else {
            return None;
        };
        let brush = self.model.brush;
        let size = self.model.size * self.dpi() * self.unit();
        let r = brush.spec().radius(size, None, 0.0);
        Some(Item::Stroke {
            brush,
            color: self.model.color,
            curved: false,
            lines: vec![[from, to].map(|p| InkPoint { p, r }).to_vec()],
        })
    }

    fn text_item(&self) -> Option<Item> {
        let Active::Text { text, at } = &self.active else {
            return None;
        };
        Some(Item::Text {
            text: text.clone(),
            color: self.model.color,
            size: self.text_size(),
            at: *at,
        })
    }

    fn refresh_text(&mut self) {
        let size = self.text_size();
        let Some(item) = self.text_item() else { return };
        if let (Item::Text { text, at, .. }, Some(c)) = (&item, &mut self.canvas) {
            let caret = *at + text::caret(text, size);
            c.replace_wet(&item, Some((caret, text::line_height(size))));
        }
    }

    fn commit_text(&mut self) {
        let item = self.text_item();
        if let Some(item) = item {
            self.active = Active::None;
            match &item {
                Item::Text { text, .. } if !text.trim().is_empty() => self.add(item),
                _ => self.drop_active(),
            }
        }
    }

    fn drop_active(&mut self) {
        self.active = Active::None;
        if let Some(c) = &mut self.canvas {
            c.drop_wet();
        }
    }

    fn add(&mut self, item: Item) {
        if !matches!(item, Item::Erase { .. }) {
            let (color, recent) = (self.model.color, &mut self.model.recent);
            recent.retain(|c| *c != color);
            recent.insert(0, color);
            recent.truncate(RECENT_COLORS);
        }
        if let Some(c) = &mut self.canvas {
            c.commit(&item);
        }
        let key = self.key();
        self.documents.entry(key).or_default().add(item);
        self.unsaved_board = true;
    }

    /// The clean version of a drawing, if the user wants it and it is a shape.
    fn clean_shape(&self, points: &[InkPoint], brush: BrushKind, smallest: f32) -> Option<Item> {
        if !self.model.clean_shapes || brush == BrushKind::Highlighter {
            return None;
        }
        let centers: Vec<Point> = points.iter().map(|q| q.p).collect();
        let outline = recognize(&centers, smallest * self.dpi() * self.unit())?;
        let mut radii: Vec<f32> = points.iter().map(|q| q.r).collect();
        radii.sort_by(f32::total_cmp);
        let r = radii[radii.len() / 2];
        let line = |l: Vec<Point>| l.into_iter().map(|p| InkPoint { p, r }).collect();
        Some(Item::Stroke {
            brush,
            color: self.model.color,
            curved: false,
            lines: outline.into_iter().map(line).collect(),
        })
    }

    fn replace_last(&mut self, item: Item) {
        self.edit(|d| d.replace_last(item));
    }

    fn edit(&mut self, f: impl FnOnce(&mut Document) -> Option<teach_core::document::Change>) {
        self.drop_active();
        let key = self.key();
        let change = self.documents.get_mut(&key).and_then(f);
        if let (Some(change), Some(c)) = (change, &mut self.canvas) {
            c.invalidate(change);
        }
        self.unsaved_board = true;
    }
}

fn board_background(dark: bool) -> Background {
    Background::Board {
        color: if dark { BLACKBOARD } else { Color::WHITE },
        dark,
    }
}

/// Ends a line at a round angle when it is close to one.
fn straighten(from: Point, to: Point) -> Point {
    let d = to - from;
    let step = std::f32::consts::PI / 12.0;
    let angle = (d.y.atan2(d.x) / step).round() * step;
    from + pt(angle.cos(), angle.sin()) * d.x.hypot(d.y)
}

/// The offset on the way between two views, so that the fixed point of the
/// zoom really stays fixed.
fn pan_between(from: View, to: View, scale: f32, k: f32) -> Point {
    let (a, b) = (from.scale, to.scale);
    if (a - b).abs() < 1e-4 {
        return from.offset.lerp(to.offset, k);
    }
    // Both offsets lie on a line that is linear in the scale.
    from.offset.lerp(to.offset, (scale - a) / (b - a))
}

#[cfg(test)]
#[path = "session_tests.rs"]
mod tests;
