//! A picture (PNG, JPEG, GIF, WebP, BMP, TIFF, ICO), read-only: fitted to its area and never enlarged
//! past its natural size, centred, with a caption (file name and pixel size). A pinch zooms and the
//! wheel moves a zoomed picture; the app binds its own zoom keys to `zoom_in`, `zoom_out` and `fit`.
//! The picture comes from a file or from bytes another app received (hoomate's documents). gpui
//! reads it in the background (an animated GIF shows its first frame); one it cannot read gets an
//! error box in place of the picture. Inkuno's image tab and hoomate's document viewer both show this.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui::{
    App, Bounds, ContentMask, Context, Corners, FocusHandle, Focusable, Image, ImageFormat,
    ImgResourceLoader, MouseButton, PinchEvent, Pixels, Render, RenderImage, Resource, ScrollEvent,
    Window, canvas, div, point, prelude::*, px, size,
};

use crate::{lang::tr, ui::theme::Theme};

/// Allowed zoom, as a share of the picture's natural size: from 5 % to 800 %, as the viewer's.
const ZOOM: (f32, f32) = (0.05, 8.);
/// One step of `zoom_in` or `zoom_out`, or of a pinch's full turn: a quarter more or less.
const STEP: f32 = 1.25;

/// Where a picture comes from.
#[derive(Clone)]
pub enum PictureSource {
    /// A file on this computer.
    File(PathBuf),
    /// Bytes received whole, with the name the caption shows.
    Bytes { name: String, image: Arc<Image> },
}

impl PictureSource {
    /// The bytes of a picture named `name`, when they are a format gpui draws (read from the bytes,
    /// not the name); `None` for anything else.
    pub fn bytes(name: &str, bytes: Vec<u8>) -> Option<PictureSource> {
        let format = format_of(&bytes)?;
        Some(PictureSource::Bytes {
            name: name.to_string(),
            image: Arc::new(Image::from_bytes(format, bytes)),
        })
    }

    /// The name the caption and the error box show.
    pub fn name(&self) -> String {
        match self {
            PictureSource::File(path) => path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            PictureSource::Bytes { name, .. } => name.clone(),
        }
    }

    fn same(&self, other: &PictureSource) -> bool {
        match (self, other) {
            (PictureSource::File(a), PictureSource::File(b)) => a == b,
            (PictureSource::Bytes { image: a, .. }, PictureSource::Bytes { image: b, .. }) => {
                a.id() == b.id()
            }
            _ => false,
        }
    }
}

/// Decodes received bytes in the background, as gpui's loader does a file.
enum Decoded {}

impl gpui::Asset for Decoded {
    type Source = Arc<Image>;
    type Output = Result<Arc<RenderImage>, String>;

    fn load(
        source: Self::Source,
        cx: &mut App,
    ) -> impl std::future::Future<Output = Self::Output> + Send + 'static {
        let renderer = cx.svg_renderer();
        async move { source.to_image_data(renderer).map_err(|e| e.to_string()) }
    }
}

/// The raster format of `bytes`, from their first bytes: PNG, JPEG, GIF, WebP, BMP, TIFF or ICO.
pub fn format_of(bytes: &[u8]) -> Option<ImageFormat> {
    let starts = |magic: &[u8]| bytes.starts_with(magic);
    if starts(b"\x89PNG\r\n\x1a\n") {
        Some(ImageFormat::Png)
    } else if starts(&[0xff, 0xd8, 0xff]) {
        Some(ImageFormat::Jpeg)
    } else if starts(b"GIF87a") || starts(b"GIF89a") {
        Some(ImageFormat::Gif)
    } else if bytes.len() >= 12 && starts(b"RIFF") && &bytes[8..12] == b"WEBP" {
        Some(ImageFormat::Webp)
    } else if starts(b"BM") {
        Some(ImageFormat::Bmp)
    } else if starts(b"II*\0") || starts(b"MM\0*") {
        Some(ImageFormat::Tiff)
    } else if starts(&[0, 0, 1, 0]) {
        Some(ImageFormat::Ico)
    } else {
        None
    }
}

