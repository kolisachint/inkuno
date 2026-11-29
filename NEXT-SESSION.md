# Next session — inkuno (Guide seed)

Date: 2026-11-29. Branch `agent/inkuno-guide` → PR to `main`. Merge-base = `b4117a8` (verified, mains stationary at PR time).

## What's in this PR
- Fresh vaults seed `Welcome.md` (WYSIWYG-first) + `Guide/` folder (Agents, Comments,
  Assistant, Links-Images, Sync-Open-Formats). Create-new-only, never overwrites.
- `create_vault` ("Start in ~/Documents/Notes") opens `Welcome.md` first.
- macOS bundle stages `docs/user/src/*.md` + screenshots into
  `Inkuno.app/Contents/Resources/Guide/`; `Info.plist` claims `.md`/`.markdown` (Editor).
- Docs: `first-steps.md` + `install.md` describe Welcome/Guide + association.
- Verified: `cargo check -p inkuno-platform`, `cargo test -p inkuno-platform vault`
  (26 passed incl. `seeds_a_guide_folder_without_overwriting`).

## Pending (NOT in this PR)
- Luna crew `general-purpose#21` was still running at close: dev showcase URL scheme
  (`inkuno-showcase://note|pending`) on branch `agent/ios-showcase-scheme` + iOS
  editor/pending retakes on `agent/demo-ios` (partial: library + clip only).
  Check its result first; review scheme, rebuild to sim, verify captures, then PR.
- No DMG build / notarization / on-device test done for the Guide bundle.
- iOS `chooseVault` seeding unwired (needs guide text plumbed into Swift).
- Open question from crew: `.md` association Editor+Alternate — confirm, or Owner
  (default handler)?
- In-app file-open handling for `.md`/`.markdown` is still pending: `Info.plist`
  keeps the user-approved Editor role but claims only
  `net.daringfireball.markdown` (dropped over-broad `public.plain-text`).
  Do not re-add `public.plain-text` until the app actually opens plain-text files.
