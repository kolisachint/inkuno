# Home and tasks

Home shows the day. Tasks lists the open tasks of the whole vault, picked by a filter you write.

## Home

Home opens:

- when no tab is open (an empty pane shows it);
- from the **Home** row at the top of the sidebar;
- from the palette: type `Home`.

It shows:

- the day of the week and the date;
- **New note** (`Ctrl + Shift + N`), **Scratch** (`Ctrl + N`) and **Search** (`Ctrl + P`);
- **Daily note**: a ring with the tasks done out of the tasks of today's note, and the start of its text. A click opens the note, and creates it if it is not there yet;
- **Today and overdue**: the open tasks due today or before today, the overdue ones first. A click on a box ticks the task. A click on its text opens the note at the task's line;
- **Recent**: the five notes you opened last, with their age, their folder and the start of their text.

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

### Writing tasks

In a note, write the due date, the priority and the tags as plain text on a task line:

```markdown
- [ ] Pack the charger due:2026-11-22 p1 #travel
```

- `due:` and a date in `YYYY-MM-DD`. A date that does not exist is not read.
- `p1` to `p4`. `p1` is the most urgent; `p4` is the same as no priority. A `p1` to `p3` marks the box in colour.
- `#tag` anywhere in the line.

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
