//! Headless tests of the ledger records, the reuse rule and the parser; no file is written.
//! plan_ref: docs/plan/11_testing_and_release.md#phase-16-macos-host
use super::{
    decide::{Rows, check_system, matrix_rows, plan},
    options::{Command, parse},
    record::{Built, Identity, Record, Revoked, consistent_with, from_evidence, read_all},
};

fn hex(c: char) -> String {
    std::iter::repeat_n(c, 64).collect()
}
fn identity() -> Identity {
    Identity {
        inputs: Some(hex('1')),
        driver: hex('d'),
        driver_inputs: Some(hex('d')),
        image: "sha256:eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee".into(),
        system: "ProductName: macOS ProductVersion: 27.2 BuildVersion: 26B123".into(),
    }
}
fn built() -> Built {
    Built {
        executable: hex('a'),
        bundle: hex('b'),
    }
}
fn automated(row: &str, verdict: &str, identity: Identity) -> Record {
    run(row, verdict, identity, 'e')
}
/// A record from the evidence whose digest is `digest` repeated.
fn run(row: &str, verdict: &str, identity: Identity, digest: char) -> Record {
    Record::Automated {
        row: row.into(),
        verdict: verdict.into(),
        identity,
        built: built(),
        evidence: format!("/runs/{row}-{digest}.json"),
        evidence_sha256: hex(digest),
        run_unix: None,
        batch: None,
        zip: None,
        recorded_unix: 1,
    }
}
fn in_batch(mut record: Record, name: &str) -> Record {
    match &mut record {
        Record::Automated { batch, .. } | Record::Manual { batch, .. } => {
            *batch = Some(name.into());
        }
        Record::Release(release) => release.batch = Some(name.into()),
        Record::Revocation { .. } => unreachable!("a revocation has no batch"),
    }
    record
}
fn manual(row: &str, inputs: Option<String>) -> Record {
    Record::Manual {
        row: row.into(),
        inputs,
        app_executable: hex('a'),
        environment: "USER desktop, recorded on macOS 27.2".into(),
        quote: "都没什么问题".into(),
        batch: None,
        recorded_unix: 2,
    }
}
fn revoke(row: &str, revoked: Revoked) -> Record {
    Record::Revocation {
        row: row.into(),
        revoked,
        quote: "看录像发现不对".into(),
        recorded_unix: 3,
    }
}
fn strings(rows: &[&str]) -> Vec<String> {
    rows.iter().map(|r| (*r).to_owned()).collect()
}

#[test]
fn only_a_pass_under_the_same_identity_is_reused() {
    let changed = |f: fn(&mut Identity)| {
        let mut i = identity();
        f(&mut i);
        i
    };
    let records = [
        automated("W02", "PASS", identity()),
        automated("W03", "FAIL", identity()),
        automated("W04", "NOT_TESTED", identity()),
        automated(
            "W07",
            "PASS",
            changed(|i| {
                i.driver = hex('f');
                i.driver_inputs = Some(hex('f'));
            }),
        ),
        automated("W08", "PASS", changed(|i| i.image = "sha256:other".into())),
        automated("W09", "PASS", changed(|i| i.inputs = Some(hex('2')))),
        automated("W11", "PASS", changed(|i| i.system = "macOS 27.3".into())),
    ];
    let rows = ["W02", "W03", "W04", "W07", "W08", "W09", "W11", "K02"];
    let result = plan(&records, &rows, &[], &identity(), &built(), None);
    assert_eq!(result.reused.len(), 1);
    assert_eq!(result.reused[0].row, "W02");
    assert_eq!(
        result.run,
        ["W03", "W04", "W07", "W08", "W09", "W11", "K02"]
    );
    assert!(result.rerun.is_empty(), "no PASS was set aside");
}

/// The anchor is the product inputs, not the bytes (plan 11 #phase-16-macos-host): a PASS for
/// other bytes built from the same inputs is reused and reported for audit; a record or an app
/// without inputs reuses nothing.
#[test]
fn the_same_inputs_reuse_a_pass_for_other_bytes_and_no_inputs_reuse_nothing() {
    let mut other_bytes = automated("W02", "PASS", identity());
    if let Record::Automated { built, .. } = &mut other_bytes {
        built.executable = hex('9');
    }
    let legacy = Identity {
        inputs: None,
        ..identity()
    };
    let records = [other_bytes, automated("W03", "PASS", legacy.clone())];
    let result = plan(&records, &["W02", "W03"], &[], &identity(), &built(), None);
    assert_eq!(result.reused.len(), 1);
    assert!(result.reused[0].other_bytes);
    assert_eq!(result.run, ["W03"]);
    let result = plan(
        &records,
        &["W02", "W03"],
        &strings(&["W06"]),
        &legacy,
        &built(),
        None,
    );
    assert!(result.reused.is_empty());
    assert_eq!(result.unconfirmed, ["W06"]);
}

/// One row of a `mac-resources` run whose evidence digest is `digest` repeated, as the importer
/// writes it: with the run's start, at the evidence path both rows share.
fn resource(row: &str, verdict: &str, identity: Identity, digest: char) -> Record {
    let mut record = run(row, verdict, identity, digest);
    if let Record::Automated {
        run_unix, evidence, ..
    } = &mut record
    {
        *run_unix = Some(1_795_018_746);
        *evidence = format!("/runs/resources-{digest}.json");
    }
    record
}

fn started(row: &str, digest: char, run_unix: Option<u64>, verdict: &str) -> Record {
    let mut record = run(row, verdict, identity(), digest);
    if let Record::Automated {
        run_unix: start, ..
    } = &mut record
    {
        *start = run_unix;
    }
    record
}

