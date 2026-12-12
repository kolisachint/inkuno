//! Where a link goes: an HTML page's title and navigations, and a note's link to another note (see
//! `inkuno_logic::html` and `inkuno_logic::routes`).

use inkuno_logic::{
    html,
    routes::{self, Route},
    wiki,
};

use crate::wiki::LinkAnchor;

/// Where a navigation of a page goes (see `page_route`).
#[derive(uniffi::Enum, Clone, Debug, PartialEq, Eq)]
pub enum PageRoute {
    /// The webview loads it.
    Allow,
    /// A `.md` file of the page's folder, opened as its note: its absolute path, normalised.
    VaultNote { path: String },
    /// An image of the page's folder the person tapped, opened in the image viewer: its absolute
    /// path, normalised.
    Image { path: String },
    /// A tapped link out of the folder or off the disk: ask before Safari.
    Ask,
    /// Any other navigation out of the folder: stopped silently.
    Cancel,
}

/// The title of an HTML page from the text of its head (the first 16 KB): its first `<title>`
/// outside comments, scripts, styles and SVG, entities decoded, whitespace collapsed, cut to 80
/// characters. `None` when there is no closed, non-empty `<title>`: the file name stands instead.
#[uniffi::export]
pub fn html_title(head: String) -> Option<String> {
    html::html_title(&head)
}

/// The name an HTML page shows in the tree and its tab: its `html_title` from `html` (the head, the
/// first 16 KB; empty when unreadable), else its file name without the extension. `file_name` is the
/// name with its extension, as the vault lists it.
#[uniffi::export]
pub fn html_page_title(html: String, file_name: String) -> String {
    html::page_title(&html, &file_name)
}

/// Where the navigation to `url` (as the webview gives it) goes from a page served from the folder
/// `root` (an absolute file path). `is_user_link` is a main-frame link the person tapped: only that
/// one asks before Safari, or opens an image. The path's `.` and `..` are resolved as text, so a
/// path climbing out of the folder is outside it.
#[uniffi::export]
pub fn page_route(url: String, root: String, is_user_link: bool) -> PageRoute {
    match routes::route(&url, &root, is_user_link) {
        Route::Allow => PageRoute::Allow,
        Route::VaultNote(path) => PageRoute::VaultNote { path },
        Route::Image(path) => PageRoute::Image { path },
        Route::Ask => PageRoute::Ask,
        Route::Cancel => PageRoute::Cancel,
    }
}

/// The vault-relative path of the note a `[text](path)` link of the note at `note_path` names: a
/// leading `/` from the vault, anything else from the note's folder; `.md` added when missing.
/// `target` is the link's path as `line_links` gives it (decoded). `None` when it climbs out of the
/// vault (see `inkuno_logic::routes::note_link`).
#[uniffi::export]
pub fn resolve_note_link(note_path: String, target: String) -> Option<String> {
    routes::note_link(&note_path, &target)
}

/// The path a `[text](path)` link names, from the vault root and as written: no `.md` added, and
/// leading `../` parts when it climbs out of the vault (a sibling folder such as `Cloud Documents`).
/// The app opens it when `resolve_note_link` names no note (see `inkuno_logic::routes::file_link`).
#[uniffi::export]
pub fn resolve_link_file(note_path: String, target: String) -> Option<String> {
    routes::file_link(&note_path, &target)
}

/// The 0-based line of `text` where the anchor starts (see `link_position`), to scroll to.
#[uniffi::export]
pub fn link_line(text: String, anchor: LinkAnchor) -> Option<u64> {
    let at = wiki::position(&text, &anchor.into())?;
    Some(text[..at].matches('\n').count() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_title_is_the_title_element() {
        assert_eq!(
            html_title("<title>A &amp; B</title>".into()).as_deref(),
            Some("A & B")
        );
        assert_eq!(html_title("<h1>No</h1>".into()), None);
    }

    #[test]
    fn a_page_is_named_by_its_title_else_its_file() {
        assert_eq!(
            html_page_title("<title>Launch metrics</title>".into(), "x.html".into()),
            "Launch metrics"
        );
        assert_eq!(html_page_title("".into(), "Launch.html".into()), "Launch");
    }

    #[test]
    fn a_page_routes_its_navigations() {
        let root = String::from("/vault/page");
        let route = |url: &str, user| page_route(url.into(), root.clone(), user);
        assert_eq!(route("file:///vault/page/fig.png", false), PageRoute::Allow);
        assert_eq!(
            route("file:///vault/page/fig.png", true),
            PageRoute::Image {
                path: "/vault/page/fig.png".into()
            }
        );
        assert_eq!(
            route("file:///vault/page/Note.md", false),
            PageRoute::VaultNote {
                path: "/vault/page/Note.md".into()
            }
        );
        assert_eq!(route("file:///vault/secret.md", true), PageRoute::Ask);
        assert_eq!(route("file:///vault/secret.md", false), PageRoute::Cancel);
        assert_eq!(route("https://example.com", true), PageRoute::Ask);
        assert_eq!(route("https://example.com", false), PageRoute::Cancel);
        assert_eq!(route("about:blank", false), PageRoute::Allow);
    }

    #[test]
    fn a_note_link_resolves_in_the_vault() {
        assert_eq!(
            resolve_note_link("sous/Lien.md".into(), "../Note A.md".into()).as_deref(),
            Some("Note A.md")
        );
        assert_eq!(
            resolve_note_link("sous/Lien.md".into(), "/x/y".into()).as_deref(),
            Some("x/y.md")
        );
        assert_eq!(resolve_note_link("Lien.md".into(), "../x.md".into()), None);
    }

    #[test]
    fn the_anchor_line_counts_the_lines_before_it() {
        let text = String::from("# A\nbody\n## Next\nmore\n");
        assert_eq!(
            link_line(
                text.clone(),
                LinkAnchor::Heading {
                    title: "Next".into()
                }
            ),
            Some(2)
        );
        assert_eq!(
            link_line(
                text,
                LinkAnchor::Heading {
                    title: "Gone".into()
                }
            ),
            None
        );
    }

    #[test]
    fn a_link_out_of_the_vault_names_its_file() {
        assert_eq!(
            resolve_link_file("Notes/C.md".into(), "../../Docs/CV.pdf".into()).as_deref(),
            Some("../Docs/CV.pdf")
        );
    }
}
