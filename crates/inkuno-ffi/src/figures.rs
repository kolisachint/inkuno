//! Figures for the iPhone app: Mermaid diagrams and LaTeX formulas, rendered to PNG.
//!
//! The engine is `inkuno-figures` (shared with the desktop, no gpui). Rendering is synchronous:
//! Swift calls it off the main thread and caches the image by the source (see `FigureCache`).

use std::sync::Mutex;

use inkuno_figures::{self as figure, Look};

/// The text face the figures draw with: the app's bundled face once `register_figure_fonts`
/// ran, Inter before that. The simulator has no readable system fonts, so diagrams render
/// their labels with whatever the app passed in at startup.
static FIGURE_SANS: Mutex<String> = Mutex::new(String::new());

/// Loads the app's bundled fonts into the figure engine (Inter Regular/Bold and JetBrains Mono
/// from the app bundle) and draws every figure's text with `sans`. Only the first call counts:
/// the font database is built once, on the first render. The app calls this once at startup,
/// before any render.
#[uniffi::export]
pub fn register_figure_fonts(fonts: Vec<Vec<u8>>, sans: String, mono: String) {
    let refs: Vec<&[u8]> = fonts.iter().map(Vec::as_slice).collect();
    figure::svg::register_fonts(&refs, &sans, &sans, &mono);
    *FIGURE_SANS.lock().unwrap() = sans;
}

/// The font the formulas are set in: `family` when it is installed and can set formulas (it has an
/// OpenType `MATH` table), else STIX Two Math, which the app bundles. An empty name is the default.
/// Formulas rendered after this use it; a cached formula image must be rendered again.
#[uniffi::export]
pub fn set_math_font(family: String) {
    figure::set_math_font(&family);
}

/// The families the formulas can be set in, for the settings: STIX Two Math first, then the
/// installed families that have an OpenType `MATH` table, sorted by name.
#[uniffi::export]
pub fn math_font_names() -> Vec<String> {
    figure::math_font_names()
}

/// The light or dark look with the registered text face, so a diagram's `font-family`
/// resolves to the bundled font.
fn figure_look(dark: bool) -> Look {
    let face = FIGURE_SANS.lock().unwrap().clone();
    let base = if dark { Look::dark() } else { Look::light() };
    if face.is_empty() {
        base
    } else {
        base.with_font(&face)
    }
}

/// A rendered figure: its PNG bytes, its size in pixels, and for a formula the pixels from the
/// image's bottom up to its baseline (0 for a diagram), so inline math sits on the text's baseline.
#[derive(uniffi::Record, Clone, Debug, PartialEq, Eq)]
pub struct FigureImage {
    pub png: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub baseline_px: u32,
}

/// The ink of a formula, one byte per channel.
#[derive(uniffi::Record, Clone, Copy, Debug, PartialEq, Eq)]
pub struct FigureInk {
    pub red: u8,
    pub green: u8,
    pub blue: u8,
}

/// A figure the engine could not read.
#[derive(uniffi::Error, Clone, Copy, Debug, PartialEq, Eq)]
pub enum FigureError {
    Unreadable,
}

impl std::fmt::Display for FigureError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unreadable => write!(f, "the figure could not be read"),
        }
    }
}

/// A Mermaid diagram as PNG, `width_px` pixels wide (the column width in points times the screen
/// scale). Taller diagrams keep their aspect ratio. `dark` picks the theme's colours.
/// `Err(Unreadable)` when the source is not a diagram the engine draws.
#[uniffi::export]
pub fn render_mermaid(
    source: String,
    dark: bool,
    width_px: f64,
) -> Result<FigureImage, FigureError> {
    let look = figure_look(dark);
    let svg = figure::mermaid(&source, &look).map_err(|_| FigureError::Unreadable)?;
    let tree = figure::parse(&svg).ok_or(FigureError::Unreadable)?;
    let (w, h) = (tree.size().width().max(1.), tree.size().height().max(1.));
    let want = if width_px > 0. {
        width_px as f32 / w
    } else {
        2.
    };
    let scale = figure::scale_for(w, h, want);
    let ground = if dark { 0x1e1e1e } else { 0xffffff };
    let png = figure::png(&svg, scale, ground).ok_or(FigureError::Unreadable)?;
    Ok(image_of(png))
}

