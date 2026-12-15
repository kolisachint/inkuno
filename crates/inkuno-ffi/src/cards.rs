//! What the iPhone's Home and Tasks screens write on their cards and chips, by the Mac's rules
//! (`inkuno_logic::task_view`, `inkuno_logic::excerpt`).

use inkuno_logic::{excerpt, task_view};

/// The due chip's words for the day `due` (`2026-11-23`) against `today`: `Today`, `Tomorrow`,
/// `Yesterday`, else `23 Nov`. A value that is no day is returned as written.
#[uniffi::export]
pub fn due_chip_label(due: String, today: String) -> String {
    task_view::due_label_iso(&due, &today)
}

/// Whether the day `due` is before `today` (the chip is red). False when either is no day.
#[uniffi::export]
pub fn due_chip_overdue(due: String, today: String) -> bool {
    task_view::overdue_iso(&due, &today)
}

/// The first line of a note that reads as text, for a card: headings, code and blank lines
/// skipped, list, quote, bold and code marks taken off, at most 140 characters.
#[uniffi::export]
pub fn note_excerpt(text: String) -> String {
    excerpt::excerpt(&text)
}

/// `saved` with `query` added at the end: trimmed, and nothing changes for an empty query or one
/// already saved (the Tasks screen's saved filters).
#[uniffi::export]
pub fn saved_filters_adding(saved: Vec<String>, query: String) -> Vec<String> {
    let query = query.trim();
    if query.is_empty() || saved.iter().any(|s| s == query) {
        return saved;
    }
    let mut saved = saved;
    saved.push(query.to_string());
    saved
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chips_and_cards_read_as_on_the_mac() {
        assert_eq!(
            due_chip_label("2026-11-22".into(), "2026-11-22".into()),
            "Today"
        );
        assert!(due_chip_overdue("2026-11-01".into(), "2026-11-22".into()));
        assert_eq!(note_excerpt("# T\n- a\n".into()), "a");
        let saved = saved_filters_adding(vec!["p1".into()], "  today ".into());
        assert_eq!(saved, vec!["p1".to_string(), "today".to_string()]);
        assert_eq!(saved_filters_adding(saved.clone(), "p1".into()), saved);
        assert_eq!(saved_filters_adding(saved.clone(), "  ".into()), saved);
    }
}
