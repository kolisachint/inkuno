//! Front matter, trash, list pages, backup.

use super::*;

/// Returns the note open where the vault-wide chapters start, where the later chapters come back.
pub(super) fn run(j: &Journey, cx: &mut gpui::VisualTestContext) -> PathBuf {
    let (shell, root) = (&j.shell, &j.root);
    let text = |cx: &mut gpui::VisualTestContext| j.text(cx);
    // The tags, backlinks, vault search and daily note are cut; what is left of the
    // panel is the tree, the recent notes, the outline and the list pages.
    let was = shell.read_with(cx, |s, _| s.pane().path.clone()).unwrap();
    // Front matter: its lines are neither a heading nor a rule, the file
    // name follows the title placed after it, and neither typing, saving,
    // renaming nor link rewriting changes a byte of it.
    let meta = "---\ntags: [projet]\n# pas un titre\nvoir: \"[[Fiche]]\"\n---\n";
    fs::write(root.join("Fiche.md"), format!("{meta}# Fiche\n\ntexte\n")).unwrap();
    fs::write(
        root.join("Renvoi.md"),
        format!("{meta}# Renvoi\n\n[[Fiche]]\n"),
    )
    .unwrap();
    j.settle(cx);
    shell.update(cx, |s, cx| s.open_note(&root.join("Fiche.md"), cx));
    cx.run_until_parked();
    assert_eq!(
        (j.kind(cx, 0), j.kind(cx, meta.find("# pas").unwrap())),
        (Some(markdown::Kind::Meta), Some(markdown::Kind::Meta))
    );
    assert_eq!(j.kind(cx, meta.len()), Some(markdown::Kind::Heading(1)));
    shell.update(cx, |s, cx| {
        s.pane()
            .editor
            .update(cx, |e, cx| e.jump(meta.len() + "# Fiche".len(), false, cx))
    });
    cx.simulate_input(" 2");
    j.settle(cx);
    assert_eq!(
        fs::read_to_string(root.join("Fiche 2.md")).unwrap(),
        format!("{meta}# Fiche 2\n\ntexte\n")
    );
    assert!(!root.join("Fiche.md").exists());
    // Links follow when leaving the renamed note.
    shell.update(cx, |s, cx| s.open_note(&root.join("Renvoi.md"), cx));
    j.settle(cx);
    assert_eq!(
        fs::read_to_string(root.join("Renvoi.md")).unwrap(),
        format!("{meta}# Renvoi\n\n[[Fiche 2]]\n")
    );
    // Its tags count as those of the text; its aliases are offered after `[[`, and a link written
    // with one of them opens the note instead of creating one.
    fs::write(
        root.join("Appli.md"),
        "---\ntags:\n  - enyaml\naliases: [Inkuno app]\n---\n# Appli\n",
    )
    .unwrap();
    j.settle(cx);
    assert!(
        shell.read_with(cx, |s, _| s.notes.iter().any(|n| n.name == "Appli"
            && n.tags[..] == ["enyaml"]
            && n.aliases[..] == ["Inkuno app"]))
    );
    let count = shell.read_with(cx, |s, _| s.notes.len());
    cx.simulate_keystrokes("secondary-end enter");
    cx.simulate_input("[[inkuno a");
    cx.simulate_keystrokes("enter");
    assert!(text(cx).ends_with("[Inkuno app](Appli.md)"));
    shell.update_in(cx, |s, window, cx| s.open_wiki("inkuno APP", window, cx));
    j.settle(cx);
    assert!(shell.read_with(cx, |s, _| s.pane().path.as_deref()
        == Some(&*root.join("Appli.md"))
        && s.notes.len() == count));
    fs::remove_file(root.join("Appli.md")).unwrap();
    shell.update(cx, |s, cx| s.open_note(&root.join("Renvoi.md"), cx));
    shell.update(cx, |s, cx| s.open_note(&was, cx));
    j.settle(cx);
    for name in ["Fiche 2.md", "Renvoi.md"] {
        fs::remove_file(root.join(name)).unwrap();
    }
    j.settle(cx);

    // Trash: the palette lists what it holds; Enter puts the note back in the vault,
    // where it reappears among the notes.
    fs::write(root.join("Jetée.md"), "# Jetée\n").unwrap();
    j.settle(cx);
    vault::trash(root, &root.join("Jetée.md")).unwrap();
    j.settle(cx);
    assert!(shell.read_with(cx, |s, _| s.notes.iter().all(|n| n.name != "Jetée")));
    cx.simulate_keystrokes("secondary-p");
    cx.simulate_input("restore from the trash");
    cx.simulate_keystrokes("enter");
    cx.simulate_input("jet");
    cx.simulate_keystrokes("enter");
    assert!(shell.read_with(cx, |s, _| s.told(Tone::Done, "Restored: Jetée.md")));
    j.settle(cx);
    assert!(root.join("Jetée.md").is_file() && !root.join(".inkuno/trash/Jetée.md").exists());
    assert!(
        shell.read_with(cx, |s, _| s.notes.iter().any(|n| n.name == "Jetée")
            && s.toasts.is_empty())
    );
    fs::remove_file(root.join("Jetée.md")).unwrap();
    j.settle(cx);

    let here = shell.read_with(cx, |s, _| s.pane().path.clone().unwrap());

    // List page: a folder or a tag shown as a table of its notes, one column per key of
    // their front matter; a click on a column sorts, typing filters, a click on a
    // cell rewrites it in the note's front matter, the chosen note opens.
    fs::create_dir_all(root.join("Livres")).unwrap();
    fs::write(
        root.join("Livres/Dune.md"),
        "---\nauteur: Herbert\nnote: 9\n---\n# Dune\n",
    )
    .unwrap();
    fs::write(
        root.join("Livres/Emma.md"),
        "---\nauteur: Austen\nnote: 10\n---\n# Emma\n\n#classique\n",
    )
    .unwrap();
    j.settle(cx);
    shell.update_in(cx, |s, window, cx| {
        s.menu_do(nav::Do::List, Some(root.join("Livres")), window, cx)
    });
    let listed = |cx: &mut gpui::VisualTestContext| {
        shell.read_with(cx, |s, cx| {
            s.listed(cx).map(|(keys, rows)| {
                (
                    keys,
                    rows.into_iter()
                        .map(|(_, cells)| cells[0].clone())
                        .collect::<Vec<_>>(),
                )
            })
        })
    };
    assert_eq!(
        listed(cx),
        Some((
            vec!["Note".to_string(), "auteur".into(), "note".into()],
            vec!["Dune".to_string(), "Emma".into()]
        ))
    );
    shell.update(cx, |s, cx| s.sort_listing(1, cx));
    assert_eq!(listed(cx).unwrap().1, ["Emma", "Dune"]);
    shell.update(cx, |s, cx| s.sort_listing(2, cx));
    shell.update(cx, |s, cx| s.sort_listing(2, cx));
    assert_eq!(listed(cx).unwrap().1, ["Emma", "Dune"]);
    // What is typed filters, in all columns or in the one named; Escape clears it.
    cx.run_until_parked();
    cx.simulate_input("auteur:her");
    assert_eq!(listed(cx).unwrap().1, ["Dune"]);
    cx.simulate_keystrokes("escape");
    cx.simulate_input("aus");
    assert_eq!(listed(cx).unwrap().1, ["Emma"]);
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert_eq!(listed(cx).unwrap().1, ["Emma", "Dune"]);
    // A click on a cell opens it; confirmed, only this key changes in the file.
    let cell = cx.debug_bounds("list-cell-1-2").unwrap().center();
    cx.simulate_click(cell, gpui::Modifiers::none());
    cx.simulate_keystrokes("backspace");
    cx.simulate_input("7.5");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(
        fs::read_to_string(root.join("Livres/Dune.md")).unwrap(),
        "---\nauteur: Herbert\nnote: 7.5\n---\n# Dune\n"
    );
    // Sorted by note in reverse: 10 before 7.5; Escape in a cell changes nothing.
    assert_eq!(listed(cx).unwrap().1, ["Emma", "Dune"]);
    shell.update_in(cx, |s, window, cx| {
        s.list_write(root.join("Livres/Emma.md"), "auteur".into(), window, cx)
    });
    cx.simulate_input(" Jane");
    cx.simulate_keystrokes("escape");
    assert!(
        fs::read_to_string(root.join("Livres/Emma.md"))
            .unwrap()
            .contains("auteur: Austen\n")
    );
    // A tag is listed like a folder.
    shell.update_in(cx, |s, window, cx| {
        s.menu_do(nav::Do::List, Some(PathBuf::from("#classique")), window, cx)
    });
    assert_eq!(listed(cx).unwrap().1, ["Emma"]);
    shell.update(cx, |s, cx| s.open_note(&root.join("Livres/Dune.md"), cx));
    assert!(
        shell.read_with(cx, |s, _| s.pane().listing.is_none()) && text(cx).ends_with("# Dune\n")
    );
    shell.update(cx, |s, cx| s.open_note(&here, cx));
    fs::remove_dir_all(root.join("Livres")).unwrap();
    j.settle(cx);

    // Terminal: the palette offers it; tests open no window, hence the refusal.
    cx.simulate_keystrokes("secondary-p");
    cx.simulate_input("terminal");
    cx.simulate_keystrokes("enter");
    assert!(shell.read_with(cx, |s, _| s.palette.is_none()
        && s.told(Tone::Failed, "$TERMINAL")));
    shell.update(cx, |s, _| s.toasts.clear());

    // Backup: a dated archive of the whole vault in the chosen folder (the picker
    // does not exist in tests); inside the vault itself, it is refused.
    let out = root.with_file_name(format!("{}-sauvegardes", vault::stem(root)));
    fs::create_dir_all(&out).unwrap();
    shell.update(cx, |s, cx| s.backup_to(out.clone(), cx));
    cx.run_until_parked();
    let saved = fs::read_dir(&out)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect::<Vec<_>>();
    let toasts = shell.read_with(cx, |s, _| {
        s.toasts.iter().map(|t| t.text.clone()).collect::<Vec<_>>()
    });
    assert!(
        saved.len() == 1 && saved[0].ends_with(&format!(" {}.tar.gz", date_name(today()))),
        "{saved:?} {toasts:?}"
    );
    assert!(shell.read_with(cx, |s, _| !s.told(Tone::Failed, "")
        && !s.told(Tone::Busy, "")
        && s.told(Tone::Done, "Backup saved:")
        && s.told(Tone::Done, &saved[0])));
    shell.update(cx, |s, cx| s.backup_to(root.join(".inkuno/trash"), cx));
    cx.run_until_parked();
    assert!(shell.read_with(cx, |s, _| s.told(Tone::Failed, "outside the vault")));
    shell.update(cx, |s, _| s.toasts.clear());
    fs::remove_dir_all(&out).unwrap();

    here
}
