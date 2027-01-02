use std::path::{Path, PathBuf};

use super::{
    MAKEFILES, Wanted, files_of_a_module, modules_of_python, named_scripts, plain, wanted,
};

fn package(names: &[&str]) -> Wanted {
    let names = names.iter().map(|name| (*name).to_owned());
    Wanted::Package(PathBuf::new(), names.collect())
}

fn file(name: &str) -> Wanted {
    Wanted::File(PathBuf::from(name))
}

#[test]
fn the_scripts_that_a_command_starts_are_found() {
    for (run, scripts) in [
        ("sh tea.sh", vec![file("tea.sh")]),
        ("sh -eu tea.sh one", vec![file("tea.sh")]),
        (
            "NODE_ENV=test node --no-warnings tea.js",
            vec![file("tea.js")],
        ),
        (
            "bun run tea.ts",
            vec![package(&["run", "tea.ts"]), file("tea.ts")],
        ),
        ("cd app && ./tea", vec![file("app/./tea")]),
        ("if . ./tea.sh; then true; fi", vec![file("./tea.sh")]),
        (
            "python -m tea tea.py",
            vec![Wanted::Module(PathBuf::new(), "tea".to_owned())],
        ),
        ("sh -c 'echo one' two", vec![]),
        ("sh -ec 'echo one' two", vec![]),
        ("node -e 1 tea.js", vec![]),
        ("cat tea.sh > out.sh", vec![]),
        (
            "make -C app",
            vec![Wanted::OneOf(PathBuf::from("app"), &MAKEFILES)],
        ),
        ("make -f tea.mk", vec![file("tea.mk")]),
        ("npm run tea", vec![package(&["run", "tea"])]),
    ] {
        let mut found = wanted(run);
        found.sort_by_key(|wanted| !matches!(wanted, Wanted::Package(..)));
        assert_eq!(found, scripts, "{run}");
    }
}

#[test]
fn a_path_is_told_as_the_inputs_are() {
    for (path, name) in [
        ("./a/../b", Some("b")),
        ("../a", Some("../a")),
        ("a/./b", Some("a/b")),
        ("/a", None),
    ] {
        assert_eq!(plain(Path::new(path)).as_deref(), name, "{path}");
    }
}

#[test]
fn the_scripts_that_a_text_names_are_those_that_it_reads() {
    for (text, scripts) in [
        ("sh \"$D/b.sh\"", vec!["b.sh"]),
        (". \"$(dirname \"$0\")/../lib/b.sh\"", vec!["../lib/b.sh"]),
        ("tea:\n\t@node b.js && ./c.sh", vec!["./c.sh", "b.js"]),
        ("cat a.sh > b.sh; cat a.sh >c.sh 2>d.sh", vec!["a.sh"]),
        (
            "esbuild a.ts -o b.js --outfile c.js --outdir=d.js",
            vec!["a.ts"],
        ),
        ("rm *.js https://tea.example/a.js b.txt", vec![]),
    ] {
        let found: Vec<&str> = named_scripts(text).into_iter().collect();
        assert_eq!(found, scripts, "{text}");
    }
}

#[test]
fn the_modules_that_python_imports_are_found() {
    let script = "import os, tea as t\nfrom .a.b import c\nfrom . import d\n  import e # f\n";
    let modules = modules_of_python(script);
    for name in ["tea", ".a.b", ".a.b.c", ".", ".d", "e"] {
        assert!(
            modules.iter().any(|known| known == name),
            "{name}: {modules:?}"
        );
    }
    let files = ["../a/b/__main__.py", "../a/b/__init__.py", "../a/b.py"];
    assert_eq!(files_of_a_module("..a.b"), files);
}
