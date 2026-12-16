//! Inkuno's Markdown on gpui: the live editor (`editor`), the read-only view of a note (`reader`,
//! in Read, Live or Source mode), the large view of a figure or picture (`viewer`), a picture file
//! or received picture fitted to its area (`picture`) and the one-line field the editor's bars use
//! (`field`).
//!
//! Inkuno's app edits notes with `editor::Editor`. Another app shows Markdown with
//! `reader::Reader`, and takes gpui from `inkuno_markdown::gpui`, so both run the one gpui Inkuno pins.

pub use gpui;

pub mod editor;
pub mod field;
pub mod palette;
pub mod picture;
pub mod reader;
pub mod viewer;

/// The paths the editor's code was written with, from when it lived in the app crate.
mod lang {
    pub use inkuno_logic::lang::*;
}
mod logic {
    pub use inkuno_logic::*;
}
mod platform {
    pub use inkuno_platform::*;
}
mod ui {
    pub use inkuno_ui::*;
}
mod views {
    pub use crate::{editor, field, palette, viewer};
}
