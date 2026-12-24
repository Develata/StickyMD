//! What each sample reads of the measured process, under the input method its group started with.
//! plan_ref: docs/plan/11_testing_and_release.md#resource-input-method

use super::{super::*, ActiveInputMethod, Output};

#[derive(Clone, Copy)]
pub(super) struct Reading {
    pub(super) memory: MemorySample,
    pub(super) loaded_modules: u32,
}

/// Memory comes first: the other two readings touch the process or the session.
pub(super) fn take(child: &Child, output: &Output) -> Result<Reading, String> {
    let reading = Reading {
        memory: process_metrics::memory(child)?,
        loaded_modules: process_metrics::loaded_modules(child)?,
    };
    unchanged(output)?;
    Ok(reading)
}

/// After a CPU window or a stress procedure: `unchanged(output).and(judged)?`, so that a switch
/// during it is the error reported, whatever the gate says.
pub(super) fn unchanged(output: &Output) -> Result<(), String> {
    let current = crate::window_control::active_input_method()?;
    same_input_method(output, Some(current))
}

/// One result has one input method, and one setting of what it applies to, so observations of
/// another cannot join it.
pub(super) fn same_input_method(
    group: &Output,
    observed: Option<ActiveInputMethod>,
) -> Result<(), String> {
    let started = group.input_method;
    if started.is_some() && started == observed {
        return Ok(());
    }
    let shown =
        |value: Option<ActiveInputMethod>| value.map_or("none".to_owned(), |known| known.json());
    Err(format!(
        "the input method is not the one this resource group started with: started={} observed={}",
        shown(started),
        shown(observed),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input_method::{InputMethod, MICROSOFT_PINYIN, WETYPE};

    #[test]
    fn observations_of_another_input_method_never_join_a_group() {
        let [pinyin, wetype] = [MICROSOFT_PINYIN, WETYPE].map(|service| ActiveInputMethod {
            method: InputMethod::TextService(service),
            per_window: false,
        });
        let group = Output::under(pinyin);
        same_input_method(&group, Some(pinyin)).unwrap();
        let error = same_input_method(&group, Some(wetype)).unwrap_err();
        assert!(error.contains("Microsoft Pinyin") && error.contains("WeType"));
        // Turning the per-window setting on during the group fails it too.
        let per_window = ActiveInputMethod {
            per_window: true,
            ..pinyin
        };
        assert!(same_input_method(&group, Some(per_window)).is_err());
        assert!(same_input_method(&Output::under(per_window), Some(pinyin)).is_err());
        same_input_method(&Output::under(per_window), Some(per_window)).unwrap();
        assert!(same_input_method(&group, None).is_err());
        assert!(same_input_method(&Output::default(), Some(pinyin)).is_err());
        assert!(same_input_method(&Output::default(), None).is_err());
    }
}
