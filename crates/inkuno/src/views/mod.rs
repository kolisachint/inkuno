//! The views: each is a gpui entity (or the drawing of one) that talks to the shell through its
//! events. The editor, the side panel, the palette and the viewer.

#[cfg(all(target_os = "macos", feature = "viewer"))]
pub mod html_page;
pub mod image_tab;
pub mod nav;
pub mod palette;

// The editor, the one-line field and the figure viewer live in the crate `inkuno-markdown`, re-exported
// here so every `crate::views::…` path keeps working.
pub use inkuno_markdown::{editor, field, viewer};
