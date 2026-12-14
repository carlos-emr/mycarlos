// The build switch (#728): whether this is an evaluation build, made for synthetic data only, or a
// release build. One environment variable sets it for the whole build: vite.config.ts reads it
// for the web UI (the `__MYCARLOS_BUILD_TYPE__` define, src/buildTypeRule.ts) and build.rs reads
// it here for Rust (`MYCARLOS_BUILD_TYPE_RESOLVED`, the `BUILD_TYPE` the app reports in
// `runtime_info`). `tauri build` runs the web build with the same environment, so the two agree.
// Unset or empty means evaluation, so a build is an evaluation build unless a release job says
// otherwise; any other value stops the build rather than guess. Both rules are tested against one
// table, testdata/build-type-cases.json.
//
// Compiled into build.rs, and into the library only for its tests.

/// The environment variable that sets the build type.
pub(crate) const VARIABLE: &str = "MYCARLOS_BUILD_TYPE";

/// The build type `value` (the variable's value, `None` when unset) asks for, or why it is refused.
pub(crate) fn resolve(value: Option<&str>) -> Result<&'static str, String> {
    match value {
        None | Some("") | Some("evaluation") => Ok("evaluation"),
        Some("release") => Ok("release"),
        Some(other) => Err(format!(
            "{VARIABLE} must be \"evaluation\" or \"release\" (or unset, for evaluation), not {other:?}"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::{resolve, VARIABLE};

    #[derive(serde::Deserialize)]
    struct Table {
        variable: String,
        cases: Vec<Case>,
    }

    #[derive(serde::Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Case {
        value: Option<String>,
        build_type: Option<String>,
        #[serde(default)]
        error: bool,
    }

    fn table() -> Table {
        serde_json::from_str(include_str!("testdata/build-type-cases.json")).unwrap()
    }

    /// The web UI's rule (src/buildTypeRule.test.ts) runs the same table: neither can change alone.
    #[test]
    fn every_shared_build_type_case_resolves_as_the_web_build_reads_it() {
        let table = table();
        assert_eq!(table.variable, VARIABLE);
        assert!(table.cases.len() >= 4);
        for case in &table.cases {
            let resolved = resolve(case.value.as_deref());
            if case.error {
                assert!(resolved.is_err(), "{:?} must stop the build", case.value);
            } else {
                assert_eq!(
                    resolved.as_deref().ok(),
                    case.build_type.as_deref(),
                    "{:?}",
                    case.value
                );
            }
        }
    }

    /// The type this binary reports is the one its build environment asked for.
    #[test]
    fn this_binary_reports_the_build_type_its_environment_set() {
        assert_eq!(
            crate::BUILD_TYPE,
            resolve(option_env!("MYCARLOS_BUILD_TYPE")).unwrap()
        );
        let info = serde_json::to_value(crate::current_runtime_info()).unwrap();
        assert_eq!(info["buildType"], serde_json::json!(crate::BUILD_TYPE));
    }
}