/// A LaTeX formula as PNG: `display` centres a `$$` block, else an inline `$…$` is drawn in the
/// line. `ink` is the text colour, `size_pt` the body size in points; the PNG is rendered at three
/// times that size for a sharp `@3x` image. `Err(Unreadable)` when the source is not a formula.
#[uniffi::export]
pub fn render_math(
    source: String,
    display: bool,
    ink: FigureInk,
    size_pt: f64,
) -> Result<FigureImage, FigureError> {
    if source.trim().is_empty() || !(0.0 < size_pt && size_pt <= 200.0) {
        return Err(FigureError::Unreadable);
    }
    let rgb = [ink.red, ink.green, ink.blue];
    let svg = figure::latex(&source, display, rgb, size_pt as f32)
        .ok_or(FigureError::Unreadable)?
        .0;
    let tree = figure::parse(&svg).ok_or(FigureError::Unreadable)?;
    let (w, h) = (tree.size().width().max(1.), tree.size().height().max(1.));
    let scale = figure::scale_for(w, h, 3.);
    // Transparent: math draws straight onto the note, with no box of its own, in both themes.
    let png = figure::png_transparent(&svg, scale).ok_or(FigureError::Unreadable)?;
    let mut image = image_of(png);
    let below = figure::latex_baseline(&source, display, size_pt as f32).unwrap_or(0.);
    image.baseline_px = (below * image.height as f32).round() as u32;
    Ok(image)
}

