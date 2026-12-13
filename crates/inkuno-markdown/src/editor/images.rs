//! Pictures of the note: web pictures fetched in the background, the box drawn in place of a
//! picture that cannot be drawn, and files dropped on the note: copied into the vault's
//! `Attachments/` folder (see `logic::attach`), or the `assets/` folder beside a note of no vault.

use super::*;
use crate::logic::markdown as md;
use crate::logic::markdown::Slot;
use crate::platform::remote;
use crate::views::field::{Field, FieldEvent};
use gpui::ExternalPaths;

/// A picture of the web, fetched by the background executor (gpui's asset cache keeps it).
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub(super) struct Remote(pub(super) String);

impl gpui::Asset for Remote {
    type Source = Self;
    type Output = Result<PathBuf, String>;

    // The future must not borrow `cx`: an `async fn` would.
    #[allow(clippy::manual_async_fn)]
    fn load(source: Self, _: &mut App) -> impl Future<Output = Self::Output> + Send + 'static {
        async move { remote::fetch_image(&source.0) }
    }
}

/// Where a web picture stands.
pub(super) enum Fetch {
    Loading,
    Ready(PathBuf),
    Failed,
}

pub(super) fn fetch(src: &str, window: &mut Window, cx: &mut App) -> Fetch {
    match window.use_asset::<Remote>(&Remote(src.to_string()), cx) {
        None => Fetch::Loading,
        Some(Ok(path)) => Fetch::Ready(path),
        Some(Err(_)) => Fetch::Failed,
    }
}

/// The box drawn in place of a picture that is not drawn: its size, its alternative text, and
/// what it says.
#[derive(Clone, Debug)]
pub(super) struct Frame {
    pub(super) size: Size<Pixels>,
    pub(super) alt: String,
    pub(super) said: &'static str,
}

/// The text of a box: its alternative text, then what it says.
pub(super) fn frame_text(frame: &Frame) -> String {
    match (frame.alt.is_empty(), frame.said.is_empty()) {
        (_, true) => frame.alt.clone(),
        (true, false) => frame.said.to_string(),
        (false, false) => format!("{} · {}", frame.alt, frame.said),
    }
}

/// The alternative text of a picture: its `alt`, else its file name.
pub(super) fn alt_of(picture: &md::Picture) -> String {
    match picture.alt.is_empty() {
        true => picture
            .src
            .rsplit('/')
            .next()
            .unwrap_or_default()
            .to_string(),
        false => picture.alt.clone(),
    }
}

/// Size of a web picture while it loads, in a text column `column` wide.
pub(super) fn loading_size(column: f32) -> (f32, f32) {
    (column.min(480.), 180.)
}

/// Height of the caption under a picture: its alternative text, dimmed and centred.
pub(super) const CAPTION: Pixels = px(20.);

/// Left edge of a box `wide` across, centred in a column `column` wide.
pub(super) fn centred(column: Pixels, wide: Pixels) -> Pixels {
    ((column - wide) / 2.).max(px(0.))
}

/// Size on screen of a picture of `natural` size, with its `width=` and `height=` attributes if
/// any, the aspect kept. With attributes, the picture is never wider than the column. Without
/// them, a picture of half the column or more fills the column; a narrower one stays natural.
pub(super) fn fit(
    natural: (f32, f32),
    attrs: (Option<f32>, Option<f32>),
    column: f32,
) -> (f32, f32) {
    let (nw, nh) = (natural.0.max(1.), natural.1.max(1.));
    // Never NaN or negative, whatever the attributes say.
    let attrs = (
        attrs.0.filter(|v| v.is_finite() && *v > 0.),
        attrs.1.filter(|v| v.is_finite() && *v > 0.),
    );
    let explicit = attrs.0.is_some() || attrs.1.is_some();
    let (w, h) = match attrs {
        (Some(w), Some(h)) => (w, h),
        (Some(w), None) => (w, w * nh / nw),
        (None, Some(h)) => (h * nw / nh, h),
        (None, None) => (nw, nh),
    };
    let scale = match explicit {
        true => (column / w.max(1.)).min(1.),
        false if w < column / 2. => 1.,
        false => column / w.max(1.),
    };
    (w * scale, h * scale)
}

/// The file name a dropped file gets in `assets/`: the same name, or the first free one. A file
/// with the same bytes is reused; nothing is overwritten.
fn save_asset(assets: &Path, name: &str, bytes: &[u8]) -> std::io::Result<String> {
    fs::create_dir_all(assets)?;
    let (name, slot) = md::free_name(name, |candidate| {
        let path = assets.join(candidate);
        if !path.exists() {
            Slot::Free
        } else if fs::read(&path).is_ok_and(|held| held == bytes) {
            Slot::Same
        } else {
            Slot::Other
        }
    });
    if slot == Slot::Free {
        vault::write(&assets.join(&name), bytes)?;
    }
    Ok(name)
}

