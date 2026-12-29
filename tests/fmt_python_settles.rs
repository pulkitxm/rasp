#![cfg(feature = "python")]

use std::path::Path;
use std::process::Command;

const SOURCE: &str = r#"with ((a, b)):
    pass

with ((a,)):
    pass

double = [
    a
    for a in # why
    ((b))
]

allowed = (
    ".com"  # shops
    in command.script or ".edu" in command.script  # schools
)

text = first(second((
    f"""
    {a}
"""
)))
"#;

const SETTLED: &str = r#"with a, b:
    pass

with (
    a,
):
    pass

double = [
    a
    for a in (b)  # why
]

allowed = (
    ".com"  # shops
    in command.script
    or ".edu" in command.script  # schools
)

text = first(
    second(
        (
            f"""
    {a}
"""
        )
    )
)
"#;

fn fmt(root: &Path, args: &[&str]) -> Option<i32> {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("fmt")
        .args(args)
        .current_dir(root)
        .env("NO_COLOR", "1")
        .env("RASP_NO_CACHE", "1")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap()
        .status
        .code()
}

fn notebook(code: &str) -> String {
    let cell = serde_json::json!({
        "cell_type": "code",
        "execution_count": null,
        "id": "a",
        "metadata": {},
        "outputs": [],
        "source": code.trim_end().split_inclusive('\n').collect::<Vec<_>>(),
    });
    let notebook = serde_json::json!({
        "cells": [cell],
        "metadata": {"language_info": {"name": "python"}},
        "nbformat": 4,
        "nbformat_minor": 5,
    });
    serde_json::to_string_pretty(&notebook).unwrap() + "\n"
}

#[test]
fn a_script_settles_in_one_run() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    let file = dir.path().join("a.py");
    std::fs::write(&file, SOURCE).unwrap();
    assert_eq!(fmt(dir.path(), &["a.py"]), Some(0));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), SETTLED);
    assert_eq!(fmt(dir.path(), &["--check", "a.py"]), Some(0));
}

#[test]
fn a_notebook_settles_in_one_run() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    let file = dir.path().join("a.ipynb");
    std::fs::write(&file, notebook(SOURCE)).unwrap();
    assert_eq!(fmt(dir.path(), &["a.ipynb"]), Some(0));
    let written: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    let lines = written["cells"][0]["source"].as_array().unwrap().iter();
    let code: String = lines.map(|line| line.as_str().unwrap()).collect();
    assert_eq!(code, SETTLED.trim_end());
    assert_eq!(fmt(dir.path(), &["--check", "a.ipynb"]), Some(0));
}

#[test]
fn a_script_that_never_settles_stays_as_written() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    let file = dir.path().join("a.py");
    let source = "def f():\n    pass\n# fmt: off\n\n# fmt: on\n\ndef g():\n    pass\n";
    std::fs::write(&file, source).unwrap();
    assert_eq!(fmt(dir.path(), &["a.py"]), Some(2));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), source);
}

const PLACES: &[&str] = &[
    "x = ({})",
    "x: int = ({})",
    "x += ({})",
    "x = [({}), 1]",
    "x = f(({}), a=({}))",
    "x = a or ({})",
    "return ({})",
    "return ({}), a",
    "assert ({}), a",
    "assert a, ({})",
    "raise ({}) from a",
    "if ({}):\n        pass",
    "if ({}) and a:\n        pass",
    "while ({}):\n        pass",
    "with ({}):\n        pass",
    "with ({}) as x:\n        pass",
    "async with ({}) as (x):\n        pass",
    "for x in ({}):\n        pass",
    "async for x in ({}):\n        pass",
];

const VALUES: &[&str] = &[
    "await k\n#\n()",
    "await k  # a\n()",
    "await k(\n# a\n)",
    "await k(  # a\n1)",
    "await k[  # a\n1:2]",
    "\n# a\nawait k()",
    "  # a\nawait k()",
    "await k()\n# a\n",
    "await (k\n# a\n())",
    "await (k(1)(2)\n# a\n)",
    "await (\n# a\n(k)())",
    "await f'{  # a\nk}'",
    "\n# a\n(await k) + 1",
    "await (k for a in b  # a\n)",
    "await (k(aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa))",
    "await kkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkk.aaaaaaaaa(1)",
];

const GAPS: &[&str] = &[
    "",
    "# fmt: off\n\n# fmt: on",
    "#fmt:off\n# a\n\n\n#fmt:on\n",
];

#[test]
fn comments_behind_await_settle_in_every_place() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    let mut sources = Vec::new();
    for place in PLACES {
        for value in VALUES {
            for gap in GAPS {
                let code = place.replace("{}", value);
                sources.push(format!("async def f():\n    {code}\n{gap}"));
            }
        }
    }
    let file = |at: usize| dir.path().join(format!("a{at}.py"));
    for (at, source) in sources.iter().enumerate() {
        std::fs::write(file(at), source).unwrap();
    }
    assert_eq!(fmt(dir.path(), &["."]), Some(0));
    let texts = || -> Vec<String> {
        let read = |at| std::fs::read_to_string(file(at)).unwrap();
        (0..sources.len()).map(read).collect()
    };
    let first = texts();
    assert_eq!(fmt(dir.path(), &["."]), Some(0));
    let moved: Vec<_> = sources
        .iter()
        .zip(first.iter().zip(texts()))
        .filter(|(_, (once, twice))| *once != twice)
        .collect();
    assert_eq!(moved, []);
}

#[test]
fn code_above_an_empty_gap_settles_in_one_run() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    let file = dir.path().join("a.py");
    let source = "t=(await  \n k\n#\n())\n#fmt:off\n\n#fmt:on";
    std::fs::write(&file, source).unwrap();
    assert_eq!(fmt(dir.path(), &["a.py"]), Some(0));
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        "t = await (\n    k\n    #\n    ()\n)\n# fmt:off\n\n# fmt:on\n"
    );
    assert_eq!(fmt(dir.path(), &["--check", "a.py"]), Some(0));
}
