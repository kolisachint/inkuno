# Home and tasks

Home shows the day. Tasks lists the open tasks of the whole vault, picked by a filter you write.

## Home

Home opens:

- when Inkuno starts, or a folder is opened: Home is the first tab and is shown, and the tabs of last time stay open beside it. Close Home and the tab you had in front last time is shown again;
- when you close the last tab: Home takes its place, and Home alone does not close;
- from the **Home** row at the top of the sidebar, or the house at the start of the tab band;
- from the palette: type `Home`.

It shows:

- the day of the week and the date;
- **New note** (`Ctrl + Shift + N`) and **Scratch note** (`Ctrl + N`); the address of the tab, *Search or go to…*, opens the palette;
- **Daily note**: a ring with the tasks done out of the tasks of today's note, and the start of its text. A click opens the note, or starts it if it is not there yet;
- **Today and overdue**: the open tasks due today or before today, the overdue ones first. A click on a box ticks the task. A click on its text opens the note at the task's line;
- **Recent**: the five notes you opened last, with their age, their folder and the start of their text. A right-click on one opens the same menu as in the sidebar: rename, move, duplicate, move to the trash…

Ticking a task on Home writes its note. A note that is open in a tab takes the tick as an undo step in its text.

## Tasks

Tasks opens:

- from the **Tasks** row in the sidebar, which also shows the number of open tasks;
- from the palette: type `Tasks`.

Type a filter in the field. It starts as `today | overdue`. The lists it picks appear under the field, each with its tasks: a box, the title, the due date and the tags, and the note's name at the right.

- A click on a box ticks the task.
- A click on a title opens the note at the task's line.
- A filter with commas shows one list per part, each under its own heading.
- A filter that does not parse shows the reason under the field.

### Saved filters

The row of chips under the field holds:

- the presets: **Today & overdue**, **Next 7 days**, **Priority 1**, **No date**, **Travel**, **Projects, by priority**, **Due vs no date**;
- the filters you saved.

Click a chip to use its filter. **Save filter** keeps the text of the field as a new chip. Saved filters are kept in the settings file.

### Adding a task

To write a task without opening a note:

- press `Ctrl + Shift + A` (`Cmd + Shift + A` on macOS), click **Add task** on Tasks, or the **+** on Home's **Today and overdue**;
- type the task and press `Enter`. `Esc` or **Cancel** closes without writing.

The task is added as a `- [ ]` line at the end of today's daily note, `Journal/2026/20261009.md`. The note is made if it is not there yet. It is due today unless you write another day, such as `due:tomorrow` or `@friday`, or a repeat. `p1` and `#tag` work as in a note.

### Writing tasks

In a note, write the due date, the priority and the tags as plain text on a task line:

```markdown
- [ ] Pack the charger due:2026-11-22 p1 #travel
```

- `due:` and a date in `YYYY-MM-DD`. `due: 2027-02-09` and `due 2027-02-09` are read too. A date that does not exist is not read.
- `p1` to `p4`. `p1` is the most urgent; `p4` is the same as no priority. A `p1` to `p3` marks the box in colour.
- `#tag` anywhere in the line.
- A repeat, as in Todoist: `every Friday`, `repeats monthly`, `repeats:every 2nd Tuesday at 3 pm`.

While you edit, the line keeps the text you wrote. Away from the cursor, and in the task lists, the date, the priority, the repeat and each tag show as pills of their own colour: the date red when it is past, the priority in its colour, the tags in the accent colour.

#### Repeating tasks

A repeat starts at `every`, `every!` or `repeats` and runs to a comma, a dash, `due`, a priority, a tag or the end of the line. These are understood, with any number in place of 2:

| Write | Comes back |
|---|---|
| `every day` · `daily` · `every 2 days` | Each day, or each second day |
| `every weekday` · `every weekend` | Monday to Friday, or Saturday and Sunday |
| `every Friday` · `every mon, fri` · `every other Monday` | On those days of the week |
| `every week` · `every 2 weeks` · `every month` · `every 3 months` · `every year` | From the due date |
| `every 2nd Tuesday` · `every first Monday` · `every last Friday` | That weekday of each month |
| `every 15th` · `every last day` | That day of each month |
| `every jan 15` | Each year on that day |
| `at 3 pm` · `at 15:30` after any of them | The time is shown on the pill |

A repeating task is listed even without a due date: it is due on the first day the repeat falls on. When you tick it, the box stays open and the due date on the same line moves to the next day the repeat falls on, so the line reads `due:2027-03-09` after `due:2027-02-09` for `every 2nd Tuesday`. `every!` counts from the day you tick the task rather than from its due date. On the iPhone, **Undo** in the notice puts the old date back.

Tasks in fenced code blocks are not read.

### Filter language

| Write | Shows |
|---|---|
| `today` · `tomorrow` · `yesterday` | Tasks due on that day |
| `overdue` | Tasks due before today |
| `7 days` | Due today or in the next 6 days |
| `due before: 25 nov` · `due after: today` · `date: 2026-11-23` | Before, after or on a date |
| `no date` | Tasks with no due date |
| `p1` · `p2` · `p3` · `p4` · `no priority` | Priority. `p4` is the same as no priority |
| `#Projects` · `#Week plan` · `##Projects` | Folder or note. `##` also takes the subfolders |
| `@design` · `@trav*` | Tasks with the `#design` tag. `*` matches any text |
| `search: spacing` | Text in the task |
| `&` · `\|` · `!` · `( )` | And, or, not, and grouping: `(p1 \| p2) & !#Scratch` |
| `today, overdue` | A comma makes separate lists |

`&` binds tighter than `|`, and `!` tighter than `&`. Done tasks are never listed.

## On the iPhone

- The **+** on Tasks and on Home opens the same quick entry.
- **Settings** is the gear at the top right of Home.
- Tapping a task opens its note with the task's line at the top of the screen. The keyboard stays down.
- A note opens for reading: taps scroll, follow links and tick boxes. **Long-press** the text to put the caret there and edit. **Done** on the bar above the keyboard goes back to reading.
- A new or empty note opens ready to write.
- After a restart, the app shows the same tab and open notes right away, from what it last saw. It then reads the vault again in the background.
