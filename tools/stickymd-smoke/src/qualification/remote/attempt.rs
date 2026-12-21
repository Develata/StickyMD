//! Bind the Windows release artifact to the latest successful attempt at registration.
//! plan_ref: docs/plan/11_testing_and_release.md#platform-artifact-reuse

use std::path::Path;

use crate::{
    qualification::receipt,
    release::json::{self, Value},
};

pub(super) fn query_release_artifact(
    root: &Path,
    run_id: u64,
    attempt: u64,
) -> Result<u64, String> {
    let endpoint = format!("repos/{{owner}}/{{repo}}/actions/runs/{run_id}");
    let query = |args: &[&str]| {
        String::from_utf8(super::artifact::gh(root, args)?)
            .map_err(|error| format!("gh output is not UTF-8: {error}"))
    };
    let started = query(&[
        "api",
        &format!("{endpoint}/attempts/{attempt}"),
        "--jq",
        ".run_started_at",
    ])?;
    let pages = query(&[
        "api",
        "--paginate",
        "--slurp",
        &format!("{endpoint}/artifacts"),
    ])?;
    // Check after the artifact listing in case a rerun began while the pages were read.
    let latest = query(&[
        "run",
        "view",
        &run_id.to_string(),
        "--json",
        "attempt",
        "--jq",
        ".attempt",
    ])?;
    select_release_artifact(attempt, &latest, &started, &pages)
}

fn select_release_artifact(
    attempt: u64,
    latest: &str,
    started: &str,
    pages: &str,
) -> Result<u64, String> {
    let latest = latest
        .trim()
        .parse::<u64>()
        .map_err(|error| format!("workflow run attempt is invalid: {error}"))?;
    if attempt == 0 || latest != attempt {
        return Err(format!(
            "attempt {attempt} is not the run's latest ({latest})"
        ));
    }
    let started = github_time(started.trim())?;
    let document = json::parse(pages)?;
    let mut selected = None;
    for page in document.array()? {
        for artifact in page.field("artifacts")?.array()? {
            if artifact.field("name")?.string()? != receipt::RELEASE_ARTIFACT_NAME {
                continue;
            }
            match artifact.field("expired")? {
                Value::Bool(true) => continue,
                Value::Bool(false) => {}
                _ => return Err("workflow artifact expiration is invalid".to_owned()),
            }
            if github_time(artifact.field("created_at")?.string()?)? < started {
                continue;
            }
            let id = artifact.field("id")?.unsigned()?;
            if id == 0 {
                return Err("workflow artifact id is zero".to_owned());
            }
            if selected.replace(id).is_some() {
                return Err("more than one unexpired release artifact was created since the attempt started".to_owned());
            }
        }
    }
    selected.ok_or_else(|| {
        "no unexpired release artifact was created since the attempt started; rerun all jobs"
            .to_owned()
    })
}

/// GitHub emits UTC timestamps at whole-second precision. Their fixed-width form sorts by time.
fn github_time(value: &str) -> Result<&str, String> {
    let invalid = || format!("invalid GitHub timestamp {value:?}");
    let format = b"0000-00-00T00:00:00Z";
    if value.len() != format.len()
        || !value.bytes().zip(format).all(|(byte, &mask)| {
            if mask == b'0' {
                byte.is_ascii_digit()
            } else {
                byte == mask
            }
        })
    {
        return Err(invalid());
    }
    let number = |start: usize, end: usize| value[start..end].parse::<u16>().map_err(|_| invalid());
    let year = number(0, 4)?;
    let days = match number(5, 7)? {
        4 | 6 | 9 | 11 => 30,
        2 if year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400)) => {
            29
        }
        2 => 28,
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        _ => return Err(invalid()),
    };
    if year == 0
        || !(1..=days).contains(&number(8, 10)?)
        || number(11, 13)? > 23
        || number(14, 16)? > 59
        || number(17, 19)? > 59
    {
        return Err(invalid());
    }
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: &str = "2026-11-02T12:41:07Z";
    const OLD: &str = "2026-11-02T12:40:00Z";
    const NEW: &str = "2026-11-02T12:42:00Z";

    fn artifact(id: u64, created: &str, expired: bool) -> String {
        format!(
            r#"{{"id":{id},"name":"{}","created_at":"{created}","expired":{expired}}}"#,
            receipt::RELEASE_ARTIFACT_NAME
        )
    }

    fn page(artifacts: &[String]) -> String {
        format!(r#"{{"artifacts":[{}]}}"#, artifacts.join(","))
    }

    #[test]
    fn retry_table_and_deleting_the_verified_artifact() {
        let old = artifact(101, OLD, false);
        let new = artifact(202, NEW, false);
        for (attempt, started, artifacts, expected) in [
            (1, "2026-11-02T12:38:44Z", vec![new.clone()], None),
            (1, "2026-11-02T12:38:44Z", vec![old.clone()], None),
            (2, START, vec![old.clone(), new.clone()], Some(202)),
            (2, START, vec![old.clone()], None),
            (2, START, vec![new.clone()], Some(202)),
        ] {
            let pages = format!("[{}]", page(&artifacts));
            assert_eq!(
                select_release_artifact(attempt, "2\n", started, &pages).ok(),
                expected
            );
        }

        let both = format!("[{}]", page(&[old.clone(), new]));
        assert_eq!(select_release_artifact(2, "2", START, &both), Ok(202));
        let after_deletion = format!("[{}]", page(&[old]));
        assert!(
            select_release_artifact(2, "2", START, &after_deletion)
                .unwrap_err()
                .contains("no unexpired")
        );
    }

    #[test]
    fn exactly_one_match_across_all_pages_with_inclusive_start() {
        let first = page(&vec![artifact(101, OLD, false); 30]);
        let second = page(&[artifact(202, START, false), artifact(203, NEW, true)]);
        let pages = format!("[{first},{second}]");
        assert_eq!(select_release_artifact(2, "2", START, &pages), Ok(202));
        let third = page(&[artifact(204, NEW, false)]);
        let pages = format!("[{first},{second},{third}]");
        assert!(
            select_release_artifact(2, "2", START, &pages)
                .unwrap_err()
                .contains("more than one")
        );
    }

    #[test]
    fn attempt_and_artifact_metadata_must_be_valid() {
        let release = artifact(490, "2026-12-20T18:52:50Z", false);
        let pages = format!("[{}]", page(&[release]));
        let started = "2026-12-20T18:26:44Z";
        assert_eq!(select_release_artifact(1, "1", started, &pages), Ok(490));
        for latest in ["", "null", "1\n2"] {
            assert!(select_release_artifact(1, latest, started, &pages).is_err());
        }
        for time in [
            "",
            "null",
            "2026-02-29T12:41:07Z",
            "2026-11-02T24:00:00Z",
            "2026-11-02T12:41:07+00:00",
        ] {
            assert!(
                select_release_artifact(1, "1", time, &pages).is_err(),
                "{time:?}"
            );
            let pages = format!("[{}]", page(&[artifact(1, time, false)]));
            assert!(
                select_release_artifact(1, "1", started, &pages).is_err(),
                "{time:?}"
            );
        }
        let zero = format!("[{}]", page(&[artifact(0, NEW, false)]));
        assert!(select_release_artifact(2, "2", START, &zero).is_err());
    }
}
