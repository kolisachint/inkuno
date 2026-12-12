//! Where a link goes. An HTML page of the vault is shown in a webview served from its own folder:
//! where a navigation of the page may go (`route`), and which notes link to the page's file
//! (`file_backlinks`). A note's `[text](path)` link names another note (`note_link`).

use crate::markdown::{self, Link};
use crate::note::Note;

/// Where a navigation of a page goes, by its URL (see `route`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Route {
    /// The webview loads it: a file of the page's folder, `about:` or an address with no scheme.
    Allow,
    /// A `.md` file of the page's folder: it opens as its note. The path is the file's, normalised.
    VaultNote(String),
    /// An image of the page's folder the person tapped: it opens in the image viewer. The path is
    /// the file's, normalised.
    Image(String),
    /// A link out of the folder or off the disk the person tapped: ask before Safari.
    Ask,
    /// Any other navigation out of the folder (a subframe, a scripted hop): stopped silently.
    Cancel,
}

/// Where the navigation to `url` goes from a page served from the folder `root` (a file path).
/// `user_link` is a main-frame link the person tapped: only that one ever asks, or opens an image.
///
/// A `file:` URL is decoded and its `.` and `..` resolved as text (no disk): a path that climbs
/// above `/`, names another host or holds a malformed escape counts as outside the folder. Inside
/// it, a `.md` file opens as its note, a tapped image in the viewer, and anything else loads.
pub fn route(url: &str, root: &str, user_link: bool) -> Route {
    let outside = if user_link { Route::Ask } else { Route::Cancel };
    let Some((scheme, rest)) = scheme_of(url) else {
        return Route::Allow;
    };
    if scheme.eq_ignore_ascii_case("about") {
        return Route::Allow;
    }
    if !scheme.eq_ignore_ascii_case("file") {
        return outside;
    }
    let (Some(path), Some(folder)) = (file_path(rest), normalised(root)) else {
        return outside;
    };
    let inside = path == folder
        || path
            .strip_prefix(folder.as_str())
            .is_some_and(|rest| rest.starts_with('/') || folder == "/");
    if !inside {
        return outside;
    }
    let name = path.rsplit('/').next().unwrap_or_default();
    let extension = name.rsplit_once('.').map(|(_, ext)| ext);
    if extension.is_some_and(|ext| ext.eq_ignore_ascii_case("md")) {
        Route::VaultNote(path)
    } else if user_link && markdown::is_image_file(name) {
        Route::Image(path)
    } else {
        Route::Allow
    }
}

/// The scheme of `url` and what follows its `:`. None when the text before the first `:` is no
/// scheme (a letter, then letters, digits, `+`, `-` or `.`).
fn scheme_of(url: &str) -> Option<(&str, &str)> {
    let (scheme, rest) = url.split_once(':')?;
    let valid = scheme.starts_with(|c: char| c.is_ascii_alphabetic())
        && scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c));
    valid.then_some((scheme, rest))
}

/// The decoded, normalised path of what follows `file:`: `//host/path` (an empty host or
/// `localhost`) or `/path`, without its query and fragment. None for another host, a malformed
/// escape, a NUL, or a path climbing above `/`.
fn file_path(rest: &str) -> Option<String> {
    let rest = rest.split(['?', '#']).next().unwrap_or_default();
    let path = match rest.strip_prefix("//") {
        Some(authority) => {
            let at = authority.find('/').unwrap_or(authority.len());
            let host = &authority[..at];
            if !(host.is_empty() || host.eq_ignore_ascii_case("localhost")) {
                return None;
            }
            &authority[at..]
        }
        None => rest,
    };
    normalised(&decoded(path)?)
}

/// The absolute path `path` with its `.` and `..` resolved and its repeated `/` folded, without a
/// trailing `/`. None for a relative path, or one whose `..` climbs above `/`.
fn normalised(path: &str) -> Option<String> {
    if !path.starts_with('/') {
        return None;
    }
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            part => parts.push(part),
        }
    }
    Some(format!("/{}", parts.join("/")))
}

/// The text of a percent-encoded path. None for a malformed escape, invalid UTF-8 or a NUL: such a
/// path names no file of the folder.
fn decoded(path: &str) -> Option<String> {
    let mut bytes = Vec::with_capacity(path.len());
    let mut rest = path.bytes();
    while let Some(byte) = rest.next() {
        if byte != b'%' {
            bytes.push(byte);
            continue;
        }
        let digit = |b: Option<u8>| (b? as char).to_digit(16);
        let (high, low) = (digit(rest.next())?, digit(rest.next())?);
        bytes.push((high * 16 + low) as u8);
    }
    if bytes.contains(&0) {
        return None;
    }
    String::from_utf8(bytes).ok()
}