/// The scale that fits a picture of `natural` pixels in `bounds`, never above 100 %: a small picture
/// stays at its size. Both sides must fit (the longer one decides).
pub fn fit_scale(natural: (f32, f32), bounds: (f32, f32)) -> f32 {
    let (w, h) = (natural.0.max(1.), natural.1.max(1.));
    (bounds.0 / w).min(bounds.1 / h).clamp(0., 1.)
}

/// The caption under a picture: its file name, then its size in pixels.
pub fn caption_text(name: &str, natural: (f32, f32)) -> String {
    format!(
        "{name} · {} × {} px",
        natural.0.round() as u32,
        natural.1.round() as u32
    )
}

/// The pan that keeps a picture of `shown` px inside `bounds` as far as it is larger than them: at
/// most half the overhang on each side, so a zoomed picture cannot be dragged off the pane.
fn pan_limit(shown: (f32, f32), bounds: (f32, f32)) -> (f32, f32) {
    (
        ((shown.0 - bounds.0) / 2.).max(0.),
        ((shown.1 - bounds.1) / 2.).max(0.),
    )
}

/// A picture, fitted to its area.
pub struct Picture {
    focus: FocusHandle,
    source: PictureSource,
    theme: Theme,
    /// The picture, once gpui has read it.
    picture: Option<Arc<RenderImage>>,
    /// The file could not be read.
    failed: bool,
    /// The zoom as a share of the natural size; None: fitted to the pane.
    zoom: Option<f32>,
    /// Offset of the picture's centre from the pane's centre, in px.
    pan: (f32, f32),
    /// The pane's bounds at the last paint: the fit and the zoom steps are measured against them.
    bounds: Bounds<Pixels>,
}

impl Focusable for Picture {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Picture {
    pub fn new(source: PictureSource, theme: Theme, cx: &mut Context<Self>) -> Self {
        cx.on_release(|this, cx| this.release(cx)).detach();
        Self {
            focus: cx.focus_handle(),
            source,
            theme,
            picture: None,
            failed: false,
            zoom: None,
            pan: (0., 0.),
            bounds: Bounds::default(),
        }
    }

    /// The theme and the file, as the window knows them: a file moved by a rename or a move follows
    /// its tab. A new path starts the read again. Called while the window draws, so it does not
    /// ask for a redraw itself.
    pub fn sync(&mut self, theme: Theme, path: &Path, cx: &mut App) {
        self.theme = theme;
        self.show(PictureSource::File(path.to_path_buf()), cx);
    }

    /// The theme, as the window knows it.
    pub fn set_theme(&mut self, theme: Theme) {
        self.theme = theme;
    }

    /// Shows another picture, fitted again; the same bytes or file keeps its zoom and takes the new
    /// name. True when something on screen changes: a caller outside a draw then calls
    /// `cx.notify()`. Received bytes that leave the screen are freed.
    pub fn show(&mut self, source: PictureSource, cx: &mut App) -> bool {
        let same = self.source.same(&source);
        let renamed = self.source.name() != source.name();
        if !same {
            self.release(cx);
        }
        self.source = source;
        if !same {
            (self.picture, self.failed, self.zoom, self.pan) = (None, false, None, (0., 0.));
        }
        !same || renamed
    }

    /// Frees the decoded copy of received bytes: gpui keeps a loaded asset until it is removed. A
    /// file's picture stays in gpui's cache, as an `img()` of that file would.
    fn release(&self, cx: &mut App) {
        if let PictureSource::Bytes { image, .. } = &self.source {
            cx.remove_asset::<Decoded>(image);
        }
    }

    /// One step larger (the app's Cmd +).
    pub fn zoom_in(&mut self, cx: &mut Context<Self>) {
        self.zoom_by(STEP, cx);
    }

