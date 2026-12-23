//! The pure logic of Inkuno: it reads and returns values, never touches the disk, a
//! window or gpui. Everything here is unit-tested in its own module.
//!
//! Moved verbatim out of the app's `logic/` layer (trim-survivor files only); the app keeps
//! shim modules that re-export these, so no call site changed.
//!
//! `history` (back/forward travel) is cut with its feature: not carried over.

pub mod assistant;
pub mod attach;
pub mod block;
pub mod commands;
pub mod daily;
pub mod edits;
pub mod entries;
pub mod excerpt;
pub mod html;
pub mod labels;
pub mod lang;
pub mod layout;
pub mod leftover;
pub mod lines;
pub mod markdown;
pub mod merge;
pub mod names;
pub mod note;
pub mod palette;
pub mod palette_list;
pub mod pending;
pub mod prefs;
pub mod rank;
pub mod recall;
pub mod recur;
pub mod review;
pub mod revision;
pub mod routes;
pub mod scratch;
pub mod session;
pub mod sidecar;
pub mod slash;
pub mod sync;
pub mod task_view;
pub mod tasks;
pub mod title;
pub mod trash;
pub mod wiki;
