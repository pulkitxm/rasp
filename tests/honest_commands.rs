use std::path::{Path, PathBuf};
use std::process::Command;

const BASE: [(&str, &str); 10] = [
    (
        "package.json",
        "{ \"name\": \"a\", \"main\": \"src/a.js\" }\n",
    ),
    (
        "src/a.js",
        "import { b } from \"./b.js\";\n\nexport const a = b;\n",
    ),
    ("src/b.js", "export const b = 1;\n"),
    ("lib/c.py", "x = 1\n"),
    ("notes.md", "# Notes\n"),
    ("locales/en/app.json", "{ \"a\": \"A\" }\n"),
    ("locales/de/app.json", "{ \"a\": \"B\" }\n"),
    (
        "dist/index.html",
        "<!doctype html>\n<html lang=\"en\"><head><title>Shop</title>\
         <meta name=\"viewport\" content=\"width=device-width\">\
         <meta name=\"description\" content=\"A shop\"></head><body><h1>Shop</h1></body></html>\n",
    ),
    (".env", "A=1\n"),
    (".env.example", "A=\n"),
];

#[derive(Clone, Copy, Debug)]
enum Harm {
    None,
    Text(&'static [u8]),
    Unreadable,
    BrokenLink,
    Folder,
    TooLarge,
}
use Harm::{BrokenLink, Folder, Text, TooLarge, Unreadable};

const LATIN: Harm = Text(b"\"caf\xe9\xff\"\n");
const NUL: Harm = Text(b"a\0b\0\n");
const EMPTY: Harm = Text(b"");

struct Project {
    root: PathBuf,
    cache: tempfile::TempDir,
    _dir: tempfile::TempDir,
}

impl Project {
    fn new(file: &str, harm: Harm) -> Option<Self> {
        let dir = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(dir.path()).unwrap();
        std::fs::create_dir_all(root.join(".git")).unwrap();
        for (name, text) in BASE {
            write(&root.join(name), text.as_bytes());
        }
        let done = harmed(&root.join(file), harm);
        done.then(|| Self {
            root,
            cache: tempfile::tempdir().unwrap(),
            _dir: dir,
        })
    }

    fn rasp(&self, args: &[&str]) -> (Option<i32>, String) {
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(args)
            .current_dir(&self.root)
            .env("RASP_CACHE_DIR", self.cache.path())
            .env_remove("GITHUB_ACTIONS")
            .env_remove("GITHUB_STEP_SUMMARY")
            .output()
            .unwrap();
        (
            output.status.code(),
            format!(
                "{}{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            ),
        )
    }
}

fn write(path: &Path, bytes: &[u8]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

fn harmed(path: &Path, harm: Harm) -> bool {
    match harm {
        Harm::None => true,
        Text(bytes) => {
            write(path, bytes);
            true
        }
        TooLarge => {
            write(path, &b"x\n".repeat(6 << 20));
            true
        }
        Folder => {
            drop(std::fs::remove_file(path));
            write(&path.join("inside.txt"), b"x\n");
            true
        }
        #[cfg(unix)]
        BrokenLink => {
            drop(std::fs::remove_file(path));
            std::os::unix::fs::symlink("nowhere", path).unwrap();
            true
        }
        #[cfg(unix)]
        Unreadable => {
            use std::os::unix::fs::PermissionsExt as _;
            if !path.exists() {
                if path.extension().is_some()
                    || path.file_name().is_some_and(|name| name == ".raspignore")
                {
                    write(path, b"a\n");
                } else {
                    std::fs::create_dir_all(path).unwrap();
                }
            }
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o000)).unwrap();
            if path.is_dir() {
                std::fs::read_dir(path).is_err()
            } else {
                std::fs::read(path).is_err()
            }
        }
        #[cfg(not(unix))]
        BrokenLink | Unreadable => false,
    }
}

struct Case {
    args: &'static [&'static str],
    file: &'static str,
    harm: Harm,
    code: i32,
    says: &'static [&'static str],
}

const fn case(
    args: &'static [&'static str],
    file: &'static str,
    harm: Harm,
    code: i32,
    says: &'static [&'static str],
) -> Case {
    Case {
        args,
        file,
        harm,
        code,
        says,
    }
}

const CHECK: &[&str] = &["check"];
const FMT: &[&str] = &["fmt", "--check"];
const DOCTOR: &[&str] = &["doctor"];
const LINT: &[&str] = &["lint"];
const DEADCODE: &[&str] = &["deadcode"];
const DEADCODE_PYTHON: &[&str] = &["deadcode", "--lang", "python"];
const DEADCODE_RUST: &[&str] = &["deadcode", "--lang", "rust"];
const SCHEMA: &[&str] = &["schema", "validate"];
const SPELL: &[&str] = &["spell"];
const ENV: &[&str] = &["env", "check"];
const I18N: &[&str] = &["i18n", "check"];
const AUDIT: &[&str] = &["audit", "web", "dist", "--static-only"];

