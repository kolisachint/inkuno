//! SVG pictures, rasterized at a bounded size. The engine lives in `inkuno-figures`
//! (gpui-free, shared with the iPhone core); this module re-exports it.

pub use inkuno_figures::{MAX_PIXELS, MAX_SIDE, bmp, parse, readable, scale_for};
