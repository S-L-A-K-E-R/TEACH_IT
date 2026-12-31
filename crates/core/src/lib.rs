//! The drawing engine behind Teach It.
//!
//! Nothing here knows about windows, mice or operating systems: it turns
//! pointer samples into smooth strokes, keeps them in an undoable document and
//! renders them into plain pixel buffers. That is what makes it testable
//! anywhere and reusable for Linux and macOS.

pub mod brush;
pub mod canvas;
pub mod color;
pub mod document;
pub mod export;
pub mod geom;
pub mod image;
pub mod parallel;
pub mod raster;
pub mod recognize;
pub mod smoothing;
pub mod text;
