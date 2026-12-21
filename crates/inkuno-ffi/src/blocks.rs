//! What the editor draws over a note's source: its figures (Mermaid diagrams, formulas), its
//! embedded pictures, and its `@` dates. Read by `inkuno_logic::markdown` (`figures`,
//! `note_pictures`, `date_runs`); the editor only lays them out and draws them.

use inkuno_logic::{lang::date_name, markdown as md};

use crate::notes::{DateSuggestion, Ymd, date_suggestions};
use crate::text::{byte_offset, offset_utf16, utf16_len};

/// What a figure is.
#[derive(uniffi::Enum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum FigureInfoKind {
    /// A ```mermaid fenced block, drawn under its lines.
    Mermaid,
    /// A `$$` block or a `$$…$$` line on its own, drawn under its lines.
    MathDisplay,
    /// A `$…$` run, drawn in the line.
    MathInline,
}

impl From<md::FigureKind> for FigureInfoKind {
    fn from(kind: md::FigureKind) -> Self {
        match kind {
            md::FigureKind::Mermaid => Self::Mermaid,
            md::FigureKind::MathDisplay => Self::MathDisplay,
            md::FigureKind::MathInline => Self::MathInline,
        }
    }
}

/// A figure of the note, in UTF-16 over the whole text.
#[derive(uniffi::Record, Clone, Debug, PartialEq, Eq)]
pub struct FigureInfo {
    pub kind: FigureInfoKind,
    /// The diagram or formula source, without fences or dollars.
    pub source: String,
    /// The 0-based lines it covers, fences and `$$` lines included.
    pub first_line: u64,
    pub last_line: u64,
    /// From the start of its first line to the end of its last one (line break excluded); the
    /// whole `$…$` run for inline math.
    pub start_utf16: u64,
    pub len_utf16: u64,
}

/// The figures of `text`, in text order: ```mermaid blocks, `$$` blocks and inline formulas, by the
/// desktop's rules (none in code, code spans or the front matter; a block that never closes is
/// source).
#[uniffi::export]
pub fn note_figures(text: String) -> Vec<FigureInfo> {
    let mut units = Utf16Cursor::new(&text);
    md::figures(&text)
        .into_iter()
        .map(|figure| FigureInfo {
            kind: figure.kind.into(),
            first_line: figure.first_line as u64,
            last_line: figure.last_line as u64,
            start_utf16: units.at(figure.range.start),
            len_utf16: utf16_len(&text[figure.range]),
            source: figure.source,
        })
        .collect()
}

/// A caret or selection range, in UTF-16 code units over the whole text (see `live_figures`).
#[derive(uniffi::Record, Clone, Debug, PartialEq, Eq)]
pub struct Utf16Range {
    pub start_utf16: u64,
    pub len_utf16: u64,
}

/// The indices (into `note_figures(text)`) of the figures that show their source: any caret or
/// selection in `carets_utf16` intersects the figure's lines (a block figure's whole span, an
/// inline formula's line), or one of `revealed_lines` (0-based) lies in them. The one «is this
/// figure live» rule (`inkuno_logic::markdown::live_figures`), so every platform folds alike.
#[uniffi::export]
pub fn live_figures(
    text: String,
    carets_utf16: Vec<Utf16Range>,
    revealed_lines: Vec<u32>,
) -> Vec<u32> {
    let carets: Vec<std::ops::Range<usize>> = carets_utf16
        .iter()
        .map(|range| {
            let start = byte_offset(&text, range.start_utf16);
            let end = byte_offset(&text, range.start_utf16 + range.len_utf16);
            start..end.max(start)
        })
        .collect();
    let revealed: Vec<usize> = revealed_lines
        .into_iter()
        .map(|line| line as usize)
        .collect();
    md::live_figures(&text, &carets, &revealed)
        .into_iter()
        .map(|index| index as u32)
        .collect()
}

/// Whether a figure spanning lines `first_line..=last_line` (0-based) shows its source, for a
/// platform that already holds the figure's lines: the caret's line (if any) is in them, or one of
/// `revealed_lines` is. The same rule as `live_figures` (`inkuno_logic::markdown::lines_live`).
#[uniffi::export]
pub fn figure_lines_live(
    first_line: u32,
    last_line: u32,
    caret_line: Option<u32>,
    revealed_lines: Vec<u32>,
) -> bool {
    let carets: Vec<std::ops::Range<usize>> = caret_line
        .map(|line| line as usize..line as usize)
        .into_iter()
        .collect();
    let revealed: Vec<usize> = revealed_lines
        .into_iter()
        .map(|line| line as usize)
        .collect();
    md::lines_live(first_line as usize..last_line as usize, &carets, &revealed)
}