    /// One step smaller (the app's Cmd −).
    pub fn zoom_out(&mut self, cx: &mut Context<Self>) {
        self.zoom_by(1. / STEP, cx);
    }

    /// Read, could not be read, the zoom (None: fitted) and the pan.
    #[cfg(any(test, feature = "test-support"))]
    pub fn state(&self) -> (bool, bool, Option<f32>, (f32, f32)) {
        (self.picture.is_some(), self.failed, self.zoom, self.pan)
    }

    /// The scale on screen, as a share of the natural size, once the picture is read.
    #[cfg(any(test, feature = "test-support"))]
    pub fn shown(&self) -> Option<f32> {
        self.natural().map(|natural| self.scale(natural))
    }

    /// The caption as it is drawn, once the picture is read.
    #[cfg(any(test, feature = "test-support"))]
    pub fn legend(&self) -> Option<String> {
        let name = self.source.name();
        self.natural().map(|natural| caption_text(&name, natural))
    }

    /// Natural size of the picture in pixels, once it is read.
    fn natural(&self) -> Option<(f32, f32)> {
        let size = self.picture.as_ref()?.size(0);
        Some((size.width.0 as f32, size.height.0 as f32))
    }

    /// The scale now on screen, as a share of the natural size. Before the first paint the fit is
    /// unknown: the picture counts as shown at 100 %.
    fn scale(&self, natural: (f32, f32)) -> f32 {
        self.zoom.unwrap_or_else(|| {
            let bounds = (
                f32::from(self.bounds.size.width),
                f32::from(self.bounds.size.height),
            );
            if bounds.0 <= 0. || bounds.1 <= 0. {
                1.
            } else {
                fit_scale(natural, bounds)
            }
        })
    }

    /// Zooms by `by` (a share of the current scale), within `ZOOM`. The pan is kept, clamped to the
    /// overhang of the new size.
    fn zoom_by(&mut self, by: f32, cx: &mut Context<Self>) {
        let Some(natural) = self.natural() else {
            return;
        };
        let zoom = (self.scale(natural) * by).clamp(ZOOM.0, ZOOM.1);
        self.zoom = Some(zoom);
        // The pan stays within the new overhang.
        let limit = pan_limit((natural.0 * zoom, natural.1 * zoom), self.pane_size());
        self.pan = (
            self.pan.0.clamp(-limit.0, limit.0),
            self.pan.1.clamp(-limit.1, limit.1),
        );
        cx.notify();
    }

    /// Back to the fit, centred (the app's Cmd 0).
    pub fn fit(&mut self, cx: &mut Context<Self>) {
        (self.zoom, self.pan) = (None, (0., 0.));
        cx.notify();
    }

    fn pane_size(&self) -> (f32, f32) {
        (
            f32::from(self.bounds.size.width),
            f32::from(self.bounds.size.height),
        )
    }

    /// Reads the picture through gpui's loader: it is drawn when ready, and gpui draws it again.
    fn load(&mut self, window: &mut Window, cx: &mut App) {
        if self.picture.is_some() || self.failed {
            return;
        }
        let read = match &self.source {
            PictureSource::File(path) => window
                .use_asset::<ImgResourceLoader>(&Resource::Path(path.clone().into()), cx)
                .map(|r| r.map_err(|_| ())),
            PictureSource::Bytes { image, .. } => window
                .use_asset::<Decoded>(image, cx)
                .map(|r| r.map_err(|_| ())),
        };
        match read {
            Some(Ok(image)) => self.picture = Some(image),
            Some(Err(_)) => self.failed = true,
            None => {}
        }
    }