/// The vault-relative path of the note a `[text](path)` link of the note at `note_path` names (both
/// vault-relative, `/` separated): a leading `/` counts from the vault, anything else from the
/// note's folder. `.` and `..` are resolved and `.md` is added when the path has none, as the
/// desktop's `wiki::note_at`. `target` is the path as the link reader gives it, already
/// percent-decoded (`Note A.md` for `Note%20A.md`). None for an empty path, or one whose `..` climbs
/// out of the vault.
pub fn note_link(note_path: &str, target: &str) -> Option<String> {
    let base = match target.starts_with('/') {
        true => "",
        false => note_path.rsplit_once('/').map_or("", |(folder, _)| folder),
    };
    let path = normalised(&format!("/{base}/{target}"))?;
    let path = path.strip_prefix('/').unwrap_or(&path);
    if path.is_empty() {
        return None;
    }
    match path.to_lowercase().ends_with(".md") {
        true => Some(path.to_string()),
        false => Some(format!("{path}.md")),
    }
}

/// The path a `[text](path)` link of the note at `note_path` names, as written: from the vault root,
/// no `.md` added, and `..` free to climb out of the vault, kept as leading `../` parts (a link to
/// `../../Cloud Documents/CV.pdf` from `Notes/Career.md` is `../Cloud Documents/CV.pdf`). For a link
/// that `note_link` finds no note for: a PDF, a picture, a folder, a file beside the vault. None for
/// an empty path.
pub fn file_link(note_path: &str, target: &str) -> Option<String> {
    let mut parts: Vec<&str> = match target.starts_with('/') {
        true => Vec::new(),
        false => note_path
            .rsplit_once('/')
            .map_or(Vec::new(), |(folder, _)| folder.split('/').collect()),
    };
    let mut ups = 0;
    for part in target.split('/') {
        match part {
            "" | "." => {}
            ".." if parts.pop().is_none() => ups += 1,
            ".." => {}
            part => parts.push(part),
        }
    }
    parts.retain(|part| !part.is_empty() && *part != ".");
    if parts.is_empty() {
        return None;
    }
    Some(format!("{}{}", "../".repeat(ups), parts.join("/")))
}

/// The file names (lowercase) the note's text links to, outside code and front matter: the
/// `[[wikilinks]]`, the `[text](path)` links and the images, by the last part of their path.
pub fn file_links(text: &str) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    let mut add = |path: &str| {
        let name = path
            .rsplit('/')
            .next()
            .unwrap_or(path)
            .trim()
            .to_lowercase();
        if !name.is_empty() && !names.contains(&name) {
            names.push(name);
        }
    };
    let start = markdown::front_matter(text);
    for (_, line) in markdown::prose_lines(&text[start..]) {
        for (_, link) in markdown::links(line) {
            match link {
                Link::Wiki(path) | Link::Note { path, .. } => add(&path),
                _ => {}
            }
        }
        // `![alt](path)`; an embed `![[file]]` reads as a wikilink above.
        for (_, _, source) in markdown::images(line) {
            add(&markdown::percent_decode(&source));
        }
    }
    names
}