/// A picture the note embeds (`![alt](src)`, `![[src]]`, `<img src>`), in UTF-16 over the text.
#[derive(uniffi::Record, Clone, Debug, PartialEq, Eq)]
pub struct PictureInfo {
    /// The 0-based line holding the markup.
    pub line: u64,
    pub start_utf16: u64,
    pub len_utf16: u64,
    /// The alternative text, as written.
    pub alt: String,
    /// The source: a path (percent-decoded) or a URL.
    pub src: String,
    /// The source has a scheme (`https:`, `data:`): it is never fetched, only its caption shows.
    pub remote: bool,
    /// The vault-relative path of the file; `None` when remote or above the vault root.
    pub vault_path: Option<String>,
    /// The caption under the picture: the alt text, or the file name when it is empty.
    pub caption: String,
}

/// The pictures of `text`, the note at the vault-relative `note_path`, in text order. Lines in code,
/// tables and figure blocks hold source; a picture in a formula belongs to the formula. A relative
/// path resolves against the note's folder, a leading `/` against the vault root.
#[uniffi::export]
pub fn note_pictures(text: String, note_path: String) -> Vec<PictureInfo> {
    let mut units = Utf16Cursor::new(&text);
    md::note_pictures(&text, &note_path)
        .into_iter()
        .map(|picture| PictureInfo {
            line: picture.line as u64,
            start_utf16: units.at(picture.range.start),
            len_utf16: utf16_len(&text[picture.range]),
            alt: picture.alt,
            src: picture.src,
            remote: picture.remote,
            vault_path: picture.path,
            caption: picture.caption,
        })
        .collect()
}

/// A size in points: a width and a height.
#[derive(uniffi::Record, Clone, Copy, Debug, PartialEq)]
pub struct PictureSize {
    pub w: f64,
    pub h: f64,
}

/// The size a picture of `natural_w` x `natural_h` draws at in a text column `text_width` points
/// wide, when its markup gives no size: natural below half the column, full width from half, aspect
/// kept (see `inkuno_logic::markdown::display_size`). `0 x 0` when a size or the column is not above zero.
#[uniffi::export]
pub fn image_display_size(natural_w: f64, natural_h: f64, text_width: f64) -> PictureSize {
    let (w, h) = md::display_size((natural_w, natural_h), text_width);
    PictureSize { w, h }
}

/// The vault-relative path of a picture's `src` (percent-decoded, as `PictureInfo.src`) in the note
/// at `note_path`; `None` for a remote source or a path above the vault root.
#[uniffi::export]
pub fn picture_vault_path(src: String, note_path: String) -> Option<String> {
    md::picture_path(&src, &note_path)
}

/// An `@` word of a line that names a day, in UTF-16 over the line, `@` included.
#[derive(uniffi::Record, Clone, Debug, PartialEq, Eq)]
pub struct DateRun {
    pub start_utf16: u64,
    pub len_utf16: u64,
    /// The word without its `@`: `tomorrow`, `2026-11-24`.
    pub word: String,
    /// The day as a note writes it: `2026-11-25`.
    pub iso: String,
}

/// The `@` words of `line` that name a day from `today`: a whole day name (English or French) or a
/// written date. A prefix (`@tom`) and an address (`a@today.fr`) are not dates.
#[uniffi::export]
pub fn line_date_runs(line: String, today: Ymd) -> Vec<DateRun> {
    md::date_runs(&line, today.date())
        .into_iter()
        .map(|(range, date)| DateRun {
            start_utf16: offset_utf16(&line, range.start),
            len_utf16: utf16_len(&line[range.start..range.end]),
            word: line[range.start + 1..range.end].to_string(),
            iso: date_name(date),
        })
        .collect()
}

/// The day the whole word `word` (after `@`) names from `today`, as the completion offers it;
/// `None` for a prefix or a word that names no day.
#[uniffi::export]
pub fn day_named(word: String, today: Ymd) -> Option<DateSuggestion> {
    let iso = date_name(md::day_named(&word, today.date())?);
    date_suggestions(word, today)
        .into_iter()
        .find(|day| day.iso == iso)
}

/// UTF-16 offsets of increasing byte offsets, in one pass over the text.
struct Utf16Cursor<'a> {
    text: &'a str,
    byte: usize,
    units: u64,
}

impl<'a> Utf16Cursor<'a> {
    fn new(text: &'a str) -> Self {
        Self {
            text,
            byte: 0,
            units: 0,
        }
    }