const CASES: &[Case] = &[
    case(CHECK, "notes.md", Harm::None, 0, &["no problems"]),
    case(SPELL, "notes.md", Harm::None, 0, &["no problems"]),
    case(DEADCODE, "notes.md", Harm::None, 0, &[]),
    case(ENV, "notes.md", Harm::None, 0, &["no problems"]),
    case(I18N, "notes.md", Harm::None, 0, &["no problems"]),
    case(AUDIT, "notes.md", Harm::None, 0, &["on 1 page"]),
    case(
        CHECK,
        "notes.md",
        BrokenLink,
        0,
        &["Skipped 1 file: 1 broken link"],
    ),
    case(
        CHECK,
        "notes.md",
        LATIN,
        0,
        &["Skipped 1 file: 1 not UTF-8"],
    ),
    case(CHECK, "notes.md", NUL, 0, &["Skipped 1 file: 1 binary"]),
    case(
        CHECK,
        "notes.md",
        TooLarge,
        0,
        &["12582912 bytes, budget is 1048576"],
    ),
    case(CHECK, "notes.md", Unreadable, 2, &["cannot read notes.md"]),
    case(
        SPELL,
        "notes.md",
        BrokenLink,
        0,
        &["Skipped 3 files: 1 broken link, 2 hidden files"],
    ),
    case(
        SPELL,
        "notes.md",
        NUL,
        0,
        &["Skipped 3 files: 1 binary, 2 hidden files"],
    ),
    case(SPELL, "notes.md", Unreadable, 2, &["cannot read notes.md"]),
    case(FMT, "notes.md", BrokenLink, 1, &["1 file skipped"]),
    case(
        FMT,
        "package.json",
        Unreadable,
        2,
        &["failed package.json  cannot read it: permission denied"],
    ),
    case(
        FMT,
        "package.json",
        LATIN,
        2,
        &[
            "failed package.json  stream did not contain valid UTF-8",
            "1 file could not be formatted\nLeft",
        ],
    ),
    case(
        DOCTOR,
        "notes.md",
        BrokenLink,
        0,
        &["Skipped 1 file: 1 broken link"],
    ),
    case(
        DOCTOR,
        "notes.md",
        LATIN,
        0,
        &["Skipped 1 file: 1 not UTF-8"],
    ),
    case(DOCTOR, "notes.md", NUL, 0, &["Skipped 1 file: 1 binary"]),
    case(
        DOCTOR,
        "notes.md",
        TooLarge,
        0,
        &["skipped notes.md: 12 MiB"],
    ),
    case(
        DOCTOR,
        "notes.md",
        Unreadable,
        2,
        &[
            "cannot read notes.md",
            "partial score: 1 path could not be read",
        ],
    ),
    case(
        DOCTOR,
        "rasp.toml",
        BrokenLink,
        2,
        &["cannot read", "rasp.toml"],
    ),
    case(
        DEADCODE,
        "package.json",
        Text(b"{ \"name\": \"a\", "),
        2,
        &["cannot parse package.json"],
    ),
    case(
        DEADCODE,
        "package.json",
        EMPTY,
        2,
        &["cannot parse package.json"],
    ),
    case(
        DEADCODE,
        "package.json",
        LATIN,
        2,
        &["cannot read package.json"],
    ),
    case(
        DEADCODE,
        "package.json",
        NUL,
        2,
        &["cannot parse package.json"],
    ),
    case(
        DEADCODE,
        "package.json",
        Unreadable,
        2,
        &["cannot read package.json"],
    ),
    case(
        DEADCODE,
        "src/a.js",
        Text(b"import { b } from \"./b.js\";\nconst c = ;\n"),
        2,
        &["cannot parse src/a.js: Unexpected token at 2:11; fix it, or add it to `files.exclude`"],
    ),
    case(
        DEADCODE,
        "src/a.js",
        Unreadable,
        2,
        &["cannot read src/a.js"],
    ),
    case(
        DEADCODE,
        "src/a.js",
        Text(b"import { b } from \"./b.js\";\n// caf\xe9\nconsole.log(b);\n"),
        0,
        &[],
    ),
    case(
        DEADCODE_PYTHON,
        "lib/c.py",
        Text(b"def f(:\n"),
        2,
        &["cannot parse lib/c.py"],
    ),
    case(SCHEMA, "notes.md", Harm::None, 0, &["no file was checked"]),
    case(SCHEMA, "locales", Unreadable, 2, &["cannot read locales"]),
    case(
        SCHEMA,
        "package.json",
        Unreadable,
        2,
        &["cannot read package.json"],
    ),
    case(
        DEADCODE,
        "tsconfig.json",
        Text(b"{ \"a\": "),
        2,
        &["cannot parse tsconfig.json"],
    ),
    case(DEADCODE, "tsconfig.json", EMPTY, 0, &[]),
    case(
        DEADCODE,
        "pnpm-workspace.yaml",
        Text(b"packages: [a\n"),
        2,
        &["cannot parse pnpm-workspace.yaml"],
    ),
    case(
        DEADCODE,
        "knip.json",
        BrokenLink,
        2,
        &["cannot read", "knip.json"],
    ),
    case(
        DEADCODE_PYTHON,
        "pyproject.toml",
        Text(b"[project\n"),
        2,
        &["cannot parse pyproject.toml"],
    ),
    case(
        DEADCODE_RUST,
        "Cargo.toml",
        Text(b"a = [\n"),
        2,
        &["cannot parse Cargo.toml"],
    ),
    case(
        LINT,
        ".oxlintrc.json",
        BrokenLink,
        2,
        &["cannot read", ".oxlintrc.json: it is a broken link"],
    ),
    case(
        FMT,
        ".prettierrc",
        BrokenLink,
        2,
        &[".prettierrc", "it is a broken link"],
    ),
    case(
        SPELL,
        "typos.toml",
        BrokenLink,
        2,
        &["cannot read", "typos.toml: it is a broken link"],
    ),
    case(
        ENV,
        ".env.schema",
        BrokenLink,
        2,
        &["cannot read", ".env.schema"],
    ),
    case(CHECK, "rasp.toml", Folder, 2, &["cannot read", "rasp.toml"]),
    case(
        CHECK,
        ".raspignore",
        Text(b"a\nb[z-a]\n"),
        2,
        &[".raspignore at line 2"],
    ),
    case(
        FMT,
        ".raspignore",
        Text(b"b[z-a]\n"),
        2,
        &[".raspignore at line 1"],
    ),
    case(
        LINT,
        ".raspignore",
        Unreadable,
        2,
        &["cannot read", ".raspignore"],
    ),
    case(
        AUDIT,
        "dist/b.html",
        BrokenLink,
        2,
        &["cannot read", "b.html: it is a broken link"],
    ),
    case(
        AUDIT,
        "dist/sub",
        Unreadable,
        2,
        &["cannot read", "sub: permission denied"],
    ),
    case(ENV, ".env", BrokenLink, 2, &["cannot read", ".env"]),
    case(ENV, ".env", LATIN, 2, &["cannot read", ".env"]),
    case(ENV, ".env", Unreadable, 2, &["cannot read", ".env"]),
    case(
        ENV,
        ".env",
        Text(b"A=\"1\n"),
        1,
        &["quoted value is never closed"],
    ),
    case(
        ENV,
        ".env.example",
        BrokenLink,
        2,
        &["cannot read", ".env.example"],
    ),
    case(
        ENV,
        ".env.example",
        LATIN,
        2,
        &["cannot read", ".env.example"],
    ),
    case(
        I18N,
        "locales/de/app.json",
        Text(b"{ \"a\": "),
        1,
        &["i18n/parse-error"],
    ),
    case(I18N, "locales/de/app.json", LATIN, 1, &["i18n/parse-error"]),
    case(
        I18N,
        "locales/de/app.json",
        BrokenLink,
        1,
        &["i18n/parse-error"],
    ),
    case(
        I18N,
        "locales/de/app.json",
        Unreadable,
        2,
        &["cannot read locales/de/app.json"],
    ),
    case(
        AUDIT,
        "dist/index.html",
        Unreadable,
        2,
        &["cannot read dist/index.html"],
    ),
    case(
        AUDIT,
        "dist/index.html",
        BrokenLink,
        2,
        &["index.html: it is a broken link"],
    ),
    case(
        AUDIT,
        "dist/index.html",
        Folder,
        2,
        &["has no HTML page to audit"],
    ),
    case(
        AUDIT,
        "dist/index.html",
        EMPTY,
        0,
        &["1 page without a doctype"],
    ),
    case(
        LINT,
        "a.sh",
        BrokenLink,
        0,
        &["Skipped 1 file: 1 broken link"],
    ),
];

