use super::*;

const MATRIX: &str = "# Phase\n\nLead.\n\n| ID | Requirement | Mode | Evidence | Status |\n| --- | --- | --- | --- | --- |\n| P01-A01 | keep the note | Automated | `cargo test` | NOT TESTED |\n\n| Other | Status |\n| --- | --- |\n| x | NOT TESTED |\n";
const ROW: &str = "`cargo test` | NOT TESTED |";

fn projected(document: &str) -> String {
    definition(document).unwrap_or_else(|| document.to_owned())
}

fn with_status(status: &str) -> String {
    MATRIX.replace(ROW, &format!("`cargo test` | {status} |"))
}

#[test]
fn a_status_and_its_report_link_are_not_part_of_the_definition() {
    for status in [
        "AUTOMATED PASS",
        "BLOCKED",
        "USER 豁免",
        "MANUAL PASS [2026-12-25](../report/2026-12-25-run.md)",
        "AGENT PASS [a](../report/a.md#x) [b](../report/b.md)",
    ] {
        assert_eq!(
            projected(&with_status(status)),
            projected(MATRIX),
            "{status}"
        );
    }
    let crlf = MATRIX.replace('\n', "\r\n");
    let changed = crlf.replacen("NOT TESTED", "BLOCKED", 1);
    assert_ne!(changed, crlf);
    assert_eq!(projected(&changed), projected(&crlf));
}

#[test]
fn everything_else_is_part_of_the_definition() {
    let changes = [
        ("P01-A01", "P01-A02"),
        ("keep the note", "keep a note"),
        ("| Automated |", "| Manual |"),
        ("`cargo test`", "`cargo test -p x`"),
        ("Lead.", "Lead: a pass needs two runs."),
        ("| x | NOT TESTED |", "| x | BLOCKED |"),
        // A definition and its status changing together.
        (
            "keep the note | Automated | `cargo test` | NOT TESTED",
            "lose the note | Automated | `cargo test` | AUTOMATED PASS",
        ),
    ];
    let statuses = [
        "PASS",
        "NOT TESTED, except Windows",
        "NOT TESTED [x](../plan/a.md)",
        "NOT TESTED [x](../report/../plan/a.md)",
        "NOT TESTED [only on Windows, after two cold boots of the machine](../report/a.md)",
        "\0",
    ];
    let documents = changes
        .into_iter()
        .map(|(from, to)| MATRIX.replace(from, to))
        .chain(statuses.into_iter().map(with_status));
    for changed in documents {
        assert_ne!(changed, MATRIX);
        assert_ne!(projected(&changed), projected(MATRIX), "{changed}");
    }
}

/// A table without a `Status` column, and a document the reader refuses, count as written.
#[test]
fn only_rows_the_reader_accepts_under_a_status_header_are_projected() {
    let other = MATRIX.replace("| Evidence | Status |", "| Status | Evidence |");
    assert_eq!(projected(&other), other);
    let broken = MATRIX.replace("\n\n| Other", "\ntext\n\n| Other");
    assert_eq!(definition(&broken), None);
}

/// Review S3: a row may leave out its closing pipe or keep blanks after it; its status is left
/// out all the same, and every other byte of the row still counts.
#[test]
fn a_status_is_left_out_of_rows_without_a_closing_pipe() {
    let document =
        |row: &str| format!("| ID | Evidence | Status |\n|---|---|---|\n{row}\n\nprose\n");
    let projected = |row: &str| definition(&document(row)).unwrap_or_else(|| panic!("{row:?}"));
    for (before, after) in [
        ("| P16-W01 | e | NOT TESTED", "| P16-W01 | e | BLOCKED"),
        ("| P16-W01 | e | NOT TESTED  ", "| P16-W01 | e | BLOCKED  "),
        (
            "| P16-W01 | e | NOT TESTED |  ",
            "| P16-W01 | e | BLOCKED |  ",
        ),
        ("| P16-W01 | e |NOT TESTED\r", "| P16-W01 | e |BLOCKED\r"),
        // Blanks pasted with a status: the reader trims these too.
        (
            "| P16-W01 | e |\u{a0}NOT TESTED\u{3000}|",
            "| P16-W01 | e | BLOCKED |",
        ),
    ] {
        assert_eq!(projected(before), projected(after), "{before:?}");
        let other = after.replacen("| e |", "| f |", 1);
        assert_ne!(projected(before), projected(&other), "{other:?}");
    }
    // The canonical row projects to the bytes the pinned digests were taken over.
    assert_eq!(
        projected("| P16-W01 | e | NOT TESTED |"),
        document("| P16-W01 | e |\0|")
    );
}
