//! Files dropped on the note: copied and linked, never overwritten. A picture asks for its name first
//! (the name it would get offered, Enter keeps it, Escape leaves the picture out) and goes in as its own
//! undo step; other files go in at once, in one. A note of the vault keeps them in
//! `Attachments/<its folders>/<note> - <file>`; a note of no vault in the `assets/` folder beside it.
//! The drop is handed to the editor directly (a gpui drop cannot be built in a test).

use super::*;

pub(super) fn run(j: &Journey, cx: &mut gpui::VisualTestContext) {
    let (shell, root) = (&j.shell, &j.root);
    let text = |cx: &mut gpui::VisualTestContext| j.text(cx);
    let drop_at_end = |cx: &mut gpui::VisualTestContext, files: Vec<PathBuf>| {
        let at = j.text(cx).len();
        shell.update(cx, |s, cx| {
            s.pane()
                .editor
                .update(cx, |e, cx| e.drop_paths(&files, at, cx))
        });
        cx.run_until_parked();
    };
    // The naming bar's answer for the first picture waiting: a name typed, the name offered (""), or Escape.
    let name = |cx: &mut gpui::VisualTestContext, typed: Option<&str>| {
        shell.update(cx, |s, cx| {
            s.pane()
                .editor
                .update(cx, |e, cx| e.name_picture(typed, cx))
        });
        cx.run_until_parked();
    };
    let offer = |cx: &mut gpui::VisualTestContext| {
        shell.update(cx, |s, cx| s.pane().editor.read(cx).naming_offer(cx))
    };
    let assets = root.join("assets");
    let depot = root.join("depot");
    fs::create_dir_all(&depot).unwrap();
    let png = b"\x89PNG\r\n\x1a\nfirst".to_vec();
    fs::write(depot.join("photo de classe.png"), &png).unwrap();

    let attach = |cx: &mut gpui::VisualTestContext, to: Option<(PathBuf, String)>| {
        shell.update(cx, |s, cx| {
            s.pane().editor.update(cx, |e, _| e.set_attach(to))
        });
    };
    // A note of no vault: `assets/` beside it.
    attach(cx, None);
    j.load(cx, "# Titre\n\nTexte", 0);
    let before = text(cx);
    drop_at_end(cx, vec![depot.join("photo de classe.png")]);
    // Nothing goes in until the picture is named; its own name is offered.
    assert_eq!(text(cx), before);
    assert_eq!(offer(cx).as_deref(), Some("photo de classe"));
    name(cx, Some(""));
    assert_eq!(offer(cx), None);
    assert_eq!(
        text(cx),
        format!("{before}\n![photo de classe.png](assets/photo%20de%20classe.png)")
    );
    assert_eq!(fs::read(assets.join("photo de classe.png")).unwrap(), png);
    // One undo step takes the drop back.
    cx.simulate_keystrokes("secondary-z");
    assert_eq!(text(cx), before);

    // Escape leaves the picture out: nothing is written or linked.
    drop_at_end(cx, vec![depot.join("photo de classe.png")]);
    name(cx, None);
    assert_eq!(text(cx), before);

    // A name typed: the file takes it, its extension kept, a slash made safe.
    drop_at_end(cx, vec![depot.join("photo de classe.png")]);
    name(cx, Some("Class/2026"));
    assert!(text(cx).ends_with("![Class-2026.png](assets/Class-2026.png)"));
    assert_eq!(fs::read(assets.join("Class-2026.png")).unwrap(), png);
    cx.simulate_keystrokes("secondary-z");
    assert_eq!(text(cx), before);
    fs::remove_file(assets.join("Class-2026.png")).unwrap();

    // The same bytes again: the file is reused, no second copy.
    drop_at_end(cx, vec![depot.join("photo de classe.png")]);
    name(cx, Some(""));
    assert!(text(cx).ends_with("![photo de classe.png](assets/photo%20de%20classe.png)"));
    assert_eq!(fs::read_dir(&assets).unwrap().count(), 1);

    // Other bytes under the same name: the copy gets the next free name, the old file stays.
    let other = depot.join("other/photo de classe.png");
    fs::create_dir_all(other.parent().unwrap()).unwrap();
    fs::write(&other, b"\x89PNG second").unwrap();
    drop_at_end(cx, vec![other]);
    name(cx, Some(""));
    assert!(text(cx).ends_with("![photo de classe 2.png](assets/photo%20de%20classe%202.png)"));
    assert_eq!(fs::read(assets.join("photo de classe.png")).unwrap(), png);
    assert_eq!(
        fs::read(assets.join("photo de classe 2.png")).unwrap(),
        b"\x89PNG second"
    );

    // Any other file is linked, not drawn; a file that cannot be read is skipped.
    fs::write(depot.join("rapport.pdf"), b"%PDF-1.4").unwrap();
    drop_at_end(
        cx,
        vec![depot.join("rapport.pdf"), depot.join("absent.png")],
    );
    assert!(text(cx).ends_with("[rapport.pdf](assets/rapport.pdf)"));
    assert!(!assets.join("absent.png").exists());
    cx.simulate_keystrokes("secondary-z");
    assert!(!text(cx).contains("rapport.pdf"));

    // A note of the vault, in a folder: `Attachments/` under the same folder, named after the
    // note, the address climbing from the note's folder; a camera's name gives way to the time.
    attach(cx, Some((root.clone(), "Notes/Career.md".into())));
    j.load(cx, "# Career\n", 0);
    fs::write(depot.join("IMG_0042.JPG"), b"\xff\xd8camera").unwrap();
    drop_at_end(
        cx,
        vec![
            depot.join("photo de classe.png"),
            depot.join("IMG_0042.JPG"),
        ],
    );
    // Two pictures: named one after the other, each offered the name it would get.
    assert_eq!(offer(cx).as_deref(), Some("Career - photo de classe"));
    name(cx, Some(""));
    assert!(
        offer(cx).is_some_and(|o| o.starts_with("Career - 20")),
        "{:?}",
        offer(cx)
    );
    name(cx, Some(""));
    assert_eq!(offer(cx), None);
    let saved = root.join("Attachments/Notes/Career - photo de classe.png");
    assert_eq!(fs::read(&saved).unwrap(), png);
    assert!(
        text(cx).contains(
            "![Career - photo de classe.png](../Attachments/Notes/Career%20-%20photo%20de%20classe.png)"
        ),
        "{}",
        text(cx)
    );
    let timed: Vec<String> = fs::read_dir(root.join("Attachments/Notes"))
        .unwrap()
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|n| n.ends_with(".jpg"))
        .collect();
    assert_eq!(timed.len(), 1, "{timed:?}");
    assert!(timed[0].starts_with("Career - 20"), "{timed:?}");
    attach(cx, None);
}
