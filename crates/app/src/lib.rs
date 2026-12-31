//! Teach It, the application.
//!
//! [`session`] is the brain: it knows the tools, the surfaces and what every
//! action means, and talks to the computer only through [`host::Host`].
//! Each operating system provides a host; `windows/` is the first one.

pub mod brand;
pub mod class;
pub mod host;
pub mod session;
pub mod settings;
#[cfg(windows)]
pub mod windows;
