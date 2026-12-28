use std::path::Path;
use std::process::Command;

const CASES: &[(&str, &str)] = &[
    (
        "async def g():\n    t = (await k\n# c\n.b())\n",
        "async def g():\n    t = await (\n        k\n        # c\n        .b()\n    )\n",
    ),
    (
        "async def g():\n    return (a + await k # c\n())\n",
        "async def g():\n    return (\n        a + await k()  # c\n    )\n",
    ),
    (
        "async def g():\n    for a in (b or await \n# c\nk): pass\n",
        "async def g():\n    for a in b or await (\n        # c\n        k\n    ):\n        pass\n",
    ),
    (
        "def g():\n    t += (yield k\n# c\n.b)\n",
        "def g():\n    t += yield (\n        k\n        # c\n        .b\n    )\n",
    ),
    (
        "if (lambda: \n# c\nk): pass\n",
        "if lambda: (\n    # c\n    k\n):\n    pass\n",
    ),
    (
        "with (not k(\n#\n)) as x: pass\n",
        "with (\n    not k(\n        #\n    ) as x\n):\n    pass\n",
    ),
];

fn fmt(root: &Path, args: &[&str]) -> (Option<i32>, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("fmt")
        .args(args)
        .current_dir(root)
        .env("NO_COLOR", "1")
        .env("RASP_NO_CACHE", "1")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    let printed = [output.stdout, output.stderr].concat();
    (
        output.status.code(),
        String::from_utf8_lossy(&printed).into_owned(),
    )
}

#[test]
fn brackets_around_a_comment_settle_in_one_run() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    let path = |at: usize| dir.path().join(format!("{at}.py"));
    for (at, (source, _)) in CASES.iter().enumerate() {
        std::fs::write(path(at), source).unwrap();
    }
    let (code, printed) = fmt(dir.path(), &[]);
    assert_eq!(code, Some(0), "{printed}");
    for (at, (source, expected)) in CASES.iter().enumerate() {
        let now = std::fs::read_to_string(path(at)).unwrap();
        assert_eq!(&now, expected, "{source}");
    }
    let (code, printed) = fmt(dir.path(), &["--check"]);
    assert_eq!(code, Some(0), "{printed}");
}
