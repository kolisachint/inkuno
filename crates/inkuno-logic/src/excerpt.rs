//! The excerpt of a note on a card (the iPhone's Home): the first line that reads as text.

/// How many characters an excerpt keeps.
pub const LIMIT: usize = 140;

/// The first line of `text` that reads as text: headings, code blocks and blank lines skipped, a
/// list, task or quote mark and the bold and code markers taken off, cut to `LIMIT` characters.
/// Empty when there is none.
pub fn excerpt(text: &str) -> String {
    let mut in_code = false;
    for raw in text.split('\n') {
        let line = raw.trim();
        if line.starts_with("```") {
            in_code = !in_code;
            continue;
        }
        if in_code || line.is_empty() || is_heading(line) {
            continue;
        }
        let plain = plain(line);
        if !plain.is_empty() {
            return plain.chars().take(LIMIT).collect();
        }
    }
    String::new()
}

/// `# Title`, `## Part`: hashes, then a space.
fn is_heading(line: &str) -> bool {
    line.starts_with('#') && line.trim_start_matches('#').starts_with(' ')
}

fn plain(line: &str) -> String {
    let mut rest = line;
    for marker in ["- [ ] ", "- [x] ", "- [X] ", "- ", "* ", "> "] {
        if let Some(after) = rest.strip_prefix(marker) {
            rest = after;
            break;
        }
    }
    rest.replace("**", "").replace('`', "").trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_line_of_text_is_kept_plain() {
        assert_eq!(
            excerpt("# Plan\n\n- [ ] **Call** the `vet`\n"),
            "Call the vet"
        );
        assert_eq!(excerpt("```\ncode\n```\n> quoted\n"), "quoted");
        assert_eq!(excerpt("#tag line\n"), "#tag line");
        assert_eq!(excerpt("# Only a title\n\n"), "");
        assert_eq!(excerpt("windows\r\n"), "windows");
        assert_eq!(excerpt(&"é".repeat(200)).chars().count(), LIMIT);
    }
}
