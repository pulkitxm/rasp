#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used)]

use rasp_cfamily::budget::Limits;
use rasp_cfamily::safe::format;
use rasp_cfamily::tool::Outcome;
use std::path::Path;

fn most_memory_used() -> u64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap();
    let line = status
        .lines()
        .find_map(|line| line.strip_prefix("VmHWM:"))
        .unwrap();
    let kibibytes: u64 = line.trim().trim_end_matches(" kB").parse().unwrap();
    kibibytes >> 10
}

#[test]
fn a_large_table_of_numbers_needs_little_memory_for_each_number() {
    let row = "0x00, 0x50, 0x1D, 0xA4, 0x60, 0x17, 0x02, 0x2A,\n";
    let code = format!("const char table[] = {{\n{}}};\n", row.repeat(16_500));
    let result = format(Path::new("table.c"), &code, Limits::default());
    assert!(matches!(result, Ok(Outcome::Formatted(_))), "{result:?}");
    let used = most_memory_used();
    assert!(used < 152, "{used} MiB");
}