    /// The UTF-16 offset of byte `at`: from where the last call stopped when `at` is past it.
    fn at(&mut self, at: usize) -> u64 {
        if at < self.byte {
            return offset_utf16(self.text, at);
        }
        self.units += utf16_len(&self.text[self.byte..at]);
        self.byte = at;
        self.units
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TODAY: Ymd = Ymd {
        year: 2026,
        month: 11,
        day: 24,
    };

    #[test]
    fn an_unsized_picture_is_natural_below_half_the_column_and_full_from_it() {
        assert_eq!(
            image_display_size(140.0, 70.0, 300.0),
            PictureSize { w: 140.0, h: 70.0 }
        );
        assert_eq!(
            image_display_size(150.0, 75.0, 300.0),
            PictureSize { w: 300.0, h: 150.0 }
        );
        assert_eq!(
            image_display_size(400.0, 200.0, 300.0),
            PictureSize { w: 300.0, h: 150.0 }
        );
        assert_eq!(
            image_display_size(0.0, 200.0, 300.0),
            PictureSize { w: 0.0, h: 0.0 }
        );
        assert_eq!(
            image_display_size(400.0, 200.0, 0.0),
            PictureSize { w: 0.0, h: 0.0 }
        );
    }

    #[test]
    fn figures_carry_utf16_offsets_and_lines() {
        let text = "é😀 $x$\n\n```mermaid\nA --> B\n```\n\n$$\ny\n$$".to_string();
        let found = note_figures(text.clone());
        let kinds: Vec<FigureInfoKind> = found.iter().map(|f| f.kind).collect();
        assert_eq!(
            kinds,
            [
                FigureInfoKind::MathInline,
                FigureInfoKind::Mermaid,
                FigureInfoKind::MathDisplay
            ]
        );
        // `é` is one unit, `😀` two, then a space.
        assert_eq!((found[0].start_utf16, found[0].len_utf16), (4, 3));
        assert_eq!((found[0].first_line, found[0].last_line), (0, 0));
        assert_eq!(found[1].source, "A --> B");
        assert_eq!((found[1].first_line, found[1].last_line), (2, 4));
        assert_eq!(found[1].start_utf16, 9);
        assert_eq!(found[1].len_utf16, "```mermaid\nA --> B\n```".len() as u64);
        assert_eq!(found[2].source, "y");
        assert_eq!((found[2].first_line, found[2].last_line), (6, 8));
    }

    #[test]
    fn live_figures_follow_the_caret_and_revealed_lines() {
        // UTF-16 over "é $a$\n\n```mermaid\nB\n```": the formula (0), the diagram (1).
        let text = "é $a$\n\n```mermaid\nB\n```".to_string();
        let at = |start: u64| {
            vec![Utf16Range {
                start_utf16: start,
                len_utf16: 0,
            }]
        };
        // `é` is one unit and two bytes: unit 3 is inside `$a$`'s line.
        assert_eq!(live_figures(text.clone(), at(3), vec![]), [0]);
        assert_eq!(live_figures(text.clone(), at(6), vec![]), Vec::<u32>::new());
        // The mermaid body line (unit 17) and a revealed line both make it live.
        assert_eq!(live_figures(text.clone(), at(17), vec![]), [1]);
        assert_eq!(live_figures(text.clone(), vec![], vec![3]), [1]);
        // A selection from the formula's line into the blank line still reaches only the formula.
        let span = vec![Utf16Range {
            start_utf16: 2,
            len_utf16: 4,
        }];
        assert_eq!(live_figures(text, span, vec![2]), [0, 1]);
    }

    #[test]
    fn figure_lines_live_follows_the_caret_line_and_revealed_lines() {
        assert!(figure_lines_live(2, 4, Some(3), vec![]));
        assert!(figure_lines_live(2, 4, Some(2), vec![]));
        assert!(!figure_lines_live(2, 4, Some(5), vec![]));
        assert!(!figure_lines_live(2, 4, None, vec![1, 5]));
        assert!(figure_lines_live(2, 4, None, vec![4]));
        assert!(figure_lines_live(0, 0, Some(0), vec![]));
    }

    #[test]
    fn pictures_resolve_against_the_note() {
        let text = "😀 ![A chart](media/chart%201.png)\n![](https://x.test/a.png)\n![](/top.png)";
        let found = note_pictures(text.into(), "notes/plan.md".into());
        assert_eq!(found.len(), 3);
        assert_eq!((found[0].line, found[0].start_utf16), (0, 3));
        assert_eq!(
            found[0].len_utf16,
            "![A chart](media/chart%201.png)".len() as u64
        );
        assert_eq!(
            found[0].vault_path.as_deref(),
            Some("notes/media/chart 1.png")
        );
        assert_eq!(found[0].caption, "A chart");
        assert!(found[1].remote && found[1].vault_path.is_none());
        assert_eq!(found[1].caption, "a.png");
        assert_eq!(found[2].vault_path.as_deref(), Some("top.png"));
        assert_eq!(
            picture_vault_path("../a b.png".into(), "x/y/n.md".into()).as_deref(),
            Some("x/a b.png")
        );
    }

    #[test]
    fn date_runs_and_day_names() {
        let runs = line_date_runs("é @tomorrow and @nonsense @2026-11-24".into(), TODAY);
        assert_eq!(
            runs,
            [
                DateRun {
                    start_utf16: 2,
                    len_utf16: 9,
                    word: "tomorrow".into(),
                    iso: "2026-11-25".into()
                },
                DateRun {
                    start_utf16: 26,
                    len_utf16: 11,
                    word: "2026-11-24".into(),
                    iso: "2026-11-24".into()
                },
            ]
        );
        let day = day_named("Monday".into(), TODAY).unwrap();
        assert_eq!(day.iso, "2026-11-30");
        assert_eq!(day.label, "Monday, 30 November");
        assert!(day_named("mo".into(), TODAY).is_none());
    }
}
