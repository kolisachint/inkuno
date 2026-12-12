# Contributing to Inkuno

Thank you for taking the time. Inkuno is a small app with a narrow goal: fast, minimal Markdown notes in a single binary. Contributions that keep it that way are welcome.

By taking part you agree to the [code of conduct](CODE_OF_CONDUCT.md). For a security problem, follow the [security policy](SECURITY.md) instead of opening an issue.

## Before you write code

- **A bug**: open an issue with the version, the system and the steps to reproduce.
- **A feature**: open an issue first and wait for an answer. Many ideas are declined to keep the app small; it is better to know before the work is done.
- **A typo, a small fix**: a pull request is enough.

## Building and testing

```bash
cargo run -p inkuno        # debug build
cargo run --release -p inkuno   # what gets installed
cargo test --locked       # or: make test
make docs                 # rewrite the shortcuts page, build the user guide (needs mdbook)
```

The system packages needed on each platform are listed in the [install guide](docs/user/src/install.md). The tests need no display: they run on GPUI's test platform. They include an end-to-end run driven by simulated keystrokes.

Linux developers can link faster with mold, if it is installed: `RUSTFLAGS="-C link-arg=-fuse-ld=mold" cargo build -p inkuno`. It is not set in the repository, since it would break the machines without mold.

Ignored benchmarks measure vaults of thousands of notes, pasting 300,000 TSV lines into a note, and notes with Markdown tables of up to tens of thousands of rows. Run them with `cargo test --release --locked -- --ignored --nocapture`; each reads its parameters from environment variables named in its doc comment. Their results are in the guide's [Performance](docs/user/src/performance.md) page.

