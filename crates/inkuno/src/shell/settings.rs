//! Settings: theme, fonts, text size and the other choices of the palette.

use super::*;
use crate::ui::figure::{STIX_TWO_MATH, math_font_names};
use crate::ui::theme::parse_themes;

impl Shell {
    /// Applies the appearance settings to the whole window.
    pub(super) fn restyle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        apply_fonts(&self.prefs);
        let theme = Theme::of(&self.prefs, window.appearance());
        self.theme = theme;
        for pane in &self.panes {
            pane.editor.update(cx, |e, cx| e.set_theme(theme, cx));
        }
        self.assistant
            .field
            .update(cx, |f, cx| f.set_theme(theme, cx));
        if let Some(quick) = &self.quick_task {
            quick.field.update(cx, |f, cx| f.set_theme(theme, cx));
        }
        if let Some(palette) = &self.palette {
            palette.update(cx, |p, cx| p.set_theme(theme, cx));
        }
        cx.notify();
    }

    /// Choice list for a setting: the choice
    /// browsed applies as a preview, Enter keeps it, Escape returns to the previous one.
    pub(super) fn choose_setting(
        &mut self,
        setting: Setting,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.vault.is_none() {
            return;
        }
        if setting == Setting::Author {
            return self.ask_author(window, cx);
        }
        if setting == Setting::Assistant {
            return self.ask_assistant(window, cx);
        }
        // The theme's default is not one of the list: it follows the system, light or dark.
        let default = match setting {
            Setting::Theme => tr(
                "Default: Quiet, light or dark like the system",
                "Par défaut : Quiet, clair ou sombre comme le système",
            ),
            // The formulas' default is a face, named as it is.
            Setting::Math => STIX_TWO_MATH,
            _ => tr("Default", "Par défaut"),
        };
        // Page width and the other short fixed lists, without "Default"; the
        // choice is stored under its key, its labels follow the language.
        let fixed: Option<Vec<(&'static str, &'static str)>> = match setting {
            Setting::Page => Some(Page::ALL.map(|p| (p.key(), p.label())).into()),
            Setting::Bar => Some(vec![
                ("on", tr("Shown", "Affichée")),
                ("off", tr("Hidden", "Masquée")),
            ]),
            Setting::Motion => Some(vec![
                ("on", tr("On", "Activées")),
                ("off", tr("Off", "Désactivées")),
            ]),
            Setting::Spacing => Some(vec![
                ("compact", tr("Compact", "Serré")),
                ("normal", tr("Normal", "Normal")),
                ("relaxed", tr("Relaxed", "Aéré")),
                ("loose", tr("Loose", "Large")),
            ]),
            _ => None,
        };
        let (mut options, current): (Vec<String>, &str) = match (setting, &fixed) {
            (Setting::Page, Some(list)) => (
                list.iter().map(|o| o.1.to_string()).collect(),
                Page::of(&self.prefs.page).label(),
            ),
            (Setting::Bar, Some(list)) => (
                list.iter().map(|o| o.1.to_string()).collect(),
                if self.prefs.bar == "off" {
                    list[1].1
                } else {
                    list[0].1
                },
            ),
            (Setting::Motion, Some(list)) => (
                list.iter().map(|o| o.1.to_string()).collect(),
                if self.prefs.motion == "off" {
                    list[1].1
                } else {
                    list[0].1
                },
            ),
            (Setting::Spacing, Some(list)) => (
                list.iter().map(|o| o.1.to_string()).collect(),
                list.iter()
                    .find(|o| o.0 == self.prefs.spacing.trim())
                    .unwrap_or(&list[1])
                    .1,
            ),
            // The installed families that set formulas; STIX Two Math is the default, above.
            (Setting::Math, _) => (
                math_font_names()
                    .into_iter()
                    .filter(|name| name != STIX_TWO_MATH)
                    .collect(),
                self.prefs.math.as_str(),
            ),
            (Setting::Theme, _) => {
                // Built-ins first, in `THEMES` order; valid custom themes from
                // `themes.json` after them (a built-in name wins a clash, as in `Theme::of`).
                let mut names: Vec<String> = THEMES.iter().map(|t| t.0.to_string()).collect();
                for custom in parse_themes(&vault::load_themes()).0 {
                    if !names.iter().any(|name| name == &custom.name) {
                        names.push(custom.name);
                    }
                }
                (names, self.prefs.theme.as_str())
            }
            _ => (
                FAMILIES
                    .get()
                    .into_iter()
                    .flatten()
                    .map(|f| f.to_string())
                    .collect(),
                if setting == Setting::Font {
                    &self.prefs.font
                } else {
                    &self.prefs.mono
                },
            ),
        };
        let current = if fixed.is_some() {
            current
        } else {
            // The current choice moves to the top, just under "Default".
            if let Some(i) = options.iter().position(|o| o == current) {
                let chosen = options.remove(i);
                options.insert(0, chosen);
            }
            options.insert(0, default.to_string());
            if current.is_empty() { default } else { current }
        };
        let (theme, before) = (self.theme, self.prefs.clone());
        let palette = cx.new(|cx| Palette::choose(setting.label(), options, current, theme, cx));
        cx.subscribe_in(&palette, window, move |this, _, event, window, cx| {
            match event {
                PaletteEvent::Preview(name) | PaletteEvent::Submit(name) => {
                    let value = if name == default {
                        String::new()
                    } else {
                        name.clone()
                    };
                    // The chosen label becomes the key that is saved again.
                    let key = fixed
                        .iter()
                        .flatten()
                        .find(|o| o.1 == name)
                        .map_or_else(String::new, |o| o.0.to_string());
                    match setting {
                        Setting::Theme => this.prefs.theme = value,
                        Setting::Font => this.prefs.font = value,
                        Setting::Mono => this.prefs.mono = value,
                        Setting::Math => this.prefs.math = value,
                        Setting::Page => this.prefs.page = key,
                        Setting::Bar => this.prefs.bar = key,
                        Setting::Motion => this.prefs.motion = key,
                        Setting::Spacing => this.prefs.spacing = key,
                        Setting::Author | Setting::Assistant => {}
                    }
                }
                _ => this.prefs = before.clone(),
            }
            if !matches!(event, PaletteEvent::Preview(_)) {
                this.palette = None;
                this.focus_note(window, cx);
                this.save_prefs();
            }
            this.restyle(window, cx);
        })
        .detach();
        window.focus(&palette.focus_handle(cx), cx);
        self.palette = Some(palette);
        cx.notify();
    }

    /// The name on the revisions: a typed line, prefilled with the current one. Empty keeps the
    /// default (`INKUNO_AUTHOR`, else the OS user name). Escape keeps the setting.
    fn ask_author(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (theme, label) = (self.theme, Setting::Author.label());
        let current = self.prefs.author.clone();
        let prompt = cx.new(|cx| Palette::prompt(label, &current, theme, cx));
        cx.subscribe_in(&prompt, window, move |this, asked, event, window, cx| {
            if this.palette.as_ref() != Some(asked) {
                return;
            }
            match event {
                PaletteEvent::Submit(text) => {
                    this.prefs.author = logic::revision::clean_author(text);
                    this.save_prefs();
                    this.palette = None;
                    this.focus_note(window, cx);
                }
                PaletteEvent::Dismiss => {
                    this.palette = None;
                    this.focus_note(window, cx);
                }
                _ => {}
            }
            cx.notify();
        })
        .detach();
        window.focus(&prompt.focus_handle(cx), cx);
        self.palette = Some(prompt);
        cx.notify();
    }

    /// The command that starts the assistant: a typed line, prefilled with the current one. Empty
    /// keeps the default (`hoocode`). Escape keeps the setting.
    fn ask_assistant(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (theme, label) = (self.theme, Setting::Assistant.label());
        let current = self.prefs.assistant.clone();
        let prompt = cx.new(|cx| Palette::prompt(label, &current, theme, cx));
        cx.subscribe_in(&prompt, window, move |this, asked, event, window, cx| {
            if this.palette.as_ref() != Some(asked) {
                return;
            }
            match event {
                PaletteEvent::Submit(text) => {
                    let text = text.trim().to_string();
                    let changed = text != this.prefs.assistant;
                    this.prefs.assistant = text;
                    this.save_prefs();
                    this.palette = None;
                    // Another command: the agent that runs is stopped, the next prompt starts the new one.
                    if changed {
                        this.assistant_halt(cx);
                    }
                    this.assistant_check(cx);
                    this.focus_note(window, cx);
                }
                PaletteEvent::Dismiss => {
                    this.palette = None;
                    this.focus_note(window, cx);
                }
                _ => {}
            }
            cx.notify();
        })
        .detach();
        window.focus(&prompt.focus_handle(cx), cx);
        self.palette = Some(prompt);
        cx.notify();
    }

    /// Enlarges or shrinks the note text; `None` returns to the original size.
    pub(super) fn resize_text(
        &mut self,
        by: Option<f32>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let size = by.map_or(Prefs::SIZE, |by| self.prefs.size + by);
        self.prefs = Prefs::parse(
            &Prefs {
                size,
                ..self.prefs.clone()
            }
            .to_text(),
        );
        self.save_prefs();
        self.restyle(window, cx);
    }
}
