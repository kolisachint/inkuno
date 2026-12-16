//! A picture of the vault (PNG, JPEG, GIF, WebP, BMP, TIFF, ICO) shown in a tab of its own: the
//! shared picture view (`inkuno_markdown::picture`), which hoomate's document viewer shows too.
//! Here Cmd + and Cmd − zoom it and Cmd 0 fits it again, before the window's text size takes the keys.

use std::path::Path;

use gpui::{App, Context, Entity, FocusHandle, Focusable, Render, Window, div, prelude::*};
use inkuno_markdown::picture::{Picture, PictureSource};

use crate::{
    actions::{ZoomIn, ZoomOut, ZoomReset},
    ui::theme::Theme,
};

/// A picture of the vault, in its tab.
pub struct ImageTab {
    picture: Entity<Picture>,
}

impl Focusable for ImageTab {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.picture.focus_handle(cx)
    }
}

impl ImageTab {
    pub fn new(path: &Path, theme: Theme, cx: &mut Context<Self>) -> Self {
        let source = PictureSource::File(path.to_path_buf());
        Self {
            picture: cx.new(|cx| Picture::new(source, theme, cx)),
        }
    }

    /// The theme and the file, as the window knows them: a file moved by a rename or a move follows
    /// its tab. A new path starts the read again.
    pub fn sync(&mut self, theme: Theme, path: &Path, cx: &mut App) {
        self.picture.update(cx, |p, cx| p.sync(theme, path, cx));
    }

    #[cfg(test)]
    pub fn state(&self, cx: &App) -> (bool, bool, Option<f32>, (f32, f32)) {
        self.picture.read(cx).state()
    }

    /// The scale on screen, as a share of the natural size, once the picture is read.
    #[cfg(test)]
    pub fn shown(&self, cx: &App) -> Option<f32> {
        self.picture.read(cx).shown()
    }

    /// The caption as it is drawn, once the picture is read.
    #[cfg(test)]
    pub fn legend(&self, cx: &App) -> Option<String> {
        self.picture.read(cx).legend()
    }
}

impl Render for ImageTab {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let picture = self.picture.clone();
        let (zoom_in, zoom_out, fit) = (picture.clone(), picture.clone(), picture.clone());
        div()
            .size_full()
            // The zoom keys are taken here, before the window's text size (the app's Cmd + and Cmd −).
            .on_action(move |_: &ZoomIn, _, cx| {
                zoom_in.update(cx, |p, cx| p.zoom_in(cx));
                cx.stop_propagation();
            })
            .on_action(move |_: &ZoomOut, _, cx| {
                zoom_out.update(cx, |p, cx| p.zoom_out(cx));
                cx.stop_propagation();
            })
            .on_action(move |_: &ZoomReset, _, cx| {
                fit.update(cx, |p, cx| p.fit(cx));
                cx.stop_propagation();
            })
            .child(picture)
    }
}
