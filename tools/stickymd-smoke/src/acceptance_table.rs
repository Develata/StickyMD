//! The acceptance matrices: the restricted table syntax every reader shares, and which part of a
//! row is its recorded result. The governance checks read rows through it, and the module
//! fingerprints hash a matrix as `definition` projects it: everything but the status cells.
//! plan_ref: docs/plan/11_testing_and_release.md#module-success-ledger

use std::path::Path;

/// The states a status cell can hold. Any other text is not a status: it is hashed as written
/// and refused by governance.
const STATUS_VALUES: [&str; 6] = [
    "AUTOMATED PASS",
    "AGENT PASS",
    "MANUAL PASS",
    "NOT TESTED",
    "BLOCKED",
    "USER 豁免",
];
/// The longest link text a status cell may carry: a date or a short name, not a sentence that
/// could restate the requirement.
const LINK_TEXT_LIMIT: usize = 40;

/// The state of a status cell: the cell without the links to `docs/report/` that may follow the
/// state. A cell of any other form is returned whole, so no reader takes it for a state.
pub(crate) fn status_token(cell: &str) -> &str {
    STATUS_VALUES
        .into_iter()
        .find(|value| cell.strip_prefix(value).is_some_and(are_report_links))
        .unwrap_or(cell)
}

/// Whether a status cell carries a link to a report after its state.
pub(crate) fn has_report_link(cell: &str) -> bool {
    status_token(cell).len() < cell.len()
}

/// Whether `rest` is empty or ` [text](../report/<name>.md[#anchor])` repeated.
fn are_report_links(mut rest: &str) -> bool {
    while !rest.is_empty() {
        let Some((text, after)) = rest.strip_prefix(" [").and_then(|r| r.split_once("](")) else {
            return false;
        };
        let Some((target, after)) = after.split_once(')') else {
            return false;
        };
        let file = target
            .strip_prefix("../report/")
            .map(|name| name.split_once('#').map_or(name, |(file, _)| file));
        if text.is_empty()
            || text.chars().count() > LINK_TEXT_LIMIT
            || text.contains(['[', ']'])
            || target.contains(char::is_whitespace)
            || !file.is_some_and(|file| file.ends_with(".md") && !file.contains('/'))
        {
            return false;
        }
        rest = after;
    }
    true
}

/// What a matrix document defines: its bytes with the status cell of every matrix row replaced,
/// when the cell holds a status. Prose, other tables, every other cell and a status cell of any
/// other form stay as written, so a row whose definition and status change together still
/// differs. `None` when the document is not in the restricted syntax: it then counts whole.
pub(crate) fn definition(content: &str) -> Option<String> {
    let rows = trace_rows(content, Path::new("acceptance matrix")).ok()?;
    let mut projected = String::with_capacity(content.len());
    let mut kept = 0;
    for row in rows.iter().filter(|row| row.status_column) {
        let Some(cell) = row.cells.last() else {
            continue;
        };
        if !STATUS_VALUES.contains(&status_token(cell)) {
            continue;
        }
        // The reader's cells are slices of `content`; the blanks around the last one go with it,
        // up to its pipes or the end of its line, closing pipe or not.
        let blank = |byte: &u8| matches!(byte, b' ' | b'\t');
        let at = cell.as_ptr() as usize - content.as_ptr() as usize;
        let bytes = content.as_bytes();
        let start = at - bytes[..at].iter().rev().take_while(|b| blank(b)).count();
        let end = at + cell.len();
        let end = end + bytes[end..].iter().take_while(|b| blank(b)).count();
        // A NUL cell is not a status, so a document that writes one does not collide.
        projected.push_str(&content[kept..start]);
        projected.push('\0');
        kept = end;
    }
    projected.push_str(&content[kept..]);
    Some(projected)
}

/// Whether `cell` is a bare row ID such as `P08-D001`, `P11B-A06`, `UX10-01` or `REL-CLI-01`:
/// hyphen-separated segments of uppercase letters and digits, starting with a letter, whose
/// last segment is optional uppercase letters followed by digits.
pub(crate) fn is_trace_id(cell: &str) -> bool {
    let segments = cell.split('-').collect::<Vec<_>>();
    let Some((last, leading)) = segments.split_last() else {
        return false;
    };
    let digits = last.trim_start_matches(|c: char| c.is_ascii_uppercase());
    !leading.is_empty()
        && cell.starts_with(|c: char| c.is_ascii_uppercase())
        && leading.iter().all(|segment| {
            !segment.is_empty()
                && segment
                    .bytes()
                    .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
        })
        && !digits.is_empty()
        && digits.bytes().all(|b| b.is_ascii_digit())
}

/// Where a line sits relative to the table blocks of a phase matrix document.
#[derive(Clone, Copy, PartialEq)]
enum MatrixTable {
    Outside,
    /// After a `| ID | … |` header of this many columns, before its delimiter row.
    Header(usize),
    /// The data rows of a matrix table with this many columns.
    Data(usize),
    /// Any other table.
    Other,
}