const WRONG_CONFIGS: &[(&str, &str, &[&str])] = &[
    (
        "[rules]\nno-em-dash = \"loud\"\n",
        "check",
        &[
            "rasp.toml",
            "expected \"off\", \"warn\", \"error\"",
            "rules.no-em-dash",
        ],
    ),
    (
        "[rules]\nno-such-rule = \"error\"\n",
        "check",
        &["unknown rule `no-such-rule`"],
    ),
    (
        "[files]\nexclude = [\"a[\"]\n",
        "check",
        &["rasp.toml", "files.exclude", "bad glob `a[`"],
    ),
    (
        "[files]\nexclude = [\"a[\"]\n",
        "lint",
        &["rasp.toml", "files.exclude", "bad glob `a[`"],
    ),
    (
        "[files]\nexclude = [\"a[\"]\n",
        "loc",
        &["rasp.toml", "files.exclude", "bad glob `a[`"],
    ),
    (
        "[pipelines]\nci = [\"check\"]\n",
        "check",
        &[
            "rasp.toml",
            "expected a table such as { tasks",
            "pipelines.ci",
        ],
    ),
    (
        "[nope]\na = 1\n",
        "check",
        &["rasp.toml", "unknown field `nope`"],
    ),
    (
        "[doctor]\npacks = [\"rasp/nope\"]\n",
        "doctor",
        &["pack rasp/nope"],
    ),
    (
        "[env]\nschema = \"nope.toml\"\n",
        "env",
        &["nope.toml does not exist"],
    ),
    ("[files\n", "spell", &["rasp.toml"]),
    (
        "[env]\nexample = \"nope\"\n",
        "env",
        &["[env].example names nope"],
    ),
];

