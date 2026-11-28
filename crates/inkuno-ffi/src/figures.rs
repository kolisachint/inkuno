//! Figures for the iPhone app: Mermaid diagrams and LaTeX formulas, rendered to PNG.
//!
//! The engine is `inkuno-figures` (shared with the desktop, no gpui). Rendering is synchronous:
//! Swift calls it off the main thread and caches the image by the source (see `FigureCache`).

use inkuno_figures::{self as figure, Look};

/// A rendered figure: its PNG bytes and its size in pixels.
#[derive(uniffi::Record, Clone, Debug, PartialEq, Eq)]
pub struct FigureImage {
    pub png: Vec<u8>,
    pub width: u32,
    pub height: u32,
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
    let look = if dark { Look::dark() } else { Look::light() };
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
    let ground = if luminance(rgb) > 0.5 {
        0x1e1e1e
    } else {
        0xffffff
    };
    let png = figure::png(&svg, scale, ground).ok_or(FigureError::Unreadable)?;
    Ok(image_of(png))
}

/// The relative luminance of an sRGB colour, 0 for black and 1 for white.
fn luminance([r, g, b]: [u8; 3]) -> f32 {
    let linear = |v: u8| {
        let v = f32::from(v) / 255.;
        if v <= 0.03928 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b)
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
    FigureImage { png, width, height }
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
