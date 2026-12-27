use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const LEVELS: usize = 100_000;
const SOUND: &str = "debugger;\n";
const CHAINS: [&str; 12] = [
    "- ",
    "a+",
    "a??",
    "a?b:",
    "a=>",
    "a=b[c]=",
    "(a,b)=>",
    "a[b,c]=",
    "a(b,c)**",
    "a(b,c)==",
    "a/*,*/*",
    "a/*;*/ in ",
];
const HEADS: [&str; 5] = ["for(;;)", "while(a,b)", "if(a,b)", "with(a,b)", "a:for(;;)"];

fn project(files: &[(&str, &str)]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    std::fs::create_dir_all(root.join(".git")).unwrap();
    for (rel, text) in files {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    (dir, root)
}

fn rasp(root: &Path, args: &[&str]) -> (Option<i32>, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .env("RASP_NO_CACHE", "1")
        .env("NO_COLOR", "1")
        .env_remove("GITHUB_ACTIONS")
        .current_dir(root)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let printed = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    (output.status.code(), printed)
}

fn json() -> [String; 3] {
    ["[", "{\"a\":", "[{\"a\":{},\"b\":"].map(|open| open.repeat(LEVELS))
}

#[cfg(feature = "js")]
#[test]
fn a_deep_script_does_not_end_the_check_of_the_others() {
    for (name, open) in [
        ("deep.js", "("),
        ("deep.js", "{"),
        ("deep.js", "function a(){"),
        ("deep.jsx", "<a>"),
        ("deep.js", "typeof "),
        ("deep.js", "if(a){}else "),
        ("deep.js", "if(a){b,c;}else "),
        ("deep.js", "a:"),
        ("deep.js", "a(b, c)||"),
        ("deep.js", "a**"),
        ("deep.js", "new "),
        ("deep.ts", "a as "),
        ("deep.js", "a=async()=>"),
        ("deep.js", "`${"),
        ("deep.ts", "namespace a{"),
        ("deep.vue", "<script>f("),
        ("deep.js", "a+\n"),
        ("deep.js", "a??"),
        ("deep.js", "for(;;)"),
        ("deep.js", "a(b,c)**"),
        ("deep.js", "a/*,*/*"),
        ("deep.js", "a=="),
    ] {
        let deep = open.repeat(LEVELS);
        let (_dir, root) = project(&[(name, &deep), ("sound.js", SOUND)]);
        let (code, printed) = rasp(&root, &["lint"]);
        assert_eq!(code, Some(2), "{name} {open}: {printed}");
        assert!(printed.contains("no-debugger"), "{name} {open}: {printed}");
        let reasons = [
            "it is nested too deeply",
            "nested more than 20000 levels deep",
        ];
        assert!(
            printed.contains(name) && reasons.iter().any(|reason| printed.contains(reason)),
            "{name} {open}: {printed}"
        );
    }
}

#[cfg(feature = "js")]
#[test]
fn a_script_within_the_limit_is_checked() {
    let nested = |open: &str, close: &str, levels: usize| {
        format!("{}{SOUND}{}", open.repeat(levels), close.repeat(levels))
    };
    for text in [
        nested("{", "}", 200),
        nested("function a(){", "}", 200),
        nested("a(()=>{", "});", 100),
        format!("{}c;\n{SOUND}", "a +\n".repeat(5000)),
        format!("{}c;\n{SOUND}", "b(d && e);\n".repeat(20_000)),
    ] {
        let (_dir, root) = project(&[("a.js", &text)]);
        let (code, printed) = rasp(&root, &["lint"]);
        assert_eq!(code, Some(0), "{printed}");
        assert!(printed.contains("no-debugger"), "{printed}");
    }
}

#[test]
fn deep_configs_and_scripts_do_not_crash_deadcode() {
    let manifest = r#"{"name":"a","main":"a.js"}"#;
    let mut cases = vec![("pnpm-workspace.yaml", "[".repeat(LEVELS))];
    for name in ["tsconfig.json", "knip.json", "bun.lock"] {
        cases.extend(json().map(|text| (name, text)));
    }
    cases.extend(["a.js", "vite.config.js"].map(|name| (name, "(".repeat(LEVELS))));
    cases.extend(CHAINS.map(|chain| ("a.js", format!("b={}c\n", chain.repeat(LEVELS)))));
    cases.extend(HEADS.map(|head| ("a.js", format!("{}c\n", head.repeat(LEVELS)))));
    for (name, text) in &cases {
        let mut files = vec![("package.json", manifest), (*name, text.as_str())];
        if *name != "a.js" {
            files.push(("a.js", SOUND));
        }
        let (_dir, root) = project(&files);
        let (code, printed) = rasp(&root, &["deadcode"]);
        assert!(matches!(code, Some(0..=2)), "{name}: {code:?} {printed}");
    }
}

#[cfg(feature = "js")]
#[test]
fn a_script_with_a_long_chain_is_read() {
    for part in ["a + ", "'a, b;' + ", "a(b, c) || ", "typeof "] {
        let chain = format!("import './used';\nb = {}c;\n", part.repeat(6000));
        let (_dir, root) = project(&[
            ("package.json", r#"{"name":"a","main":"a.js"}"#),
            ("a.js", &chain),
            ("b.js", SOUND),
            ("used.js", SOUND),
            ("unused.js", SOUND),
        ]);
        let (code, printed) = rasp(&root, &["deadcode"]);
        assert_eq!(code, Some(1), "{part}: {printed}");
        assert!(
            printed.contains("unused.js") && !printed.contains("/used.js"),
            "{part}: {printed}"
        );
    }
}

#[test]
fn deep_settings_are_named_when_they_cannot_be_read() {
    for text in json() {
        let (_dir, root) = project(&[("biome.json", &text), ("a.js", SOUND)]);
        let (code, printed) = rasp(&root, &["fmt", "--check"]);
        assert_eq!(code, Some(2), "{printed}");
        assert!(
            printed.contains("biome.json") && printed.contains("nested more than 500 levels deep"),
            "{printed}"
        );
        let (_dir, root) = project(&[
            ("a.schema.json", &text),
            ("a.json", r#"{"$schema":"./a.schema.json"}"#),
        ]);
        let (code, printed) = rasp(&root, &["schema", "validate"]);
        assert!(matches!(code, Some(1 | 2)), "{code:?} {printed}");
        assert!(printed.contains("a.schema.json"), "{printed}");
    }
}

#[cfg(feature = "js")]
#[test]
fn a_deep_script_does_not_crash_the_check_of_messages() {
    let chains = std::iter::once("(").chain(CHAINS).map(|deep| ("b=", deep));
    for (start, deep) in chains.chain(HEADS.map(|head| ("", head))) {
        let (_dir, root) = project(&[
            ("package.json", r#"{"dependencies":{"i18next":"1"}}"#),
            ("locales/en.json", r#"{"a":"b"}"#),
            (
                "src/deep.tsx",
                &format!("{start}{}c\n", deep.repeat(LEVELS)),
            ),
            ("src/a.tsx", "t('a');\n"),
        ]);
        for command in ["check", "extract"] {
            let (code, printed) = rasp(&root, &["i18n", command]);
            assert!(
                matches!(code, Some(0..=2)),
                "{command} {deep}: {code:?} {printed}"
            );
        }
    }
}