    fn paint(&mut self, bounds: Bounds<Pixels>, window: &mut Window) {
        self.bounds = bounds;
        let (Some(image), Some(natural)) = (self.picture.clone(), self.natural()) else {
            return;
        };
        let scale = self.scale(natural);
        let (w, h) = (natural.0 * scale, natural.1 * scale);
        let limit = pan_limit((w, h), self.pane_size());
        self.pan = (
            self.pan.0.clamp(-limit.0, limit.0),
            self.pan.1.clamp(-limit.1, limit.1),
        );
        // Centred in the pane, then moved by the pan.
        let centre = point(
            bounds.origin.x + bounds.size.width / 2. + px(self.pan.0),
            bounds.origin.y + bounds.size.height / 2. + px(self.pan.1),
        );
        let picture = Bounds::new(
            point(centre.x - px(w / 2.), centre.y - px(h / 2.)),
            size(px(w), px(h)),
        );
        window
            .paint_image(picture, picture, Corners::default(), image, 0, false)
            .ok();
    }
}

impl Render for Picture {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        self.load(window, cx);
        let this = cx.entity();
        let drawing = canvas(
            |_, _, _| (),
            move |bounds, _, window, cx| {
                window.with_content_mask(Some(ContentMask { bounds }), |window| {
                    this.update(cx, |tab, _| tab.paint(bounds, window))
                })
            },
        )
        .size_full();
        let name = self.source.name();
        let legend = self.natural().map(|natural| {
            div()
                .absolute()
                .bottom_3()
                .w_full()
                .flex()
                .justify_center()
                .text_size(t.px(12.))
                .text_color(t.soft)
                .debug_selector(|| "image-caption".into())
                .child(caption_text(&name, natural))
        });
        // A picture not read yet says so; one that cannot be read gets its box, with the file's name.
        let said = (!self.failed && self.picture.is_none()).then(|| {
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .text_size(t.px(13.))
                .text_color(t.soft)
                .debug_selector(|| "image-said".into())
                .child(tr("Loading…", "Chargement…"))
        });
        let broken = self.failed.then(|| {
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .debug_selector(|| "image-said".into())
                        .flex()
                        .flex_col()
                        .gap(t.px(4.))
                        .p(t.px(16.))
                        .rounded(t.large())
                        .bg(t.panel)
                        .border_1()
                        .border_color(t.border)
                        .text_size(t.px(13.))
                        .child(
                            div()
                                .text_color(t.text)
                                .child(tr("Unreadable image", "Image illisible")),
                        )
                        .child(div().text_size(t.px(12.)).text_color(t.soft).child(name)),
                )
        });
        div()
            .id("image-tab")
            .debug_selector(|| "image-tab".into())
            .size_full()
            .relative()
            .track_focus(&self.focus)
            .overflow_hidden()
            .bg(t.bg)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    window.focus(&this.focus, cx);
                }),
            )
            .on_scroll(cx.listener(|this, e: &ScrollEvent, _, cx| {
                let delta = e.delta.pixel_delta(px(26.));
                this.pan = (
                    this.pan.0 + f32::from(delta.x),
                    this.pan.1 + f32::from(delta.y),
                );
                cx.notify();
            }))
            .on_pinch(cx.listener(|this, e: &PinchEvent, _, cx| {
                this.zoom_by(1. + e.delta, cx);
            }))
            .child(drawing)
            .children(said)
            .children(broken)
            .children(legend)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_is_fitted_and_never_enlarged() {
        // Smaller than the pane: shown at its natural size.
        assert_eq!(fit_scale((40., 20.), (800., 600.)), 1.);
        // Wider or taller than the pane: the longer side decides.
        assert_eq!(fit_scale((1600., 400.), (800., 600.)), 0.5);
        assert_eq!(fit_scale((400., 1200.), (800., 600.)), 0.5);
        // Degenerate sizes never give a NaN or a negative scale.
        assert_eq!(fit_scale((0., 0.), (800., 600.)), 1.);
        assert_eq!(fit_scale((100., 100.), (-5., 600.)), 0.);
    }

    #[test]
    fn the_caption_names_the_file_and_its_pixels() {
        assert_eq!(
            caption_text("photo.png", (640., 480.)),
            "photo.png · 640 × 480 px"
        );
        assert_eq!(caption_text("a.gif", (1.4, 2.6)), "a.gif · 1 × 3 px");
    }

    #[test]
    fn the_format_is_read_from_the_bytes() {
        assert_eq!(format_of(b"\x89PNG\r\n\x1a\nrest"), Some(ImageFormat::Png));
        assert_eq!(
            format_of(&[0xff, 0xd8, 0xff, 0xe0]),
            Some(ImageFormat::Jpeg)
        );
        assert_eq!(format_of(b"GIF89a.."), Some(ImageFormat::Gif));
        assert_eq!(format_of(b"RIFF\0\0\0\0WEBPVP8 "), Some(ImageFormat::Webp));
        assert_eq!(format_of(b"RIFF\0\0\0\0WAVE"), None);
        assert_eq!(format_of(b"<svg"), None);
        assert!(PictureSource::bytes("a.txt", b"hello".to_vec()).is_none());
        let png = PictureSource::bytes("p.png", b"\x89PNG\r\n\x1a\n".to_vec()).unwrap();
        assert_eq!(png.name(), "p.png");
        assert!(png.same(&png.clone()));
        assert!(!png.same(&PictureSource::File("p.png".into())));
    }

    #[test]
    fn a_zoomed_picture_moves_only_over_its_overhang() {
        // 2,000 px wide in 800: 1,200 px of overhang, 600 px each side.
        assert_eq!(pan_limit((2000., 300.), (800., 600.)), (600., 0.));
        // Smaller than the pane: no pan at all.
        assert_eq!(pan_limit((100., 100.), (800., 600.)), (0., 0.));
    }

    #[gpui::test]
    fn received_bytes_show_decode_and_take_a_new_name(cx: &mut gpui::TestAppContext) {
        use crate::logic::prefs::Prefs;
        // A 1×1 PNG.
        const PNG: &[u8] = &[
            0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48,
            0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00,
            0x00, 0x1f, 0x15, 0xc4, 0x89, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x78,
            0x9c, 0x63, 0x60, 0x60, 0x60, 0xf8, 0x0f, 0x00, 0x01, 0x04, 0x01, 0x00, 0x5f, 0xe5,
            0xc3, 0x4b, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
        ];
        cx.update(crate::ui::assets::init_fonts);
        let theme = Theme::of(&Prefs::parse(""), gpui::WindowAppearance::Light);
        let first = PictureSource::bytes("a.png", PNG.to_vec()).unwrap();
        let (picture, cx) = cx.add_window_view(|_, cx| Picture::new(first, theme, cx));
        let draw = |cx: &mut gpui::VisualTestContext| {
            cx.run_until_parked();
            let _ = cx.update(|window, cx| window.draw(cx));
            cx.run_until_parked();
            let _ = cx.update(|window, cx| window.draw(cx));
        };
        draw(cx);
        picture.read_with(cx, |p, _| {
            assert!(p.state().0, "the bytes decode: {:?}", p.state())
        });
        // The same bytes under another name: kept as they are, the caption names the new file.
        let renamed = PictureSource::bytes("b.png", PNG.to_vec()).unwrap();
        let changed = picture.update(cx, |p, cx| p.show(renamed, cx));
        assert!(changed);
        picture.read_with(cx, |p, _| {
            assert_eq!(p.source.name(), "b.png");
            assert!(p.state().0, "the same bytes stay decoded");
        });
        // The very same picture again changes nothing.
        let again = PictureSource::bytes("b.png", PNG.to_vec()).unwrap();
        assert!(!picture.update(cx, |p, cx| p.show(again, cx)));
        // Bytes that are no picture are refused before they reach the viewer.
        assert!(PictureSource::bytes("c.png", b"not a picture".to_vec()).is_none());
    }
}
