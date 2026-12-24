use std::process::Command;

const CASES: &[(&str, &str)] = &[
    (
        "[a\\_b]\n\n  [a\\_b]: https://a.b\n",
        "[a\\_b]\n\n[a\\_b]: https://a.b\n",
    ),
    (
        "[a][\\#1] [\\#1][]\n\n[\\#1]:   https://a.b\n",
        "[a][\\#1] [\\#1][]\n\n[\\#1]: https://a.b\n",
    ),
    (
        "![\\<a\\>]\n\n[\\<a\\>]: a.png   'b'\n",
        "![\\<a\\>]\n\n[\\<a\\>]: a.png \"b\"\n",
    ),
    (
        "[a&amp;b] [&copy;]\n\n[a&amp;b]: <https://a.b>\n[&copy;]: <https://c.d>\n",
        "[a&amp;b] [&copy;]\n\n[a&amp;b]: https://a.b\n[&copy;]: https://c.d\n",
    ),
    (
        "[x\\]y] [\\\\a]\n\n[x\\]y]:  https://a.b\n[\\\\a]: https://c.d\n",
        "[x\\]y] [\\\\a]\n\n[x\\]y]: https://a.b\n[\\\\a]: https://c.d\n",
    ),
    (
        "[a][b   c]\n\n[b\n  c]: https://a.b\n",
        "[a][b c]\n\n[b c]: https://a.b\n",
    ),
];

#[test]
fn a_link_label_keeps_its_escapes() {
    let project = tempfile::tempdir().unwrap();
    let path = project.path().join("a.md");
    for (source, expected) in CASES {
        std::fs::write(&path, source).unwrap();
        for run in ["first", "second"] {
            let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
                .args(["fmt", "--no-cache", "a.md"])
                .current_dir(project.path())
                .output()
                .unwrap();
            assert!(output.status.success(), "{source:?}");
            assert_eq!(
                std::fs::read_to_string(&path).unwrap(),
                *expected,
                "{run} run of {source:?}"
            );
        }
    }
}
