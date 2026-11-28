//! Editing a table in a note: keeping its columns even, moving between its cells, adding and
//! taking away rows and columns.
//!
//! A table is lines that begin with `|`, the second of them a row of dashes. This reads one from
//! the text, changes it, and gives back the lines that replace it, with where the caret goes. It
//! knows nothing of the window. The text stays Markdown that any other program reads: all this
//! does is the spacing, which a person does not have to keep by hand.

/// What to do to the table the caret is in.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Op {
    /// Pad every cell so the columns line up.
    Tidy,
    /// Tab: the next cell, and a new row after the last.
    Next,
    /// Shift and Tab: the cell before.
    Prev,
    /// Enter: a new row under this one, or out of the table from an empty row.
    Enter,
    /// A column after this one.
    AddColumn,
    /// Take this column away. The last column cannot be.
    DeleteColumn,
    /// A row under this one.
    AddRow,
    /// Take this row away. The head and the dashes cannot be.
    DeleteRow,
}

/// A change to the text: what bytes `from..to` are replaced with, and where the caret is in
/// what replaced them.
#[derive(Debug, Eq, PartialEq)]
pub(crate) struct Edit {
    pub from: usize,
    pub to: usize,
    pub insert: String,
    pub caret: usize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Align {
    None,
    Left,
    Right,
    Center,
}

fn is_row(line: &str) -> bool {
    let trimmed = line.trim();
    trimmed.starts_with('|') && trimmed.matches('|').count() >= 2
}

/// The cells of a row, as written, trimmed. A `\|` stays in its cell.
fn split_cells(line: &str) -> Vec<String> {
    let trimmed = line.trim();
    let inner = trimmed.strip_prefix('|').unwrap_or(trimmed);
    let inner = if inner.ends_with('|') && !inner.ends_with("\\|") {
        inner.strip_suffix('|').unwrap_or(inner)
    } else {
        inner
    };
    let mut cells = Vec::new();
    let mut cell = String::new();
    let mut escaped = false;
    for ch in inner.chars() {
        if escaped {
            cell.push(ch);
            escaped = false;
        } else if ch == '\\' {
            cell.push(ch);
            escaped = true;
        } else if ch == '|' {
            cells.push(cell.trim().to_owned());
            cell.clear();
        } else {
            cell.push(ch);
        }
    }
    cells.push(cell.trim().to_owned());
    cells
}

fn rule_align(cell: &str) -> Option<Align> {
    let left = cell.starts_with(':');
    let right = cell.ends_with(':');
    let dashes = cell.trim_matches(':');
    if dashes.is_empty() || !dashes.chars().all(|ch| ch == '-') {
        return None;
    }
    Some(match (left, right) {
        (true, true) => Align::Center,
        (true, false) => Align::Left,
        (false, true) => Align::Right,
        _ => Align::None,
    })
}

/// A table as it is read: the rows with their cells, which row is the dashes, and how each column
/// is aligned.
struct Grid {
    /// Where the first line of it starts, in the text.
    start: usize,
    /// Where its last line ends.
    end: usize,
    rows: Vec<Vec<String>>,
    aligns: Vec<Align>,
}

impl Grid {
    fn columns(&self) -> usize {
        self.rows.iter().map(Vec::len).max().unwrap_or(1).max(1)
    }

    /// The width a column needs, never less than the three a row of dashes needs.
    fn widths(&self) -> Vec<usize> {
        let mut widths = vec![3_usize; self.columns()];
        for (at, row) in self.rows.iter().enumerate() {
            if at == 1 {
                continue;
            }
            for (column, cell) in row.iter().enumerate() {
                if let Some(width) = widths.get_mut(column) {
                    *width = (*width).max(cell.chars().count());
                }
            }
        }
        widths
    }