/// The notes whose text links to a file named `file_name` (any case, in any folder; see
/// `file_links`), by name order.
pub fn file_backlinks<'a>(notes: &'a [Note], file_name: &str) -> Vec<&'a Note> {
    let wanted = file_name.to_lowercase();
    let mut found: Vec<&Note> = notes
        .iter()
        .filter(|note| file_links(&note.body).contains(&wanted))
        .collect();
    found.sort_by_cached_key(|note| note.name.to_lowercase());
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROOT: &str = "/vault/page";

    #[test]
    fn files_of_the_folder_load() {
        for user in [true, false] {
            assert_eq!(
                route("file:///vault/page/report.html", ROOT, user),
                Route::Allow
            );
            assert_eq!(
                route("file:///vault/page/data/x.js", ROOT, user),
                Route::Allow
            );
            assert_eq!(route("file:///vault/page", ROOT, user), Route::Allow);
        }
        // A figure loads in a frame; tapped, it opens in the image viewer.
        assert_eq!(
            route("file:///vault/page/fig.png", ROOT, false),
            Route::Allow
        );
        assert_eq!(
            route("file:///vault/page/fig.PNG", ROOT, true),
            Route::Image("/vault/page/fig.PNG".into())
        );
    }

    #[test]
    fn a_note_of_the_folder_opens_as_its_note() {
        for user in [true, false] {
            assert_eq!(
                route("file:///vault/page/Note.md", ROOT, user),
                Route::VaultNote("/vault/page/Note.md".into())
            );
        }
        assert_eq!(
            route("file:///vault/page/My%20Note.MD#top", ROOT, true),
            Route::VaultNote("/vault/page/My Note.MD".into())
        );
        assert_eq!(
            route(
                "file://localhost/vault/page/./sub/../Note.md?x=1",
                ROOT,
                true
            ),
            Route::VaultNote("/vault/page/Note.md".into())
        );
    }

    #[test]
    fn outside_the_folder_asks_only_for_a_tapped_link() {
        for url in [
            "file:///vault/secret.md",
            "file:///vault/page/../secret.md",
            "file:///vault/page/%2E%2E/secret.md",
            "file:///vault/pages/x.md",
            "file:///../../etc/passwd",
            "file://server/vault/page/x.md",
            "file:///vault/page/bad%zz.md",
            "file:///vault/page/nul%00.md",
            "https://example.com",
            "mailto:a@b.c",
            "javascript:alert(1)",
        ] {
            assert_eq!(route(url, ROOT, true), Route::Ask, "{url}");
            assert_eq!(route(url, ROOT, false), Route::Cancel, "{url}");
        }
    }

    #[test]
    fn about_and_scheme_less_addresses_load() {
        for user in [true, false] {
            assert_eq!(route("about:blank", ROOT, user), Route::Allow);
            assert_eq!(route("ABOUT:srcdoc", ROOT, user), Route::Allow);
            assert_eq!(route("page.html", ROOT, user), Route::Allow);
        }
    }

    #[test]
    fn the_root_is_normalised_too() {
        assert_eq!(
            route("file:///vault/page/Note.md", "/vault/./page/", true),
            Route::VaultNote("/vault/page/Note.md".into())
        );
        assert_eq!(
            route("file:///x.md", "/", true),
            Route::VaultNote("/x.md".into())
        );
        // A relative root has no folder: everything is outside.
        assert_eq!(
            route("file:///vault/page/Note.md", "vault", true),
            Route::Ask
        );
    }

    #[test]
    fn a_note_link_resolves_from_the_note_or_the_vault() {
        let from = "sous/Lien.md";
        assert_eq!(note_link(from, "Note.md").as_deref(), Some("sous/Note.md"));
        assert_eq!(
            note_link(from, "../Note A.md").as_deref(),
            Some("Note A.md")
        );
        assert_eq!(note_link(from, "./a/../b.md").as_deref(), Some("sous/b.md"));
        assert_eq!(note_link(from, "/x/y").as_deref(), Some("x/y.md"));
        assert_eq!(
            note_link(from, "Note.v2").as_deref(),
            Some("sous/Note.v2.md")
        );
        assert_eq!(note_link("Top.md", "Other.MD").as_deref(), Some("Other.MD"));
        assert_eq!(note_link("Top.md", "sub/../B.md").as_deref(), Some("B.md"));
        // Out of the vault, or nothing named: no note.
        assert_eq!(note_link(from, "../../Secret.md"), None);
        assert_eq!(note_link("Top.md", "../x.md"), None);
        assert_eq!(note_link(from, "/"), None);
        assert_eq!(note_link(from, ".."), None);
    }

    fn note(name: &str, body: &str) -> Note {
        let (tags, links) = Note::index(body);
        let body: std::sync::Arc<str> = body.into();
        Note {
            name: name.into(),
            path: format!("{name}.md").into(),
            tags,
            links,
            aliases: Vec::new().into(),
            mtime: std::time::UNIX_EPOCH,
            lower: crate::note::lowered(&body),
            body,
        }
    }

    #[test]
    fn file_links_are_the_linked_file_names() {
        assert_eq!(
            file_links(
                "---\nx: [y](skip.html)\n---\n[a](sub/Report.html#top) [[Page.html|p]]\n\
                 ![f](img/My%20Fig.png) ![[draw.svg]]\n```\n[c](code.html)\n```\n"
            ),
            ["report.html", "page.html", "draw.svg", "my fig.png"]
        );
    }

    #[test]
    fn file_backlinks_are_the_linking_notes_by_name() {
        let notes = [
            note("b", "see [report](../pages/report.html)"),
            note("A", "[[report.html]]"),
            note("C", "the report.html is mentioned, not linked"),
            note("D", "```\n[x](report.html)\n```"),
            note("E", "[x](report.htm)"),
        ];
        let found: Vec<&str> = file_backlinks(&notes, "Report.html")
            .into_iter()
            .map(|n| n.name.as_str())
            .collect();
        assert_eq!(found, ["A", "b"]);
    }

    #[test]
    fn a_file_link_keeps_its_extension_and_may_leave_the_vault() {
        assert_eq!(
            file_link(
                "Notes/Career documents.md",
                "../../Cloud Documents/Career/CV 2026.pdf"
            )
            .as_deref(),
            Some("../Cloud Documents/Career/CV 2026.pdf")
        );
        assert_eq!(
            file_link("Notes/a.md", "pics/b.png").as_deref(),
            Some("Notes/pics/b.png")
        );
        assert_eq!(file_link("a.md", "/x/./y.pdf").as_deref(), Some("x/y.pdf"));
        assert_eq!(file_link("a.md", "Plan").as_deref(), Some("Plan"));
        assert_eq!(file_link("a.md", ""), None);
        assert_eq!(file_link("a.md", ".."), None);
    }
}
