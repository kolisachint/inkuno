# Working in this vault (for agents)

This page is Inkuno's guide for an AI agent, such as Claude Code or Codex, that works on a vault. Save it at the top of your vault as `AGENTS.md` (or `CLAUDE.md`), where agents read it at each start:

```sh
inkuno guide vault-agents > AGENTS.md
```

Then add, under **This vault**, what is yours: the folders you use and what each holds. Everything below holds for any Inkuno vault.

## This vault

This folder is a personal notes vault: plain Markdown files that the owner reads and edits in Inkuno on the desktop and the iPhone. It is a workspace, not a code repository. Keep it tidy and easy to find things in, and never lose a line the owner wrote.

- If the vault has a `README.md`, read it first: it says what each folder holds. If it has a `FORMAT.md`, follow it; where it and this guide differ, `FORMAT.md` wins.
- `.inkuno/` holds the app's state (trash, versions, settings). Never edit it by hand.

## How to read and change notes

Use the `inkuno` command when it is installed (`inkuno help` lists the commands). It keeps Inkuno's rules for you: a taken name is refused, a rename rewrites the links, and a trashed note goes to `.inkuno/trash`.

- Read with `inkuno read <note> --json`, and keep its `token`.
- Change a passage with `inkuno edit <note> --old OLD --new NEW --token T`, add with `inkuno append`, create with `inkuno new`.
- Move or rename with `inkuno move`, never with `mv`: the links to the note follow.
- Never delete. Use `inkuno trash`.
- For a large rewrite the owner should check first, use `inkuno write --author NAME`: the changes wait in the note until the owner accepts them.

Without the command, edit the files directly, and keep every rule below by hand.

## Files and names

- One note is one `.md` file, in UTF-8, written in GitHub Flavored Markdown. No other syntax.
- The first line is the title, `# Title`, and the file is named after it: `# Groceries` is `Groceries.md`.
- Dates are always `YYYY-MM-DD`. A daily note is `Journal/YYYY/YYYYMMDD.md`; an older one may be named `YYYY-MM-DD.md`.
- Never overwrite a file. Pick another name when one is taken.

## Links

- Link notes with standard Markdown links and paths relative to the note: `[Money](../Projects/Money.md)`. Write a space as `%20`.
- `[[Note name]]` links by name also work in Inkuno.
- A link may leave the vault, such as `../../Cloud%20Documents/Report.pdf` for a document kept next to it. Check that the file exists before you write such a link.
- After a move or rename done without `inkuno move`, fix every link to the old path.

## Pictures and attachments

Files that notes show or link to go under `Attachments/`, in the same folders as the note, named after the note and then the file:

```text
Notes/Trip.md                      the note
Attachments/Notes/Trip - map.png   its picture
![Trip - map.png](../Attachments/Notes/Trip%20-%20map.png)
```

A file with a camera or generic name (`IMG_0042.jpg`, `image.png`) takes the date and time instead: `Trip - 2026-12-12 15.04.05.jpg`. This is what Inkuno does when a picture is dropped or pasted into a note.

## Tasks

A task is a GFM task item in the note it belongs to, under a `## Tasks` heading near the end of the note. Inkuno reads these on the same line:

```markdown
- [ ] Renew the passport due:2027-03-01 p1 #admin
- [ ] Water the plants — repeats every Friday, due:2026-12-18
- [x] Book the dentist — done 2026-12-12
```

| Write | Means |
|---|---|
| `due:2027-03-01` (also `due 2027-03-01`) | Due date. Only for a real deadline |
| `p1` · `p2` · `p3` | Priority, `p1` most urgent |
| `#tag` | Tag |
| `every Friday`, `repeats monthly`, `every 2nd Tuesday at 3 pm`, `every weekday` | Repeat |

- Start each task with a verb, and name the next physical step.
- When a repeating task is done, leave the box open and move the date on the same line to the next date. Inkuno does this when the owner ticks it.
- Done tasks stay in their note, ticked, with "done" and the date.

## Keeping the vault tidy

When the owner asks you to tidy or review the vault, do these, and report what you changed:

1. Sort the inbox note, if there is one: move each task to the note it belongs to.
2. Find notes at the top of the vault that belong in a folder, and move them with their links.
3. Find broken links (`inkuno links <note>` shows a note's links) and fix the paths.
4. Find attachments that no note links to, and list them for the owner. Do not trash them yourself.
5. Once a year, move ticked tasks under a `## Done YYYY` heading in the same note.

Ask the owner before you trash, merge or split notes, or reorganise folders.

## What not to do

- Never put passwords, ID numbers or account numbers in a note.
- Never edit `.inkuno/`, and never delete a file.
- Never rewrite text the owner wrote just to change its style.
