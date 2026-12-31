//! Teach It's own interface: a small toolbar and the panels it opens.
//!
//! Everything is drawn into an [`Image`](teach_core::image::Image) and hit
//! tested here, so every platform shows exactly the same thing and the
//! interface can be checked without opening a window.

pub mod flower;
pub mod glass;
pub mod icons;
pub mod loupe;
pub mod model;
pub mod painter;
pub mod panel;
pub mod theme;
pub mod tip;
pub mod toolbar;

pub use model::{Action, Format, Model, PanelKind, Shot, Summary, Surface, Tool};
