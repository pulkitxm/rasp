#![cfg(all(test, target_os = "linux"))]

use rasp_rustfmt::{Config, format};

fn peak_of_reserved_kib() -> Option<usize> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let peak = status
        .lines()
        .find_map(|line| line.strip_prefix("VmPeak:"))?;
    peak.trim().strip_suffix(" kB")?.parse().ok()
}

#[test]
fn a_large_file_reserves_no_larger_stack() {
    let text = format!("fn f( {{\n// {}\n", "a".repeat(10 << 20));
    let error = format(&text, &Config::default()).unwrap_err().to_string();
    assert!(!error.contains("cannot start a thread"), "{error}");
    let peak = peak_of_reserved_kib().unwrap();
    assert!(peak < 1 << 20, "{peak} KiB");
}
