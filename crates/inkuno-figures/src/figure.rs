//! Figures: Mermaid diagrams and LaTeX formulas, rendered as SVG. Pure
//! functions, with no dependency on gpui or on any UI.

use std::panic::{AssertUnwindSafe, catch_unwind};

use latex_rust::{
    Color, Dim, MathFont, MathStyle, SvgOptions, latex_to_svg, layout_with_em_size_pt,
    parse as parse_latex,
};
use mermaid_rs_renderer::{RenderOptions, Theme, render_with_options};

/// Theme colours, as `#rrggbb`, and text font.
#[derive(Clone, Hash, PartialEq)]
pub struct Look {
    pub dark: bool,
    pub bg: String,
    pub fill: String,
    pub text: String,
    pub line: String,
    pub font: String,
}

impl Look {
    /// The look of a theme given as `#rrggbb` colours and a `dark` flag: what the desktop's
    /// `inkuno-ui` builds from its `Theme`, and what `inkuno-ffi` builds from the iPhone's traits.
    pub fn themed(dark: bool, bg: &str, fill: &str, text: &str, line: &str, font: &str) -> Self {
        Look {
            dark,
            bg: bg.into(),
            fill: fill.into(),
            text: text.into(),
            line: line.into(),
            font: font.into(),
        }
    }

    /// Draws the diagram's labels in `family`: the bundled text face the app registered.
    pub fn with_font(mut self, family: &str) -> Self {
        self.font = family.into();
        self
    }

    /// The look of the desktop's light theme, as `draw.rs` renders blind (no vault open).
    pub fn light() -> Self {
        Look::themed(
            false,
            "#ffffff",
            "#f3f3f3",
            "#1c1c1c",
            "#5c5c5c",
            "sans-serif",
        )
    }

    /// The look of the desktop's dark theme, as `draw.rs` renders blind.
    pub fn dark() -> Self {
        Look::themed(
            true,
            "#1e1e1e",
            "#2a2a2a",
            "#e6e6e6",
            "#9a9a9a",
            "sans-serif",
        )
    }
}

/// An SVG and its size on screen, in pixels.
pub type Figure = (String, f32, f32);

/// The SVG of the Mermaid diagram in `source`. The error is the engine's own words,
/// or a note that it panicked: a diagram from elsewhere must not take down the app.
pub fn mermaid(source: &str, look: &Look) -> Result<String, String> {
    let base = if look.dark {
        Theme::dark()
    } else {
        Theme::modern()
    };
    let theme = Theme {
        font_family: look.font.clone(),
        background: look.bg.clone(),
        primary_color: look.fill.clone(),
        primary_text_color: look.text.clone(),
        text_color: look.text.clone(),
        primary_border_color: look.line.clone(),
        line_color: look.line.clone(),
        edge_label_background: look.bg.clone(),
        cluster_background: look.fill.clone(),
        cluster_border: look.line.clone(),
        sequence_actor_fill: look.fill.clone(),
        sequence_actor_border: look.line.clone(),
        sequence_actor_line: look.line.clone(),
        ..base
    };
    let options = RenderOptions {
        theme,
        ..Default::default()
    };
    match catch_unwind(AssertUnwindSafe(|| render_with_options(source, options))) {
        Ok(Ok(svg)) => Ok(svg),
        Ok(Err(e)) => Err(e.to_string()),
        Err(_) => Err("the diagram engine panicked".into()),
    }
}

/// Room around a formula's box, in em: a superscript or a fraction reaches past the box the
/// typesetter gives it, and an SVG is cut at its own edges.
pub const FORMULA_ROOM: f32 = 0.3;

/// The LaTeX formula `source`, in colour `rgb` and size `size` (pixels);
/// `display` for a display formula. `None` if it is invalid. The figure has `FORMULA_ROOM` em
/// of room on each side of the formula's box.
pub fn latex(source: &str, display: bool, rgb: [u8; 3], size: f32) -> Option<Figure> {
    // The size is in points: 3/4 of a pixel.
    let pt = size * 0.75;
    let room = pt * FORMULA_ROOM;
    let svg = catch_unwind(|| {
        let options = SvgOptions {
            font_size_pt: Dim::parse(&format!("{pt:.2}")),
            color: Color::rgb(rgb[0], rgb[1], rgb[2]),
            display,
        };
        latex_to_svg(source, &MathFont::stix_two_math().ok()?, &options).ok()
    })
    .ok()??;
    let (w, h) = dims(&svg)?;
    // The viewBox grows by `room` on each side and its origin moves back by it. Unitless, like
    // the user units of the figure (a length in points would be scaled again inside it).
    let (w, h) = (w + 2. * room, h + 2. * room);
    let start = svg.find("<svg")?;
    let head_end = start + svg[start..].find('>')?;
    let body = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="{} {} {w} {h}""#,
        -room, -room,
    ) + &svg[head_end..];
    let wrapped = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}pt" height="{h}pt" viewBox="0 0 {w} {h}">{body}</svg>"#
    );
    sharpen(&wrapped)
}

