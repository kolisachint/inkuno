import InkunoCore
import InkunoMarkdown

/// The file name a note's text asks for on save, decided as the desktop decides it (`platform/vault.rs` `save`,
/// and the shell's `Pane.synced` and `Pane.h1`). The rule is `inkuno_logic::title` (exported as `titles.rs`).
/// Pure: the rename itself is `NoteView`'s, through `VaultStore`.
enum NoteName {
    /// Whether a note loaded from `text` follows its title: a new note always does, and so does one whose file
    /// already bears its title. A scratch note never does (`ScratchStore`), and the caller checks that.
    static func followsAtLoad(stem: String, text: String, created: Bool) -> Bool {
        InkunoCore.followsTitleAtLoad(stem: stem, content: text, created: created)
    }

    /// Whether the note follows its title from this save on. It does once it has: when its `#` title is new or
    /// changed since it loaded (`loadedH1`, the `#` title it loaded with), it follows from then on.
    static func follows(_ followed: Bool, loadedH1: String?, text: String) -> Bool {
        InkunoCore.followsTitle(followed: followed, loadedH1: loadedH1, content: text)
    }

    /// The file name (without extension) the note takes: its title.
    static func wantedStem(text: String) -> String {
        InkunoCore.titleOf(content: text)
    }
}
