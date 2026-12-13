//! The palette's action names that the editor's bars and the one-line field answer to. The palette
//! itself lives in the app (`views/palette.rs`), which uses these same actions.

use gpui::actions;

actions!(palette, [Prev, Next, Confirm, ConfirmAside, Dismiss]);