**CI caching and sharding:** CI compiles through [sccache](https://github.com/mozilla/sccache) (GitHub Actions cache backend, alongside the `target/` cache) and runs the tests with [cargo-nextest](https://nexte.st) in the `ci` profile from `.config/nextest.toml`, sharded over two runners (`--partition count:1/2`). The end-to-end suite is one serial test (all its chapters in a single session), so it always runs whole on one shard. Local opt-ins; plain `cargo test --locked` stays the default and is unaffected:

```bash
RUSTC_WRAPPER=sccache cargo build --locked   # needs `sccache` installed
cargo install cargo-nextest --locked         # once
cargo nextest run --locked                   # same tests, faster feedback
```

## Rules of the code base

- **Read [docs/design/architecture.md](docs/design/architecture.md) first**: the layers (`logic`, `platform`, `ui`, `views`, `shell`), which way they depend, and where each feature lives. A file that passes 1,500 lines gets split by subject.
- **GPUI is `gpui-pre` 0.3.14**, a crates.io snapshot of Zed's GPUI (zed@f126950), pinned with `=` and renamed to `gpui` in `Cargo.toml` (`package = "gpui-pre"`); the app starts through `gpui_platform::application()` (`gpui-pre-platform`). Its API moves. Check a signature in the source of that version, not in the documentation of `main`.
- **`Cargo.lock` is fragile**: it is the one `gpui-pre` 0.3.14 resolved to. No global `cargo update`; one dependency at a time. No new dependency without an agreement in the issue.
- **Code, comments**, commit messages, the README and issues are in English.
- **Interface texts** always go through `tr("English", "Français")`: the app is English-only for now and the French forms are being removed.
- **Nothing is destroyed or overwritten on disk**: atomic writes (`vault::write`), the `.inkuno/trash` folder, and a refusal when a name is taken. The exceptions are Empty Trash, Purge Revisions and Clear history: explicit, confirmed, and the confirmation names the count.
- **A deliberate shortcut** carries a `// ponytail:` comment that names its limit and what would come next.

## Tests

- Pure functions are tested in their own module.
- Every user path is tested end to end in `crates/inkuno/src/shell/tests/`, with simulated keystrokes: a chapter of `end_to_end/`, or a journey of its own. A new feature adds its path there.
- Unit tests do not show how Markdown is drawn. After a change to the editor's layout, paint or Markdown classification, run `scripts/visual-check.sh` on Linux and look at the screenshots of each component's fixture note (`tests/visual/fixtures/`). The steps and what to look for are in [docs/workflow.md](docs/workflow.md#visual-check-markdown-rendering).

## Documentation

Each kind of reader has one place:

| Reader | Place |
|---|---|
| someone deciding whether to try Inkuno | `README.md` and the website, `docs/index.html`: what it is, why, how to install. Short. |
| a user | the user guide, `docs/user/src/` (an [mdBook](https://rust-lang.github.io/mdBook/)), one page per subject |
| a contributor | `CONTRIBUTING.md`, `docs/design/architecture.md` |

A visible feature updates:

- the help panel (`help_sections` in `crates/inkuno/src/shell/keymap.rs`), then `make docs`, which rewrites `docs/user/src/shortcuts.md` from it. The test `shortcuts_page_is_current` fails until the page matches;
- the page of the guide on its subject, or a new page listed in `docs/user/src/SUMMARY.md`;
- the README and the feature list of `docs/index.html`, only for a feature worth a line there.

- **Diagrams**: a complex one has its source in `docs/diagrams/<name>.d2`; `scripts/diagrams.sh` renders it to the committed SVG in `docs/user/src/img/`. Edit the `.d2`, never the SVG. A simple flow is an inline ```` ```mermaid ```` block, which Inkuno draws (class, sequence and state diagrams).

Write the guide in short sentences, one idea per bullet, keys in backticks, button and command names in bold. The README stays under about 120 lines: details go to the guide. README images are light-theme PNG screenshots of the running app in `docs/assets/screenshot-*.png`; no GIFs.

CI builds the guide and checks every link (`.github/workflows/docs.yml`); pushes to `main` publish it with the website.

## Commits and pull requests

- One branch per change, from `main`: `feat/…` or `fix/…`.
- Subjects start with `feat:`, `fix:`, `docs:`, `test:`, `refactor:`, `build:` or `chore:`, in the imperative; the body explains why.
- One commit per coherent step, tests passing at each commit — style preference, not a merge gate.
- No rebase required: small PRs are squash-merged, multi-step work is merged with a merge commit. If your branch falls behind `main`, use the Update-branch button; never rebase or force-push.
- CI is tiered and it has to pass: every push/PR runs fmt + Clippy (it type-checks every target, so there is no separate `cargo check`) + fast tests (everything except the end-to-end session) on Linux; the full suite (`cargo test`, unit + shell + end-to-end) runs on Linux and macOS on `main`, nightly and manual dispatch.
- A pull request that changes only docs skips those Rust jobs. Docs count as docs when they are under `docs/` but not `docs/user/` (the binary embeds the user guide), or are root-level `*.md`.
- The macOS and iOS checks run in one `apple` job on a `macos-26` runner (one runner per CI run), after `fast` passes. Its desktop leg runs the native-code checks; its iOS leg builds the simulator slice only and uploads the UI walk's screenshots as the `ios-screenshots` artifact, pass or fail. `ios/InkunoUITests/export-screenshots.sh` writes the same names locally. The job can be re-run from the Actions page.
- When macOS runs, by event:
  - Pull request: the Apple job starts only if the pull request changes a file under `crates/` (any crate, since the macOS app compiles them all), `Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml`, `.github/workflows/ci.yml`, or the iOS side (`ios/`, the iOS core and figure crates, `crates/inkuno-ui/assets/fonts/`, `scripts/build-ios-core.sh`, `scripts/package-ios-ipa.sh`). Whenever the iOS leg runs, a second macOS runner builds the unsigned iPhone IPA beside it (artifact `Inkuno-ios-unsigned`). Three labels steer it:
    - `macos`: run both Apple legs on this pull request.
    - `ios`: run the iOS leg on this pull request. The desktop leg still follows the changed paths.
    - `skip-macos`: skip the Apple job for this pull request. It overrides the labels and the paths.
  - Adding or removing a label re-decides the legs and never cancels a build that is already running. On the labeled event itself, `macos` runs both legs and `ios` runs only the iOS leg.
  - Push to `main`: each leg runs only when the changed paths match it (the same path sets as for pull requests).
  - Pushes to any other branch run no Apple leg.
  - Nightly schedule and manual dispatch: both legs, always.

## Releasing (maintainer)

`scripts/release.sh X.Y.Z` prepares a draft and explicitly starts the native packaging workflow. The release is published only after all expected downloads have been built, attached and checked. See [docs/releasing.md](docs/releasing.md) for simulation, recovery and artifact-only builds.
