# Syncing a vault

A vault is a folder of plain files. To have the same notes on every computer, and a copy somewhere else, sync that folder with the tool of your choice: git, Syncthing, iCloud, Dropbox or Google Drive. Inkuno itself syncs nothing: it [follows what changes in the folder](vault.md#changes-from-other-programs), whatever put it there.

Pick one tool, never two on the same folder: a git repository inside a cloud folder ends up corrupted.

## With a cloud folder

Put the vault in a folder synced by iCloud, Dropbox, Google Drive or Syncthing. Nothing more is needed.

## With git

Keep the vault in a git repository and commit, pull and push with git itself, in a terminal or with the graphical tool you prefer. Any empty repository works: create one on GitHub, GitLab or Codeberg, or on any server you reach by SSH with `git init --bare notes.git`.

A repository that already has a history is never overwritten by a clone: fetch it first, then move your notes in.

## Conflicts

When the same note changed on both sides between two syncs, both versions are kept at first, as Dropbox and Syncthing do: the note keeps the version of this computer, and the other one is written next to it as `Note (conflict 2026-10-09).md`. You never get `<<<<<<<` markers in a note, and nothing is overwritten.

Inkuno then settles such a copy by itself, on the computer and on the iPhone, while no note is being typed in. On the computer it waits a few seconds after the copy appears, so a sync tool still writing it can finish. It knows the copies of Inkuno, of Dropbox (`Note (Ana's conflicted copy).md`) and of Syncthing (`Note.sync-conflict-20261009-101500-ABC.md`):

- A copy with nothing the note lacks goes to the trash.
- When only one side added or removed lines, the two versions are merged into the note. The note's text before the merge stays in its Versions.
- When both sides changed the same lines, the note keeps its text and the other version waits in it as [pending changes](agents.md#pending-changes), to accept or reject one by one.

The copy then goes to the vault's trash, where it can be restored. A copy is left as it is when the note or the copy already has pending changes of its own. A message says what was done each time.

## Limits

- Syncing happens in your sync tool, not in Inkuno: there is no timer, no sync on quit, and no sync button.
- git syncs computers. There is no Inkuno on a phone, where the repository stays readable with another app.