/// The PNG with the size read from its header.
fn image_of(png: Vec<u8>) -> FigureImage {
    let word = |at: usize| {
        png.get(at..at + 4)
            .and_then(|w| w.try_into().ok())
            .map(u32::from_be_bytes)
            .unwrap_or(0)
    };
    let (width, height) = if png.len() >= 24 {
        (word(16), word(20))
    } else {
        (0, 0)
    };
    FigureImage {
        png,
        width,
        height,
        baseline_px: 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DIAGRAM: &str =
        "classDiagram\nclass Note {\n+String title\n+save()\n}\nNote --> Vault : stored in";

    fn png_magic(png: &[u8]) -> bool {
        png.starts_with(&[137, 80, 78, 71, 13, 10, 26, 10])
    }

    #[test]
    fn renders_a_diagram_at_the_asked_width() {
        for dark in [false, true] {
            let image = render_mermaid(DIAGRAM.into(), dark, 600.).unwrap();
            assert!(png_magic(&image.png), "not a PNG");
            assert_eq!((image.width, image.height), png_size(&image.png));
            assert!(image.width > 0 && image.height > 0);
            // The asked width is the target: within a pixel of rounding.
            assert!((f64::from(image.width) - 600.).abs() <= 1.);
        }
    }

    #[test]
    fn inline_math_reports_its_baseline() {
        let ink = FigureInk {
            red: 0,
            green: 0,
            blue: 0,
        };
        // A superscript raises the top, not the baseline: most of the image sits above it.
        let image = render_math("e^{i\\pi}+1=0".into(), false, ink, 16.).unwrap();
        assert!(image.baseline_px > 0 && image.baseline_px < image.height / 2);
        let diagram = render_mermaid(DIAGRAM.into(), false, 300.).unwrap();
        assert_eq!(diagram.baseline_px, 0);
    }

    #[test]
    fn registered_fonts_shape_the_node_labels() {
        // The simulator run showed blank node labels: the app passes its bundled fonts at
        // startup, and with them every label of the repro diagram finds a font (no empty text).
        register_figure_fonts(
            vec![
                include_bytes!("../../inkuno-ui/assets/fonts/Inter-Regular.otf").to_vec(),
                include_bytes!("../../inkuno-ui/assets/fonts/Inter-Bold.otf").to_vec(),
                include_bytes!("../../inkuno-ui/assets/fonts/JetBrainsMono[wght].ttf").to_vec(),
                include_bytes!("../../inkuno-ui/assets/fonts/JetBrainsMono-Bold.ttf").to_vec(),
            ],
            "Inter".into(),
            "JetBrains Mono".into(),
        );
        let image = render_mermaid(
            "flowchart LR\n    A[Start] --> B{Ok?}\n    B -->|yes| C[Done]".into(),
            false,
            600.0,
        )
        .expect("the repro diagram renders");
        assert!(image.width > 0 && image.height > 0);
        let look = figure_look(false);
        assert_eq!(look.font, "Inter");
        let svg = figure::mermaid(
            "flowchart LR\n    A[Start] --> B{Ok?}\n    B -->|yes| C[Done]",
            &look,
        )
        .expect("the repro diagram reads");
        let tree = figure::svg::parse(&svg).expect("the svg parses");
        let runs = figure::svg::text_runs(&tree);
        assert!(runs.len() >= 3, "labels for Start, Ok? and Done: {runs:?}");
        for (box_, glyphs) in &runs {
            assert!(*glyphs > 0, "a font is found for the label at {box_:?}");
        }
    }

    #[test]
    fn the_math_font_names_start_with_stix_and_the_choice_falls_back() {
        // The list starts with the bundled formula face; the test database holds Inter and
        // JetBrains Mono, which have no MATH table, so neither is offered.
        let names = math_font_names();
        assert_eq!(names.first().map(String::as_str), Some("STIX Two Math"));
        assert!(!names.iter().any(|n| n == "Inter" || n == "JetBrains Mono"));
        // A choice that cannot set formulas still draws them, in the fallback face.
        set_math_font("Inter".into());
        let ink = FigureInk {
            red: 0,
            green: 0,
            blue: 0,
        };
        let drawn = render_math("\\frac{1}{2}".into(), true, ink, 16.);
        set_math_font(String::new());
        assert!(drawn.is_ok_and(|image| png_magic(&image.png)));
    }

    #[test]
    fn an_unreadable_diagram_is_an_error() {
        assert_eq!(
            render_mermaid("[invalid mermaid syntax".into(), false, 600.),
            Err(FigureError::Unreadable)
        );
        assert_eq!(
            render_mermaid(String::new(), false, 600.),
            Err(FigureError::Unreadable)
        );
    }

    #[test]
    fn renders_inline_and_display_math() {
        let ink = FigureInk {
            red: 0x1c,
            green: 0x1c,
            blue: 0x1c,
        };
        let inline = render_math("e^{i\\pi}+1=0".into(), false, ink, 16.).unwrap();
        assert!(png_magic(&inline.png));
        assert!(inline.width > 0 && inline.height > 0);
        let display = render_math("\\int_0^1 x^2".into(), true, ink, 16.).unwrap();
        assert!(png_magic(&display.png));
        assert!(display.height >= inline.height, "display math draws larger");
    }

    #[test]
    fn an_unreadable_formula_is_an_error() {
        let ink = FigureInk {
            red: 0x1c,
            green: 0x1c,
            blue: 0x1c,
        };
        assert_eq!(
            render_math("\\unknowncommand".into(), false, ink, 16.),
            Err(FigureError::Unreadable)
        );
        assert_eq!(
            render_math("x^2".into(), false, ink, 0.),
            Err(FigureError::Unreadable)
        );
        assert_eq!(
            render_math(String::new(), true, ink, 16.),
            Err(FigureError::Unreadable)
        );
    }

    #[test]
    fn a_light_ink_draws_on_a_dark_ground() {
        // White ink on white would be invisible: the ground follows the darker side.
        let light = FigureInk {
            red: 0xe6,
            green: 0xe6,
            blue: 0xe6,
        };
        let dark_png = render_math("x".into(), false, light, 16.).unwrap().png;
        let dark_ink = FigureInk {
            red: 0x1c,
            green: 0x1c,
            blue: 0x1c,
        };
        let light_png = render_math("x".into(), false, dark_ink, 16.).unwrap().png;
        assert_ne!(dark_png, light_png);
    }

    fn png_size(png: &[u8]) -> (u32, u32) {
        let word = |at: usize| {
            png.get(at..at + 4)
                .and_then(|w| w.try_into().ok())
                .map(u32::from_be_bytes)
                .unwrap_or(0)
        };
        (word(16), word(20))
    }
}
