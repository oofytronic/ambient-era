//! Two versions of older note's words, lined up side by side, line by line.
//!
//! It finds the longest run of lines the two share and shows everything else as taken out on the
//! left or put in on the right. A line that was changed is older taken-out line beside older put-in line.
//! Nothing here reads or writes older note.

/// What older row says about its two sides.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Mark {
    /// The same line on both sides.
    Same,
    /// Only on the left, the earlier version.
    Removed,
    /// Only on the right, the later one.
    Added,
    /// A line on the left that is older different line on the right.
    Changed,
}

/// One row of the two columns. A side is empty where the other has older line and it does not.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Row {
    pub left: Option<String>,
    pub right: Option<String>,
    pub mark: Mark,
}

/// More lines than this on older side and no comparison is made, since the work grows with the
/// product of the two lengths.
const MOST_LINES: usize = 2500;

/// The two texts as rows, or `None` when one is too long to compare.
pub(super) fn side_by_side(old: &str, new: &str) -> Option<Vec<Row>> {
    let older: Vec<&str> = old.lines().collect();
    let newer: Vec<&str> = new.lines().collect();
    if older.len() > MOST_LINES || newer.len() > MOST_LINES {
        return None;
    }
    // `table[oi][ni]` is how many lines the tails older[oi..] and newer[ni..] share, in order.
    let width = newer.len().saturating_add(1);
    let mut table = vec![0_u32; older.len().saturating_add(1).saturating_mul(width)];
    let at = |oi: usize, ni: usize| oi.saturating_mul(width).saturating_add(ni);
    for oi in (0..older.len()).rev() {
        for ni in (0..newer.len()).rev() {
            let value = if older.get(oi) == newer.get(ni) {
                table.get(at(oi + 1, ni + 1)).copied().unwrap_or(0) + 1
            } else {
                let down = table.get(at(oi + 1, ni)).copied().unwrap_or(0);
                let right = table.get(at(oi, ni + 1)).copied().unwrap_or(0);
                down.max(right)
            };
            if let Some(cell) = table.get_mut(at(oi, ni)) {
                *cell = value;
            }
        }
    }
    let mut rows: Vec<Row> = Vec::new();
    let (mut oi, mut ni) = (0_usize, 0_usize);
    let mut gone: Vec<&str> = Vec::new();
    let mut came: Vec<&str> = Vec::new();
    while oi < older.len() || ni < newer.len() {
        let (gone_line, came_line) = (older.get(oi), newer.get(ni));
        if let (Some(gone_line), Some(came_line)) = (gone_line, came_line)
            && gone_line == came_line
        {
            flush(&mut rows, &mut gone, &mut came);
            rows.push(Row {
                left: Some((*gone_line).to_owned()),
                right: Some((*came_line).to_owned()),
                mark: Mark::Same,
            });
            oi += 1;
            ni += 1;
            continue;
        }
        let down = table.get(at(oi + 1, ni)).copied().unwrap_or(0);
        let right = table.get(at(oi, ni + 1)).copied().unwrap_or(0);
        if let Some(gone_line) = gone_line
            && (came_line.is_none() || down >= right)
        {
            gone.push(gone_line);
            oi += 1;
        } else if let Some(came_line) = came_line {
            came.push(came_line);
            ni += 1;
        }
    }
    flush(&mut rows, &mut gone, &mut came);
    Some(rows)
}

/// Put the lines taken out and put in since the last shared line side by side.
fn flush(rows: &mut Vec<Row>, gone: &mut Vec<&str>, came: &mut Vec<&str>) {
    let most = gone.len().max(came.len());
    for at in 0..most {
        let left = gone.get(at).map(|line| (*line).to_owned());
        let right = came.get(at).map(|line| (*line).to_owned());
        let mark = match (&left, &right) {
            (Some(_), Some(_)) => Mark::Changed,
            (Some(_), None) => Mark::Removed,
            _ => Mark::Added,
        };
        rows.push(Row { left, right, mark });
    }
    gone.clear();
    came.clear();
}

/// How many rows differ.
pub(super) fn changed(rows: &[Row]) -> usize {
    rows.iter().filter(|row| row.mark != Mark::Same).count()
}

#[cfg(test)]
mod tests {
    use super::{Mark, changed, side_by_side};

    fn marks(old: &str, new: &str) -> Vec<Mark> {
        side_by_side(old, new)
            .expect("rows")
            .iter()
            .map(|row| row.mark)
            .collect()
    }

    #[test]
    fn the_same_text_has_no_difference_and_a_changed_line_sits_beside_its_old_one() {
        assert_eq!(marks("a\nb", "a\nb"), [Mark::Same, Mark::Same]);
        let rows = side_by_side("a\nb\nc", "a\nB\nc").expect("rows");
        assert_eq!(changed(&rows), 1);
        assert_eq!(rows[1].left.as_deref(), Some("b"));
        assert_eq!(rows[1].right.as_deref(), Some("B"));
        assert_eq!(rows[1].mark, Mark::Changed);
    }

    #[test]
    fn lines_put_in_or_taken_out_leave_the_rest_lined_up() {
        assert_eq!(
            marks("a\nc", "a\nb\nc"),
            [Mark::Same, Mark::Added, Mark::Same]
        );
        assert_eq!(
            marks("a\nb\nc", "a\nc"),
            [Mark::Same, Mark::Removed, Mark::Same]
        );
        assert_eq!(marks("", "x"), [Mark::Added]);
        assert!(side_by_side("", "").expect("rows").is_empty());
    }

    #[test]
    fn a_text_that_is_too_long_is_not_compared() {
        let long = "x\n".repeat(2600);
        assert!(side_by_side(&long, "x").is_none());
    }
}
