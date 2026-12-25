use std::path::Path;
use std::process::{Command, Output};

const HEAD: &str = "syntax = \"proto3\";\n\n";

fn rasp(root: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "--no-cache"])
        .current_dir(root)
        .output()
        .unwrap()
}

#[test]
fn files_formatted_together_come_out_as_they_do_alone() {
    let sources = [
        ("a.proto", "message A{string a=1;}\n"),
        (
            "b/a.proto",
            "import \"no/such.proto\";\nmessage A{no.Such a=1;}\n",
        ),
        (".c/-d e.proto", "message A{\r\nstring a=1;}\r\n"),
        ("broken.proto", "message {\n"),
        ("lost.proto", "message A {\n    string b = 1 [d];\n}\n"),
        ("empty.proto", ""),
    ];
    let write = |root: &Path, name: &str, text: &str| {
        let path = root.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let head = if text.is_empty() { "" } else { HEAD };
        std::fs::write(path, format!("{head}{text}")).unwrap();
    };
    let together = tempfile::tempdir().unwrap();
    for (name, text) in sources {
        write(together.path(), name, text);
    }
    let shown = rasp(together.path());
    let shown = String::from_utf8_lossy(&shown.stdout).into_owned();
    assert!(shown.contains("missing name after `message`"), "{shown}");
    assert!(shown.contains("failed lost.proto"), "{shown}");
    for (name, text) in sources {
        let alone = tempfile::tempdir().unwrap();
        write(alone.path(), name, text);
        drop(rasp(alone.path()));
        assert_eq!(
            std::fs::read_to_string(together.path().join(name)).unwrap(),
            std::fs::read_to_string(alone.path().join(name)).unwrap(),
            "{name}"
        );
    }
}