/// A dropped file once copied: the name it is shown by, its address from the note, and whether
/// it is a picture (drawn) or any other file (linked).
pub(super) struct Dropped {
    name: String,
    address: String,
    image: bool,
}

/// Where a dropped picture's file goes once it is named: the vault's `Attachments/` folder, linked from
/// the note at `note` (vault-relative), or the `assets/` folder beside a note of no vault.
enum Home {
    Vault { root: PathBuf, note: String },
    Assets,
}

/// A picture dropped on the note, waiting for its name: its bytes, the folder its file goes in (relative
/// to the vault for `Home::Vault`, absolute for `Home::Assets`), and the file name it is offered under.
pub(super) struct Unnamed {
    bytes: Vec<u8>,
    folder: String,
    offered: String,
    home: Home,
}

impl Unnamed {
    /// The name shown in the field: the offered file name without its extension.
    fn label(&self) -> &str {
        crate::logic::attach::label(&self.offered)
    }
}

/// The pictures of a drop being named, one at a time (`Editor::naming_bar`): the field holds the name of
/// the first; Enter keeps it under the name typed, Escape leaves it out. Each one's line goes at `at`.
pub(super) struct Naming {
    queue: VecDeque<Unnamed>,
    at: usize,
    pub(super) field: Entity<Field>,
    /// The field takes the keys at the next frame (the drop has no window at hand).
    pub(super) grab: bool,
    _field: gpui::Subscription,
}

/// Copies a dropped file into its folder under the name `file` (the first free one; the same bytes
/// are reused) and gives its line: the name shown and its address from the note. `None` when it
/// cannot be written.
fn save_dropped(file: &Unnamed, name: &str, image: bool) -> Option<Dropped> {
    let saved = match &file.home {
        Home::Vault { root, note } => {
            save_asset(&root.join(&file.folder), name, &file.bytes).map(|saved| {
                let target = format!("{}/{saved}", file.folder);
                (saved, crate::logic::attach::link(note, &target))
            })
        }
        Home::Assets => save_asset(Path::new(&file.folder), name, &file.bytes).map(|saved| {
            let address = format!("assets/{}", md::percent_encode(&saved));
            (saved, address)
        }),
    };
    saved.ok().map(|(name, address)| Dropped {
        name,
        address,
        image,
    })
}

/// The text that a drop inserts at `at`: one line per file, an image as `![name](address)`, any
/// other file as a link. Each one starts on its own line.
fn drop_text(content: &str, at: usize, files: &[Dropped]) -> String {
    let lines: Vec<String> = files
        .iter()
        .map(
            |Dropped {
                 name,
                 address,
                 image,
             }| {
                let label = name.replace(['[', ']'], "");
                let target = address;
                match image {
                    true => format!("![{label}]({target})"),
                    false => format!("[{label}]({target})"),
                }
            },
        )
        .collect();
    let lead = if at > 0 && !content[..at].ends_with('\n') {
        "\n"
    } else {
        ""
    };
    let tail = if at < content.len() && !content[at..].starts_with('\n') {
        "\n"
    } else {
        ""
    };
    format!("{lead}{}{tail}", lines.join("\n"))
}

/// The largest dropped file that is read and copied.
const MAX_DROP: u64 = 50 * 1024 * 1024;

impl Editor {
    /// Files dropped on the note, at the pointer: see `drop_paths`.
    pub(super) fn drop_files(
        &mut self,
        paths: &ExternalPaths,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let at = self.index_at(window.mouse_position());
        self.drop_paths(paths.paths(), at, cx);
    }

