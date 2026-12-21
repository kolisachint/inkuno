# docs/design — index

Design ground truth for the note app. App code follows these docs, never the
reverse (`CONTRIBUTING.md`).

- **`app-ui.md` — philosophy home.** Vision, tokens, layout, components, prefs,
  acceptance, locks (§10), keybinding philosophy (§11, the WHY), visual spec
  v1 (§12), strip-down v1 (§13, user-approved 2026-11-08 — supersedes the
  §10.2 KEEP-all stance; §10 item-4 geometry locks still hold). North star:
  the product direction in §2 (Typora-inspired, three regions toggleable,
  quiet chrome, Inter + JetBrains Mono, 800 px target, phases).
- **`keybindings.md` — chords.** Source-of-truth contract, binding tables,
  palette-alias convention, changelog (T-fix: `Ctrl+Shift+T` = reopen tab,
  Recent unbound), reserved keys (`F9` focus/zen candidate). Implements
  `app-ui.md` §11; if it disagrees with `defaults()`, code wins.
- **Assistant v1 — `app-ui.md` §16** (owner-approved 2026-11-14): the round button and the right-dock
  panel; the process and `comment --file` are in `cli.md` (Decisions).
- **`ios.md` — iPhone app.** Status, owner and build decisions, v1 scope and risks for the
  native iPhone app (`ios/`, UniFFI over `inkuno-logic`); the iPhone UI itself is `app-ui.md` §23.
- **`ios-platform-map.md` — iOS platform map.** Where the iPhone app keeps its vault I/O,
  index, editor and platform code, and which Rust call each place uses.
- **`ios-ui-spec.md` — iPhone UI spec.** The v6.4 prototype's tokens, type scale,
  metrics and the differences between the prototype and the Swift code.
- **`ffi-api.md` — UniFFI surface.** The functions, records and enums of
  `crates/inkuno-ffi`, and the iOS editor's styling call order.
- **`revisions.md` — saved versions.** The revision file format, where the
  history lives (`.inkuno/revisions/`), the diffs, and the dated decisions of
  idea refinement (2026-11-14).
- **`signing.md` — signing & distribution.** Ad-hoc macOS truth, owner-only iOS dev builds, the locked bundle id, and the paid-team handoff (what agents can and cannot do). Overarching truth; the walkthroughs live in the user guide and `../releasing.md`.
- **`cli.md` — command line.** The one binary with no window, for people and agents with a
  shell: files only, hand-written arguments, text or `--json`, exit codes, the vault rules, the
  token, the engine files, and the dated decisions (2026-11-14) that replaced the server.
- **Steering log:** `app-ui.md` §15 (2026-11-08 session — 7 user-agreed decisions;
  done: rebuild-trigger armed, Rail kept; queued: split-hide, F9, GPUI
  upgrade, docs sweep, Linux CI-confirm). Pointer only — crews land the work
  in their own files.
- **`mockups/` — visual truth.** `editor-current-v1.html` (CURRENT-behavior
  build; CURRENT vs TBD badges per `app-ui.md` §12.5). Reference only: never edit
  markup to change behavior — change code + doc first.

Conventions: one calm chord per intent, palette-first discoverability
(everything stripped stays typed-reachable), chords are stable API (renames
need a deprecation path). Stripped components stay modular in code —
bring-back anytime, just not in main UI now.
