//! What each sample reads of the measured process, under the input method its group started with.
//! plan_ref: docs/plan/11_testing_and_release.md#resource-input-method

use super::{super::*, InputMethod, Output};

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
    same_input_method(output, Some(&current))
}

/// One result has one input method, so observations of another cannot join it.
pub(super) fn same_input_method(
    group: &Output,
    observed: Option<&InputMethod>,
) -> Result<(), String> {
    let started = group.input_method.as_ref();
    if started.is_some() && started == observed {
        return Ok(());
    }
    let shown = |value: Option<&InputMethod>| value.map_or("none".to_owned(), InputMethod::json);
    Err(format!(
        "the input method is not the one this resource group started with: started={} observed={}",
        shown(started),
        shown(observed),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resource_plan::input_method::{MICROSOFT_PINYIN, WETYPE, tests::text_service};

    #[test]
    fn observations_of_another_input_method_never_join_a_group() {
        let pinyin = text_service(MICROSOFT_PINYIN);
        let wetype = text_service(WETYPE);
        let group = Output::under(pinyin.clone());
        same_input_method(&group, Some(&pinyin)).unwrap();
        let error = same_input_method(&group, Some(&wetype)).unwrap_err();
        assert!(error.contains("Microsoft Pinyin") && error.contains("WeType"));
        assert!(same_input_method(&group, None).is_err());
        assert!(same_input_method(&Output::default(), Some(&pinyin)).is_err());
        assert!(same_input_method(&Output::default(), None).is_err());
    }
}
