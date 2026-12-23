use std::path::Path;
use std::process::{Command, Output};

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
        ("main.tf", "locals {\na=1\n  b   = \"${var.x}\"\n}\n"),
        ("b/main.tf", "locals {\r\na=1\r\n}\r\n"),
        ("b/-d e.tfvars", "\u{feff}a=1\nbcd=2\n"),
        (
            "x.tftest.hcl",
            "run \"a\" {\ncommand=plan\nvariables {\nab=1\nc=2\n}\n}\n",
        ),
        ("broken.tf", "locals {\n"),
        ("clean.tf", "a = 1\n"),
        ("no_end.tf", "a=1"),
        ("empty.tf", ""),
    ];
    let write = |root: &Path, name: &str, text: &str| {
        let path = root.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    let together = tempfile::tempdir().unwrap();
    for (name, text) in sources {
        write(together.path(), name, text);
    }
    let shown = rasp(together.path());
    let shown = String::from_utf8_lossy(&shown.stdout).into_owned();
    assert!(shown.contains("failed broken.tf"), "{shown}");
    for (name, text) in sources {
        let alone = tempfile::tempdir().unwrap();
        write(alone.path(), name, text);
        drop(rasp(alone.path()));
        let read = |root: &Path| std::fs::read_to_string(root.join(name)).unwrap();
        assert_eq!(read(together.path()), read(alone.path()), "{name}");
        if !matches!(name, "broken.tf" | "clean.tf" | "empty.tf") {
            assert_ne!(read(together.path()), text, "{name}");
        }
    }
}
