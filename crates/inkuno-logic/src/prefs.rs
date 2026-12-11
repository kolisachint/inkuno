//! User preferences (`settings` file): parsed from and written to `key=value` lines.

/// Appearance chosen by the user; an empty field keeps the default value.
#[derive(Clone, Debug, PartialEq)]
pub struct Prefs {
    pub theme: String,
    pub font: String,
    pub mono: String,
    /// Font of the LaTeX formulas, an installed family with an OpenType `MATH` table; empty: STIX Two Math.
    pub math: String,
    /// Size of the note's body text, in pixels.
    pub size: f32,
    /// Width of the text column (a key of `editor::Page`); empty: the default choice.
    pub page: String,
    /// The former "Wide tables" choice. Wide blocks now always stay in the text column: the key is
    /// still read and written back so that an older settings file loads and keeps its line.
    pub wide: String,
    /// Formatting bar at the bottom of the note: `off` hides it, anything else shows it.
    pub bar: String,
    /// Short fades when something opens: `off` makes everything instant, anything else keeps them.
    pub motion: String,
    /// Author of the revisions a person saves; empty: `INKUNO_AUTHOR`, else the OS user name.
    pub author: String,
    /// Command that starts the assistant; empty: `hoocode` (see `assistant_command`).
    pub assistant: String,
    /// Line spacing of the text: `compact`, `normal`, `relaxed` or `loose` (see `leading`); empty: normal.
    pub spacing: String,
    /// Line numbers of a code block: `off` hides them, anything else shows them.
    pub gutter: String,
    /// Line numbers of the note's lines, in a gutter left of the text: `off` hides them, empty or anything else
    /// shows them (on by default). While they show, a code block has no numbers of its own.
    pub line_numbers: String,
    /// The tabs of last time come back on start: `off` starts with an empty window.
    pub restore: String,
    /// Which windows open on start (`Launch`): empty or `all`, `last` or `blank`.
    pub launch: String,
    /// What a folder chosen in a window does: `here` (empty) replaces the window's folder, `new` opens a window.
    pub open_folder: String,
    /// The folder of the scratch notes while no vault is open, an absolute path; empty: `inkuno/scratch`
    /// in the config folder. Read when Inkuno starts, so a change takes effect at the next start. While a
    /// vault is open the scratch notes are in its `.inkuno/scratch` and this setting is not used.
    pub scratch: String,
    /// The filters saved in the Tasks view, as (name, query), in the order they were saved: one
    /// `filter=name<TAB>query` line each. A name is never empty and has no tab or line break.
    pub filters: Vec<(String, String)>,
}

/// Which windows open when the app starts: every window of the last session, only the window of the
/// last folder (its tabs too), or a blank note in the last folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Launch {
    All,
    Last,
    Blank,
}

impl Launch {
    /// The choices, in the order the settings offer them.
    pub const ALL: [Launch; 3] = [Launch::All, Launch::Last, Launch::Blank];

    /// The value written in the settings file.
    pub fn key(self) -> &'static str {
        match self {
            Launch::All => "all",
            Launch::Last => "last",
            Launch::Blank => "blank",
        }
    }

    /// The choice a settings value names; empty or unknown is all windows.
    pub fn of(key: &str) -> Launch {
        match key.trim() {
            "last" => Launch::Last,
            "blank" => Launch::Blank,
            _ => Launch::All,
        }
    }
}

impl Prefs {
    /// The default body size; the reference every size proportion (UI scale, measure, headings) is taken from.
    pub const SIZE: f32 = 16.;
    /// Version of the file's layout, written on every save. Version 3 is the V4.2 body of 16 px; a file
    /// of an older version saved the former default of 15 px, which then reads as `SIZE`.
    pub const VERSION: u32 = 3;
    /// The assistant's command when the setting is empty.
    pub const ASSISTANT: &'static str = "hoocode";

