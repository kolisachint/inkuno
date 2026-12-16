//! A picture of the vault opens from the tree in a tab of its own (`views/image_tab.rs`): fitted and
//! never enlarged, captioned with its name and pixel size, zoomed by the keys and the pinch, says so
//! when it cannot be read, and follows its file when the tree moves it or trashes it.

use super::*;
use crate::views::image_tab::ImageTab;
use gpui::{PinchEvent, ScrollDelta, ScrollEvent, TouchPhase};

/// A PNG of `w` × `h` pixels, drawn from an SVG of that size.
fn picture(path: &Path, w: u32, h: u32) {
    let svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}"><rect width="{w}" height="{h}" fill="#3875c9"/></svg>"##
    );
    fs::write(path, crate::ui::figure::png(&svg, 1., 0xffffff).unwrap()).unwrap();
}

/// Lets gpui read the pictures and the window draw them.
fn settle(cx: &mut gpui::VisualTestContext) {
    for _ in 0..6 {
        cx.executor().advance_clock(Duration::from_millis(500));
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    }
}

/// The image tab the active pane shows, if it shows one.
fn image_tab(shell: &Entity<Shell>, cx: &mut gpui::VisualTestContext) -> Option<Entity<ImageTab>> {
    shell.read_with(cx, |s, _| match s.pane().file.as_ref().map(|f| &f.kind) {
        Some(FileKind::Image(image)) => Some(image.clone()),
        _ => None,
    })
}

/// Clicks the tree row of `name` (a click selects a picture, it does not preview it), then Enter opens it.
fn open_from_tree(cx: &mut gpui::VisualTestContext, name: &str) {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let row = cx
        .debug_bounds(leak(format!("nav-row-{name}")))
        .unwrap_or_else(|| panic!("{name} is listed in the tree"))
        .center();
    cx.simulate_click(row, gpui::Modifiers::none());
    cx.run_until_parked();
    cx.simulate_keystrokes("enter");
    settle(cx);
}