    /// Files dropped on the note, at byte `at`: copied into the vault's `Attachments/` folder, under
    /// the note's own folders and named after it (`crate::logic::attach::place`), or into the `assets/`
    /// folder beside a note of no vault (a scratch or unsaved note); then linked, in one undo step. A
    /// picture is named first: the naming bar offers that name, and its line goes in once the name is
    /// confirmed (`name_done`).
    // ponytail: a file that cannot be read is skipped without a message.
    pub fn drop_paths(&mut self, paths: &[PathBuf], at: usize, cx: &mut Context<Self>) {
        if self.readonly {
            return self.refuse_pending(cx);
        }
        let Some(dir) = self.dirs.first().cloned() else {
            return;
        };
        let assets = dir.join("assets");
        let (y, mo, d) = crate::platform::clock::today();
        let (h, mi, sec) = crate::platform::clock::hms();
        let stamp = crate::logic::attach::stamp(y, mo, d, h, mi, sec);
        let mut files = Vec::new();
        let mut unnamed = Vec::new();
        let mut too_big = false;
        for path in paths {
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            // ponytail: a file over 50 MB is not read whole on the UI thread; it is skipped and said so.
            if fs::metadata(path).is_ok_and(|m| m.len() > MAX_DROP) {
                too_big = true;
                continue;
            }
            let Ok(bytes) = fs::read(path) else {
                continue;
            };
            let image = md::is_image_file(name);
            // A note of a vault: `Attachments/<its folders>/<note> - <file>`; any other note: `assets/`.
            let (home, folder, file) = match &self.attach {
                Some((root, note)) => {
                    let ext = Path::new(name).extension().and_then(|e| e.to_str());
                    let place =
                        crate::logic::attach::place(note, Some(name), ext.unwrap_or(""), &stamp);
                    let (folder, file) = place.rsplit_once('/').unwrap_or(("", &place));
                    let home = Home::Vault {
                        root: root.clone(),
                        note: note.clone(),
                    };
                    (home, folder.to_string(), file.to_string())
                }
                None => (Home::Assets, assets.display().to_string(), name.to_string()),
            };
            let picture = Unnamed {
                bytes,
                folder,
                offered: file,
                home,
            };
            // A picture waits for its name; any other file goes in as it is.
            match image {
                true => unnamed.push(picture),
                false => files.extend(save_dropped(&picture, &picture.offered, false)),
            }
        }
        if too_big {
            cx.emit(EditorEvent::Notice(
                tr(
                    "A dropped file is over 50 MB and was not added.",
                    "Un fichier déposé dépasse 50 Mo et n'a pas été ajouté.",
                )
                .into(),
            ));
        }
        let mut at = at.min(self.content.len());
        if !files.is_empty() {
            let text = drop_text(&self.content, at, &files);
            if self.touches_pending(&(at..at), &text) {
                return self.refuse_pending(cx);
            }
            self.push_undo(true);
            self.edit(at..at, &text, cx);
            at += text.len();
        }
        if !unnamed.is_empty() {
            self.ask_names(unnamed, at, cx);
        }
    }

    /// Opens the naming bar on `pictures`, the first one's name offered and all selected, so that typing
    /// replaces it and Enter keeps it. Pictures of an earlier drop still waiting are named first.
    fn ask_names(&mut self, pictures: Vec<Unnamed>, at: usize, cx: &mut Context<Self>) {
        if let Some(naming) = &mut self.naming {
            naming.queue.extend(pictures);
            naming.grab = true;
            return cx.notify();
        }
        let theme = self.theme;
        let queue = VecDeque::from(pictures);
        let Some(first) = queue.front() else {
            return;
        };
        let label = first.label().to_string();
        let field = cx.new(|cx| {
            let mut field = Field::new("", theme, cx).scrolling();
            field.set(&label, cx);
            field
        });
        let sub = cx.subscribe(
            &field,
            |this: &mut Self, _, event: &FieldEvent, cx| match event {
                FieldEvent::Done => this.name_done(true, cx),
                FieldEvent::Cancel => this.name_done(false, cx),
                FieldEvent::Changed => cx.notify(),
            },
        );
        self.naming = Some(Naming {
            queue,
            at,
            field,
            grab: true,
            _field: sub,
        });
        cx.notify();
    }

    /// The first picture waiting for its name: kept under the name typed (`keep`, Enter or Add) or
    /// left out (Escape or Skip). Its line goes in where the drop was, as its own undo step; the next
    /// picture's name is offered, or the note takes the keys back once all are named.
    pub(super) fn name_done(&mut self, keep: bool, cx: &mut Context<Self>) {
        let Some(naming) = &mut self.naming else {
            return;
        };
        let Some(picture) = naming.queue.pop_front() else {
            self.naming = None;
            self.refocus = true;
            return cx.notify();
        };
        let typed = naming.field.read(cx).line.text.to_string();
        let at = naming.at;
        let next = naming.queue.front().map(|next| next.label().to_string());
        if let Some(label) = &next {
            naming.field.update(cx, |field, cx| field.set(label, cx));
            naming.grab = true;
        }
        if keep && !self.readonly {
            let name = crate::logic::attach::rename(&picture.offered, &typed)
                .unwrap_or_else(|| picture.offered.clone());
            if let Some(file) = save_dropped(&picture, &name, true) {
                // The note may have changed while the bar was open: the line goes at the nearest char boundary.
                let mut at = at.min(self.content.len());
                while !self.content.is_char_boundary(at) {
                    at -= 1;
                }
                let text = drop_text(&self.content, at, &[file]);
                match self.touches_pending(&(at..at), &text) {
                    true => self.refuse_pending(cx),
                    false => {
                        self.push_undo(true);
                        self.edit(at..at, &text, cx);
                        if let Some(naming) = &mut self.naming {
                            naming.at = at + text.len();
                        }
                    }
                }
            }
        }
        if next.is_none() {
            self.naming = None;
            self.refocus = true;
        }
        cx.notify();
    }

