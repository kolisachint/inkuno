//! A table block drawn as a grid: which characters of each row take no room, and how far each
//! inner pipe pads the cell before it so the columns line up. The editor applies the result as
//! attributes (a pipe's padding is `pad_columns` advances of the table's monospace font).

use inkuno_logic::markdown as md;

/// A range of a row, in UTF-16 over the row.
#[derive(uniffi::Record, Clone, Copy, Debug, PartialEq, Eq)]
pub struct GridSpan {
    pub start_utf16: u64,
    pub len_utf16: u64,
}

/// A pipe separating two cells (an escaped `\|` or the `|` of a `[[link|alias]]` is none).
#[derive(uniffi::Record, Clone, Copy, Debug, PartialEq, Eq)]
pub struct GridPipe {
    /// Where the pipe is, in UTF-16 over the row.
    pub at_utf16: u64,
    /// The pipe is an outer one, with nothing but spaces between it and the row's edge: drawn as nothing.
    pub outer: bool,
    /// The columns of padding the pipe adds after the cell before it, to reach the widest cell of
    /// its column. 0 for an outer pipe.
    pub pad_columns: u64,
}

/// One row of a table block.
#[derive(uniffi::Record, Clone, Debug, PartialEq, Eq)]
pub struct GridRow {
    /// The delimiter row (`| --- | :-: |`): it collapses whole, so it carries no spans and no pipes.
    pub is_delimiter: bool,
    /// What takes no room: the inline syntax (`**`, a link's address), the leading outer pipe with the
    /// spaces after it, and the spaces before the trailing outer pipe. In order, not overlapping.
    pub hidden_utf16: Vec<GridSpan>,
    pub pipes: Vec<GridPipe>,
}

/// A table block as a grid.
#[derive(uniffi::Record, Clone, Debug, PartialEq, Eq)]
pub struct TableGrid {
    pub rows: Vec<GridRow>,
    /// The index of the header row: the first row, when the second is the delimiter row.
    pub header: Option<u64>,
    /// The width of the table's rules in columns: its padded cells and one column for each inner
    /// pipe. The cell after a trailing outer pipe (spaces) is not counted.
    pub rule_columns: u64,
}

/// A row as the grid reads it, in bytes of the line. A quoted row (`> | a |`) reads after its markers:
/// its pipes and cells are the quote's content, and the markers take no room.
struct Row<'a> {
    line: &'a str,
    /// Where the row's content starts: after its quote markers, 0 when it is not quoted.
    base: usize,
    hidden: Vec<bool>,
    bars: Vec<usize>,
    is_delimiter: bool,
}

fn is_blank(text: &str) -> bool {
    text.bytes().all(|b| b == b' ' || b == b'\t')
}

impl Row<'_> {
    fn read(line: &str) -> Row<'_> {
        let base = md::quote(line).map_or(0, |q| q.at);
        let body = &line[base..];
        let (_, marker) = md::classify(body, false);
        // The quote markers are hidden, as the syntax of a cell is.
        let mut hidden = vec![true; base];
        hidden.extend(
            md::flags(body, marker)
                .into_iter()
                .map(|bits| bits & (md::DIM | md::QUIET) != 0),
        );
        let bars: Vec<usize> = md::bars(body).into_iter().map(|bar| bar + base).collect();
        let blank = |b: u8| b == b' ' || b == b'\t';
        let bytes = line.as_bytes();
        // The leading outer pipe and the spaces after it: the first cell starts at the margin.
        let mut lead = 0;
        if let Some(&first) = bars.first()
            && is_blank(&line[base..first])
        {
            lead = first + 1;
            while lead < bytes.len() && blank(bytes[lead]) {
                lead += 1;
            }
        }
        hidden[..lead].fill(true);
        // The spaces before the trailing outer pipe: the last cell ends at the border.
        if let Some(&last) = bars.last()
            && is_blank(&line[last + 1..])
        {
            let mut tail = last;
            while tail > lead && blank(bytes[tail - 1]) {
                tail -= 1;
            }
            hidden[tail.min(last)..last].fill(true);
        }
        let cells: Vec<String> = md::cells(body)
            .into_iter()
            .map(|r| body[r].to_string())
            .collect();
        Row {
            line,
            base,
            hidden,
            bars,
            is_delimiter: md::is_dashes(&cells),
        }
    }

    /// The cells: the spans between the pipes, the first before the first pipe, the last after the last.
    fn spans(&self) -> Vec<(usize, usize)> {
        let mut out = Vec::with_capacity(self.bars.len() + 1);
        let mut start = self.base;
        for &bar in &self.bars {
            out.push((start, bar));
            start = bar + 1;
        }
        out.push((start, self.line.len()));
        out
    }

    /// The display width of the shown characters of `start..end` (a wide character takes two).
    fn width(&self, (start, end): (usize, usize)) -> usize {
        let shown: String = self.line[start..end]
            .char_indices()
            .filter(|&(i, _)| !self.hidden[start + i])
            .map(|(_, c)| c)
            .collect();
        md::columns(&shown)
    }

    /// The pipe at `column` is an outer one.
    fn is_outer(&self, column: usize) -> bool {
        let bar = self.bars[column];
        (column == 0 && is_blank(&self.line[self.base..bar]))
            || (column == self.bars.len() - 1 && is_blank(&self.line[bar + 1..]))
    }
}