/// One row whose first cell is a row ID, in the canonical form.
pub(crate) struct TraceRow<'a> {
    pub(crate) line: usize,
    pub(crate) id: &'a str,
    pub(crate) cells: Vec<&'a str>,
    /// Whether the row is a data row of a matrix table (an `ID` header).
    pub(crate) in_matrix: bool,
    /// Whether that table's last column is headed `Status`.
    status_column: bool,
}

/// The cells of a table line: one optional outer pipe on each side, split on the rest.
fn table_cells(line: &str) -> Vec<&str> {
    let line = line.trim();
    let line = line.strip_prefix('|').unwrap_or(line);
    let line = line.strip_suffix('|').unwrap_or(line);
    line.split('|').map(str::trim).collect()
}

/// `cell` without HTML tags and the inline markers `*`, `_` and `` ` ``, to recognise a row ID
/// or an `ID` header however it is decorated.
fn undecorated(cell: &str) -> String {
    let mut text = String::with_capacity(cell.len());
    let mut in_tag = false;
    for c in cell.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            '*' | '_' | '`' => {}
            _ if !in_tag => text.push(c),
            _ => {}
        }
    }
    text.trim().to_owned()
}

/// Whether `line` is a table delimiter row such as `| --- | :---: |` with `width` columns.
fn is_delimiter(line: &str, width: usize) -> bool {
    let cells = table_cells(line);
    cells.len() == width
        && cells
            .iter()
            .all(|cell| cell.contains('-') && cell.bytes().all(|b| b == b'-' || b == b':'))
}

/// The ID rows of `content` under the restricted matrix syntax every governance check reads.
///
/// A table starts at a line beginning with `|` (or a header whose first cell reads `ID`) and
/// must end at a blank line: GFM would take a following text line as one more row. A matrix
/// table is `| ID | … |`, then a delimiter row of the same width, then data rows of that width,
/// each exactly `| <row ID> | …` — no indentation, one space after the pipe, a bare ID, no
/// escaped pipes — and no second header. Anywhere else a line whose first cell names a row ID,
/// bare or decorated with HTML tags, `*`, `_` or backticks, must use the same form; other
/// inline syntax (links, entities) is not recognised. Frozen IDs, mode/status rows and the registry
/// comparison all read these rows. The syntax is deliberately narrow; documents whose rows
/// must be complete (phase-08, plan 09 and phase-12 for the manual mapping) are also bound by
/// digest, so this reader is not their only guard.
pub(crate) fn trace_rows<'a>(content: &'a str, path: &Path) -> Result<Vec<TraceRow<'a>>, String> {
    let mut rows = Vec::new();
    let mut table = MatrixTable::Outside;
    let mut status_column = false;
    let mut last = 0;
    for (index, line) in content.lines().enumerate() {
        last = index + 1;
        let refuse = |problem: &str| Err(format!("{}:{} {problem}", path.display(), index + 1));
        let cells = table_cells(line);
        let bare = undecorated(cells.first().copied().unwrap_or(""));
        let header = line.contains('|') && bare == "ID";
        if !line.trim_start().starts_with('|') && !header {
            match table {
                MatrixTable::Header(_) => return refuse("a matrix header has no delimiter row"),
                MatrixTable::Outside => {}
                _ if !line.trim().is_empty() => {
                    return refuse("a table must end with a blank line");
                }
                _ => {}
            }
            table = MatrixTable::Outside;
            if line.contains('|') && is_trace_id(&bare) {
                return refuse("a matrix row must start with `| `");
            }
            continue;
        }
        let id = line
            .strip_prefix("| ")
            .and_then(|rest| rest.split_once(" |"))
            .map(|(id, _)| id)
            .filter(|id| is_trace_id(id));
        table = match table {
            MatrixTable::Outside if header => {
                if !line.starts_with("| ID |") {
                    return refuse("a matrix header must start with `| ID |`");
                }
                status_column = cells.last() == Some(&"Status");
                MatrixTable::Header(cells.len())
            }
            MatrixTable::Outside => MatrixTable::Other,
            MatrixTable::Header(width) if is_delimiter(line, width) => MatrixTable::Data(width),
            MatrixTable::Header(_) => {
                return refuse("a matrix header must be followed by a delimiter of its width");
            }
            MatrixTable::Data(_) if id.is_none() => {
                return refuse("a matrix data row must be `| <row ID> | …` with a bare row ID");
            }
            MatrixTable::Data(width) if cells.len() != width => {
                return refuse("a matrix data row must have its header's width");
            }
            state => state,
        };
        if id.is_none() && is_trace_id(&bare) {
            return refuse("a matrix row must be `| <row ID> | …` with a bare row ID");
        }
        let Some(id) = id else {
            continue;
        };
        if line.contains("\\|") {
            return refuse("escaped pipes are not supported in matrix rows");
        }
        rows.push(TraceRow {
            line: index + 1,
            id,
            cells,
            in_matrix: matches!(table, MatrixTable::Data(_)),
            status_column: status_column && matches!(table, MatrixTable::Data(_)),
        });
    }
    if matches!(table, MatrixTable::Header(_)) {
        return Err(format!(
            "{}:{last} a matrix header has no delimiter row",
            path.display()
        ));
    }
    Ok(rows)
}

#[cfg(test)]
mod tests;
