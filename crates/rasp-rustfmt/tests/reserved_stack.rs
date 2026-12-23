#![cfg(all(test, target_os = "linux"))]

use rasp_rustfmt::{Config, format};

fn peak_of_reserved_kib() -> usize {
    std::fs::read_to_string("/proc/self/status")
        .unwrap()
        .lines()
        .find_map(|line| line.strip_prefix("VmPeak:"))
        .and_then(|size| size.trim().strip_suffix(" kB"))
        .and_then(|size| size.parse().ok())
        .unwrap()
}

#[test]
fn a_large_file_reserves_no_larger_stack() {
    let text = format!("fn f( {{\n// {}\n", "a".repeat(10 << 20));
    assert!(format(&text, &Config::default()).is_err());
    let peak = peak_of_reserved_kib();
    assert!(peak < 1 << 20, "{peak} KiB");
}