/// The share of `latex`'s figure height below the formula's baseline, room included: an inline
/// formula sits on the text's baseline at this height from its image's bottom. `None` if invalid.
pub fn latex_baseline(source: &str, display: bool, size: f32) -> Option<f32> {
    let pt = size * 0.75;
    let room = pt * FORMULA_ROOM;
    let (height, depth) = catch_unwind(|| {
        let font = MathFont::stix_two_math().ok()?;
        let style = if display {
            MathStyle::Display
        } else {
            MathStyle::Text
        };
        let em = Dim::parse(&format!("{pt:.2}"));
        let tree = layout_with_em_size_pt(&parse_latex(source).ok()?, &font, style, &em).ok()?;
        let dim = |d: Dim| d.to_svg_string().parse::<f32>().ok();
        Some((dim(&tree.height * &em)?, dim(&tree.depth * &em)?))
    })
    .ok()??;
    let total = height + depth + 2. * room;
    (total > 0.).then(|| ((depth + room) / total).clamp(0., 1.))
}

/// The width and height of an SVG, in points.
fn dims(svg: &str) -> Option<(f32, f32)> {
    let body = &svg[svg.find("<svg")?..];
    let head = &body[..body.find('>')?];
    let dim = |name: &str| {
        let value = head
            .split(&format!(" {name}=\""))
            .nth(1)?
            .split('"')
            .next()?;
        let (value, unit) = match value.strip_suffix("pt") {
            Some(points) => (points, 1.),
            None => (value.trim_end_matches("px"), 0.75),
        };
        Some(value.parse::<f32>().ok()? * unit)
    };
    Some((dim("width")?, dim("height")?))
}

/// The PNG image of an SVG, `scale` times larger than life, on a transparent background:
/// math draws straight onto the note in both themes, with no box of its own.
pub fn png_transparent(svg: &str, scale: f32) -> Option<Vec<u8>> {
    use resvg::tiny_skia;
    let tree = crate::svg::parse(svg)?;
    let size = tree.size();
    let mut pixmap = tiny_skia::Pixmap::new(
        ((size.width() * scale).ceil() as u32).max(1),
        ((size.height() * scale).ceil() as u32).max(1),
    )?;
    // No fill: the pixmap stays transparent where the formula draws nothing.
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    pixmap.encode_png().ok()
}

/// The PNG image of an SVG, `scale` times larger than life, on a white background.
pub fn png(svg: &str, scale: f32, ground: u32) -> Option<Vec<u8>> {
    use resvg::tiny_skia;
    let tree = crate::svg::parse(svg)?;
    let size = tree.size();
    let mut pixmap = tiny_skia::Pixmap::new(
        (size.width() * scale).ceil() as u32,
        (size.height() * scale).ceil() as u32,
    )?;
    let [_, r, g, b] = ground.to_be_bytes();
    pixmap.fill(tiny_skia::Color::from_rgba8(r, g, b, 255));
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    pixmap.encode_png().ok()
}

