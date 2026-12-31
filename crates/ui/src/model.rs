//! What the interface shows, and what it can ask for.

use crate::flower::Petal;
use serde::{Deserialize, Serialize};
use std::rc::Rc;
use teach_core::brush::BrushKind;
use teach_core::color::Color;
use teach_core::image::Image;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tool {
    /// Clicks go to the other apps; drawings stay visible.
    Pointer,
    Draw,
    Text,
    Erase,
}

/// Where the drawing happens.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Surface {
    Screen,
    Zoom,
    Board,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PanelKind {
    Pens,
    Colors,
    Board,
    Summary,
}

/// What the class summary can be made into.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// One document, a picture per page.
    Pdf,
    WebP,
    Png,
}

/// A picture of the class summary.
pub struct Shot {
    /// Loaded only while its page is shown.
    pub small: Option<Rc<Image>>,
    /// Will be in the summary.
    pub kept: bool,
}

#[derive(Default)]
pub struct Summary {
    pub shots: Vec<Shot>,
    pub page: usize,
    /// Copied pictures join the summary by themselves.
    pub keep_copies: bool,
    /// A new class was just started, and the one before can come back.
    pub can_go_back: bool,
}

impl Summary {
    pub const PER_PAGE: usize = 9;

    pub fn pages(&self) -> usize {
        self.shots.len().div_ceil(Self::PER_PAGE).max(1)
    }

    /// The pictures on the current page.
    pub fn visible(&self) -> std::ops::Range<usize> {
        let from = self.page.min(self.pages() - 1) * Self::PER_PAGE;
        from..(from + Self::PER_PAGE).min(self.shots.len())
    }
}

/// Every command of the app, whatever triggers it: button, key or menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Pointer,
    Draw,
    Text,
    Erase,
    Colors,
    PickColor,
    Zoom,
    /// Opens the board and its choice of dark or light.
    Board,
    /// Opens or closes the board at once.
    ToggleBoard,
    Undo,
    Redo,
    Clear,
    Copy,
    /// Adds what is displayed to the class summary.
    Save,
    /// Opens the class summary.
    Summary,
    ToggleHidden,
    NextScreen,
    Quit,
}

pub struct Model {
    pub tool: Tool,
    pub surface: Surface,
    /// The panel opened next to the toolbar for a moment.
    pub popup: Option<PanelKind>,
    /// Panels the user keeps around, each floating where they left it.
    pub pinned: Vec<PanelKind>,
    /// The board is black rather than white.
    pub dark_board: bool,
    pub collapsed: bool,
    pub brush: BrushKind,
    pub size: f32,
    pub smoothing: f32,
    /// Rough circles, lines and so on become clean ones.
    pub clean_shapes: bool,
    pub color: Color,
    pub petal: Petal,
    pub recent: Vec<Color>,
    pub can_undo: bool,
    pub can_redo: bool,
    /// The toolbar is left out of screen sharing and copies.
    pub hidden_from_share: bool,
    /// How many screens are connected, and the one worked on, from 0.
    pub screens: usize,
    pub screen: usize,
    pub summary: Summary,
}

impl PanelKind {
    pub const ALL: [PanelKind; 4] = [
        PanelKind::Pens,
        PanelKind::Colors,
        PanelKind::Board,
        PanelKind::Summary,
    ];
}

impl Model {
    /// Kept panels step aside while the mouse is used for other apps.
    pub fn shows(&self, kind: PanelKind) -> bool {
        self.popup == Some(kind) || (self.tool != Tool::Pointer && self.pinned.contains(&kind))
    }
}

impl Action {
    pub fn label(self) -> &'static str {
        match self {
            Action::Pointer => "Mouse: use your computer normally (Esc)",
            Action::Draw => "Draw on the screen (Ctrl+Shift+1)",
            Action::Text => "Type text (T)",
            Action::Erase => "Eraser (E)",
            Action::Colors => "Color",
            Action::PickColor => "Pick a color from the screen (Ctrl+Shift+4)",
            Action::Zoom => "Zoom and draw (Ctrl+Shift+2)",
            Action::Board | Action::ToggleBoard => "Board, dark or light (Ctrl+Shift+3)",
            Action::Undo => "Undo (Ctrl+Z)",
            Action::Redo => "Redo (Ctrl+Y)",
            Action::Clear => "Erase everything (Delete)",
            Action::Copy => "Copy picture for the chat (Ctrl+C)",
            Action::Save => "Keep this for the class summary (Ctrl+S)",
            Action::Summary => "Class summary: choose and export",
            Action::ToggleHidden => "Show or hide this toolbar for students",
            Action::NextScreen => "Work on the next screen",
            Action::Quit => "Close Teach It",
        }
    }
}
