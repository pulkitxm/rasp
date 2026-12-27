use std::process::Command;

#[test]
fn a_sarif_report_has_no_line_zero() {
    if std::env::var_os("RASP_PARITY_ACTIONLINT").is_none() {
        assert!(
            std::env::var_os("CI").is_none(),
            "RASP_PARITY_ACTIONLINT must point at the official actionlint binary in CI"
        );
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let workflows = dir.path().join(".github/workflows");
    std::fs::create_dir_all(&workflows).unwrap();
    std::fs::write(workflows.join("a.yml"), "on: push\n\0\n").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--output-format", "sarif", "."])
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let region = report
        .pointer("/runs/0/results/0/locations/0/physicalLocation/region")
        .unwrap();
    for key in ["startLine", "startColumn", "endLine", "endColumn"] {
        assert!(
            region.get(key).unwrap().as_u64().unwrap() >= 1,
            "{key}: {region}"
        );
    }
}