    /// The table as lines of text, the columns even, and where each cell's text ends in the
    /// result: `(row, column) -> byte offset`.
    fn lines(&self) -> (String, Vec<Vec<usize>>) {
        let widths = self.widths();
        let mut out = String::new();
        let mut ends: Vec<Vec<usize>> = Vec::new();
        for (at, row) in self.rows.iter().enumerate() {
            if at > 0 {
                out.push('\n');
            }
            let mut stops = Vec::new();
            out.push('|');
            for (column, width) in widths.iter().enumerate() {
                out.push(' ');
                if at == 1 {
                    let align = self.aligns.get(column).copied().unwrap_or(Align::None);
                    out.push_str(&dashes(*width, align));
                    stops.push(out.len());
                } else {
                    let cell = row.get(column).map_or("", String::as_str);
                    out.push_str(cell);
                    stops.push(out.len());
                    for _ in cell.chars().count()..*width {
                        out.push(' ');
                    }
                }
                out.push_str(" |");
            }
            ends.push(stops);
        }
        (out, ends)
    }
}

fn dashes(width: usize, align: Align) -> String {
    match align {
        Align::None => "-".repeat(width),
        Align::Left => format!(":{}", "-".repeat(width.saturating_sub(1))),
        Align::Right => format!("{}:", "-".repeat(width.saturating_sub(1))),
        Align::Center => format!(":{}:", "-".repeat(width.saturating_sub(2))),
    }
}

/// The byte where each line starts.
fn line_starts(text: &str) -> Vec<usize> {
    let mut starts = vec![0];
    for (at, byte) in text.bytes().enumerate() {
        if byte == b'\n' {
            starts.push(at.saturating_add(1));
        }
    }
    starts
}

/// The table the caret is in, and the row and cell it is on.
fn grid_at(text: &str, caret: usize) -> Option<(Grid, usize, usize, usize)> {
    let starts = line_starts(text);
    let caret = caret.min(text.len());
    let line = starts.iter().rposition(|start| *start <= caret)?;
    let line_text = |at: usize| -> &str {
        let from = starts.get(at).copied().unwrap_or(text.len());
        let to = starts
            .get(at + 1)
            .map_or(text.len(), |next| next.saturating_sub(1));
        text.get(from..to).unwrap_or("")
    };
    if !is_row(line_text(line)) {
        return None;
    }
    let mut first = line;
    while first > 0 && is_row(line_text(first - 1)) {
        first -= 1;
    }
    let mut last = line;
    while is_row(line_text(last + 1)) && starts.get(last + 1).is_some() {
        last += 1;
    }
    // A table has its dashes second, and nothing else is one.
    let second: Vec<String> = split_cells(line_text(first + 1));
    let aligns: Vec<Align> = second.iter().filter_map(|cell| rule_align(cell)).collect();
    if first + 1 > last || aligns.len() != second.len() {
        return None;
    }
    let rows: Vec<Vec<String>> = (first..=last)
        .map(|at| split_cells(line_text(at)))
        .collect();
    let start = starts.get(first).copied().unwrap_or(0);
    let end = starts
        .get(last + 1)
        .map_or(text.len(), |next| next.saturating_sub(1));
    // The cell: counted by the bars before the caret on its line.
    let line_from = starts.get(line).copied().unwrap_or(0);
    let before = text.get(line_from..caret).unwrap_or("");
    let bars = before.trim_start().matches('|').count();
    let escaped = before.matches("\\|").count();
    let cell = bars.saturating_sub(1).saturating_sub(escaped);
    let width = rows.get(line - first).map_or(1, Vec::len);
    Some((
        Grid {
            start,
            end,
            rows,
            aligns,
        },
        line - first,
        cell.min(width.saturating_sub(1)),
        caret.saturating_sub(line_from),
    ))
}

/// Whether the caret is in a table.
pub(crate) fn in_table(text: &str, caret: usize) -> bool {
    grid_at(text, caret).is_some()
}

fn pad(grid: &mut Grid) {
    let columns = grid.columns();
    for row in &mut grid.rows {
        row.resize(columns, String::new());
    }
    grid.aligns.resize(columns, Align::None);
}

/// The edit that puts `grid` back in the text with the caret at the end of `cell` in `row`.
fn put_back(grid: &Grid, row: usize, cell: usize) -> Edit {
    let (insert, ends) = grid.lines();
    let caret = ends
        .get(row)
        .and_then(|stops| stops.get(cell))
        .copied()
        .unwrap_or(0);
    Edit {
        from: grid.start,
        to: grid.end,
        insert,
        caret,
    }
}

/// Enter: a new row under this one, or out of the table from an empty row.
fn enter(mut grid: Grid, row: usize, columns: usize) -> Edit {
    let empty = grid
        .rows
        .get(row)
        .is_some_and(|cells| cells.iter().all(String::is_empty));
    if empty && row > 1 {
        // An empty row leaves the table: it becomes the blank line after it.
        grid.rows.remove(row);
        if row == grid.rows.len() {
            let (rest, _) = grid.lines();
            let insert = format!("{rest}\n");
            let caret = insert.len();
            return Edit {
                from: grid.start,
                to: grid.end,
                insert,
                caret,
            };
        }
        let show = row.min(grid.rows.len().saturating_sub(1));
        return put_back(&grid, show, 0);
    }
    let below = if row == 0 { 2 } else { row + 1 };
    grid.rows
        .insert(below.min(grid.rows.len()), vec![String::new(); columns]);
    let show = below.min(grid.rows.len().saturating_sub(1));
    put_back(&grid, show, 0)
}

/// Do `op` to the table the caret is in. `None` when the caret is not in one, or the change is
/// not one that can be made.
pub(crate) fn edit(text: &str, caret: usize, op: Op) -> Option<Edit> {
    let (mut grid, row, cell, _) = grid_at(text, caret)?;
    pad(&mut grid);
    let columns = grid.columns();
    let last_row = grid.rows.len().saturating_sub(1);
    let empty_row = || vec![String::new(); columns];
    match op {
        Op::Tidy => Some(put_back(&grid, row, cell)),
        Op::Next => {
            let (mut next_row, mut next_cell) = (row, cell + 1);
            if next_cell >= columns {
                next_row += 1;
                next_cell = 0;
            }
            // The dashes are not a place to type.
            if next_row == 1 {
                next_row = 2;
            }
            if next_row > last_row {
                grid.rows.push(empty_row());
                next_row = grid.rows.len() - 1;
            }
            Some(put_back(&grid, next_row, next_cell))
        }
        Op::Prev => {
            let (mut prev_row, mut prev_cell) = (row, cell);
            if prev_cell == 0 {
                if prev_row == 0 {
                    return Some(put_back(&grid, row, cell));
                }
                prev_row -= 1;
                prev_cell = columns - 1;
            } else {
                prev_cell -= 1;
            }
            if prev_row == 1 {
                prev_row = 0;
                prev_cell = columns - 1;
            }
            Some(put_back(&grid, prev_row, prev_cell))
        }
        Op::Enter => Some(enter(grid, row, columns)),
        Op::AddRow => {
            let below = if row == 0 { 2 } else { row + 1 };
            grid.rows.insert(below.min(grid.rows.len()), empty_row());
            Some(put_back(&grid, below.min(grid.rows.len() - 1), cell))
        }
        Op::DeleteRow => {
            if row <= 1 {
                return None;
            }
            grid.rows.remove(row);
            let show = row.min(grid.rows.len() - 1).max(2.min(grid.rows.len() - 1));
            Some(put_back(&grid, show, cell))
        }
        Op::AddColumn => {
            for (at, cells) in grid.rows.iter_mut().enumerate() {
                cells.insert(
                    cell + 1,
                    if at == 1 {
                        "---".to_owned()
                    } else {
                        String::new()
                    },
                );
            }
            grid.aligns.insert(cell + 1, Align::None);
            Some(put_back(&grid, row, cell + 1))
        }
        Op::DeleteColumn => {
            if columns <= 1 {
                return None;
            }
            for cells in &mut grid.rows {
                cells.remove(cell);
            }
            grid.aligns.remove(cell);
            Some(put_back(&grid, row, cell.min(columns - 2)))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Op, edit, in_table};

    const TABLE: &str = "intro\n| name | qty |\n| --- | :-: |\n| apple | 3 |\n| fig | 12 |\nafter";

    /// The text after `op` with the caret at the byte of `at` in `TABLE`, and where the caret is.
    fn run(text: &str, at: usize, op: Op) -> Option<(String, usize)> {
        let e = edit(text, at, op)?;
        let mut out = String::new();
        out.push_str(text.get(..e.from)?);
        out.push_str(&e.insert);
        out.push_str(text.get(e.to..)?);
        Some((out, e.from + e.caret))
    }

    fn at(text: &str, needle: &str) -> usize {
        text.find(needle).expect("in the text")
    }

    #[test]
    fn a_table_is_found_only_when_its_second_line_is_dashes() {
        assert!(in_table(TABLE, at(TABLE, "apple")));
        assert!(in_table(TABLE, at(TABLE, "name")));
        assert!(!in_table(TABLE, at(TABLE, "intro")));
        assert!(!in_table(TABLE, at(TABLE, "after")));
        assert!(!in_table("| a | b |\n| c | d |", 3), "no dashes, no table");
        assert!(!in_table("not a table", 3));
    }

    #[test]
    fn tidying_pads_the_columns_and_keeps_the_alignment_and_the_words() {
        let (text, caret) = run(TABLE, at(TABLE, "fig") + 1, Op::Tidy).expect("tidy");
        assert_eq!(
            text,
            "intro\n| name  | qty |\n| ----- | :-: |\n| apple | 3   |\n| fig   | 12  |\nafter"
        );
        // The caret is in the same cell, at the end of its words.
        assert_eq!(
            text.get(..caret),
            Some("intro\n| name  | qty |\n| ----- | :-: |\n| apple | 3   |\n| fig")
        );
        // Doing it again changes nothing, and a ragged row is made even.
        let (again, _) = run(&text, caret, Op::Tidy).expect("tidy");
        assert_eq!(again, text);
        let ragged = "| a | b | c |\n|--|--|--|\n| 1 |\n| 1 | 2 | 3 | 4 |";
        let (made, _) = run(ragged, 3, Op::Tidy).expect("tidy");
        assert_eq!(made.lines().count(), 4);
        assert!(
            made.lines().all(|line| line.matches('|').count() == 5),
            "{made}"
        );
        // A bar in a cell, written with a backslash, stays in it.
        let bar = "| a\\|b | c |\n| --- | --- |\n| 1 | 2 |";
        let (made, _) = run(bar, 3, Op::Tidy).expect("tidy");
        assert!(made.starts_with("| a\\|b | c   |"), "{made}");
    }

    #[test]
    fn tab_goes_cell_to_cell_over_the_dashes_and_adds_a_row_after_the_last() {
        let first = at(TABLE, "name") + 4;
        let (text, caret) = run(TABLE, first, Op::Next).expect("next");
        assert!(
            text.get(..caret)
                .is_some_and(|before| before.ends_with("| name  | qty")),
            "to the next cell"
        );
        // From the last cell of the head, on to the first cell of the first row, past the dashes.
        let (text, caret) = run(&text, caret, Op::Next).expect("next");
        assert!(
            text.get(..caret)
                .is_some_and(|before| before.ends_with("| apple")),
            "{}",
            &text[..caret]
        );
        // From the last cell of the last row, a new row.
        let last = at(TABLE, "12") + 2;
        let (text, caret) = run(TABLE, last, Op::Next).expect("next");
        assert_eq!(text.lines().count(), TABLE.lines().count() + 1);
        assert!(text.contains("|       |     |\nafter"), "{text}");
        assert_eq!(
            text.get(..caret).map(|b| b.ends_with("|\n| ")),
            Some(true),
            "in the new row's first cell"
        );
        // Shift and Tab go back, over the dashes, and stop at the first cell.
        let (text, caret) = run(TABLE, at(TABLE, "apple") + 2, Op::Prev).expect("prev");
        assert!(
            text.get(..caret).is_some_and(|b| b.ends_with("| qty")),
            "{}",
            &text[..caret]
        );
        let head = at(TABLE, "name");
        let (same, caret) = run(TABLE, head, Op::Prev).expect("prev");
        assert!(same.contains("| name"));
        assert!(!text.is_empty() && caret > 0);
    }

    #[test]
    fn enter_adds_a_row_and_an_empty_one_leaves_the_table() {
        let (text, caret) = run(TABLE, at(TABLE, "apple"), Op::Enter).expect("enter");
        assert_eq!(text.lines().nth(4), Some("|       |     |"), "{text}");
        assert!(text.get(..caret).is_some_and(|b| b.ends_with("|\n| ")));
        // From the head, the new row goes under the dashes.
        let (text, _) = run(TABLE, at(TABLE, "name"), Op::Enter).expect("enter");
        assert_eq!(text.lines().nth(3), Some("|       |     |"), "{text}");
        // An empty row is the way out: it becomes the blank line after the table.
        let (with_empty, at_empty) = run(TABLE, at(TABLE, "12"), Op::Enter).expect("enter");
        let (out, caret) = run(&with_empty, at_empty, Op::Enter).expect("out");
        assert!(out.ends_with("| 12  |\n\nafter"), "{out:?}");
        assert_eq!(
            out.get(caret..).map(|rest| rest.starts_with("\nafter")),
            Some(true),
            "{out:?} {caret}"
        );
        // An empty row in the middle is taken out, and the caret stays in the table.
        let middle = "| a | b |\n| --- | --- |\n|  |  |\n| 1 | 2 |";
        let (out, _) =
            run(middle, middle.find("|  |").expect("row") + 2, Op::Enter).expect("enter");
        assert!(!out.contains("|     |"), "{out}");
        assert!(out.contains("| 1   | 2   |"), "{out}");
    }

    #[test]
    fn rows_and_columns_are_added_and_taken_away() {
        let c = at(TABLE, "apple");
        let (text, _) = run(TABLE, c, Op::AddColumn).expect("add");
        assert_eq!(text.lines().nth(1), Some("| name  |     | qty |"), "{text}");
        assert!(
            text.lines()
                .nth(2)
                .is_some_and(|l| l.contains("| --- |") || l.contains("-----")),
            "{text}"
        );
        let (text, _) = run(TABLE, at(TABLE, "3"), Op::DeleteColumn).expect("delete");
        assert_eq!(text.lines().nth(1), Some("| name  |"), "{text}");
        assert_eq!(text.lines().nth(2), Some("| ----- |"));
        // The last column stays.
        let one = "| a |\n| --- |\n| 1 |";
        assert!(run(one, 3, Op::DeleteColumn).is_none());
        // A row goes under the caret's, and the head and the dashes cannot be taken away.
        let (text, _) = run(TABLE, c, Op::AddRow).expect("row");
        assert_eq!(text.lines().count(), TABLE.lines().count() + 1);
        assert_eq!(text.lines().nth(4), Some("|       |     |"));
        let (text, _) = run(TABLE, c, Op::DeleteRow).expect("row");
        assert!(!text.contains("apple") && text.contains("fig"), "{text}");
        assert!(run(TABLE, at(TABLE, "name"), Op::DeleteRow).is_none());
        assert!(run(TABLE, at(TABLE, "---"), Op::DeleteRow).is_none());
        // None of it is done outside a table.
        assert!(run(TABLE, 1, Op::AddRow).is_none());
    }
}