/// Any FAIL or NOT_TESTED of the row under the identity, before or after the PASS, stops its
/// reuse with the reason: wall-clock starts cannot prove the order, so it is not relied on. A
/// failure under another identity changes nothing.
#[test]
fn any_non_pass_under_the_identity_stops_reuse_whatever_the_order() {
    for later in ["FAIL", "NOT_TESTED"] {
        let records = [
            run("W02", "PASS", identity(), 'e'),
            run("W02", later, identity(), 'f'),
        ];
        let result = plan(&records, &["W02"], &[], &identity(), &built(), None);
        assert!(result.reused.is_empty(), "{later}");
        assert_eq!(result.run, ["W02"]);
        assert_eq!(result.rerun.len(), 1);
    }
    let records = [
        started("W02", 'f', Some(200), "FAIL"),
        started("W02", 'e', Some(100), "PASS"),
    ];
    let result = plan(&records, &["W02"], &[], &identity(), &built(), None);
    assert!(
        result.reused.is_empty(),
        "a PASS imported after a later failure is not reused"
    );
    assert_eq!(result.rerun.len(), 1);
    let mut other = identity();
    other.driver = hex('f');
    other.driver_inputs = Some(hex('f'));
    let records = [
        run("W02", "PASS", identity(), 'e'),
        run("W02", "FAIL", other, 'f'),
    ];
    let result = plan(&records, &["W02"], &[], &identity(), &built(), None);
    assert_eq!(result.reused.len(), 1);
}

/// A driver stands for another by what it was built from, not by its bytes; one with no record
/// of that never lends a PASS, and its FAIL, NOT_TESTED or revoked PASS still stops the reuse.
#[test]
fn a_driver_is_matched_by_what_it_was_built_from() {
    let rebuilt = Identity {
        driver: hex('f'),
        ..identity()
    };
    let unrecorded = Identity {
        driver_inputs: None,
        ..identity()
    };
    let reused = |records: &[Record], current: &Identity| {
        plan(records, &["W02"], &[], current, &built(), None)
            .reused
            .len()
    };
    let pass = run("W02", "PASS", identity(), 'c');
    assert_eq!(reused(std::slice::from_ref(&pass), &rebuilt), 1);
    assert_eq!(reused(std::slice::from_ref(&pass), &unrecorded), 0);
    let lent = run("W02", "PASS", unrecorded.clone(), 'c');
    assert_eq!(reused(std::slice::from_ref(&lent), &identity()), 0);
    assert_eq!(reused(std::slice::from_ref(&lent), &unrecorded), 0);
    for spoiler in [
        vec![run("W02", "FAIL", unrecorded.clone(), 'e')],
        vec![run("W02", "NOT_TESTED", unrecorded.clone(), 'e')],
        vec![
            run("W02", "PASS", unrecorded.clone(), 'e'),
            revoke("W02", Revoked::Evidence(hex('e'))),
        ],
        vec![run("W02", "FAIL", rebuilt.clone(), 'e')],
    ] {
        let mut records = vec![pass.clone()];
        records.extend(spoiler);
        assert_eq!(reused(&records, &identity()), 0, "{records:?}");
    }
    // The line keeps the inputs, and a line without them reads as a record with none.
    let lines = format!(
        "{}\n{}\n",
        pass.line(),
        lent.line().replace(&hex('c'), &hex('e'))
    );
    let read = read_all(&lines).unwrap();
    assert_eq!(read[0], pass);
    assert!(matches!(
        &read[1],
        Record::Automated { identity, .. } if identity.driver_inputs.is_none()
    ));
}

/// A revoked latest PASS is not reused and an older PASS is not fallen back to. Nothing recorded
/// later restores reuse under that identity: neither the same run re-imported with other bytes
/// nor an older run imported after the revocation can be told apart from a real rerun.
#[test]
fn a_revocation_stops_reuse_of_its_row_for_the_identity() {
    let records = [
        run("W02", "PASS", identity(), 'c'),
        run("W02", "PASS", identity(), 'e'),
        revoke("W02", Revoked::Evidence(hex('e'))),
    ];
    let result = plan(&records, &["W02"], &[], &identity(), &built(), None);
    assert!(result.reused.is_empty(), "no fallback to the older PASS");
    assert_eq!(result.rerun.len(), 1);
    let later = [
        run("W02", "PASS", identity(), 'e'),
        revoke("W02", Revoked::Evidence(hex('e'))),
        run("W02", "PASS", identity(), 'f'),
    ];
    let result = plan(&later, &["W02"], &[], &identity(), &built(), None);
    assert!(
        result.reused.is_empty(),
        "a PASS recorded after the revocation"
    );
    assert!(result.rerun[0].1.contains("revoked"));
    // A new identity starts clean.
    let other = Identity {
        driver: hex('9'),
        driver_inputs: Some(hex('9')),
        ..identity()
    };
    let result = plan(&later, &["W02"], &[], &other, &built(), None);
    assert!(result.reused.is_empty() && result.rerun.is_empty());
    let moved = [
        run("W02", "PASS", identity(), 'e'),
        revoke("W02", Revoked::Evidence(hex('e'))),
        run("W02", "PASS", other.clone(), 'f'),
    ];
    let result = plan(&moved, &["W02"], &[], &other, &built(), None);
    assert_eq!(result.reused[0].evidence_sha256, hex('f'));
    // For a never-reused row the revocation holds in its batch; a new batch is clean.
    let batched = [
        in_batch(run("R03", "PASS", identity(), 'e'), "b1"),
        revoke("R03", Revoked::Evidence(hex('e'))),
        in_batch(run("R03", "PASS", identity(), 'f'), "b1"),
        in_batch(run("R03", "PASS", identity(), 'c'), "b2"),
    ];
    let b1 = plan(&batched, &["R03"], &[], &identity(), &built(), Some("b1"));
    assert!(b1.reused.is_empty() && b1.rerun[0].1.contains("revoked"));
    let b2 = plan(&batched, &["R03"], &[], &identity(), &built(), Some("b2"));
    assert_eq!(b2.reused[0].evidence_sha256, hex('c'));
    // A revocation of another row or digest changes nothing.
    let records = [
        run("W02", "PASS", identity(), 'e'),
        run("W03", "PASS", identity(), 'e'),
        revoke("W03", Revoked::Evidence(hex('e'))),
    ];
    let result = plan(&records, &["W02"], &[], &identity(), &built(), None);
    assert_eq!(result.reused.len(), 1);
}