    /// The name offered for the first picture waiting (the field's text), if any is waiting.
    #[cfg(any(test, feature = "test-support"))]
    pub fn naming_offer(&self, cx: &App) -> Option<String> {
        let naming = self.naming.as_ref()?;
        Some(naming.field.read(cx).line.text.to_string())
    }

    /// Answers the naming bar as a person would: `Some(name)` types it and presses Enter (an empty
    /// one keeps the name offered), `None` presses Escape.
    #[cfg(any(test, feature = "test-support"))]
    pub fn name_picture(&mut self, typed: Option<&str>, cx: &mut Context<Self>) {
        if let (Some(typed), Some(naming)) = (typed, &self.naming)
            && !typed.is_empty()
        {
            naming.field.update(cx, |field, cx| field.set(typed, cx));
        }
        self.name_done(typed.is_some(), cx);
    }

    /// The bar that asks for a dropped picture's name, over the note's top edge: the name offered all
    /// selected, Add (Enter) and Skip (Escape).
    pub(super) fn naming_bar(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<gpui::Stateful<gpui::Div>> {
        let (t, naming) = (self.theme, self.naming.as_ref()?);
        let button = crate::ui::components::button::button;
        let field = &naming.field;
        let (on, empty) = (
            field.focus_handle(cx).is_focused(window),
            field.read(cx).line.text.is_empty(),
        );
        let left = naming.queue.len();
        let title = match left {
            1 => tr("Name the picture", "Nommer l'image").to_string(),
            n => format!("{} ({n})", tr("Name the pictures", "Nommer les images")),
        };
        let bar = div()
            .id("naming-bar")
            .debug_selector(|| "naming-bar".into())
            .w(t.px(400.))
            .max_w_full()
            .p_1p5()
            .rounded(t.large())
            .bg(t.panel)
            .border_1()
            .border_color(t.border)
            .text_size(t.px(13.))
            .text_color(t.text)
            .cursor(CursorStyle::Arrow)
            .flex()
            .flex_col()
            .gap_1p5()
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(div().text_color(t.soft).child(title))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(crate::ui::widgets::field_frame(
                        "naming-field",
                        field.clone(),
                        on,
                        empty,
                        tr("File name", "Nom du fichier"),
                        t,
                    ))
                    .child(
                        button("naming-add", tr("Add", "Ajouter"), t)
                            .on_click(cx.listener(|this, _, _, cx| this.name_done(true, cx))),
                    )
                    .child(
                        button("naming-skip", tr("Skip", "Passer"), t)
                            .on_click(cx.listener(|this, _, _, cx| this.name_done(false, cx))),
                    ),
            );
        Some(
            div()
                .id("naming-place")
                .absolute()
                .top(t.px(52.))
                .left_4()
                .right_4()
                .flex()
                .justify_center()
                .child(bar),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_follow_the_column_and_the_attributes() {
        assert_eq!(fit((400., 200.), (None, None), 200.), (200., 100.));
        // Half the column or more fills it; a narrower picture stays natural.
        assert_eq!(fit((90., 45.), (None, None), 200.), (90., 45.));
        assert_eq!(fit((100., 50.), (None, None), 200.), (200., 100.));
        assert_eq!(fit((40., 20.), (None, None), 800.), (40., 20.));
        assert_eq!(fit((500., 250.), (None, None), 800.), (800., 400.));
        // Attributes give the size: only a picture wider than the column shrinks.
        assert_eq!(fit((100., 50.), (Some(300.), None), 200.), (200., 100.));
        assert_eq!(fit((100., 50.), (Some(50.), Some(20.)), 200.), (50., 20.));
        assert_eq!(fit((100., 50.), (None, Some(100.)), 800.), (200., 100.));
        assert_eq!(fit((100., 50.), (Some(300.), None), 800.), (300., 150.));
    }

    #[test]
    fn drop_lines_sit_on_their_own_lines() {
        let dropped = |name: &str, address: &str, image| Dropped {
            name: name.into(),
            address: address.into(),
            image,
        };
        let files = [
            dropped("a 2.png", "assets/a%202.png", true),
            dropped("doc.pdf", "assets/doc.pdf", false),
        ];
        assert_eq!(
            drop_text("x\ny", 2, &files),
            "![a 2.png](assets/a%202.png)\n[doc.pdf](assets/doc.pdf)\n"
        );
        assert_eq!(
            drop_text("xy", 1, &files[..1]),
            "\n![a 2.png](assets/a%202.png)\n"
        );
        assert_eq!(
            drop_text("x\n", 2, &files[..1]),
            "![a 2.png](assets/a%202.png)"
        );
        assert_eq!(
            drop_text("", 0, &files[..1]),
            "![a 2.png](assets/a%202.png)"
        );
    }
}