#[gpui::test]
fn a_picture_opens_from_the_tree_in_a_tab_of_its_own(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "image-tab");
    fs::write(root.join("Note.md"), "# Note\n").unwrap();
    picture(&root.join("Photo.png"), 640, 480);
    picture(&root.join("Small.png"), 40, 20);
    fs::write(root.join("Cassée.png"), "not a picture").unwrap();
    shell.update(cx, |s, cx| s.rescan(&root, cx));
    shell.update_in(cx, |s, window, cx| {
        s.show_nav(Mode::Tree, false, window, cx)
    });
    cx.run_until_parked();
    // Listed with the notes, and found by the palette under its name.
    shell.read_with(cx, |s, _| {
        assert!(s.images.contains(&root.join("Photo.png")));
    });

    // Opened: its own tab, named by the file, captioned with its pixels; the picture is drawn fitted.
    open_from_tree(cx, "Photo.png");
    let photo = image_tab(&shell, cx).expect("the picture has a tab of its own");
    shell.read_with(cx, |s, _| {
        assert_eq!(s.pane().file_path(), Some(&root.join("Photo.png")));
    });
    assert_eq!(
        photo.read_with(cx, |p, cx| p.legend(cx)).as_deref(),
        Some("Photo.png · 640 × 480 px")
    );
    assert!(cx.debug_bounds("image-caption").is_some());
    assert!(
        cx.debug_bounds("image-said").is_none(),
        "a good picture says nothing"
    );
    let fit = photo.read_with(cx, |p, cx| p.shown(cx)).unwrap();
    assert!(fit > 0. && fit <= 1., "fitted: {fit}");

    // A picture smaller than the pane is shown at its own size: never enlarged.
    open_from_tree(cx, "Small.png");
    let small = image_tab(&shell, cx).unwrap();
    assert_eq!(small.read_with(cx, |p, cx| p.shown(cx)), Some(1.));
    assert_eq!(
        small.read_with(cx, |p, cx| p.legend(cx)).as_deref(),
        Some("Small.png · 40 × 20 px")
    );
    open_from_tree(cx, "Photo.png");

    // Cmd + and Cmd − zoom the picture, not the text of the window.
    let text_size = |cx: &mut gpui::VisualTestContext| shell.read_with(cx, |s, _| s.theme.size);
    let zoom = |cx: &mut gpui::VisualTestContext| photo.read_with(cx, |p, cx| p.shown(cx).unwrap());
    let size = text_size(cx);
    let center = cx.debug_bounds("image-tab").unwrap().center();
    cx.simulate_click(center, gpui::Modifiers::none());
    cx.simulate_keystrokes("secondary-=");
    assert!((zoom(cx) - fit * 1.25).abs() < 1e-4, "{}", zoom(cx));
    assert_eq!(text_size(cx), size, "the text size stays");
    cx.simulate_keystrokes("secondary--");
    assert!((zoom(cx) - fit).abs() < 1e-4);
    for _ in 0..40 {
        cx.simulate_keystrokes("secondary-=");
    }
    assert_eq!(zoom(cx), 8., "the largest zoom");
    for _ in 0..40 {
        cx.simulate_keystrokes("secondary--");
    }
    assert_eq!(zoom(cx), 0.05, "the smallest zoom");
    cx.simulate_keystrokes("secondary-0");
    assert_eq!(
        photo.read_with(cx, |p, cx| p.state(cx).2),
        None,
        "fitted again"
    );
    assert_eq!(text_size(cx), size);

    // A pinch zooms in; a zoomed picture is moved by the wheel, and fitted again by Cmd 0.
    let center = cx.debug_bounds("image-tab").unwrap().center();
    // The pinch goes to the picture under the pointer.
    cx.simulate_mouse_move(center, None, gpui::Modifiers::none());
    cx.simulate_event(PinchEvent {
        position: center,
        delta: 0.25,
        ..Default::default()
    });
    assert!(
        (zoom(cx) - fit * 1.25).abs() < 1e-4,
        "pinched: {}",
        zoom(cx)
    );
    for _ in 0..40 {
        cx.simulate_keystrokes("secondary-=");
    }
    cx.simulate_event(ScrollEvent {
        position: center,
        delta: ScrollDelta::Pixels(gpui::point(px(0.), px(40.))),
        touch_phase: TouchPhase::Moved,
        ..Default::default()
    });
    cx.run_until_parked();
    let pan = photo.read_with(cx, |p, cx| p.state(cx).3);
    assert!(pan.1 > 0. && pan.0 == 0., "the wheel moves it: {pan:?}");
    cx.simulate_keystrokes("secondary-0");
    assert_eq!(photo.read_with(cx, |p, cx| p.state(cx).3), (0., 0.));

    // A file that is no picture gets an error box with its name, and the tab opens all the same.
    open_from_tree(cx, "Cassée.png");
    assert!(cx.debug_bounds("image-said").is_some(), "the box says so");
    let broken = image_tab(&shell, cx).unwrap();
    assert!(broken.read_with(cx, |p, cx| p.state(cx).1), "unreadable");

    // The tree moves the picture into a folder: its tab follows it. Trashed, the tab closes.
    fs::create_dir(root.join("Pics")).unwrap();
    open_from_tree(cx, "Photo.png");
    shell.update_in(cx, |s, _, cx| {
        s.move_into(&root.join("Photo.png"), &root.join("Pics"), cx)
    });
    settle(cx);
    let moved = root.join("Pics/Photo.png");
    shell.read_with(cx, |s, _| assert_eq!(s.pane().file_path(), Some(&moved)));
    assert!(image_tab(&shell, cx).is_some(), "still a picture tab");
    assert_eq!(
        photo.read_with(cx, |p, cx| p.legend(cx)).as_deref(),
        Some("Photo.png · 640 × 480 px")
    );
    shell.update_in(cx, |s, _, cx| s.trash(&root, &moved, cx));
    settle(cx);
    assert!(!moved.exists());
    shell.read_with(cx, |s, _| assert!(s.pane().file.is_none()));
    let _ = fs::remove_dir_all(&root);
}