/// The never-reused rows count only results of the batch being planned: none without a batch, a
/// retry within the batch, and nothing from another batch under the same identity.
#[test]
fn the_never_reused_rows_count_only_their_batch() {
    let records = [
        in_batch(run("R03", "PASS", identity(), 'e'), "b1"),
        in_batch(manual("I02", Some(hex('1'))), "b1"),
    ];
    let manual_rows = strings(&["I02"]);
    let none = plan(
        &records,
        &["R03"],
        &manual_rows,
        &identity(),
        &built(),
        None,
    );
    assert!(none.reused.is_empty() && none.confirmed.is_empty());
    assert_eq!(none.rerun.len(), 1, "the plan says why without a batch");
    let same = plan(
        &records,
        &["R03"],
        &manual_rows,
        &identity(),
        &built(),
        Some("b1"),
    );
    assert_eq!(same.reused.len(), 1);
    assert_eq!(same.confirmed.len(), 1);
    let next = plan(
        &records,
        &["R03"],
        &manual_rows,
        &identity(),
        &built(),
        Some("b2"),
    );
    assert!(next.reused.is_empty() && next.confirmed.is_empty());
    assert!(next.rerun.is_empty(), "nothing of b2 exists yet");
    // An unbatched record of a never-reused row counts for no batch.
    let unbatched = [run("I03", "PASS", identity(), 'e')];
    let result = plan(&unbatched, &["I03"], &[], &identity(), &built(), Some("b1"));
    assert!(result.reused.is_empty());
    // Other rows ignore the batch.
    let other = [run("W02", "PASS", identity(), 'e')];
    let result = plan(&other, &["W02"], &[], &identity(), &built(), Some("b9"));
    assert_eq!(result.reused.len(), 1);
}

/// A revocation withdraws the receipts recorded before it; a receipt recorded after it holds.
#[test]
fn a_revocation_withdraws_earlier_receipts_only() {
    let rows = strings(&["W06"]);
    let withdrawn = [
        manual("W06", Some(hex('1'))),
        revoke("W06", Revoked::Inputs(hex('1'))),
    ];
    let result = plan(&withdrawn, &[], &rows, &identity(), &built(), None);
    assert_eq!(result.unconfirmed, ["W06"]);
    let renewed = [
        manual("W06", Some(hex('1'))),
        revoke("W06", Revoked::Inputs(hex('1'))),
        manual("W06", Some(hex('1'))),
    ];
    let result = plan(&renewed, &[], &rows, &identity(), &built(), None);
    assert_eq!(result.confirmed.len(), 1);
}

#[test]
fn a_user_receipt_holds_only_for_its_inputs() {
    let records = [
        manual("W06", Some(hex('1'))),
        manual("W11", Some(hex('2'))),
        manual("W12", None),
    ];
    let result = plan(
        &records,
        &[],
        &strings(&["W06", "W11", "W12"]),
        &identity(),
        &built(),
        None,
    );
    assert_eq!(result.confirmed.len(), 1);
    assert_eq!(result.confirmed[0].0, "W06");
    assert_eq!(result.unconfirmed, ["W11", "W12"]);
}

#[test]
fn records_survive_a_round_trip_and_bad_lines_reject_the_ledger() {
    let mut quoted = manual("W06", Some(hex('1')));
    if let Record::Manual { quote, .. } = &mut quoted {
        *quote = "引号\"、反斜杠\\、换行\n与制表\t都要保留 ✓".into();
    }
    let mut timed = run("W03", "PASS", identity(), 'c');
    if let Record::Automated { run_unix, .. } = &mut timed {
        *run_unix = Some(1_795_018_746);
    }
    let records = vec![
        automated("W02", "PASS", identity()),
        timed,
        // A batch is written only beside the run's start (M5 gate review C6).
        in_batch(started("R03", 'f', Some(5), "FAIL"), "batch-1"),
        quoted,
        in_batch(manual("I02", Some(hex('1'))), "batch-1"),
        manual("W11", None),
        revoke("W02", Revoked::Evidence(hex('e'))),
        revoke("W06", Revoked::Inputs(hex('1'))),
    ];
    let text: String = records.iter().map(|r| r.line() + "\n").collect();
    assert_eq!(read_all(&text).unwrap(), records);
    let bad = |line: String| read_all(&format!("{text}{line}\n")).is_err();
    assert!(bad("{\"kind\":\"other\"}".into()));
    assert!(bad("not json".into()));
    assert!(bad(run("W09", "BANANA", identity(), '7').line()));
    // A digest in capitals is read, lowercased; the ledger's bytes stay as written.
    let mut upper = identity();
    upper.driver = hex('D');
    let line = run("W09", "PASS", upper, '7').line();
    let read = read_all(&format!("{text}{line}\n")).unwrap();
    assert!(matches!(
        read.last(),
        Some(Record::Automated { identity, .. }) if identity.driver == hex('d')
    ));
    assert!(bad(manual("W06", Some("not-a-hash".into())).line()));
    assert!(
        bad(in_batch(run("W09", "PASS", identity(), '7'), "no spaces").line()),
        "a batch name is a plain token"
    );
    assert!(
        bad(manual("W06", Some(hex('1')))
            .line()
            .replace("MANUAL PASS", "PASS")),
        "a manual record must say MANUAL PASS"
    );
    // The same evidence twice for a row is a replay; another row of it is fine.
    assert!(bad(automated("W02", "PASS", identity()).line()));
    assert!(!bad(automated("W04", "PASS", identity()).line()));
    // A revocation names a result recorded before it, exactly one target, and the USER's words.
    assert!(bad(revoke("W07", Revoked::Evidence(hex('e'))).line()));
    assert!(
        bad(revoke("R03", Revoked::Evidence(hex('f'))).line()),
        "only a PASS"
    );
    assert!(bad(revoke("W06", Revoked::Inputs(hex('2'))).line()));
    let both = revoke("W02", Revoked::Evidence(hex('e'))).line().replace(
        ",\"quote\"",
        &format!(",\"app_inputs\":\"{}\",\"quote\"", hex('1')),
    );
    assert!(bad(both), "a revocation names one target");
    let mut silent = revoke("W02", Revoked::Evidence(hex('e')));
    if let Record::Revocation { quote, .. } = &mut silent {
        *quote = " ".into();
    }
    assert!(bad(silent.line()), "a revocation carries the USER's words");
    // JSON Lines: no byte-order mark, no blank line; a final newline is fine.
    assert!(read_all(&format!("\u{feff}{text}")).is_err());
    assert!(
        read_all(&text.replacen('\n', "\n\u{feff}", 1)).is_err(),
        "nor on a later line"
    );
    assert!(read_all(&text.replacen('\n', "\n\n", 1)).is_err());
    assert!(read_all(text.trim_end()).is_ok());
}

