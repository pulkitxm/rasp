use std::path::{Path, PathBuf};

use super::{MAKEFILES, Wanted, plain, wanted};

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
        ("python -m tea tea.py", vec![]),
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
