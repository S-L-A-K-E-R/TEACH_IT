//! What the interface shows, and what it can ask for.

use crate::flower::Petal;
use serde::{Deserialize, Serialize};
use teach_core::brush::BrushKind;
use teach_core::color::Color;
use teach_core::shapes::ShapeKind;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tool {
    /// Clicks go to the other apps; drawings stay visible.
    Pointer,
    Draw,
    Shape,
    Text,
    Erase,
}

/// Where the drawing happens.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Surface {
    Screen,
    Zoom,
    Whiteboard,
    Blackboard,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelKind {
    Pens,
    Shapes,
    Colors,
    More,
}

/// Every command of the app, whatever triggers it: button, key or menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Pointer,
    Draw,
    Shapes,
    Text,
    Erase,
    Colors,
    PickColor,
    Zoom,
    Whiteboard,
    Blackboard,
    Undo,
    Redo,
    Clear,
    Copy,
    Save,
    More,
    ToggleHidden,
    Quit,
}

pub struct Model {
    pub tool: Tool,
    pub surface: Surface,
    pub panel: Option<PanelKind>,
    pub collapsed: bool,
    pub brush: BrushKind,
    pub size: f32,
    pub smoothing: f32,
    pub shape: ShapeKind,
    pub color: Color,
    pub petal: Petal,
    pub recent: Vec<Color>,
    pub can_undo: bool,
    /// The toolbar is left out of screen sharing and copies.
    pub hidden_from_share: bool,
    /// Names of the connected screens.
    pub screens: Vec<String>,
    /// The screen to work on; `None` follows the toolbar.
    pub screen: Option<usize>,
}

impl Action {
    pub fn label(self) -> &'static str {
        match self {
            Action::Pointer => "Mouse: use your computer normally (Esc)",
            Action::Draw => "Draw on the screen (Ctrl+Shift+1)",
            Action::Shapes => "Shapes",
            Action::Text => "Type text (T)",
            Action::Erase => "Eraser (E)",
            Action::Colors => "Color",
            Action::PickColor => "Pick a color from the screen (Ctrl+Shift+5)",
            Action::Zoom => "Zoom and draw (Ctrl+Shift+2)",
            Action::Whiteboard => "Whiteboard (Ctrl+Shift+3)",
            Action::Blackboard => "Blackboard (Ctrl+Shift+4)",
            Action::Undo => "Undo (Ctrl+Z)",
            Action::Redo => "Redo (Ctrl+Y)",
            Action::Clear => "Erase everything (Delete)",
            Action::Copy => "Copy picture for the chat (Ctrl+C)",
            Action::Save => "Save as a picture (Ctrl+S)",
            Action::More => "More",
            Action::ToggleHidden => "Hide me from students",
            Action::Quit => "Close Teach It",
        }
    }
}
