#![expect(clippy::unwrap_used, reason = "tests fail by panicking")]

use std::fmt::Write as _;
use std::path::Path;

use rasp_shell::{Finding, LintOptions, lint};

const SMALL_STACK: usize = 1 << 20;

fn found(script: &str, options: LintOptions<'_>) -> Vec<Finding> {
    lint(Path::new("a.bash"), script, options).unwrap()
}

fn on_a_small_stack(script: String) -> usize {
    std::thread::Builder::new()
        .stack_size(SMALL_STACK)
        .spawn(move || found(&script, LintOptions::default()).len())
        .unwrap()
        .join()
        .unwrap()
}

#[test]
fn findings_do_not_depend_on_the_depth_or_size_of_the_script() {
    let around = [
        ("(", ")"),
        ("a && ", ""),
        ("a | ", ""),
        ("{ ", "; }"),
        ("b $(", ")"),
        ("b \"$(", ")\""),
        ("while a; do ", "; done"),
        ("[[ -n $(", ") ]]"),
        ("[[ $1 == @(\"$(", ")\"|b) ]]"),
        ("b \"${a:-$(", ")}\""),
    ];
    let inside = [
        "cat $x",
        "[[ $1 == @(a|$(cat $x)) ]]",
        "[[ $1 == @(\"$((1+(2*(3+$y))))\"|\"$(cat $x)\") ]]",
        "[ $x -a b -a c -a d ]",
        "let \"y=((((1+$x))))\"",
    ];
    let padding = format!("{}a{}\n", "{ ".repeat(60), "; }".repeat(60));
    for (open, close) in around {
        for inner in inside {
            let deepest = if open.starts_with("while") { 8 } else { 50 };
            for depth in 0..=deepest {
                let script = format!(
                    "#!/bin/bash\n{}{inner}{}\n",
                    open.repeat(depth),
                    close.repeat(depth)
                );
                let short = found(&script, LintOptions::default());
                let long = found(&format!("{script}{padding}"), LintOptions::default());
                assert_eq!(short, long, "{script}");
            }
        }
    }
}

#[test]
fn nested_text_and_long_tests_fit_on_a_small_stack() {
    let many = 3_000;
    let scripts = [
        format!("let \"{}$x+1{}\" && a", "(".repeat(many), ")".repeat(many)),
        format!("let \"{}1\" && a", "-".repeat(many)),
        format!("[ $a{} ]", " -a b".repeat(many)),
        format!("test $a{}", " -o b".repeat(many)),
        format!("[[ $a{} ]]", " && b".repeat(many)),
    ];
    for script in scripts {
        assert_ne!(on_a_small_stack(format!("#!/bin/bash\n{script}\n")), 0);
    }
}

#[test]
fn calls_between_nested_functions_fit_on_a_small_stack() {
    for (functions, depth) in [(62, 11), (70, 8), (50, 60), (20, 300)] {
        let (open, close) = ("( ".repeat(depth), " )".repeat(depth));
        let mut chain = String::new();
        for at in 0..functions {
            let next = at + 1;
            writeln!(chain, "f{at}() {{ {open}f{next}{close}; }}").unwrap();
        }
        let script = format!("#!/bin/bash\n{chain}f{functions}() {{ echo $x; }}\nf0\n");
        assert_ne!(on_a_small_stack(script), 0);
    }
}

#[test]
fn a_script_that_is_too_deep_is_not_reported_as_broken() {
    for (open, close) in [("[[ ", " ]]"), ("", "")] {
        let nested = format!("{}a{}", "( ".repeat(12_000), " )".repeat(12_000));
        let script = format!("#!/bin/bash\n{open}{nested}{close}\n");
        let read = lint(Path::new("a.bash"), &script, LintOptions::default());
        assert!(read.is_err_and(|error| error.contains("too deep")));
    }
}

#[test]
fn a_long_chain_of_sourced_files_fits_on_a_small_stack() {
    let chain = |path: &Path| {
        let name = path.file_stem()?.to_str()?;
        let next = name.parse::<u32>().ok()? + 1;
        Some(if next < 1_000 {
            format!(". ./{next}.sh\n")
        } else {
            "x=1\n".to_owned()
        })
    };
    let read = move || {
        let options = LintOptions {
            source: Some(&chain),
            ..LintOptions::default()
        };
        found("#!/bin/bash\n. ./0.sh\necho $x\n", options)
    };
    let found = std::thread::Builder::new()
        .stack_size(SMALL_STACK)
        .spawn(read)
        .unwrap()
        .join()
        .unwrap();
    assert!(found.is_empty(), "{found:?}");
}
