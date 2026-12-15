//! The editor and vault logic of `inkuno-logic`, exported to Swift through UniFFI (proc-macro mode).
//!
//! The iOS app (`ios/`) links `InkunoCore.xcframework` built from this crate and imports the Swift
//! module `InkunoCore` generated into `ios/Generated/` (`scripts/build-ios-core.sh`).
//!
//! Positions: every offset that crosses the FFI is a `u64`. Records carry UTF-16 offsets
//! (`*_utf16`), the unit UITextView counts in; `utf8_to_utf16` and `utf16_to_utf8` convert the
//! rest. No function here touches the disk, a window or a clock: the dates are passed in, and the
//! Swift side reads and writes the vault's files itself (with `NSFileCoordinator`). The desktop's
//! file formats are here as pure functions: the pending-changes list (`changes`), the revisions
//! (`history`), the paths and trash names (`files`), the links (`wiki`), the comments (`comments`), the note's name from its text (`titles`),
//! the merge of an outside change (`merging`), and the vault index with its search (`index`).

mod attach;
mod blocks;
mod cards;
mod changes;
mod commands;
mod comments;
mod conflicts;
mod editing;
mod figures;
mod files;
mod history;
mod index;
mod lines;
mod merging;
mod notes;
mod pages;
mod palette;
mod palette_cmds;
mod search;
mod sync;
mod tables;
mod tasks;
mod text;
mod titles;
mod vault;
mod wiki;

pub use blocks::{DateRun, FigureInfo, FigureInfoKind, PictureInfo};
pub use changes::{PendingArea, PendingEntry, PendingSplit, ProposeError};
pub use commands::{BlockTurn, EditSpan, InlineStyle, SlashBlock, TaskBox};
pub use comments::{CommentError, CommentInfo, ReplyInfo};
pub use conflicts::{ConflictLine, MergeChoice};
pub use editing::{EnterOutcome, TextEdit};
pub use figures::{FigureError, FigureImage, FigureInk};
pub use history::{
    Revision, RevisionCompareError, RevisionError, RevisionFormat, RevisionHeader, RevisionKind,
};
pub use index::{NoteInput, NoteRef, RecalledNote, SearchHit, SearchKind, VaultIndex};
pub use lines::{
    CalloutInfo, DocumentLayout, HeadingInfo, LineInfo, LineKind, LineLayout, LineSpan, LinkInfo,
    LinkKind, NoteIndex, StyleBits, StyleRun,
};
pub use merging::MergeEdit;
pub use notes::{DateSuggestion, Hms, Ymd};
pub use pages::PageRoute;
pub use palette::Palette;
pub use palette_cmds::PaletteCommandInfo;
pub use search::SnippetLine;
pub use tables::{GridPipe, GridRow, GridSpan, TableGrid};
pub use tasks::{
    FilterPreset, FilterResult, FoundTask, NoteTasksInput, TaskChip, TaskGroup, TaskItem,
};
pub use titles::{follows_title, follows_title_at_load, h1_of, title_of};
pub use vault::{ClassifiedEntry, EntryKind, RawDirItem};
pub use wiki::{LinkAnchor, LinkTarget, NoteRelink};

uniffi::setup_scaffolding!();
