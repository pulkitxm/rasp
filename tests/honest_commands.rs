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
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o000)).unwrap();
            std::fs::read(path).is_err()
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
        &["Skipped 1 file: 1 broken link"],
    ),
    case(SPELL, "notes.md", NUL, 0, &["Skipped 1 file: 1 binary"]),
    case(SPELL, "notes.md", Unreadable, 2, &["cannot read notes.md"]),
    case(FMT, "notes.md", BrokenLink, 1, &["1 file skipped"]),
    case(
        FMT,
        "package.json",
        Unreadable,
        2,
        &["failed package.json  cannot read"],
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
        &["cannot parse src/a.js: Unexpected token at 2:11; fix it, or exclude it"],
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
        0,
        &["warning: skipped lib/c.py"],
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
        &["has no HTML page to audit"],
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
];

#[test]
fn every_command_tells_what_it_could_not_read() {
    let mut wrong = Vec::new();
    for case in CASES {
        let Some(project) = Project::new(case.file, case.harm) else {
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