/// The SVG ready for gpui 0.2, and its original size in pixels. An SVG given in
/// memory is rendered there at scale 1, hence blurry, and with red and blue
/// swapped (only loading a file puts them back in order): we enlarge it
/// twice and swap the two colours in advance.
pub fn sharpen(svg: &str) -> Option<Figure> {
    let body = &svg[svg.find("<svg")?..];
    let head = &body[..body.find('>')?];
    let dim = |name: &str| {
        let value = head
            .split(&format!(" {name}=\""))
            .nth(1)?
            .split('"')
            .next()?;
        let (value, unit) = match value.strip_suffix("pt") {
            Some(points) => (points, 4. / 3.),
            None => (value.trim_end_matches("px"), 1.),
        };
        Some(value.parse::<f32>().ok()? * unit)
    };
    let (w, h) = (dim("width")?, dim("height")?);
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{}" height="{}" viewBox="0 0 {w} {h}"><filter id="bgr" x="0" y="0" width="100%" height="100%" color-interpolation-filters="sRGB"><feColorMatrix values="0 0 1 0 0 0 1 0 0 0 1 0 0 0 0 0 0 0 1 0"/></filter><g filter="url(#bgr)">{body}</g></svg>"#,
        w * 2.,
        h * 2.,
    );
    Some((svg, w, h))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mermaid_node_labels_shape_glyphs_and_draw_ink() {
        // The simulator run showed blank node labels: with the bundled fonts every label
        // shapes glyphs, and the label areas rasterize to ink, not the background.
        let svg = mermaid(
            "flowchart LR\n    A[Start] --> B{Ok?}\n    B -->|yes| C[Done]",
            &Look::light(),
        )
        .expect("the repro diagram reads");
        let tree = crate::svg::parse(&svg).expect("the svg parses");
        let runs = crate::svg::text_runs(&tree);
        assert!(runs.len() >= 3, "labels for Start, Ok? and Done: {runs:?}");
        for (box_, glyphs) in &runs {
            assert!(*glyphs > 0, "a font is found for the label at {box_:?}");
        }
        // The labels draw in near-black ink (#1c1c1c): boxes (#f3f3f3), edges (#5c5c5c) and the
        // ground (#ffffff) all stay well above this threshold, so dark pixels are label ink.
        let scale = 2.;
        let size = tree.size();
        let (w, h) = (
            (size.width() * scale).ceil() as u32,
            (size.height() * scale).ceil() as u32,
        );
        let bmp = crate::svg::bmp(&tree, scale, (0, 0, w, h), [255, 255, 255])
            .expect("the diagram rasterizes");
        let stride = (w as usize * 3).div_ceil(4) * 4;
        let mut ink = 0;
        for y in 0..h as usize {
            let row = &bmp[54 + y * stride..54 + y * stride + w as usize * 3];
            for px in row.as_chunks::<3>().0 {
                let luminance = 0.2126 * f32::from(px[2])
                    + 0.7152 * f32::from(px[1])
                    + 0.0722 * f32::from(px[0]);
                if luminance < 38.0 {
                    ink += 1;
                }
            }
        }
        assert!(ink >= 50, "label ink rasterizes, not just boxes and edges");
    }

    #[test]
    fn math_png_has_no_box_of_its_own() {
        // Inline math draws straight onto the note: transparent RGBA, in both themes.
        let (svg, _, _) = latex("e^{i\\pi}+1=0", false, [0x1c, 0x1c, 0x1c], 16.).unwrap();
        let clear = png_transparent(&svg, 3.).expect("the formula rasterizes");
        assert!(
            clear.starts_with(&[137, 80, 78, 71, 13, 10, 26, 10]),
            "a PNG"
        );
        assert_eq!(clear[25], 6, "an RGBA PNG");
        let opaque = png(&svg, 3., 0xffffff).expect("the opaque render");
        assert_ne!(clear, opaque, "the background is not painted");
    }

    #[test]
    fn draws_figures() {
        let look = Look {
            dark: true,
            bg: "#101010".into(),
            fill: "#202020".into(),
            text: "#eeeeee".into(),
            line: "#808080".into(),
            font: "sans-serif".into(),
        };
        let svg = mermaid("flowchart LR\n    A --> B", &look).unwrap();
        let size = crate::svg::parse(&svg).unwrap().size();
        assert!(svg.contains("#101010") && size.width() > size.height() && size.height() > 10.);
        let broken = mermaid("ceci n'est pas un diagramme", &look).unwrap_err();
        assert!(!broken.is_empty() && mermaid("", &look).is_err());

        let (svg, w, h) = latex(r"\frac{1}{2}", true, [255, 0, 0], 16.).unwrap();
        assert!(svg.starts_with("<svg") && svg.contains("<path") && w > 4. && h > 16.);
        assert!(latex(r"\frac{1}{", false, [0, 0, 0], 16.).is_none());
        let (_, _, inline_h) = latex("x^2", false, [0, 0, 0], 16.).unwrap();
        assert!(inline_h > 16. * 0.6);
    }
}
