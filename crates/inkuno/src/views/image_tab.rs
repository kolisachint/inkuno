//! A picture of the vault (PNG, JPEG, GIF, WebP, BMP, TIFF, ICO) shown in a tab of its own: read-only,
//! fitted to the pane and never enlarged past its natural size, centred, with a caption (file name and
//! pixel size). Cmd + and Cmd − zoom, Cmd 0 fits again, a pinch zooms and the wheel moves a zoomed
//! picture. gpui reads the file in the background (`ImgResourceLoader`; an animated GIF shows its first
//! frame); a file it cannot read gets an error box in place of the picture.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui::{
    App, Bounds, ContentMask, Context, Corners, FocusHandle, Focusable, ImgResourceLoader,
    MouseButton, PinchEvent, Pixels, Render, RenderImage, Resource, ScrollEvent, Window, canvas,
    div, point, prelude::*, px, size,
};

use crate::{
    actions::{ZoomIn, ZoomOut, ZoomReset},
    lang::tr,
    ui::theme::Theme,
};

/// Allowed zoom, as a share of the picture's natural size: from 5 % to 800 %, as the viewer's.
const ZOOM: (f32, f32) = (0.05, 8.);
/// One step of Cmd + or Cmd −, or of a pinch's full turn: a quarter more or less.
const STEP: f32 = 1.25;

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

/// A picture of the vault, in its tab.
pub struct ImageTab {
    focus: FocusHandle,
    path: PathBuf,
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

impl Focusable for ImageTab {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl ImageTab {
    pub fn new(path: &Path, theme: Theme, cx: &mut Context<Self>) -> Self {
        Self {
            focus: cx.focus_handle(),
            path: path.to_path_buf(),
            theme,
            picture: None,
            failed: false,
            zoom: None,
            pan: (0., 0.),
            bounds: Bounds::default(),
        }
    }

    /// The theme and the file, as the window knows them: a file moved by a rename or a move follows
    /// its tab. A new path starts the read again.
    pub fn sync(&mut self, theme: Theme, path: &Path) {
        self.theme = theme;
        if self.path != path {
            self.path = path.to_path_buf();
            (self.picture, self.failed, self.zoom, self.pan) = (None, false, None, (0., 0.));
        }
    }

    #[cfg(test)]
    pub fn state(&self) -> (bool, bool, Option<f32>, (f32, f32)) {
        (self.picture.is_some(), self.failed, self.zoom, self.pan)
    }

    /// The scale on screen, as a share of the natural size, once the picture is read.
    #[cfg(test)]
    pub fn shown(&self) -> Option<f32> {
        self.natural().map(|natural| self.scale(natural))
    }

    /// The caption as it is drawn, once the picture is read.
    #[cfg(test)]
    pub fn legend(&self) -> Option<String> {
        let name = self.path.file_name()?.to_string_lossy().into_owned();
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

    /// Back to the fit, centred.
    fn fit(&mut self, cx: &mut Context<Self>) {
        (self.zoom, self.pan) = (None, (0., 0.));
        cx.notify();
    }

    fn pane_size(&self) -> (f32, f32) {
        (
            f32::from(self.bounds.size.width),
            f32::from(self.bounds.size.height),
        )
    }

    /// Reads the picture through gpui's loader: it is drawn when ready, and gpui draws the tab again.
    fn load(&mut self, window: &mut Window, cx: &mut App) {
        if self.picture.is_some() || self.failed {
            return;
        }
        match window.use_asset::<ImgResourceLoader>(&Resource::Path(self.path.clone().into()), cx) {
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

impl Render for ImageTab {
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
        let name = self
            .path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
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
            // The zoom keys are taken here, before the window's text size (the app's Cmd + and Cmd −).
            .on_action(cx.listener(|this, _: &ZoomIn, _, cx| {
                this.zoom_by(STEP, cx);
                cx.stop_propagation();
            }))
            .on_action(cx.listener(|this, _: &ZoomOut, _, cx| {
                this.zoom_by(1. / STEP, cx);
                cx.stop_propagation();
            }))
            .on_action(cx.listener(|this, _: &ZoomReset, _, cx| {
                this.fit(cx);
                cx.stop_propagation();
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
    fn a_zoomed_picture_moves_only_over_its_overhang() {
        // 2,000 px wide in 800: 1,200 px of overhang, 600 px each side.
        assert_eq!(pan_limit((2000., 300.), (800., 600.)), (600., 0.));
        // Smaller than the pane: no pan at all.
        assert_eq!(pan_limit((100., 100.), (800., 600.)), (0., 0.));
    }
}
