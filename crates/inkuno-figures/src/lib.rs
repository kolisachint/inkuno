//! The figures of a note: Mermaid diagrams and LaTeX formulas, rendered as SVG and
//! rasterized to PNG. Pure functions, with no dependency on gpui or on any UI: the desktop app
//! (`inkuno-ui`, which adds the theme's `Look::of`) and the iPhone core (`inkuno-ffi`) share this.

pub mod figure;
pub mod math;
pub mod svg;

pub use figure::{
    FORMULA_ROOM, Figure, Look, latex, latex_baseline, mermaid, png, png_transparent, sharpen,
};
pub use math::{STIX_TWO_MATH, math_font, math_font_names, set_math_font};
pub use svg::{MAX_PIXELS, MAX_SIDE, bmp, parse, readable, scale_for, text_runs};
