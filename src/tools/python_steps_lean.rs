use rasp_ci::shell::{PythonIssue, PythonScript};

pub(super) fn check(scripts: &[&PythonScript]) -> Vec<Result<Vec<PythonIssue>, String>> {
    let reason = "this build of rasp has no Python linter".to_owned();
    vec![Err(reason); scripts.len()]
}
