//! A finished `mac-resources` run in the ledger (plan 11 #phase-16-macos-host, "资源运行进账本"):
//! P16-R01 and P16-R02, recomputed from the runs in the evidence's bytes, under the identity a
//! `mac-gui` run is kept under (product inputs, driver, VM image, system from `sw_vers`) with both
//! byte identities of the bundle, so the release gate can judge them on a candidate's bytes. As
//! for `mac-gui` evidence, only a finished run in the VM is recorded; schema 4 and older cannot
//! say which bundle or driver they measured, schema 5 takes no sample before 60 s, schemas 5 and
//! 6 do not say which view each run showed (review F7), and schema 7 does not say by which rule its
//! run counts were chosen (#resource-early-stop), so they are rerun, not recorded. The
//! `--wrong-view` calibration is never recorded.
//! plan_ref: docs/plan/11_testing_and_release.md#phase-16-macos-host

use super::record::{self, Built, Identity, Record, optional_text};
use crate::release::json::Value;

/// The `tool` member that marks `mac-resources` evidence.
pub(super) const TOOL: &str = "mac-resources";

pub(super) fn from_evidence(
    value: &Value,
    bytes: &[u8],
    evidence: &str,
    image: &str,
    recorded_unix: u64,
) -> Result<Vec<Record>, String> {
    match value.field("schema_version").and_then(Value::unsigned) {
        Ok(8) => {}
        // What each older schema lacks: rerun, not recorded.
        Ok(7) => {
            return Err("mac-resources evidence of schema 7 does not say how its run counts were chosen (plan 11 #resource-early-stop); it cannot be recorded".into());
        }
        Ok(6) => {
            return Err("mac-resources evidence of schema 6 records no view for its runs (review F7); it cannot be recorded".into());
        }
        Ok(5) => {
            return Err("mac-resources evidence of schema 5 takes no sample before 60 s and records no view for its runs; it cannot be recorded".into());
        }
        Ok(version) if version < 5 => {
            return Err(format!(
                "mac-resources evidence of schema {version} names neither the bundle nor the driver; it cannot be recorded"
            ));
        }
        _ => {
            return Err("mac-resources evidence is not of schema 8, the one this reader knows; it cannot be recorded".into());
        }
    }
    // The --wrong-view calibration is a bad sample of the driver itself (review F7).
    if optional_text(value, "calibration")?.is_some() {
        return Err(
            "calibration evidence (--wrong-view) is a bad sample; it cannot be recorded".into(),
        );
    }
    // Only R03 opens a ZIP; resource evidence naming one is not this tool's (review S4).
    if optional_text(value, "zip_sha256")?.is_some() {
        return Err("mac-resources evidence names a ZIP, which only R03 opens".into());
    }
    let field =
        |v: &Value, key: &str| -> Result<String, String> { Ok(v.field(key)?.string()?.to_owned()) };
    let environment = value.field("environment")?;
    // Only a run in the dedicated VM is acceptance evidence (plan 11 #phase-16-macos-host).
    if field(environment, "hv_vmm_present")? != "1" {
        return Err("the run was not in a virtual machine; it cannot be recorded".into());
    }
    // The tool rewrites the evidence after every run and marks it finished only after the last.
    if !matches!(value.field("finished"), Ok(Value::Bool(true))) {
        return Err(
            "the run is not finished (a checkpoint or a stopped campaign); it cannot be recorded"
                .into(),
        );
    }
    let identity = Identity {
        inputs: optional_text(value, "app_inputs")?,
        driver: field(value, "driver_sha256")?,
        driver_inputs: None,
        image: image.to_owned(),
        system: record::system(&field(environment, "os")?),
    };
    let built = Built {
        executable: field(value, "app_executable_sha256")?,
        bundle: field(value, "app_bundle_manifest_sha256")?,
    };
    let run_unix = environment.field("unix_seconds")?.unsigned()?;
    let evidence_sha256 = crate::integrity::sha256_bytes(bytes)?;
    crate::mac_resources::rows::from_evidence(value)?
        .into_iter()
        .map(|row| {
            let record = Record::Automated {
                row: row.row.to_owned(),
                verdict: row.verdict.to_owned(),
                identity: identity.clone(),
                built: built.clone(),
                evidence: evidence.to_owned(),
                evidence_sha256: evidence_sha256.clone(),
                run_unix: Some(run_unix),
                batch: None,
                zip: None,
                recorded_unix,
            };
            record.validate()?;
            Ok(record.normalized())
        })
        .collect()
}