/// The UTF-16 offset of every byte of `line`, and of its end.
fn utf16_offsets(line: &str) -> Vec<u64> {
    let mut out = vec![0u64; line.len() + 1];
    let mut units = 0u64;
    for (i, c) in line.char_indices() {
        for slot in &mut out[i..i + c.len_utf8()] {
            *slot = units;
        }
        units += c.len_utf16() as u64;
    }
    out[line.len()] = units;
    out
}

/// The grid of a table block, from its rows (each line without its line break). Pipes are read as
/// `inkuno_logic::markdown::bars` reads them, the delimiter row as `is_dashes`, and widths in
/// display columns (`columns`: an ideograph or an emoji takes two).
#[uniffi::export]
pub fn table_grid(rows: Vec<String>) -> TableGrid {
    let read: Vec<Row> = rows.iter().map(|line| Row::read(line)).collect();
    let mut widths: Vec<usize> = Vec::new();
    for row in read.iter().filter(|r| !r.is_delimiter) {
        for (column, span) in row.spans().into_iter().enumerate() {
            if column == widths.len() {
                widths.push(0);
            }
            widths[column] = widths[column].max(row.width(span));
        }
    }
    let inner = read
        .iter()
        .map(|row| (0..row.bars.len()).filter(|&c| !row.is_outer(c)).count())
        .max()
        .unwrap_or(0);
    let trailing = read
        .iter()
        .any(|row| !row.bars.is_empty() && row.is_outer(row.bars.len() - 1));
    let counted = widths.len() - usize::from(trailing && !widths.is_empty());
    let rule_columns = (widths[..counted].iter().sum::<usize>() + inner) as u64;
    let header = (read.len() > 1 && read[1].is_delimiter).then_some(0);

    let rows = read
        .iter()
        .map(|row| {
            if row.is_delimiter {
                return GridRow {
                    is_delimiter: true,
                    hidden_utf16: Vec::new(),
                    pipes: Vec::new(),
                };
            }
            let units = utf16_offsets(row.line);
            let mut hidden_utf16: Vec<GridSpan> = Vec::new();
            let mut i = 0;
            while i < row.hidden.len() {
                if !row.hidden[i] {
                    i += 1;
                    continue;
                }
                let start = i;
                while i < row.hidden.len() && row.hidden[i] {
                    i += 1;
                }
                hidden_utf16.push(GridSpan {
                    start_utf16: units[start],
                    len_utf16: units[i] - units[start],
                });
            }
            let spans = row.spans();
            let pipes = row
                .bars
                .iter()
                .enumerate()
                .map(|(column, &bar)| {
                    let outer = row.is_outer(column);
                    let pad = if outer {
                        0
                    } else {
                        widths[column] - row.width(spans[column])
                    };
                    GridPipe {
                        at_utf16: units[bar],
                        outer,
                        pad_columns: pad as u64,
                    }
                })
                .collect();
            GridRow {
                is_delimiter: false,
                hidden_utf16,
                pipes,
            }
        })
        .collect();
    TableGrid {
        rows,
        header,
        rule_columns,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid(rows: &[&str]) -> TableGrid {
        table_grid(rows.iter().map(|r| r.to_string()).collect())
    }

    fn span(start_utf16: u64, len_utf16: u64) -> GridSpan {
        GridSpan {
            start_utf16,
            len_utf16,
        }
    }

    #[test]
    fn the_delimiter_row_collapses_and_makes_the_first_row_the_header() {
        let g = grid(&["| a | b |", "| - | :-: |", "| 1 | two |"]);
        assert_eq!(g.header, Some(0));
        assert!(g.rows[1].is_delimiter);
        assert!(g.rows[1].pipes.is_empty() && g.rows[1].hidden_utf16.is_empty());
        assert!(!g.rows[0].is_delimiter && !g.rows[2].is_delimiter);
        // No delimiter row in second place: no header.
        assert_eq!(grid(&["| a |", "| b |"]).header, None);
    }

    #[test]
    fn outer_pipes_and_their_spaces_take_no_room() {
        let g = grid(&["| a | b |"]);
        let row = &g.rows[0];
        // `| ` before `a`, and the space before the trailing pipe.
        assert_eq!(row.hidden_utf16, [span(0, 2), span(7, 1)]);
        let outer: Vec<bool> = row.pipes.iter().map(|p| p.outer).collect();
        assert_eq!(outer, [true, false, true]);
        assert_eq!(row.pipes[1].at_utf16, 4);
    }

    #[test]
    fn inner_pipes_pad_their_cell_to_the_widest_of_its_column() {
        let g = grid(&["| ab | b |", "| - | - |", "| 1 | two |"]);
        // Column 1 is `ab ` (3 shown) against `1 ` (2): the pipe after `1` pads one column.
        assert_eq!(g.rows[0].pipes[1].pad_columns, 0);
        assert_eq!(g.rows[2].pipes[1].pad_columns, 1);
        assert!(
            g.rows[2]
                .pipes
                .iter()
                .all(|p| !p.outer || p.pad_columns == 0)
        );
        // Rules: cells 0 (hidden lead), `ab ` 3, ` two` 4, plus one inner pipe; the trailing cell is left out.
        assert_eq!(g.rule_columns, 3 + 4 + 1);
    }

    #[test]
    fn hidden_syntax_takes_no_room_in_a_cell() {
        // `**b**` shows as `b`: both cells of the column are as wide.
        let g = grid(&["| **b** | x |", "| - | - |", "| c | y |"]);
        // The lead `| ` and the opening `**` make one span.
        assert_eq!(g.rows[0].hidden_utf16[0], span(0, 4));
        assert_eq!(g.rows[0].pipes[1].pad_columns, 0);
        assert_eq!(g.rows[2].pipes[1].pad_columns, 0);
    }

    #[test]
    fn escaped_pipes_and_wikilink_aliases_split_no_cell() {
        let g = grid(&["| a \\| b | [[x|y]] |"]);
        assert_eq!(g.rows[0].pipes.len(), 3);
    }

    #[test]
    fn wide_characters_take_two_columns_and_offsets_are_utf16() {
        let g = grid(&["| 漢 | 😀 |", "| - | - |", "| abc | d |"]);
        // `漢 ` is 3 columns and `abc ` 4: the pipe after `漢` pads one.
        assert_eq!(g.rows[0].pipes[1].pad_columns, 1);
        assert_eq!(g.rows[2].pipes[1].pad_columns, 0);
        // The emoji is two UTF-16 units: the trailing pipe sits at unit 9.
        assert_eq!(g.rows[0].pipes[2].at_utf16, 9);
    }

    #[test]
    fn a_row_without_outer_pipes_keeps_its_edges() {
        let g = grid(&["a | b"]);
        assert!(g.rows[0].hidden_utf16.is_empty());
        assert_eq!(g.rows[0].pipes.len(), 1);
        assert!(!g.rows[0].pipes[0].outer);
        assert_eq!(g.rule_columns, 2 + 2 + 1);
    }

    #[test]
    fn a_quoted_table_grids_as_the_plain_one_inside_its_markers() {
        let plain = grid(&["| ab | b |", "| - | - |", "| 1 | two |"]);
        let quoted = grid(&["> | ab | b |", "> | - | - |", "> | 1 | two |"]);
        assert_eq!(quoted.header, plain.header);
        assert_eq!(quoted.rule_columns, plain.rule_columns);
        let pads = |row: &GridRow| -> Vec<(bool, u64)> {
            row.pipes.iter().map(|p| (p.outer, p.pad_columns)).collect()
        };
        for (q, p) in quoted.rows.iter().zip(&plain.rows) {
            assert_eq!(q.is_delimiter, p.is_delimiter);
            assert_eq!(pads(q), pads(p));
        }
        // Positions are over the whole line: the inner pipe is past the two markers.
        assert_eq!(
            quoted.rows[0].pipes[1].at_utf16,
            plain.rows[0].pipes[1].at_utf16 + 2
        );
        // The markers and the lead `| ` are one hidden span, as is the space before the trailing pipe.
        assert_eq!(quoted.rows[0].hidden_utf16, [span(0, 4), span(10, 1)]);
    }

    #[test]
    fn no_rows_make_an_empty_grid() {
        let g = grid(&[]);
        assert!(g.rows.is_empty());
        assert_eq!((g.header, g.rule_columns), (None, 0));
    }
}
