use std::path::Path;
use std::process::Command;

fn rasp(dir: &Path, args: &[&str]) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr)
}

fn after(name: &str, source: &str, args: &[&str]) -> String {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, source).unwrap();
    let said = rasp(dir.path(), args);
    let left = std::fs::read_to_string(&path).unwrap();
    let rules = ["F401", "I001", "SIM114", "RUF023", "F841", "B009"];
    let names_it = rules.map(|rule| said.contains(rule));
    assert!(left != source || names_it.contains(&true), "{name}: {said}");
    left
}

const NEEDED: [(&str, &str); 7] = [
    ("tea/__init__.pyi", "from . import cups\n"),
    (
        "tea/__init__.py",
        "from .storages import Cup\nfrom .database import Tea\n\n__all__ = [\"Cup\", \"Tea\"]\n",
    ),
    ("tests/__main__.py", "from .test_trees import TestTrees\n"),
    ("conftest.py", "from fixtures import database\n"),
    (
        "test_a.py",
        "from fixtures import database\n\n\ndef test_a(database):\n    assert database\n",
    ),
    (
        "a.py",
        "from b import Kind, Tea\n\nCup: \"Kind\" = \"list[Tea]\"\n",
    ),
    (
        "b.py",
        "from c import Tea\n\ncups = []  # type: list[Tea]\n",
    ),
];

#[test]
fn an_import_that_something_else_may_need_stays() {
    for (name, source) in NEEDED {
        assert_eq!(after(name, source, &["lint", "--fix"]), source, "{name}");
        let asked = after(name, source, &["lint", "--fix", "--unsafe-fixes"]);
        assert_ne!(asked, source, "{name}");
    }
}

#[test]
fn an_import_that_nothing_needs_is_removed() {
    for (name, source) in [
        ("a.py", "import os\n\nprint(\"tea\")\n"),
        ("tests/a.py", "import os\n\nprint(\"tea\")\n"),
        ("b.py", "import os\n\n\ndef a(os):\n    return os\n"),
    ] {
        let left = after(name, source, &["lint", "--fix"]);
        assert!(!left.contains("import os"), "{name}: {left}");
    }
}

#[test]
fn imports_of_a_package_are_sorted_where_its_modules_load_in_the_same_order() {
    let source = "from .a import C, B\nimport sys\nfrom .d import E\n\n__all__ = [\"B\", \"C\", \"E\", \"sys\"]\n";
    let left = after("tea/__init__.py", source, &["lint", "--fix"]);
    assert!(
        left.starts_with("import sys\n\nfrom .a import B, C\nfrom .d import E\n"),
        "{left}"
    );
    let source = "from .b import B\nfrom .a import A\n\n__all__ = [\"A\", \"B\"]\n";
    let left = after("tea/cup.py", source, &["lint", "--fix"]);
    assert!(left.starts_with("from .a"), "{left}");
}

#[test]
fn branches_and_slots_keep_what_a_reader_needs() {
    let branches = "def tea(a, b):\n    if a:\n        c = 1\n    # only without milk\n    elif b:\n        c = 1\n    else:\n        c = 2\n    return c\n";
    let slots = "class Cup:\n    __slots__ = (\"tea\", \"milk\")\n\n    def __init__(self, *parts):\n        for name, part in zip(self.__slots__, parts):\n            setattr(self, name, part)\n";
    let fix = ["lint", "--fix", "--select", "SIM114,RUF023"];
    for source in [branches, slots] {
        assert_eq!(after("a.py", source, &fix), source);
    }
    let bare = branches.replace("    # only without milk\n", "");
    assert_ne!(after("a.py", &bare, &fix), bare);
    let unread = "class Cup:\n    __slots__ = (\"tea\", \"milk\")\n";
    assert_ne!(after("a.py", unread, &fix), unread);
}

#[test]
fn a_try_that_type_checks_stays_as_it_is() {
    let again = "def tea(cup):\n    try:\n        return cup[0]\n    except TypeError as error:\n        if not cup:\n            error = ValueError(cup)\n            raise error\n        return None\n";
    let asks = "def tea(cup: tuple[int, ...]) -> bool:\n    try:\n        getattr(cup, \"milk\")\n    except AttributeError:\n        return False\n    return True\n";
    let fix = ["lint", "--fix", "--select", "F841,B009"];
    for source in [again, asks] {
        assert_eq!(after("a.py", source, &fix), source);
        let unsafe_too = [&fix[..], &["--unsafe-fixes"]].concat();
        assert_ne!(after("a.py", source, &unsafe_too), source);
    }
    let unused = again.replace("error = ValueError(cup)\n            raise error", "pass");
    assert_ne!(after("a.py", &unused, &fix), unused);
    let read = asks.replace("getattr(cup", "milk = getattr(cup");
    assert_ne!(after("a.py", &read, &fix), read);
}

#[test]
fn another_rule_keeps_the_safety_that_a_project_chose() {
    let dir = tempfile::tempdir().unwrap();
    let write = |name: &str, text: &str| std::fs::write(dir.path().join(name), text).unwrap();
    let source = "from fixtures import database\n\nprint(f\"tea\")\n";
    write("ruff.toml", "[lint]\nextend-unsafe-fixes = [\"F541\"]\n");
    write("conftest.py", source);
    drop(rasp(dir.path(), &["lint", "--fix"]));
    let left = std::fs::read_to_string(dir.path().join("conftest.py")).unwrap();
    assert_eq!(left, source);
}

#[test]
fn the_safety_that_a_project_chose_is_kept() {
    let dir = tempfile::tempdir().unwrap();
    let write = |name: &str, text: &str| std::fs::write(dir.path().join(name), text).unwrap();
    write("ruff.toml", "[lint]\nextend-safe-fixes = [\"F401\"]\n");
    write("conftest.py", "from fixtures import database\n");
    drop(rasp(dir.path(), &["lint", "--fix"]));
    let left = std::fs::read_to_string(dir.path().join("conftest.py")).unwrap();
    assert!(!left.contains("database"), "{left}");
}