/// M5 gate review C6: a program result or a USER receipt is read only in a field set some writer
/// of it wrote (`git log -p` of the record writers); any other member, a misspelled one above
/// all, rejects the ledger rather than being dropped.
#[test]
fn each_record_kind_takes_exactly_the_field_sets_its_writers_wrote() {
    let timed = |mut record: Record| {
        if let Record::Automated { run_unix, .. } = &mut record {
            *run_unix = Some(1_795_018_746);
        }
        record
    };
    let opened = |mut record: Record, write_watch: bool| {
        if let Record::Automated { zip, .. } = &mut record {
            *zip = Some(super::record::OpenedZip {
                sha256: hex('7'),
                write_watch,
            });
        }
        record
    };
    let legacy = || Identity {
        inputs: None,
        ..identity()
    };
    // One synthetic sample per historical shape.
    let shapes = [
        // automated, 5e57b5a: the result fields alone.
        run("W02", "PASS", legacy(), '1'),
        // 2853071: with the bundle's product inputs.
        run("W03", "PASS", identity(), '2'),
        // be07b02 on: the run's start, with or without inputs and a batch.
        timed(run("W04", "PASS", legacy(), '3')),
        timed(run("W05", "PASS", identity(), '4')),
        in_batch(timed(run("R03", "FAIL", legacy(), '5')), "rc1"),
        in_batch(timed(run("R03", "FAIL", identity(), '6')), "rc1"),
        // 8c47cfc: R03 names the ZIP it opened; f0aec99: and the write watch.
        opened(timed(run("R03", "FAIL", identity(), '7')), false),
        in_batch(
            opened(timed(run("R03", "PASS", identity(), '8')), true),
            "rc1",
        ),
        // resources, 1c45e17: R01 and R02 of one run, with the run's start, with or without inputs.
        resource("R01", "PASS", identity(), '9'),
        resource("R02", "PASS", identity(), '9'),
        resource("R01", "PASS", legacy(), 'a'),
        resource("R02", "FAIL", legacy(), 'a'),
        // manual, 5e57b5a: its fields alone; 2853071: with inputs; be07b02: and a batch.
        manual("W06", None),
        manual("W01", Some(hex('1'))),
        in_batch(manual("I01", Some(hex('1'))), "rc1"),
    ];
    let text: String = shapes.iter().map(|r| r.line() + "\n").collect();
    assert_eq!(read_all(&text).unwrap(), shapes);
    let refused = |line: String, why: &str| match read_all(&format!("{text}{line}\n")) {
        Ok(_) => panic!("read, not refused ({why}): {line}"),
        Err(error) => assert!(error.contains(why), "{line}: {error}"),
    };
    // The review's sample: an R03 FAIL whose batch is misspelled is not read as batchless.
    let fail = in_batch(timed(run("R03", "FAIL", identity(), 'b')), "rc1").line();
    refused(fail.replace("\"batch\"", "\"Batch\""), "has no field Batch");
    // Any other member of each kind.
    let note =
        |line: String| line.replace(",\"recorded_unix\"", ",\"note\":\"x\",\"recorded_unix\"");
    refused(note(fail), "has no field note");
    refused(
        note(timed(run("R01", "PASS", identity(), 'c')).line()),
        "has no field note",
    );
    refused(
        note(manual("W11", Some(hex('1'))).line()),
        "has no field note",
    );
    // Fields of one kind in another.
    refused(
        timed(run("W09", "PASS", identity(), 'd'))
            .line()
            .replace(",\"recorded_unix\"", ",\"quote\":\"q\",\"recorded_unix\""),
        "has no field quote",
    );
    refused(
        manual("W11", Some(hex('1'))).line().replace(
            ",\"recorded_unix\"",
            &format!(",\"evidence_sha256\":\"{}\",\"recorded_unix\"", hex('e')),
        ),
        "has no field evidence_sha256",
    );
    // Combinations no writer wrote: a batch or a ZIP before the run's start was kept, a
    // resource record without the run's start or with a batch, a batch on an old receipt.
    refused(
        in_batch(run("R03", "FAIL", identity(), 'b'), "rc1").line(),
        "batch only beside run_unix",
    );
    refused(
        opened(run("R03", "FAIL", identity(), 'b'), false).line(),
        "zip_sha256 only beside run_unix",
    );
    refused(run("R01", "PASS", identity(), 'c').line(), "run_unix");
    refused(
        in_batch(timed(run("R01", "PASS", identity(), 'c')), "rc1").line(),
        "has no field batch",
    );
    refused(
        in_batch(manual("I02", None), "rc1").line(),
        "batch only beside app_inputs",
    );
}

