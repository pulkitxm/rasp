use std::path::Path;
use std::process::Command;

fn node_strips_types() -> bool {
    let version = Command::new("node")
        .arg("--version")
        .output()
        .ok()
        .filter(|output| output.status.success())
        .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_owned());
    let parts: Vec<u32> = version
        .as_deref()
        .unwrap_or_default()
        .trim_start_matches('v')
        .split('.')
        .filter_map(|part| part.parse().ok())
        .collect();
    let found = match parts.as_slice() {
        [major, minor, ..] => *major > 22 || (*major == 22 && *minor >= 18),
        _ => false,
    };
    assert!(
        found || std::env::var_os("CI").is_none(),
        "node 22.18 or newer must be on PATH in CI, found {version:?}"
    );
    found
}

#[test]
fn the_written_routes_answer_like_next_intl_and_never_leave_the_site() {
    if !node_strips_types() {
        return;
    }
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("eval/next_intl_routes/fixed.mjs");
    let output = Command::new("node")
        .arg("--disable-warning=ExperimentalWarning")
        .arg(script)
        .output()
        .unwrap();
    let text = [output.stdout, output.stderr].concat();
    let text = String::from_utf8_lossy(&text);
    assert!(output.status.success(), "{text}");
    assert!(text.contains("requests and links are right"), "{text}");
}
