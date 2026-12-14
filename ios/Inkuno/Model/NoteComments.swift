import Foundation
import InkunoCore
import InkunoMarkdown

/// A comment of the note, as the Comments panel lists it.
struct NoteComment: Identifiable {
    var id: Int
    /// The commented text; empty for a comment on its own.
    var passage: String
    /// Who wrote it and when (UTC, `2026-11-24T10:02Z`); nil when unknown (the legacy form, or `Unknown`).
    var author: String?
    var time: String?
    var text: String
    var replies: [ReplyInfo]
    /// Where the comment starts, in UTF-16 units of the note: what the core finds it by.
    var startUtf16: UInt64
    /// 0-based line number, for `onSelectLine`.
    var line: Int
}

/// The comments of a note: `passage<!-- comment @name time: text ↳ @name time: reply -->`. The parse, the
/// write, the replies, Resolve, the line and the relative time are the core's
/// (`inkuno-logic/src/markdown/comments.rs`); what is left here is the clock and the author's name.
enum CommentFormat {
    /// The comments outside code blocks, in order (core `allComments`).
    static func parse(_ text: String) -> [NoteComment] {
        allComments(text: text).enumerated().map { index, comment in
            NoteComment(
                id: index, passage: comment.noted, author: comment.author, time: comment.time,
                text: comment.said, replies: comment.replies, startUtf16: comment.startUtf16,
                line: Int(comment.line)
            )
        }
    }

    /// The line with a comment written after it, by `author` at `at` (core `commentOnLineTail`): the passage is
    /// the part of the line after its last comment, so a line can take another comment. Nil when that part is
    /// blank, or the core refuses the comment (empty text, comment marks in the passage).
    static func commented(
        line: String, said: String, author: String = AuthorName.resolved(), at: Date = Date()
    ) -> String? {
        try? commentOnLineTail(
            line: line, comment: said, author: author, unixTime: Int64(at.timeIntervalSince1970)
        )
    }

    /// The note with the comment resolved: its markup goes, the passage stays (core `commentResolve`).
    static func resolve(in text: String, comment: NoteComment) throws -> String {
        try commentResolve(text: text, commentStartUtf16: comment.startUtf16)
    }

    /// The note with `said` added as a reply to the comment, by `author` at `at` (core `commentReply`).
    static func reply(
        in text: String, comment: NoteComment, said: String, author: String = AuthorName.resolved(), at: Date = Date()
    ) throws -> String {
        try commentReply(
            text: text, commentStartUtf16: comment.startUtf16, reply: said, author: author,
            unixTime: Int64(at.timeIntervalSince1970)
        )
    }

    /// The name a comment or reply is shown under: its author, or `Unknown`.
    static func displayName(_ author: String?) -> String {
        author ?? "Unknown"
    }

    /// How long ago a stored UTC minute (`2026-11-24T10:02Z`) was, as the desktop's cards say it (core
    /// `commentAgeLabel`: `now`, `12 min`, `3 h`, `2 d`, then the date); the stamp itself when it does not read
    /// as one.
    static func relativeTime(_ stamp: String, now: Date = Date()) -> String {
        let label = commentAgeLabel(time: stamp, nowUnix: Int64(now.timeIntervalSince1970))
        return label.isEmpty ? stamp : label
    }
}