/// M5 gate review C2: the records of one `mac-resources` evidence are exactly one R01 and one
/// R02, sharing everything but row and verdict, wherever they stand in the ledger; a `mac-gui`
/// run of one row (`--only`) stays one line.
#[test]
fn one_resource_evidence_is_one_r01_and_one_r02_under_one_identity() {
    let resource =
        |row: &str, verdict: &str, digest: char| resource(row, verdict, identity(), digest);
    let lines =
        |records: &[Record]| -> String { records.iter().map(|r| r.line() + "\n").collect() };
    let pair = [resource("R01", "PASS", '9'), resource("R02", "FAIL", '9')];
    let gui = automated("W02", "PASS", identity());
    // Apart, in either order, beside another row's single line.
    let held = [
        pair[1].clone(),
        gui.clone(),
        resource("R01", "PASS", '8'),
        pair[0].clone(),
        resource("R02", "PASS", '8'),
    ];
    assert_eq!(read_all(&lines(&held)).unwrap(), held);
    let refused = |records: &[Record], why: &str| match read_all(&lines(records)) {
        Ok(_) => panic!("read, not refused ({why})"),
        Err(error) => assert!(error.contains(why), "{error}"),
    };
    // The review's sample: R01's line alone, R02's FAIL lost.
    refused(&[gui.clone(), pair[0].clone()], "both P16-R01 and P16-R02");
    refused(&[pair[1].clone()], "both P16-R01 and P16-R02");
    // Gate review round 2, R2-5: a third program result naming the same evidence is not of that
    // run, whatever its row; a revocation naming the evidence is not a result.
    refused(
        &[
            pair[0].clone(),
            pair[1].clone(),
            run("W02", "PASS", identity(), '9'),
        ],
        "not both P16-R01 and P16-R02",
    );
    // Or one alike in all but its row, standing in for R02.
    refused(
        &[pair[0].clone(), resource("W02", "PASS", '9')],
        "recorded as P16-R01, P16-W02,",
    );
    let withdrawn = [
        pair[0].clone(),
        pair[1].clone(),
        revoke("R01", Revoked::Evidence(hex('9'))),
    ];
    assert_eq!(read_all(&lines(&withdrawn)).unwrap(), withdrawn);
    // The two lines of one evidence under different identities or runs.
    type Change = (&'static str, fn(&mut Record));
    let changes: [Change; 7] = [
        ("driver", |r| {
            if let Record::Automated { identity, .. } = r {
                identity.driver = hex('f');
            }
        }),
        ("inputs", |r| {
            if let Record::Automated { identity, .. } = r {
                identity.inputs = None;
            }
        }),
        ("system", |r| {
            if let Record::Automated { identity, .. } = r {
                identity.system = "macOS 27.3".into();
            }
        }),
        ("bundle", |r| {
            if let Record::Automated { built, .. } = r {
                built.bundle = hex('f');
            }
        }),
        ("evidence path", |r| {
            if let Record::Automated { evidence, .. } = r {
                *evidence = "/runs/elsewhere.json".into();
            }
        }),
        ("run start", |r| {
            if let Record::Automated { run_unix, .. } = r {
                *run_unix = Some(1);
            }
        }),
        ("recording", |r| {
            if let Record::Automated { recorded_unix, .. } = r {
                *recorded_unix = 9;
            }
        }),
    ];
    for (what, change) in changes {
        let mut other = pair[1].clone();
        change(&mut other);
        match read_all(&lines(&[pair[0].clone(), other])) {
            Ok(_) => panic!("{what}: read, not refused"),
            Err(error) => assert!(error.contains("one identity"), "{what}: {error}"),
        }
    }
    // One row twice from one evidence: the read refuses it as a replay first, and the pair
    // check (also run before an append) on its own as well.
    let mut again = pair[0].clone();
    if let Record::Automated { verdict, .. } = &mut again {
        *verdict = "FAIL".into();
    }
    let error = super::record::resource_pairs(&[pair[0].clone(), again]).unwrap_err();
    assert!(error.contains("recorded as P16-R01, P16-R01,"), "{error}");
}

/// The ledger takes runs in any order: only the same evidence for a row twice is refused.
#[test]
fn runs_are_recorded_in_any_order_but_never_twice() {
    let earlier = [started("W09", 'e', Some(200), "PASS")];
    assert!(consistent_with(&earlier, &started("W09", 'f', Some(100), "FAIL")).is_ok());
    assert!(consistent_with(&earlier, &started("W09", 'f', None, "PASS")).is_ok());
    assert!(consistent_with(&earlier, &started("W09", 'e', Some(300), "PASS")).is_err());
    assert!(consistent_with(&earlier, &started("W02", 'e', Some(200), "PASS")).is_ok());
}

/// A revocation recorded before its target would otherwise reach back to it.
#[test]
fn a_revocation_cannot_precede_its_target() {
    let early = revoke("W02", Revoked::Evidence(hex('e')));
    assert!(consistent_with(&[], &early).is_err());
    let target = automated("W02", "PASS", identity());
    assert!(consistent_with(std::slice::from_ref(&target), &early).is_ok());
    assert!(
        consistent_with(std::slice::from_ref(&target), &target).is_err(),
        "a replay"
    );
}

fn evidence(scenarios: &str, environment: &str) -> String {
    evidence_marked(scenarios, environment, ",\"finished\":true")
}
fn evidence_marked(scenarios: &str, environment: &str, finished: &str) -> String {
    format!(
        "{{\"schema_version\":2{finished},\"environment\":{{\"os\":\"ProductName:\\tmacOS\\nProductVersion:\\t27.2\\nBuildVersion:\\t26B123\\n\"{environment}}},\"app_inputs\":\"{}\",\"app_executable_sha256\":\"{}\",\"app_bundle_manifest_sha256\":\"{}\",\"driver_sha256\":\"{}\",\"scenarios\":[{scenarios}]}}",
        hex('1'),
        hex('a'),
        hex('b'),
        hex('d')
    )
}
const VM: &str = ",\"hv_vmm_present\":\"1\",\"allow_host\":false,\"unix_seconds\":42";
const PASSED: &str =
    "{\"id\":\"P16-W02\",\"verdict\":\"PASS\",\"checks\":[{\"name\":\"a\",\"verdict\":\"PASS\"}]}";
const WAITED: &str = "{\"id\":\"P16-W05\",\"verdict\":\"NOT_TESTED\",\"checks\":[{\"name\":\"a\",\"verdict\":\"PASS\"},{\"name\":\"b\",\"verdict\":\"NOT_TESTED\"}]}";

#[test]
fn evidence_is_recorded_from_one_read_of_a_vm_run_with_consistent_rows() {
    // The batch is the one the driver wrote into the evidence when the run started.
    let bytes = evidence_marked(
        &format!("{PASSED},{WAITED}"),
        VM,
        ",\"finished\":true,\"batch\":\"b1\"",
    );
    let records = from_evidence(
        bytes.as_bytes(),
        "/e.json",
        "sha256:eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee",
        3,
    )
    .unwrap();
    assert_eq!(records.len(), 2);
    let expected_sha = crate::integrity::sha256_bytes(bytes.as_bytes()).unwrap();
    assert!(matches!(
        &records[0],
        Record::Automated { row, verdict, identity: id, evidence_sha256, run_unix: Some(42), batch: Some(b), .. }
            if row == "W02" && verdict == "PASS" && *id == Identity { driver_inputs: None, ..identity() } && *evidence_sha256 == expected_sha && b == "b1"
    ));
    let refused = |bytes: String| {
        from_evidence(
            bytes.as_bytes(),
            "/e.json",
            "sha256:eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee",
            3,
        )
        .is_err()
    };
    // Without a batch in the evidence the run belongs to no batch.
    let records = from_evidence(
        evidence(PASSED, VM).as_bytes(),
        "/e.json",
        "sha256:eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee",
        3,
    )
    .unwrap();
    assert!(matches!(&records[0], Record::Automated { batch: None, .. }));
    assert!(refused(evidence_marked(
        PASSED,
        VM,
        ",\"finished\":true,\"batch\":\"no spaces\""
    )));
    // Schema 1 drivers could mark a cut-short run finished and cannot name a batch.
    assert!(refused(
        evidence(PASSED, VM).replace("\"schema_version\":2", "\"schema_version\":1")
    ));
    // Not a VM run, or one that allowed a host.
    assert!(refused(evidence(PASSED, &VM.replace("\"1\"", "\"0\""))));
    assert!(refused(evidence(PASSED, &VM.replace("false", "true"))));
    assert!(refused(evidence(PASSED, "")));
    // A row twice, or a verdict its checks do not give.
    assert!(refused(evidence(&format!("{PASSED},{PASSED}"), VM)));
    assert!(refused(evidence(
        &PASSED.replace(
            "\"verdict\":\"PASS\",\"checks\"",
            "\"verdict\":\"PASS\",\"checks\":[],\"x\""
        ),
        VM
    )));
    assert!(refused(evidence(
        &WAITED.replace("NOT_TESTED\",\"checks", "PASS\",\"checks"),
        VM
    )));
    assert!(refused(evidence(
        &PASSED.replace("\"verdict\":\"PASS\"}]", "\"verdict\":\"FAIL\"}]"),
        VM
    )));
    // A checkpoint of an unfinished run, an older driver's evidence, an empty run, an unknown check.
    assert!(refused(evidence_marked(PASSED, VM, ",\"finished\":false")));
    assert!(refused(evidence_marked(PASSED, VM, "")));
    assert!(refused(evidence("", VM)));
    // An older driver marked a run finished although rows were stopped or never started.
    let stopped = "{\"id\":\"P16-W06\",\"verdict\":\"NOT_TESTED\",\"checks\":[{\"name\":\"shared stop\",\"verdict\":\"NOT_TESTED\",\"observation\":\"cancelled\"}]}";
    assert!(refused(evidence(&format!("{PASSED},{stopped}"), VM)));
    let unstarted = stopped
        .replace("shared stop", "execution")
        .replace("cancelled", "not started");
    assert!(refused(evidence(&format!("{PASSED},{unstarted}"), VM)));
    // Upper-case digests in the evidence are stored in lower case.
    let upper = evidence(PASSED, VM).replace(&hex('d'), &hex('D'));
    let records = from_evidence(
        upper.as_bytes(),
        "/e.json",
        "sha256:eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee",
        3,
    )
    .unwrap();
    assert!(
        matches!(&records[0], Record::Automated { identity, .. } if identity.driver == hex('d'))
    );
    assert!(refused(evidence(
        &PASSED.replace("\"verdict\":\"PASS\"}]", "\"verdict\":\"MAYBE\"}]"),
        VM
    )));
    // No driver named: the evidence cannot say which driver produced it.
    assert!(refused(
        evidence(PASSED, VM).replace(&format!("\"driver_sha256\":\"{}\",", hex('d')), "")
    ));
    // Evidence from a bundle built without its inputs is recorded, as history only.
    let legacy = evidence(PASSED, VM).replace(&format!("\"app_inputs\":\"{}\",", hex('1')), "");
    let records = from_evidence(
        legacy.as_bytes(),
        "/e.json",
        "sha256:eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee",
        3,
    )
    .unwrap();
    assert!(matches!(
        &records[0],
        Record::Automated {
            identity: Identity { inputs: None, .. },
            ..
        }
    ));
}

#[test]
fn one_image_digest_names_one_system_across_the_whole_ledger() {
    let mut other = identity();
    other.system = "macOS 27.3".into();
    let known = automated("W02", "PASS", identity());
    assert!(check_system(&[known.clone(), automated("W03", "FAIL", other.clone())]).is_err());
    assert!(check_system(&[known.clone(), automated("W03", "PASS", identity())]).is_ok());
    assert!(check_system(&[known, manual("W06", Some(hex('1')))]).is_ok());
    let mut new_image = other;
    new_image.image = "sha256:new".into();
    assert!(
        check_system(&[
            automated("W02", "PASS", identity()),
            automated("W03", "PASS", new_image)
        ])
        .is_ok()
    );
}

#[test]
fn the_matrix_rows_come_from_the_mode_column() {
    let matrix = "| ID | Requirement | Mode | Evidence | Status |\n\
                  | --- | --- | --- | --- | --- |\n\
                  | P16-W06 | a | Manual | receipt: r1 | MANUAL PASS |\n\
                  | P16-W13 | b | Automated | e | AUTOMATED PASS |\n\
                  | P16-W16 | c | — | e | USER 豁免 |\n\
                  | P16-I01 | d | Manual | e | NOT TESTED |\n\
                  | P16-V04 | f | Review | e | NOT TESTED |\n\
                  | P16-W01 | g | Agent | e | NOT TESTED |\n\
                  | P16-V05 | h | Manual | receipt: Windows report | MANUAL PASS |\n";
    assert_eq!(
        matrix_rows(matrix).unwrap(),
        Rows {
            manual: strings(&["W06", "I01"]),
            review: strings(&["V04"]),
            agent: strings(&["W01"]),
        },
        "V05 is judged on Windows"
    );
    assert!(
        matrix_rows(&format!(
            "{matrix}| P16-W02 | x | Reveiw | e | NOT TESTED |\n"
        ))
        .is_err()
    );
    assert!(matrix_rows("| P16-W06 | a | Manual |\n").is_err());
    assert!(
        matrix_rows(&format!(
            "{matrix}| P16-V04 | f | Manual | e | NOT TESTED |\n"
        ))
        .is_err(),
        "a row appears once"
    );
    assert!(
        matrix_rows(&format!(
            "{matrix}| `P16-W02` | x | Manual | e | NOT TESTED |\n"
        ))
        .is_err()
    );
    // Prose may name a row anywhere; only table rows count.
    assert_eq!(
        matrix_rows(&format!(
            "{matrix}\nProse naming P16-W02 and `P16-R03` is not a row.\n"
        ))
        .unwrap()
        .manual,
        strings(&["W06", "I01"])
    );
    assert!(matrix_rows("no rows").is_err());
    // The governance parser decides what a row is: a lower-case id or a row the matrix rules
    // refuse is an error here too.
    assert!(
        matrix_rows(&format!(
            "{matrix}| P16-w03 | x | Manual | e | NOT TESTED |\n"
        ))
        .is_err()
    );
    assert!(
        matrix_rows(&format!(
            "{matrix}| P16-W03 | x | Manual | e | MANUAL PASS |\n"
        ))
        .is_err()
    );
}

#[test]
fn the_real_matrix_has_manual_rows_and_mac_gui_has_executable_ones() {
    let matrix = std::fs::read_to_string(
        crate::governance::find_repository_root(&std::env::current_dir().unwrap())
            .unwrap()
            .join("docs/acceptance-cases/phase-16.md"),
    )
    .unwrap();
    let rows = matrix_rows(&matrix).unwrap();
    // W05 and I01 stay with the USER; W12 became an automated row (USER 2026-11-20).
    assert!(rows.manual.iter().any(|r| r == "W05") && rows.manual.iter().any(|r| r == "I01"));
    assert!(!rows.manual.iter().any(|r| r == "W12"));
    assert!(!rows.manual.iter().any(|r| r == "V05"));
    let executable = crate::mac_gui::executable_ids();
    assert!(executable.contains(&"W12") && !executable.contains(&"W05"));
}

#[test]
fn each_command_requires_its_options_and_refuses_others() {
    let args = |s: &str| s.split(' ').map(String::from).collect::<Vec<_>>();
    assert!(parse(&args("plan --app a.app --driver d --image sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")).is_err());
    let plan = parse(&args(
        "plan --app a.app --driver d --image sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa --system s --batch b-1",
    ))
    .unwrap();
    assert_eq!(plan.command, Some(Command::Plan));
    assert_eq!(plan.batch.as_deref(), Some("b-1"));
    assert!(
        parse(&args(
            "plan --app a.app --driver d --image sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa --system s --batch b/1"
        ))
        .is_err()
    );
    assert!(parse(&args("record --evidence e.json")).is_err());
    assert!(parse(&args("record --evidence e.json --image sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")).is_ok());
    assert!(
        parse(&args("record --evidence e.json --image sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa --app a.app")).is_err(),
        "not a record option"
    );
    assert!(parse(&args("receipt --app a.app --rows W06")).is_err());
    let receipt = parse(&[
        "receipt".into(),
        "--app".into(),
        "a.app".into(),
        "--rows".into(),
        "P16-W06,W11".into(),
        "--quote=--试过了，没问题".into(),
    ])
    .unwrap();
    assert_eq!(receipt.rows, ["W06", "W11"]);
    assert_eq!(
        receipt.quote.as_deref(),
        Some("--试过了，没问题"),
        "the inline form is verbatim"
    );
    // A separate value that looks like an option is refused, so a missing quote cannot swallow
    // the next option.
    assert!(parse(&args("revoke --rows W02 --app a.app --quote --help")).is_err());
    assert!(parse(&args("revoke --rows W02 --app a.app --quote -h")).is_err());
    assert_eq!(
        parse(&args("revoke --rows W02 --app a.app --quote=-h"))
            .unwrap()
            .quote
            .as_deref(),
        Some("-h")
    );
    assert!(
        parse(&args("receipt --app a.app --rows W06 --quote=q --quote=r")).is_err(),
        "once"
    );
    assert!(parse(&args("receipt --app a.app --rows W06,W06 --quote q")).is_err());
    let revoke = |extra: &str| {
        let mut a = args(&format!("revoke --rows W02{extra}"));
        a.extend(["--quote".into(), "撤销".into()]);
        parse(&a)
    };
    let upper = revoke(&format!(" --evidence-sha256 {}", hex('E'))).unwrap();
    assert_eq!(upper.command, Some(Command::Revoke));
    assert_eq!(
        upper.evidence_sha256,
        Some(hex('e')),
        "a digest is lowercased"
    );
    assert!(revoke(" --app a.app").is_ok());
    assert!(revoke("").is_err(), "a revocation names a target");
    assert!(
        revoke(" --app a.app --evidence-sha256 x").is_err(),
        "one target only"
    );
    assert!(
        revoke(" --app a.app --evidence e.json").is_err(),
        "not a revoke option"
    );
    assert!(parse(&args("revoke --rows W02,W03 --app a.app --quote q")).is_err());
    assert!(parse(&args("revoke --rows W02 --app a.app")).is_err());
    assert!(parse(&args("inputs --batch b")).is_err());
    assert!(parse(&args("frobnicate")).is_err());
    assert!(parse(&[]).unwrap().help);
}

#[test]
fn public_evidence_writers_refuse_the_ledger() {
    let root = crate::governance::find_repository_root(&std::env::current_dir().unwrap()).unwrap();
    let path = std::path::Path::new("dist/evidence/mac-gui-ledger/records.jsonl");
    assert!(crate::qualification::validate_public_evidence_path(&root, path).is_err());
    let directory = std::path::Path::new("dist/evidence/mac-gui-ledger");
    assert!(stickymd_package::output_guard::check_directory(&root, &root.join(directory)).is_err());
    let other = std::path::Path::new("dist/evidence/mac-gui-r14/mac-gui.json");
    assert!(crate::qualification::validate_public_evidence_path(&root, other).is_ok());
}

/// W12 counts only with its three logout cases: complete when all four are reused; a missing,
/// failed or revoked part leaves it incomplete.
#[test]
fn w12_is_complete_only_with_all_its_logout_parts() {
    use super::decide::{complete, composite};
    let (parent, parts) = composite();
    assert_eq!(parent, "W12");
    let rows: Vec<&str> = std::iter::once(parent)
        .chain(parts.iter().map(String::as_str))
        .collect();
    let all: Vec<Record> = rows
        .iter()
        .map(|row| run(row, "PASS", identity(), 'e'))
        .collect();
    let result = plan(&all, &rows, &[], &identity(), &built(), None);
    assert_eq!(complete(&result, parent, &parts), Ok(()));
    // One part missing.
    let result = plan(&all[..3], &rows, &[], &identity(), &built(), None);
    assert_eq!(
        complete(&result, parent, &parts),
        Err(vec!["W12-logout-fault".to_string()])
    );
    // One part also failed once, or revoked.
    let mut failed = all.clone();
    failed.push(run("W12-logout-dialog", "FAIL", identity(), 'f'));
    let result = plan(&failed, &rows, &[], &identity(), &built(), None);
    assert!(complete(&result, parent, &parts).is_err());
    let mut revoked = all.clone();
    revoked.push(revoke("W12", Revoked::Evidence(hex('e'))));
    let result = plan(&revoked, &rows, &[], &identity(), &built(), None);
    assert_eq!(
        complete(&result, parent, &parts),
        Err(vec!["W12".to_string()])
    );
}

/// The printed commands carry the batch being planned, so a row run by them counts for it; the
/// logout cases each get a command of their own.
#[test]
fn printed_commands_keep_the_batch() {
    use super::decide::commands;
    let gui = ["I03", "R03"];
    let logout = ["W12-logout-text", "W12-logout-fault"];
    let printed = commands(&gui, &logout, Some("b1"));
    assert_eq!(printed.len(), 4);
    assert!(printed[0].contains("mac-gui") && printed[0].contains("--only I03,R03 --batch b1"));
    assert!(printed[0].contains("--out <a new directory>"));
    // The commands end with their arguments: nothing a shell would read as more of them.
    assert!(printed[1].ends_with("--case text --batch b1"));
    assert!(printed[2].ends_with("--case fault --batch b1"));
    assert!(printed[3].starts_with("note:"));
    let printed = commands(&gui, &[], None);
    assert_eq!(printed.len(), 1);
    // Each part missing on its own leaves W12 incomplete.
    {
        use super::decide::{complete, composite};
        let (parent, parts) = composite();
        let rows: Vec<&str> = std::iter::once(parent)
            .chain(parts.iter().map(String::as_str))
            .collect();
        for skip in &rows {
            let some: Vec<Record> = rows
                .iter()
                .filter(|r| r != &skip)
                .map(|row| run(row, "PASS", identity(), 'e'))
                .collect();
            let result = plan(&some, &rows, &[], &identity(), &built(), None);
            assert_eq!(
                complete(&result, parent, &parts),
                Err(vec![skip.to_string()]),
                "without {skip}"
            );
        }
    }
    assert!(!printed[0].contains("--batch"));
    assert!(commands(&[], &[], Some("b1")).is_empty());
}

/// Review B1: the binary that lent the PASS carries its failures, also those recorded without
/// the driver's inputs.
#[test]
fn a_negative_run_of_the_lending_binary_stops_reuse() {
    let current = Identity {
        driver: hex('f'),
        ..identity()
    };
    let unrecorded = Identity {
        driver_inputs: None,
        ..identity()
    };
    let lent = run("W02", "PASS", identity(), 'c');
    let reused = |records: &[Record]| {
        plan(records, &["W02"], &[], &current, &built(), None)
            .reused
            .len()
    };
    assert_eq!(reused(std::slice::from_ref(&lent)), 1);
    for spoiler in [
        // The current binary, in a record that names no inputs and in no other.
        vec![run(
            "W02",
            "FAIL",
            Identity {
                driver_inputs: None,
                ..current.clone()
            },
            '9',
        )],
        vec![run("W02", "FAIL", unrecorded.clone(), 'e')],
        vec![run("W02", "NOT_TESTED", unrecorded.clone(), 'e')],
        vec![
            run("W02", "PASS", unrecorded.clone(), 'e'),
            revoke("W02", Revoked::Evidence(hex('e'))),
        ],
    ] {
        let mut records = vec![lent.clone()];
        records.extend(spoiler);
        assert_eq!(reused(&records), 0, "{records:?}");
    }
}
