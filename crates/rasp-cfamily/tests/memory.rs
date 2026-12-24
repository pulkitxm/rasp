#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used)]

use rasp_cfamily::budget::{Limits, Spent};
use rasp_cfamily::safe::{Failure, format};
use std::fmt::Write as _;
use std::path::Path;
use std::time::Duration;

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
fn deep_code_stays_below_the_memory_limit() {
    let limit = 256;
    let limits = Limits {
        memory: Some(limit),
        ..Limits::default()
    };
    let braces = "{".repeat(20_000);
    assert!(format(Path::new("braces.c"), &braces, limits).is_ok());
    for operator in ["!", "- "] {
        let code = format!("int x = {}1;\n", operator.repeat(20_000));
        let result = format(Path::new("operators.c"), &code, limits);
        assert!(
            matches!(result, Err(Failure::Spent(Spent::Memory(256)))),
            "{result:?}"
        );
    }
    let folder = tempfile::tempdir().unwrap();
    let config = "BasedOnStyle: LLVM\nRemoveBracesLLVM: true\n";
    std::fs::write(folder.path().join(".clang-format"), config).unwrap();
    let code = format!("void f() {{\n{};\n}}\n", "do ".repeat(20_000));
    let result = format(&folder.path().join("do.c"), &code, limits);
    assert!(
        matches!(result, Err(Failure::Spent(Spent::Memory(256)))),
        "{result:?}"
    );
    for option in [
        "SpacesBeforeTrailingComments: 2147483647",
        "SpacesInLineCommentPrefix: {Minimum: 2000000000, Maximum: -1}",
    ] {
        let dir = tempfile::tempdir().unwrap();
        let config = format!("BasedOnStyle: LLVM\n{option}\n");
        std::fs::write(dir.path().join(".clang-format"), config).unwrap();
        let code = "//a\nint x; //a\n";
        let result = format(&dir.path().join("x.c"), code, limits);
        assert!(
            matches!(result, Err(Failure::Spent(Spent::Memory(256)))),
            "{option}: {result:?}"
        );
    }
    let arguments = "argument_number + another_argument(value, other), ".repeat(30);
    let mut branches = String::new();
    for index in 0..60 {
        let word = if index == 0 { "if" } else { "elif" };
        let _ = writeln!(
            branches,
            "#{word} X == {index}\n  call{index}({arguments}0);"
        );
    }
    let code = format!("void f() {{\n{branches}#endif\n}}\n");
    let result = format(Path::new("branches.cpp"), &code, limits);
    assert!(result.is_ok(), "{result:?}");
    let depth = 20_000;
    let lambdas = ["a([] {\n".repeat(depth), "});\n".repeat(depth)].concat();
    let short = Limits {
        time: Some(Duration::from_secs(4)),
        ..limits
    };
    let _ = format(Path::new("lambdas.cpp"), &lambdas, short);
    let used = most_memory_used();
    assert!(used < 2 * limit, "{used} MiB");
}