#[test]
fn every_command_tells_what_it_could_not_read() {
    let mut wrong = Vec::new();
    let mut left = Vec::new();
    for case in CASES {
        let Some(project) = Project::new(case.file, case.harm) else {
            left.push(case.harm);
            continue;
        };
        let runs = [project.rasp(case.args), project.rasp(case.args)];
        for (round, (code, said)) in runs.iter().enumerate() {
            let missing: Vec<&&str> = case
                .says
                .iter()
                .filter(|word| !said.replace('\\', "/").contains(**word))
                .collect();
            if *code != Some(case.code) || !missing.is_empty() {
                wrong.push(format!(
                    "{:?}, {} {:?}, run {round}: {code:?} instead of {}, without {missing:?}\n{said}",
                    case.args, case.file, case.harm, case.code
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    let may_be_left =
        |harm: &Harm| matches!(harm, Unreadable) || cfg!(windows) && matches!(harm, BrokenLink);
    assert!(left.iter().all(may_be_left), "{left:?}");
}

#[test]
fn a_wrong_config_is_named_with_its_place() {
    let mut wrong = Vec::new();
    for (config, command, says) in WRONG_CONFIGS {
        let project = Project::new("notes.md", Harm::None).unwrap();
        write(&project.root.join("rasp.toml"), config.as_bytes());
        let args: &[&str] = if *command == "env" {
            ENV
        } else {
            std::slice::from_ref(command)
        };
        let (code, said) = project.rasp(args);
        if code != Some(2) || says.iter().any(|word| !said.contains(word)) {
            wrong.push(format!("{config:?}, {command}: {code:?}\n{said}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn doctor_counts_what_it_did_not_read_in_its_json() {
    let project = Project::new("notes.md", NUL).unwrap();
    let (code, said) = project.rasp(&["doctor", "--format", "json"]);
    assert_eq!(code, Some(0), "{said}");
    let start = said.find('{').unwrap();
    let report: serde_json::Value = serde_json::Deserializer::from_str(said.get(start..).unwrap())
        .into_iter()
        .next()
        .unwrap()
        .unwrap();
    assert_eq!(report["skipped"][0]["path"], "notes.md", "{report}");
    assert_eq!(report["skipped"][0]["reason"], "binary", "{report}");
}

#[test]
fn what_the_settings_of_other_tools_leave_out_is_counted() {
    let project = Project::new("notes.md", Harm::None).unwrap();
    for (name, text) in [
        (
            "ruff.toml",
            "extend-exclude = [\"lib/gen\", \"lib/one.py\"]\n",
        ),
        ("lib/gen/a.py", "x=1\n"),
        ("lib/one.py", "x=1\n"),
        (".prettierignore", "old.json\n"),
        ("old.json", "{\"a\":1}\n"),
    ] {
        write(&project.root.join(name), text.as_bytes());
    }
    let python = if cfg!(feature = "python") { 2 } else { 0 };
    let (_, said) = project.rasp(FMT);
    let wanted = match python {
        0 => "1 file skipped",
        _ => "3 files skipped",
    };
    assert!(said.contains(wanted), "{said}");
    let (_, said) = project.rasp(&["lint"]);
    assert_eq!(
        said.contains("Skipped 2 files: 2 left out by the settings of ruff"),
        python == 2,
        "{said}"
    );
}

fn git(root: &Path, args: &[&str]) {
    let git = Command::new("git").args(args).current_dir(root).status();
    assert!(git.unwrap().success());
}

fn with(files: &[(&str, &str)]) -> Project {
    let project = Project::new("notes.md", Harm::None).unwrap();
    for (name, text) in files {
        write(&project.root.join(name), text.as_bytes());
    }
    project
}

#[test]
fn deadcode_accepts_every_correct_kind_of_component() {
    let project = with(&[
        (
            "src/a.js",
            "import \"./g.vue\";\nimport \"./c.vue\";\nimport \"./p.astro\";\nimport \"./m.mdx\";\n\
             import { b } from \"./b.js\";\n\nexport const a = b;\n",
        ),
        (
            "src/g.vue",
            "<script setup lang=\"ts\">\nconst pick = <T>(a: T): T => a;\n\
             const body = <HTMLElement>document.body;\npick(body);\n</script>\n",
        ),
        (
            "src/c.vue",
            "<!-- <script>\nconst a = ;\n</script> -->\n<script lang=\"coffee\">\na = -> 1 if b\n</script>\n",
        ),
        (
            "src/p.astro",
            "---\nif (!Astro.props.a) return Astro.redirect(\"/\");\n---\n\
             <script type=\"application/ld+json\">{\"a\":1}</script>\n",
        ),
        (
            "src/m.mdx",
            "import x from \"./b.js\";\n\nSome text about\nimport statements, and\n\
             export controls of goods.\n\n````md\n```js\nimport nothing here\n```\n````\n",
        ),
    ]);
    let (code, said) = project.rasp(DEADCODE);
    assert_eq!(code, Some(0), "{said}");
    assert!(!said.contains("cannot parse"), "{said}");
    assert!(!said.contains("was not read"), "{said}");
}

#[test]
fn code_that_deadcode_cannot_read_is_named_and_can_be_excluded() {
    let broken = [
        (
            "src/a.js",
            "import \"./x.js\";\nimport \"./flow.js\";\nimport { b } from \"./b.js\";\n\nexport const a = b;\n",
        ),
        ("src/x.js", "const = ;\n"),
        (
            "src/flow.js",
            "// @flow\nexport const f = (a: ?string) => a;\n",
        ),
    ];
    let project = with(&broken);
    let (code, said) = project.rasp(DEADCODE);
    assert_eq!(code, Some(2), "{said}");
    assert!(said.contains("cannot parse src/x.js"), "{said}");
    assert!(said.contains("warning: skipped src/flow.js"), "{said}");
    write(
        &project.root.join("rasp.toml"),
        b"[files]\nexclude = [\"src/x.js\"]\n",
    );
    let (code, said) = project.rasp(DEADCODE);
    assert_ne!(code, Some(2), "{said}");
    let (_, said) = project.rasp(&["deadcode", "--fix"]);
    assert!(said.contains("removed nothing from"), "{said}");
}

#[test]
fn a_broken_package_of_a_workspace_does_not_hide_the_others() {
    let project = with(&[
        (
            "package.json",
            "{ \"name\": \"a\", \"main\": \"src/a.js\", \"workspaces\": [\"packages/*\"] }\n",
        ),
        (
            "packages/tpl/package.json",
            "{ \"name\": \"{{name}}\", {{deps}} }\n",
        ),
        ("src/unused.js", "export const u = 1;\n"),
    ]);
    let (code, said) = project.rasp(DEADCODE);
    assert_eq!(code, Some(2), "{said}");
    assert!(
        said.contains("cannot parse packages/tpl/package.json"),
        "{said}"
    );
    assert!(said.contains("src/unused.js"), "{said}");
}

#[test]
fn deadcode_leaves_a_file_that_is_not_utf_8_as_it_is() {
    let project = with(&[
        (
            "src/a.js",
            "import \"./z.js\";\nimport \"./c.js\";\nimport { b } from \"./b.js\";\n\nexport const a = b;\n",
        ),
        ("src/c.js", "export const one = 1;\n"),
    ]);
    let latin = b"// caf\xe9\nexport const two = 2;\n";
    write(&project.root.join("src/z.js"), latin);
    let (code, said) = project.rasp(&["deadcode", "--fix"]);
    assert_eq!(code, Some(0), "{said}");
    assert!(
        said.contains("src/z.js, because it is not UTF-8 text"),
        "{said}"
    );
    assert_eq!(std::fs::read(project.root.join("src/z.js")).unwrap(), latin);
    let other = std::fs::read_to_string(project.root.join("src/c.js")).unwrap();
    assert_eq!(other, "const one = 1;\nexport {};\n");
}

#[test]
fn lint_does_not_pass_a_path_that_is_not_there() {
    for file in ["src/a.js", "notes.md"] {
        let project = with(&[]);
        if file == "notes.md" {
            for code in ["src", "lib", "dist"] {
                std::fs::remove_dir_all(project.root.join(code)).unwrap();
            }
        }
        let (code, said) = project.rasp(&["lint", "nope.js"]);
        assert_eq!(code, Some(1), "{file}: {said}");
        assert!(said.starts_with("No files found to lint"), "{said}");
        for name in ["nope.md", "nope.py"] {
            let (code, said) = project.rasp(&["lint", name]);
            assert_eq!(code, Some(2), "{file} {name}: {said}");
            assert_eq!(said.trim(), format!("rasp: no such path {name}"));
        }
    }
}

#[test]
fn a_glob_of_a_config_above_is_blamed_on_that_config() {
    let project = with(&[
        ("rasp.toml", "[files]\nexclude = [\"a[\"]\n"),
        ("sub/rasp.toml", "[files]\nvendored = true\n"),
    ]);
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("check")
        .current_dir(project.root.join("sub"))
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&output.stderr).replace('\\', "/");
    assert_eq!(output.status.code(), Some(2), "{said}");
    assert!(!said.contains("sub/rasp.toml"), "{said}");
    assert!(said.contains("rasp.toml"), "{said}");
    assert!(said.contains("files.exclude"), "{said}");
}

#[cfg(unix)]
#[test]
fn a_link_that_leads_nowhere_is_counted_once_in_every_selection() {
    let project = Project::new("b.py", BrokenLink).unwrap();
    let round = project.root.join("round.js");
    std::os::unix::fs::symlink("round.js", round).unwrap();
    std::fs::remove_dir_all(project.root.join(".git")).unwrap();
    for args in [&["init", "-q"][..], &["add", "."]] {
        git(&project.root, args);
    }
    let mut wrong = Vec::new();
    for (args, says) in [
        (&["check"][..], "Skipped 2 files: 2 broken links"),
        (&["check", "--staged"], "Skipped 2 files: 2 broken links"),
        (
            &["check", "--changed", "HEAD"],
            "Skipped 2 files: 2 broken links",
        ),
        (&["spell", "--staged"], "2 broken links, 2 hidden files"),
        (&["lint", "--staged"], "Skipped 2 files: 2 broken links"),
        (&["fmt", "--check", "--staged"], "2 files skipped"),
        (
            &["fmt", "--check"],
            "1 file could not be formatted, 1 file skipped",
        ),
    ] {
        let (code, said) = project.rasp(args);
        if !said.contains(says) {
            wrong.push(format!("{args:?} {code:?} without {says}\n{said}"));
        }
    }
    let (_, said) = project.rasp(&["check", "--staged", "src"]);
    if said.contains("broken link") {
        wrong.push(said);
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn hidden_files_are_counted_by_spell_and_ignored_ones_are_not() {
    let project = with(&[
        (".gitignore", ".cache/\n"),
        (".cache/a.md", "x\n"),
        (".github/b.md", "x\n"),
    ]);
    let (_, said) = project.rasp(SPELL);
    assert!(
        said.contains("Skipped 3 files and 1 folder: 3 hidden files, 1 hidden folder"),
        "{said}"
    );
}

#[test]
fn an_env_file_that_is_not_there_yet_is_named_without_failing() {
    let project = with(&[(
        "rasp.toml",
        "[env]\nfiles = [\".env\", \"config/x.env\"]\n\n[env.vars.A]\ntype = \"int\"\n",
    )]);
    let (code, said) = project.rasp(&["env", "check"]);
    assert_eq!(code, Some(0), "{said}");
    assert!(
        said.contains("[env].files names config/x.env, which is not there, so it was not checked"),
        "{said}"
    );
    for file in [".env", ".env.example"] {
        std::fs::remove_file(project.root.join(file)).unwrap();
    }
    let (code, said) = project.rasp(&["env", "check", "--process"]);
    assert_eq!(code, Some(0), "{said}");
    assert!(said.contains("no problems"), "{said}");
    assert!(!said.contains("not checked"), "{said}");
}

#[test]
fn a_wrong_raspignore_in_a_folder_below_is_named() {
    let project = with(&[("sub/.raspignore", "ok\nb[z-a]\n"), ("sub/a.md", "x\n")]);
    for args in [&["check"][..], &["fmt", "--check"], &["spell"]] {
        let (code, said) = project.rasp(args);
        assert_eq!(code, Some(2), "{args:?}: {said}");
        assert!(said.contains("sub/.raspignore"), "{args:?}: {said}");
        assert!(said.contains("line 2"), "{args:?}: {said}");
    }
    write(
        &project.root.join("sub/.raspignore"),
        b"b[z-a]\nq\nc[z-a]\n",
    );
    write(
        &project.root.join("rasp.toml"),
        b"[files]\nexclude = [\"sub/**\"]\n",
    );
    for args in [&["check"][..], &["fmt", "--check"], &["spell"]] {
        let (code, said) = project.rasp(args);
        assert_eq!(code, Some(2), "{args:?}: {said}");
        assert!(!said.contains("files.exclude"), "{args:?}: {said}");
    }
}

#[cfg(unix)]
#[test]
fn only_the_oxlint_config_in_use_must_lead_somewhere() {
    let project = with(&[
        ("in/a.js", "export const a = 1;\n"),
        ("in/.oxlintrc.json", "{}\n"),
        ("deep/b.js", "export const b = 1;\n"),
    ]);
    let link = |name: &str| {
        std::os::unix::fs::symlink("nowhere", project.root.join(name)).unwrap();
    };
    link("deep/.oxlintrc.json");
    let (code, said) = project.rasp(&["lint"]);
    assert_eq!(code, Some(2), "{said}");
    assert!(said.contains("cannot read deep/.oxlintrc.json"), "{said}");
    let (code, said) = project.rasp(&["lint", "in", "notes.md"]);
    assert_eq!(code, Some(0), "{said}");
    std::fs::remove_file(project.root.join("deep/b.js")).unwrap();
    let (code, said) = project.rasp(&["lint"]);
    assert_eq!(code, Some(0), "{said}");
    std::fs::remove_file(project.root.join("deep/.oxlintrc.json")).unwrap();
    link(".oxlintrc.json");
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "a.js"])
        .current_dir(project.root.join("in"))
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0), "{output:?}");
}

#[cfg(unix)]
#[test]
fn a_selection_of_broken_links_alone_is_counted() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["z.js", "y.py", "x.sh", "w.md"] {
        std::os::unix::fs::symlink("nowhere", dir.path().join(name)).unwrap();
    }
    let run = |program: &str, args: &[&str]| {
        Command::new(program)
            .args(args)
            .current_dir(dir.path())
            .env_remove("GITHUB_ACTIONS")
            .output()
            .unwrap()
    };
    assert!(run("git", &["init", "-q"]).status.success());
    assert!(run("git", &["add", "."]).status.success());
    let rasp = env!("CARGO_BIN_EXE_rasp");
    let said = String::from_utf8(run(rasp, &["lint", "--staged"]).stdout).unwrap();
    assert!(said.contains("no file was checked"), "{said}");
    let json = run(rasp, &["lint", "--staged", "--output-format", "json"]).stdout;
    let report: serde_json::Value = serde_json::from_slice(&json).unwrap();
    assert_eq!(report["skipped"].as_array().unwrap().len(), 4, "{report}");
}

#[test]
fn a_link_to_a_heading_that_was_not_checked_is_told_on_every_run() {
    let project = with(&[("a.md", "# A [x](b.md#nope)\n")]);
    write(&project.root.join("b.md"), b"# B\xe9\n");
    for _ in 0..2 {
        let (code, said) = project.rasp(&["lint", "a.md"]);
        assert_eq!(code, Some(0), "{said}");
        assert!(
            said.contains("b.md: links to its headings were not checked"),
            "{said}"
        );
    }
    write(&project.root.join("b.md"), b"# B\n");
    if !harmed(&project.root.join("b.md"), Unreadable) {
        return;
    }
    for _ in 0..2 {
        let (code, said) = project.rasp(&["lint", "a.md"]);
        assert_eq!(code, Some(2), "{said}");
        assert!(
            said.contains("it links to a heading in b.md, which cannot be read"),
            "{said}"
        );
    }
}

#[test]
fn a_python_file_in_a_prettierignore_is_formatted_without_a_wrong_word() {
    let project = with(&[(".prettierignore", "a.py\n"), ("a.py", "x  =  1\n")]);
    let (code, said) = project.rasp(&["fmt", "a.py"]);
    assert_eq!(code, Some(0), "{said}");
    assert!(!said.contains("ignore file"), "{said}");
    let text = std::fs::read_to_string(project.root.join("a.py")).unwrap();
    assert_eq!(text, "x = 1\n");
}

#[test]
fn an_editorconfig_that_cannot_be_read_stops_the_format() {
    for harm in [Unreadable, BrokenLink] {
        let project = with(&[
            (".editorconfig", "[*]\nindent_size = 8\n"),
            ("a.js", "if (a) {\n        b();\n}\n"),
        ]);
        if !harmed(&project.root.join(".editorconfig"), harm) {
            continue;
        }
        let (code, said) = project.rasp(&["fmt"]);
        assert_eq!(code, Some(2), "{harm:?}: {said}");
        assert!(said.contains(".editorconfig"), "{harm:?}: {said}");
        let text = std::fs::read_to_string(project.root.join("a.js")).unwrap();
        assert!(text.contains("        b();"), "{harm:?}: {text}");
    }
}

#[test]
fn nothing_to_do_is_told_as_it_is() {
    let project = with(&[]);
    std::fs::create_dir_all(project.root.join("empty")).unwrap();
    let (_, said) = project.rasp(&["doctor", "empty"]);
    assert!(said.contains("no file was checked"), "{said}");
    git(&project.root, &["init", "-q"]);
    let (code, said) = project.rasp(&["hooks", "run", "pre-comit"]);
    assert_eq!(code, Some(2), "{said}");
    assert!(said.contains("`pre-comit` is not a git hook"), "{said}");
    let project = with(&[
        ("rasp.toml", "[env]\nfiles = [\"nope*\"]\n[env.vars.A]\n"),
        (".env.example", "A=\n"),
    ]);
    let (code, said) = project.rasp(&["env", "check"]);
    assert_eq!(code, Some(0), "{said}");
    assert!(said.contains("nope*, which matches no file"), "{said}");
    write(&project.root.join("config/y.env"), b"A=1\n");
    write(
        &project.root.join("rasp.toml"),
        b"[env]\nfiles = [\"./*.env\"]\n[env.vars.A]\n",
    );
    let (code, said) = project.rasp(&["env", "check"]);
    assert_eq!(code, Some(0), "{said}");
    assert!(!said.contains("matches no file"), "{said}");
}

#[cfg(unix)]
#[test]
fn a_config_to_migrate_behind_a_broken_link_is_named() {
    for (name, command) in [
        ("lefthook.yml", ["hooks", "migrate", "--dry-run"]),
        (".eslintrc.json", ["config", "migrate", "--dry-run"]),
    ] {
        let project = with(&[]);
        git(&project.root, &["init", "-q"]);
        std::os::unix::fs::symlink("nowhere", project.root.join(name)).unwrap();
        let (code, said) = project.rasp(&command);
        assert_eq!(code, Some(2), "{said}");
        assert!(
            said.contains(&format!("cannot read {name}: it is a broken link")),
            "{said}"
        );
    }
}

#[test]
fn a_linked_file_that_was_not_read_does_not_hide_the_checked_one() {
    let project = with(&[
        ("a.md", "# A [x](b.md#nope)\n"),
        ("c.md", "[x](d.html#nope)\n"),
    ]);
    write(&project.root.join("b.md"), b"# B\xe9\n");
    write(&project.root.join("d.html"), b"<p>\xe9</p>\n");
    let (_, said) = project.rasp(&["lint", "a.md"]);
    assert!(said.contains("inted 1 file"), "{said}");
    assert!(!said.contains("no file was checked"), "{said}");
    let (_, said) = project.rasp(&["lint", "c.md"]);
    assert!(
        said.contains("d.html: links to its headings were not checked"),
        "{said}"
    );
    let project = with(&[("a.md", "[x](b.md#first)\n")]);
    write(&project.root.join("b.md"), b"\xef\xbb\xbf# First\n");
    let (code, said) = project.rasp(&["lint", "a.md"]);
    assert_eq!(code, Some(0), "{said}");
    let project = with(&[
        ("a.md", "[x](docs/#first)\n"),
        ("docs/README.md", "# First\n"),
    ]);
    let (code, said) = project.rasp(&["lint", "a.md"]);
    assert_eq!(code, Some(0), "{said}");
    write(&project.root.join("docs/README.md"), b"# Second\n");
    let (code, said) = project.rasp(&["lint", "a.md"]);
    assert_eq!(code, Some(1), "{said}");
}

#[test]
fn env_checks_every_file_it_is_given_or_names_it() {
    let schema = "[env]\nfiles = [\"target/.env\"]\n[env.vars.A]\ntype = \"int\"\n";
    let project = with(&[("rasp.toml", schema), ("target/.env", "A=x\n")]);
    let (code, said) = project.rasp(&["env", "check"]);
    assert_eq!(code, Some(1), "{said}");
    let schema = "[env]\nfiles = [\"apps/*/.env\"]\n[env.vars.A]\n";
    let project = with(&[
        ("rasp.toml", schema),
        ("apps/a/.env", "A=1\n"),
        ("apps/b/.env", "B=1\n"),
    ]);
    if harmed(&project.root.join("apps/b"), Unreadable) {
        let (code, said) = project.rasp(&["env", "check"]);
        assert_eq!(code, Some(2), "{said}");
        assert!(said.contains("cannot read apps/b"), "{said}");
    }
}

#[test]
fn hooks_migrate_keeps_what_the_hooks_call() {
    let project = with(&[
        (".husky/pre-commit", "sh .husky/check.sh\n"),
        (".husky/check.sh", "true\n"),
    ]);
    git(&project.root, &["init", "-q"]);
    let (code, said) = project.rasp(&["hooks", "migrate", "--remove-sources"]);
    assert_eq!(code, Some(0), "{said}");
    assert!(project.root.join(".husky/check.sh").is_file(), "{said}");
    assert!(!project.root.join(".husky/pre-commit").exists(), "{said}");
    assert!(said.contains("check.sh"), "{said}");
}

#[test]
fn a_commit_msg_hook_without_a_message_is_an_error() {
    let project = with(&[("rasp.toml", "[hooks.commit-msg]\nconventional = true\n")]);
    git(&project.root, &["init", "-q"]);
    let (code, said) = project.rasp(&["hooks", "run", "commit-msg"]);
    assert_eq!(code, Some(2), "{said}");
    assert!(said.contains("needs the file with the message"), "{said}");
}

#[test]
fn migrated_hooks_keep_their_meaning_and_name_what_they_lose() {
    let project = with(&[
        (
            "lefthook.yml",
            "remotes: []\npre-commit:\n  exclude_tags: [a]\n  commands:\n    lint:\n      run: \
             npx eslint --max-warnings 0 src && npm test\n      only: main\n      env:\n        A: 1\n    \
             show:\n      run: prettier src\n    pipe:\n      run: eslint src | tee log\n    \
             many:\n      run: |\n        npx eslint {staged_files}\n        npx prettier --check {staged_files}\n  \
             scripts:\n    a.sh:\n      stage_fixed: true\n",
        ),
        (
            ".husky/pre-push",
            "npx eslint --ext .js lib\nbiome migrate\n",
        ),
        (
            "package.json",
            "{ \"name\": \"a\", \"lint-staged\": { \"*.js\": \"prettier --write --tab-width 4\" } }\n",
        ),
    ]);
    git(&project.root, &["init", "-q"]);
    let (code, said) = project.rasp(&["hooks", "migrate", "--dry-run"]);
    assert_eq!(code, Some(0), "{said}");
    for expected in [
        "\"rasp lint src && npm test\"",
        "\"prettier src\"",
        "rasp lint {staged_files}\nrasp fmt --check {staged_files}",
        "`stage_fixed` of lefthook pre-commit `a.sh` was dropped",
        "\"eslint src | tee log\"",
        "\"rasp lint lib\"",
        "\"biome migrate\"",
        "A = \"1\"",
        "`--max-warnings 0` of eslint was dropped",
        "`--ext .js` of eslint was dropped",
        "`only` of lefthook pre-commit `lint` was dropped",
        "`exclude_tags` of lefthook pre-commit was dropped",
        "`remotes` of the lefthook config was dropped",
    ] {
        assert!(said.contains(expected), "{expected}: {said}");
    }
    let project = with(&[("lefthook.toml", "[pre-commit]\n")]);
    git(&project.root, &["init", "-q"]);
    let (_, said) = project.rasp(&["hooks", "migrate", "--dry-run"]);
    assert!(said.contains("lefthook.toml was not imported"), "{said}");
}

#[test]
fn hooks_that_rasp_cannot_express_stay_as_they_are() {
    let project = with(&[
        (".husky/pre-commit", "cd web && npm test\n"),
        (
            ".husky/pre-push",
            "[ -n \"$CI\" ] && exit 0\nexport NODE_ENV=test\nnpm test\n",
        ),
        (
            ".pre-commit-config.yaml",
            "exclude: ^vendor/\nrepos:\n- repo: https://example.com/ruff\n  hooks:\n  - id: ruff-format\n  \
             - id: black\n    exclude: '\\.md$'\n- repo: local\n  hooks:\n  - id: no-pdb\n    language: pygrep\n    \
             entry: import pdb\n  - id: cop\n    language: system\n    entry: rubocop\n    types: [ruby]\n",
        ),
        ("package.json", "{ \"name\": \"a\" }\n"),
    ]);
    git(&project.root, &["init", "-q"]);
    let (code, said) = project.rasp(&["hooks", "migrate", "--dry-run"]);
    assert_eq!(code, Some(0), "{said}");
    for expected in [
        "\"cd web && npm test\"",
        "set -e\n[ -n \"$CI\" ] && exit 0\nexport NODE_ENV=test\nnpm test",
        "\"*.ipynb\"",
        "(?:^vendor/)|(?:",
        "pre-commit run no-pdb",
        "pre-commit run cop",
    ] {
        assert!(said.contains(expected), "{expected}: {said}");
    }
}

fn migrated(files: &[(&str, &str)], args: &[&str]) -> (Project, String) {
    let project = with(files);
    git(&project.root, &["init", "-q"]);
    let all: Vec<&str> = ["hooks", "migrate"].iter().chain(args).copied().collect();
    let (code, said) = project.rasp(&all);
    assert_eq!(code, Some(0), "{said}");
    (project, said)
}

fn pre_commit(hooks: &str) -> String {
    format!("repos:\n- repo: https://example.com/a\n  hooks:\n{hooks}")
}

#[test]
fn common_hooks_keep_what_they_do() {
    let config = ".pre-commit-config.yaml";
    let husky = ".husky/pre-commit";
    for (name, text, expected) in [
        (
            config,
            pre_commit("  - id: codespell\n    args: [--ignore-words-list, \"nd, te\"]\n"),
            vec!["\"rasp spell {files}\"", "`--ignore-words-list nd, te`"],
        ),
        (
            config,
            pre_commit("  - id: flake8\n    args: [\"--extend-ignore=E203, W503\"]\n"),
            vec!["\"rasp lint {files}\"", "`--extend-ignore=E203, W503`"],
        ),
        (
            config,
            pre_commit("  - id: gitlint\n"),
            vec!["[hooks.commit-msg", "pre-commit run gitlint --hook-stage commit-msg --commit-msg-filename {1}"],
        ),
        (
            config,
            pre_commit("  - id: commitizen\n"),
            vec!["[hooks.commit-msg]\nconventional = true"],
        ),
        (
            config,
            pre_commit("  - id: conventional-pre-commit\n    args: [--strict, --force-scope, feat, ticket]\n"),
            vec!["types = [\"feat\", \"ticket\"]", "require_scope = true", "`--strict`"],
        ),
        (
            config,
            pre_commit("  - id: conventional-pre-commit\n    args: [ticket]\n    additional_dependencies: [x]\n"),
            vec!["types = [\"ticket\", \"feat\", \"fix\"]", "`additional_dependencies`"],
        ),
        (
            config,
            pre_commit("  - id: ruff-format\n    always_run: true\n    exclude: ^vendor/\n"),
            vec!["exclude_regex = \"^vendor/\"", "always runs, but rasp runs it only when files match"],
        ),
        (
            config,
            pre_commit("  - id: other\n    always_run: true\n"),
            vec!["run = \"pre-commit run other --hook-stage pre-commit\"\n"],
        ),
        (
            config,
            "repos:\n- repo: local\n  hooks:\n  - id: t\n    entry: x\n    language: system\n    args: [\"--re=[A-Z]{4}\"]\n"
                .to_owned(),
            vec!["[A-Z]{''4}"],
        ),
        (
            husky,
            "git diff --name-only | awk '{print $0}'\n".to_owned(),
            vec!["awk '{print $0}'"],
        ),
        (
            husky,
            "# don't accept\ngrep -qE '^[A-Z]+-[0-9]{4}' \"${0}\"\n".to_owned(),
            vec!["[0-9]{''4}", "\".husky/pre-commit\""],
        ),
        (
            husky,
            "npx lint-staged --config tools/a.json\n".to_owned(),
            vec!["run = \"npx lint-staged --config tools/a.json\""],
        ),
        (
            husky,
            "git diff --cached --name-only | grep -q x && echo ruff\necho tests\n".to_owned(),
            vec!["set -e\ngit diff --cached --name-only | grep -q x && echo ruff\necho tests"],
        ),
        (
            husky,
            "grep -q x a.txt || exit 0\nnpm test\n".to_owned(),
            vec!["set -e\ngrep -q x a.txt || exit 0\nnpm test"],
        ),
        (
            config,
            "repos:\n- repo: local\n  hooks:\n  - id: t\n    entry: >\n      tool a\n      --x\n    language: system\n"
                .to_owned(),
            vec!["\"tool a --x {files}\""],
        ),
        (
            husky,
            ". \"${0%/*}/common.sh\"\n".to_owned(),
            vec!["uses `$0`"],
        ),
        (
            config,
            "default_install_hook_types: [pre-commit, pre-push, commit-msg]\nrepos:\n- repo: local\n  hooks:\n  - id: t\n    entry: run.sh\n    language: script\n"
                .to_owned(),
            vec!["[[hooks.pre-push.commands]]\nname = \"t\"\nrun = \"./run.sh {files}\"", "[[hooks.pre-commit.commands]]"],
        ),
        (
            ".huskyrc.yaml",
            "hooks:\n  pre-push: npm test\n".to_owned(),
            vec!["[[hooks.pre-push.commands]]\nrun = \"npm test\""],
        ),
        (
            "package.json",
            "{ \"commitlint\": { \"rules\": {} }, \"husky\": { \"hooks\": { \"commit-msg\": \"commitlint -E X\" } } }\n"
                .to_owned(),
            vec!["the rules of the `commitlint` key in package.json were not imported"],
        ),
        (
            config,
            pre_commit("  - id: black\n    entry: black --check --diff\n"),
            vec!["pre-commit run black"],
        ),
        (
            config,
            "exclude: ^docs/\nrepos:\n- repo: local\n  hooks:\n  - id: t\n    entry: pytest -q\n    language: system\n    \
             always_run: true\n    pass_filenames: false\n  - id: m\n    entry: ./m.sh\n    language: script\n    stages: [commit-msg]\n"
                .to_owned(),
            vec!["name = \"t\"\nrun = \"pytest -q\"\n", "\"./m.sh {1}\""],
        ),
        (
            husky,
            "npx eslint \"src/**/*.{js,ts}\"\nprettier --check \"**/*.md\"\n".to_owned(),
            vec!["npx eslint \"src/**/*.{js,ts}\"", "prettier --check \"**/*.md\""],
        ),
        (
            husky,
            "npm run lint; npm test\n".to_owned(),
            vec!["set -e\nnpm run lint; npm test"],
        ),
        (
            husky,
            "node \"$(dirname \"$0\")/check.js\" \"$1\"\n".to_owned(),
            vec!["$(dirname \".husky/pre-commit\")/check.js"],
        ),
        (
            husky,
            "grep -qE \"^[A-Z]{3}-[0-9]{1,4}: \" \"$1\"\ngrep -E 'a{2}' x\n".to_owned(),
            vec!["[A-Z]{\"\"3}-[0-9]{1,4}: ", "'a{''2}'"],
        ),
        (husky, "npm run eslint\n".to_owned(), vec!["\"npm run eslint\""]),
        (
            ".husky/pre-push",
            "npx commitlint --from origin/main --to HEAD\n".to_owned(),
            vec!["\"npx commitlint --from origin/main --to HEAD\""],
        ),
        (
            "package.json",
            "{ \"husky\": { \"hooks\": { \"pre-push\": \"npm test\", \"commit-msg\": \"commitlint -E HUSKY_GIT_PARAMS\" } } }\n"
                .to_owned(),
            vec!["[[hooks.pre-push.commands]]\nrun = \"npm test\"", "[hooks.commit-msg]\nconventional = true"],
        ),
        (
            "package.json",
            "{ \"lint-staged\": { \"*.ts?(x)\": \"stylelint --fix\", \"*.@(a|b)\": \"x\" } }\n".to_owned(),
            vec!["\"*.tsx\"", "\"*.ts\"", "\"*.a\"", "\"*.b\""],
        ),
        (
            "lefthook.yml",
            "pre-commit:\n  commands:\n    10_c:\n      run: c\n    2_b:\n      run: b\n      exclude: \"*.snap\"\n      \
             fail_text: no\n  scripts:\n    a.py: {}\n"
                .to_owned(),
            vec![
                "stage_fixed = false",
                "exclude = [\"*.snap\"]",
                "run = \"./.lefthook/pre-commit/a.py {0}\"",
                "is not executable; run `chmod +x",
                "`fail_text` of lefthook",
            ],
        ),
    ] {
        let (_, said) = migrated(&[(name, &text)], &["--dry-run"]);
        for part in expected {
            let plain = said.replace("\\\"", "\"").replace("\\n", "\n");
            if cfg!(windows) && part.contains("chmod") {
                continue;
            }
            assert!(said.contains(part) || plain.contains(part), "{part}: {said}");
        }
    }
}

#[test]
fn a_config_that_was_not_imported_stays() {
    let (project, said) = migrated(
        &[
            (".husky/pre-commit", "npx lint-staged\n"),
            ("lint-staged.config.mjs", "export default {};\n"),
            (
                "package.json",
                "{ \"scripts\": { \"prepare\": \"husky install && npm run build\" } }\n",
            ),
        ],
        &["--remove-sources"],
    );
    let config = std::fs::read_to_string(project.root.join("rasp.toml")).unwrap();
    assert!(
        config.contains("run = \"npx lint-staged\""),
        "{config}{said}"
    );
    assert!(!said.contains("no lint-staged config"), "{said}");
    assert!(
        project.root.join("lint-staged.config.mjs").is_file(),
        "{said}"
    );
    let package = std::fs::read_to_string(project.root.join("package.json")).unwrap();
    assert!(
        package.contains("\"prepare\": \"npm run build\""),
        "{package}"
    );
}

#[cfg(unix)]
#[test]
fn a_hook_finds_the_tools_of_the_project() {
    use std::os::unix::fs::PermissionsExt as _;
    let project = with(&[
        (
            "rasp.toml",
            "[[hooks.pre-push.commands]]\nrun = \"own-tool\"\n",
        ),
        ("node_modules/.bin/own-tool", "#!/bin/sh\necho found it\n"),
    ]);
    git(&project.root, &["init", "-q"]);
    let tool = project.root.join("node_modules/.bin/own-tool");
    std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
    let (code, said) = project.rasp(&["hooks", "run", "pre-push"]);
    assert_eq!(code, Some(0), "{said}");
    assert!(said.contains("found it"), "{said}");
}

#[test]
fn hooks_of_an_old_husky_stay_retired() {
    let package = "{ \"scripts\": { \"prepare\": \"husky && npm run build || true\" }, \"husky\": { \"hooks\": { \"pre-push\": \"npm run old\" } } }\n";
    let (project, said) = migrated(
        &[
            (".husky/pre-commit", "npm test\n"),
            ("package.json", package),
        ],
        &["--remove-sources"],
    );
    let config = std::fs::read_to_string(project.root.join("rasp.toml")).unwrap();
    assert!(!config.contains("npm run old"), "{config}{said}");
    assert!(
        said.contains("are from husky 4 and were not imported"),
        "{said}"
    );
    let package = std::fs::read_to_string(project.root.join("package.json")).unwrap();
    assert!(package.contains("\"npm run build || true\""), "{package}");
}

#[test]
fn a_hook_leaves_the_variables_of_the_shell_alone() {
    let run = "files=own; echo \"[${files}] [${1}] {1} {files}\"";
    let project = with(&[
        (
            "rasp.toml",
            &format!("[[hooks.pre-commit.commands]]\nrun = '{run}'\n"),
        ),
        ("a{1}.txt", "a\n"),
    ]);
    git(&project.root, &["init", "-q"]);
    git(&project.root, &["add", "a{1}.txt"]);
    let (code, said) = project.rasp(&["hooks", "run", "pre-commit", "--", "one"]);
    assert_eq!(code, Some(0), "{said}");
    assert!(said.contains("[own] [one] one"), "{said}");
    assert!(said.contains("a{1}.txt"), "{said}");
}

#[test]
fn lint_staged_stays_when_rasp_would_do_something_else() {
    for (name, text) in [
        (
            "a/package.json",
            "{ \"lint-staged\": { \"*.css\": \"x\" } }\n",
        ),
        ("a/.lintstagedrc.json", "{ \"*.css\": \"x\" }\n"),
        (
            "package.json",
            "{ \"lint-staged\": { \"src/*.js\": \"x\" } }\n",
        ),
        (
            "package.json",
            "{ \"lint-staged\": { \"!*.css\": \"x\" } }\n",
        ),
    ] {
        let root = "{ \"lint-staged\": { \"*.js\": \"y\", \"src/**/*.js\": \"z\" } }\n";
        let (_, said) = migrated(
            &[
                (".husky/pre-commit", "npx lint-staged\n"),
                ("package.json", root),
                (name, text),
            ],
            &["--dry-run"],
        );
        assert!(said.contains("run = \"npx lint-staged\""), "{text}: {said}");
        assert!(
            said.contains("so the hook still runs lint-staged"),
            "{text}: {said}"
        );
    }
}

#[test]
fn a_script_that_brings_husky_back_is_told() {
    for script in [
        "is-ci || husky install",
        "npx husky install",
        "cd .. && husky install web/.husky",
    ] {
        let package = format!("{{ \"scripts\": {{ \"prepare\": \"{script}\" }} }}\n");
        let (project, said) = migrated(
            &[
                (".husky/pre-commit", "npm test\n"),
                ("package.json", &package),
            ],
            &["--remove-sources"],
        );
        assert!(
            said.contains("the `prepare` script in package.json still runs husky"),
            "{script}: {said}"
        );
        let now = std::fs::read_to_string(project.root.join("package.json")).unwrap();
        assert!(now.contains(script), "{now}");
    }
}