    /// The keys of the line spacing, from the most compact to the loosest.
    pub const SPACINGS: [&'static str; 4] = ["compact", "normal", "relaxed", "loose"];

    /// The multiplier of every line height for the spacing key: empty or unknown is normal (1).
    pub fn leading(&self) -> f32 {
        match self.spacing.trim() {
            "compact" => 0.9,
            "relaxed" => 1.15,
            "loose" => 1.3,
            _ => 1.,
        }
    }

    /// The launch in effect. `restore=off` (the tabs of last time switched off) is a blank note, whatever
    /// `launch` says.
    pub fn on_launch(&self) -> Launch {
        if self.restore == "off" {
            Launch::Blank
        } else {
            Launch::of(&self.launch)
        }
    }

    /// Whether a folder chosen in a window opens in a window of its own (`open_folder=new`).
    pub fn folder_in_new_window(&self) -> bool {
        self.open_folder.trim() == "new"
    }

    /// The command the assistant starts: the setting, trimmed; `hoocode` when it is empty.
    pub fn assistant_command(&self) -> &str {
        match self.assistant.trim() {
            "" => Self::ASSISTANT,
            command => command,
        }
    }

    /// The scratch folder the setting names: the trimmed path, or `None` when it is empty.
    pub fn scratch_dir(&self) -> Option<&str> {
        Some(self.scratch.trim()).filter(|dir| !dir.is_empty())
    }

    pub fn parse(text: &str) -> Self {
        let mut version = 0;
        let mut prefs = Self {
            theme: String::new(),
            font: String::new(),
            mono: String::new(),
            math: String::new(),
            size: Self::SIZE,
            page: String::new(),
            wide: String::new(),
            bar: String::new(),
            motion: String::new(),
            author: String::new(),
            assistant: String::new(),
            spacing: String::new(),
            gutter: String::new(),
            line_numbers: String::new(),
            restore: String::new(),
            launch: String::new(),
            open_folder: String::new(),
            scratch: String::new(),
            filters: Vec::new(),
        };
        for (key, value) in text.lines().filter_map(|line| line.split_once('=')) {
            match key {
                "prefs" => version = value.parse().unwrap_or(0),
                // Settings written before the rename still name the Quiet themes.
                "theme" => {
                    prefs.theme = match value {
                        "Quiet Dark" => "Dark",
                        "Quiet Light" => "Light",
                        other => other,
                    }
                    .into()
                }
                "font" => prefs.font = value.into(),
                "mono" => prefs.mono = value.into(),
                "math" => prefs.math = value.into(),
                "size" => {
                    prefs.size = value
                        .parse()
                        .ok()
                        .filter(|s: &f32| s.is_finite())
                        .unwrap_or(Self::SIZE)
                }
                "page" => prefs.page = value.into(),
                "wide" => prefs.wide = value.into(),
                "bar" => prefs.bar = value.into(),
                "motion" => prefs.motion = value.into(),
                "author" => prefs.author = value.into(),
                "assistant" => prefs.assistant = value.into(),
                "spacing" => prefs.spacing = value.into(),
                "gutter" => prefs.gutter = value.into(),
                "line_numbers" => prefs.line_numbers = value.into(),
                "restore" => prefs.restore = value.into(),
                "launch" => prefs.launch = value.into(),
                "open_folder" => prefs.open_folder = value.into(),
                "scratch" => prefs.scratch = value.into(),
                "filter" => {
                    if let Some((name, query)) = value.split_once('\t')
                        && !name.is_empty()
                    {
                        prefs.filters.push((name.into(), query.into()));
                    }
                }
                _ => {}
            }
        }
        // The former default of 15 px, kept by a file of an older version, is the default now.
        if version < Self::VERSION && prefs.size == 15. {
            prefs.size = Self::SIZE;
        }
        prefs.size = prefs.size.clamp(11., 32.);
        prefs
    }

    pub fn to_text(&self) -> String {
        let mut text = format!(
            "prefs={}\ntheme={}\nfont={}\nmono={}\nsize={}\n",
            Self::VERSION,
            self.theme,
            self.font,
            self.mono,
            self.size
        );
        for (key, value) in [
            ("page", &self.page),
            ("wide", &self.wide),
            ("bar", &self.bar),
            ("motion", &self.motion),
            ("author", &self.author),
            ("assistant", &self.assistant),
            ("spacing", &self.spacing),
            ("gutter", &self.gutter),
            ("line_numbers", &self.line_numbers),
            ("restore", &self.restore),
            ("launch", &self.launch),
            ("open_folder", &self.open_folder),
            ("scratch", &self.scratch),
            // Written only when chosen: a default file keeps its lines.
            ("math", &self.math),
        ] {
            if !value.is_empty() {
                text.push_str(&format!("{key}={value}\n"));
            }
        }
        for (name, query) in &self.filters {
            // One line each: a line break in a name or a query would write a setting of its own.
            let name = one_line(name, "\t\r\n");
            let query = one_line(query, "\r\n");
            text.push_str(&format!("filter={name}\t{query}\n"));
        }
        text
    }
}

/// `text` with each character of `breaks` replaced by a space: what a saved line can hold.
fn one_line(text: &str, breaks: &str) -> String {
    text.chars()
        .map(|c| if breaks.contains(c) { ' ' } else { c })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_former_default_size_moves_to_the_new_one() {
        // Saved before the V4.2 body (no `prefs` key, or an older one): 15 px was the default, and every save writes it.
        assert_eq!(Prefs::parse("theme=Quiet\nsize=15\n").size, 16.);
        assert_eq!(Prefs::parse("prefs=2\nsize=15\n").size, 16.);
        // Any other size is kept as saved.
        assert_eq!(Prefs::parse("size=18\n").size, 18.);
        assert_eq!(Prefs::parse("prefs=2\nsize=14\n").size, 14.);
        // Saved with the version: a size of 15 is a choice.
        let kept = Prefs::parse("prefs=3\nsize=15\n");
        assert_eq!(kept.size, 15.);
        // Every save writes the version, and the migrated size is what the next read finds.
        assert_eq!(Prefs::parse(&kept.to_text()), kept);
        let migrated = Prefs::parse("size=15\n");
        assert_eq!(Prefs::parse(&migrated.to_text()).size, 16.);
        assert!(migrated.to_text().starts_with("prefs=3\n"));
    }

    #[test]
    fn the_scratch_folder_is_a_path_or_the_default() {
        assert_eq!(Prefs::parse("").scratch_dir(), None);
        assert_eq!(Prefs::parse("scratch=  \n").scratch_dir(), None);
        let set = Prefs::parse("scratch=/Users/ana/Brouillons=2026\n");
        // A path may hold `=`: the value is what follows the first one.
        assert_eq!(set.scratch_dir(), Some("/Users/ana/Brouillons=2026"));
        assert_eq!(Prefs::parse(&set.to_text()), set);
        assert!(!Prefs::parse("").to_text().contains("scratch="));
    }

    #[test]
    fn reads_settings() {
        let prefs = Prefs::parse("theme=Dracula\nfont=Inter\nsize=99\nbogus\nmono=\n");
        assert_eq!(
            (
                prefs.theme.as_str(),
                prefs.font.as_str(),
                prefs.mono.as_str()
            ),
            ("Dracula", "Inter", "")
        );
        // Size clamped, and unreadable value ignored.
        assert_eq!((prefs.size, Prefs::parse("size=NaN").size), (32., 16.));
        assert_eq!(Prefs::parse(&prefs.to_text()), prefs);
        assert!(prefs.to_text().contains("prefs=3\n"));
        // Unknown keys are ignored (the removed `updates` setting reads as defaults).
        assert_eq!(Prefs::parse("updates=off\n"), Prefs::parse(""));
        // Page width and wide tables: absent until chosen.
        let wide = Prefs::parse("page=wide\nwide=column\n");
        assert_eq!((wide.page.as_str(), wide.wide.as_str()), ("wide", "column"));
        assert_eq!(Prefs::parse(&wide.to_text()), wide);
        // Motion: absent until chosen, anything but `off` keeps the fades.
        let still = Prefs::parse("motion=off\n");
        assert_eq!(still.motion, "off");
        assert_eq!(Prefs::parse(&still.to_text()), still);
        assert!(!prefs.to_text().contains("motion="));
        // Revision author: absent until chosen, kept as typed.
        let named = Prefs::parse("author=Sachin Kolisetty\n");
        assert_eq!(named.author, "Sachin Kolisetty");
        assert_eq!(Prefs::parse(&named.to_text()), named);
        assert!(!prefs.to_text().contains("author="));
        assert!(!prefs.to_text().contains("page=") && !prefs.to_text().contains("wide="));
        // Assistant command: absent until chosen, `hoocode` when empty or blank.
        assert_eq!(prefs.assistant_command(), "hoocode");
        assert!(!prefs.to_text().contains("assistant="));
        let agent = Prefs::parse("assistant=mybot --fast\n");
        assert_eq!(agent.assistant_command(), "mybot --fast");
        assert_eq!(Prefs::parse(&agent.to_text()), agent);
        assert_eq!(
            Prefs::parse("assistant=  \n").assistant_command(),
            "hoocode"
        );
    }

    #[test]
    fn line_spacing_gutter_and_restore_round_trip() {
        // Absent until chosen: normal spacing, numbered code, tabs restored.
        let plain = Prefs::parse("theme=Quiet\n");
        assert_eq!(
            (
                plain.spacing.as_str(),
                plain.gutter.as_str(),
                plain.restore.as_str()
            ),
            ("", "", "")
        );
        assert_eq!(plain.leading(), 1.);
        assert!(
            !plain.to_text().contains("spacing=")
                && !plain.to_text().contains("gutter=")
                && !plain.to_text().contains("restore=")
        );
        // Each key is kept and written back; the multipliers of the four choices.
        let set = Prefs::parse("spacing=relaxed\ngutter=off\nrestore=off\n");
        assert_eq!(Prefs::parse(&set.to_text()), set);
        assert!(
            set.to_text().contains("spacing=relaxed\n")
                && set.to_text().contains("gutter=off\n")
                && set.to_text().contains("restore=off\n")
        );
        assert_eq!(set.leading(), 1.15);
        let leads: Vec<f32> = Prefs::SPACINGS
            .iter()
            .map(|key| Prefs::parse(&format!("spacing={key}")).leading())
            .collect();
        assert_eq!(leads, [0.9, 1., 1.15, 1.3]);
        // An unknown key reads as normal.
        assert_eq!(Prefs::parse("spacing=huge").leading(), 1.);
    }

    #[test]
    fn line_numbers_are_on_until_switched_off() {
        // Absent: on, and not written back.
        let plain = Prefs::parse("theme=Quiet\n");
        assert_eq!(plain.line_numbers, "");
        assert!(!plain.to_text().contains("line_numbers="));
        // Off is kept and written back.
        let off = Prefs::parse("line_numbers=off\n");
        assert_eq!(off.line_numbers, "off");
        assert_eq!(Prefs::parse(&off.to_text()), off);
        assert!(off.to_text().contains("line_numbers=off\n"));
    }

    #[test]
    fn windows_settings_round_trip_and_pick_the_launch() {
        // Absent until chosen: all windows open, a folder replaces the window's own.
        let plain = Prefs::parse("theme=Quiet\n");
        assert_eq!(plain.on_launch(), Launch::All);
        assert!(!plain.folder_in_new_window());
        assert!(!plain.to_text().contains("launch=") && !plain.to_text().contains("open_folder="));
        // Each key is kept and written back.
        let set = Prefs::parse("launch=last\nopen_folder=new\n");
        assert_eq!(Prefs::parse(&set.to_text()), set);
        assert_eq!(set.on_launch(), Launch::Last);
        assert!(set.folder_in_new_window());
        // The tabs switched off mean a blank note, whatever the launch says.
        let off = Prefs::parse("launch=all\nrestore=off\n");
        assert_eq!(off.on_launch(), Launch::Blank);
        // Each choice reads back from its key; an unknown one is all windows.
        for launch in Launch::ALL {
            assert_eq!(Launch::of(launch.key()), launch);
        }
        assert_eq!(Launch::of("nonsense"), Launch::All);
    }

    #[test]
    fn the_math_font_is_empty_until_chosen_and_round_trips() {
        // Empty: the formulas use STIX Two Math, and the line is not written.
        let default = Prefs::parse("theme=Quiet\n");
        assert_eq!(default.math, "");
        assert!(!default.to_text().contains("math="));
        // A chosen family is kept, written back, and read again unchanged.
        let set = Prefs::parse("math=Latin Modern Math\n");
        assert_eq!(set.math, "Latin Modern Math");
        assert!(set.to_text().contains("math=Latin Modern Math\n"));
        assert_eq!(Prefs::parse(&set.to_text()), set);
        // Cleared again, the line goes away.
        let cleared = Prefs::parse(&set.to_text().replace("math=Latin Modern Math", "math="));
        assert_eq!(cleared.math, "");
        assert!(!cleared.to_text().contains("math="));
    }

    #[test]
    fn quiet_theme_names_read_as_the_renamed_ones() {
        assert_eq!(Prefs::parse("theme=Quiet Dark\n").theme, "Dark");
        assert_eq!(Prefs::parse("theme=Quiet Light\n").theme, "Light");
        assert_eq!(Prefs::parse("theme=Quiet\n").theme, "Quiet");
    }
}

#[cfg(test)]
mod saved_filter_tests {
    use super::*;

    #[test]
    fn saved_filters_are_kept_in_order_and_read_back() {
        let prefs = Prefs {
            filters: vec![
                ("p1".into(), "p1".into()),
                ("Work".into(), "#Work & !no date".into()),
            ],
            ..Prefs::parse("")
        };
        let text = prefs.to_text();
        assert!(text.contains("filter=Work\t#Work & !no date\n"));
        assert_eq!(Prefs::parse(&text).filters, prefs.filters);
        // A line without a query, or with an empty name, is not a filter.
        assert!(
            Prefs::parse("filter=nothing\nfilter=\tq\n")
                .filters
                .is_empty()
        );
    }

    #[test]
    fn a_saved_filter_with_a_line_break_cannot_change_a_setting() {
        let prefs = Prefs {
            size: 18.,
            filters: vec![("x\nsize=30".into(), "p1\r\nsize=30\ttab".into())],
            ..Prefs::parse("")
        };
        let back = Prefs::parse(&prefs.to_text());
        assert_eq!(back.size, 18.);
        // The line breaks become spaces; a tab in the name would split it, so it becomes one too.
        assert_eq!(
            back.filters,
            [("x size=30".into(), "p1  size=30\ttab".into())]
        );
    }
}
