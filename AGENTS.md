# Agent instructions

Contributor rules live in `CONTRIBUTING.md` and `docs/design/architecture.md`; follow them. This file adds two rules: where code goes between the Rust core and the platform layers, and one coordination rule for parallel agent work.

## Where code goes: Rust core vs platform layers

- **Shared behaviour goes in the Rust core.** The core is `crates/inkuno-logic`; iOS reaches it through the wrapper `crates/inkuno-ffi`. It owns: Markdown reading and styling decisions (including which markers hide while editing); editing rules (Return and list continuation, indent, block turns); dates and date arithmetic; tasks and filters; vault index and search; conflict merge and reconcile; file naming; link rewriting on rename; trash and origin records; table and figure layout decisions.
- **Platforms hold only platform code.** Desktop: GPUI in `crates/inkuno`, `crates/inkuno-ui` and `crates/inkuno-markdown`, with `crates/inkuno-platform` for disk and processes. iOS: Swift in `ios/`.
- **The core does no disk IO and draws nothing.** Platforms read and write files and pass strings or bytes in.
- **Rule of thumb:** if a second platform would have to re-implement it, it belongs in Rust. Check the other platforms before adding logic to one.
- **Duplicates move to Rust.** When the same logic sits in two places, move it into `crates/inkuno-logic` and delete the copies; do not fix each copy. Known today: the quote prefix is hidden by both desktop `elided()` (`crates/inkuno-markdown/src/editor/layout.rs`) and `document_layout` (`crates/inkuno-ffi/src/lines.rs`); fence visibility is decided again in `ios/Packages/InkunoMarkdown/Sources/InkunoMarkdown/MarkdownStyler.swift`.

## Parallel work: one worktree per writer

Parallel writer crews sharing one tree collide (stash sweeps, overwrites, E0004 blockers). Every writer crew gets its own worktree.

- **When**: more than one writer works at once. Readers and scouts stay on the main tree; each writer gets a worktree.
- **Coordinator setup** (record the base first):
  ```bash
  git rev-parse HEAD                              # record this base
  git branch --list agent/<label>                 # must print nothing
  git worktree add -b agent/<label> ~/.hoocode/worktrees/<repo>/<label> <base>
  ```
- **Per writer**: file-scoped (edit only its assigned files), commits on its own `agent/<label>` branch, never switches branches, never writes the parent tree, never pushes.
- **Merge + cleanup**: merge onto the base only after verifying (diff + tests). Coordinator merges use `git merge --no-ff` onto the base by design — merge commits are welcome; do not rebase agent branches onto `main`. Remove the worktree and branch only after merged:
  ```bash
  git worktree remove ~/.hoocode/worktrees/<repo>/<label>
  git branch -d agent/<label>
  ```
