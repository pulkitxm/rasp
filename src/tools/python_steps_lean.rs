use rasp_ci::shell::{PythonIssue, PythonScript};

pub(super) fn check(scripts: &[&PythonScript]) -> Vec<Result<Vec<PythonIssue>, String>> {
    vec![Ok(Vec::new()); scripts.len()]
}
