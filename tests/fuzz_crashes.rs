#![expect(
    clippy::string_slice,
    reason = "every index is rounded down to the start of a character"
)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const LARGEST_SEED: u64 = 48 * 1024;
const SEEDS_PER_KIND: usize = 4000;
const LONGEST_RUN: Duration = Duration::from_mins(5);
const SPLICES: &[&str] = &[
    "\u{feff}",
    "\r\n",
    "\r",
    "\0",
    "\u{2028}",
    "\u{e9}",
    "e\u{301}",
    "\u{1f468}\u{200d}\u{1f469}",
    "\u{202e}",
    "\t",
    "\\",
    "\\\n",
    "'",
    "\"",
    "`",
    "\"\"\"",
    "```",
    "$",
    "${",
    "{{",
    "}}",
    "{%",
    "%}",
    "{% if a %}",
    "{% endif %}",
    "<!--",
    "-->",
    "/*",
    "*/",
    "//",
    "#",
    "--",
    "---",
    "<",
    ">",
    "</",
    "<a",
    "(",
    ")",
    "[",
    "]",
    "{",
    "}",
    ":",
    ";",
    ",",
    ".",
    "..",
    "=",
    "=>",
    "@",
    "&",
    "*",
    "!",
    "?",
    "|",
    "%",
    "0x",
    "1e999",
    "99999999999999999999",
    "-9223372036854775808",
];
const CONFIGS: &[&str] = &[
    "rasp.toml",
    "pyproject.toml",
    "package.json",
    "tsconfig.json",
    "jsconfig.json",
    ".sqlfluff",
    ".sqruff",
    ".prettierrc",
    ".prettierrc.json",
    ".prettierrc.yaml",
    ".prettierignore",
    ".editorconfig",
    ".oxlintrc.json",
    ".oxfmtrc.json",
    ".clang-format",
    ".clang-tidy",
    ".gitignore",
    "ruff.toml",
    ".ruff.toml",
    "biome.json",
    "Cargo.toml",
    "rustfmt.toml",
    "go.mod",
    "buf.yaml",
    ".hadolint.yaml",
    ".markdownlint.json",
    ".markdownlint.yaml",
    ".rubocop.yml",
    ".stylelintrc.json",
    "pnpm-workspace.yaml",
    "_typos.toml",
    ".eslintrc.json",
    ".yamllint",
    "knip.json",
];

struct Dice(u64);

impl Dice {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        mixed ^ (mixed >> 31)
    }

    fn below(&mut self, limit: usize) -> usize {
        usize::try_from(self.next() % u64::try_from(limit.max(1)).unwrap()).unwrap()
    }

    fn one<'a, T>(&mut self, from: &'a [T]) -> &'a T {
        &from[self.below(from.len())]
    }

    fn range(&mut self, text: &str) -> (usize, usize) {
        let start = self.below(text.len() + 1);
        let longest = if self.below(8) == 0 { text.len() } else { 60 };
        let end = (start + self.below(longest + 1)).min(text.len());
        (
            text.floor_char_boundary(start),
            text.floor_char_boundary(end),
        )
    }

    fn line(&mut self, text: &str) -> (usize, usize) {
        let at = text.floor_char_boundary(self.below(text.len() + 1));
        let start = text[..at].rfind('\n').map_or(0, |end| end + 1);
        let end = text[at..].find('\n').map_or(text.len(), |end| at + end + 1);
        (start, end)
    }
}

fn mutate(text: &str, other: &str, dice: &mut Dice) -> String {
    let mut text = text.to_owned();
    for _ in 0..=dice.below(6) {
        let (start, end) = if dice.below(3) == 0 {
            dice.line(&text)
        } else {
            dice.range(&text)
        };
        let at = dice.range(&text).0;
        match dice.below(12) {
            0..=2 => text.replace_range(start..end, ""),
            3 | 4 => {
                let copied = text[start..end].to_owned();
                text.insert_str(at, &copied);
            }
            5 => {
                let moved = text[start..end].to_owned();
                text.replace_range(start..end, "");
                let at = text.floor_char_boundary(at);
                text.insert_str(at, &moved);
            }
            6 | 7 => text.insert_str(at, dice.one(SPLICES)),
            8 => {
                let (from, to) = dice.range(other);
                text.insert_str(at, &other[from..to]);
            }
            9 => {
                let (from, to) = dice.line(other);
                text.replace_range(start..end, &other[from..to]);
            }
            10 => text.truncate(at),
            _ => {
                let count = 1 + dice.below(40);
                let piece = dice.one(SPLICES).repeat(count);
                text.insert_str(at, &piece);
            }
        }
    }
    text
}

#[derive(Default)]
struct Seeds {
    kinds: BTreeMap<String, Vec<String>>,
}

impl Seeds {
    fn collect(folders: &[PathBuf], dice: &mut Dice) -> Self {
        let mut found: BTreeMap<String, Vec<PathBuf>> = BTreeMap::new();
        let mut waiting: Vec<PathBuf> = folders.to_vec();
        while let Some(folder) = waiting.pop() {
            for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
                let Ok(meta) = entry.metadata() else {
                    continue;
                };
                let path = entry.path();
                if meta.is_dir() && entry.file_name() != ".git" {
                    waiting.push(path);
                } else if meta.is_file()
                    && meta.len() <= LARGEST_SEED
                    && let Some(kind) = kind(&path)
                {
                    found.entry(kind).or_default().push(path);
                }
            }
        }
        let kinds = found
            .into_iter()
            .filter_map(|(kind, mut paths)| {
                paths.sort();
                while paths.len() > SEEDS_PER_KIND {
                    drop(paths.swap_remove(dice.below(paths.len())));
                }
                let texts: Vec<String> = paths
                    .iter()
                    .filter_map(|path| std::fs::read_to_string(path).ok())
                    .collect();
                (!texts.is_empty()).then_some((kind, texts))
            })
            .collect();
        Self { kinds }
    }

    fn mutant(&self, kind: &str, dice: &mut Dice) -> String {
        let texts = &self.kinds[kind];
        let text = dice.one(texts);
        let other = dice.one(texts);
        mutate(text, other, dice)
    }
}

fn kind(path: &Path) -> Option<String> {
    let name = path.file_name()?.to_str()?;
    if CONFIGS.contains(&name) || name == "Dockerfile" || name == "Makefile" {
        return Some(name.to_owned());
    }
    let extension = path.extension()?.to_str()?;
    KINDS.contains(&extension).then(|| format!("*.{extension}"))
}

const KINDS: &[&str] = &[
    "astro",
    "bash",
    "c",
    "cc",
    "cjs",
    "cpp",
    "css",
    "cts",
    "dart",
    "env",
    "go",
    "gql",
    "graphql",
    "h",
    "handlebars",
    "hbs",
    "hpp",
    "htm",
    "html",
    "ipynb",
    "java",
    "js",
    "json",
    "json5",
    "jsonc",
    "jsx",
    "kt",
    "kts",
    "less",
    "m",
    "md",
    "mdx",
    "mjs",
    "mm",
    "mts",
    "php",
    "po",
    "proto",
    "py",
    "pyi",
    "rb",
    "rs",
    "scss",
    "sh",
    "sql",
    "svelte",
    "swift",
    "tf",
    "toml",
    "ts",
    "tsx",
    "vue",
    "xliff",
    "xml",
    "yaml",
    "yml",
    "zig",
];

#[derive(Debug, PartialEq, Eq)]
struct Crash {
    engine: String,
    file: String,
    reason: String,
}

fn crashes(stderr: &str) -> Vec<Crash> {
    let digits = |character: char| character.is_ascii_digit();
    let mut lines = stderr.lines();
    let mut found = Vec::new();
    while let Some(line) = lines.next() {
        let Some((engine, rest)) = line
            .strip_prefix("rasp: ")
            .and_then(|line| line.split_once(" crashed on "))
        else {
            continue;
        };
        let Some((file, place)) = rest.rsplit_once(", thread ") else {
            continue;
        };
        let place = place.split_once("panicked at ").map_or(place, |(_, at)| at);
        found.push(Crash {
            engine: engine.to_owned(),
            file: file.to_owned(),
            reason: format!(
                "{place} {}",
                lines.next().unwrap_or_default().replace(digits, "0")
            ),
        });
    }
    found
}

struct Ended {
    code: Option<i32>,
    stderr: String,
    late: bool,
    large: bool,
}

const MIB: u64 = 1024 * 1024;

fn most_memory() -> u64 {
    number("RASP_FUZZ_MEMORY", 2048) * MIB
}

struct Memory {
    system: sysinfo::System,
    process: sysinfo::Pid,
    measured: Instant,
}

impl Memory {
    fn of(child: &std::process::Child) -> Self {
        Self {
            system: sysinfo::System::new(),
            process: sysinfo::Pid::from_u32(child.id()),
            measured: Instant::now(),
        }
    }

    fn is_over(&mut self, limit: u64) -> bool {
        if self.measured.elapsed() < Duration::from_millis(20) {
            return false;
        }
        self.measured = Instant::now();
        _ = self.system.refresh_processes_specifics(
            sysinfo::ProcessesToUpdate::Some(&[self.process]),
            true,
            sysinfo::ProcessRefreshKind::nothing()
                .without_tasks()
                .with_memory(),
        );
        self.system
            .process(self.process)
            .is_some_and(|process| process.memory() > limit)
    }
}

fn rasp(folder: &Path, arguments: &[&str], planned: &str) -> Ended {
    rasp_within(folder, arguments, planned, most_memory())
}

fn rasp_within(folder: &Path, arguments: &[&str], planned: &str, memory: u64) -> Ended {
    let binary = std::env::var_os("RASP_CRASH_BINARY")
        .map_or_else(|| PathBuf::from(env!("CARGO_BIN_EXE_rasp")), PathBuf::from);
    let errors = tempfile::NamedTempFile::new().unwrap();
    let mut child = Command::new(binary)
        .args(arguments)
        .current_dir(folder)
        .env("RASP_NO_CACHE", "1")
        .env("RASP_OFFLINE", "1")
        .env("RASP_CRASH_DETAILS", "1")
        .env("RASP_CRASH_ON", planned)
        .env("NO_COLOR", "1")
        .env("PATH", "")
        .env_remove("GITHUB_ACTIONS")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(errors.reopen().unwrap())
        .spawn()
        .unwrap();
    let started = Instant::now();
    let mut late = false;
    let mut large = false;
    let mut used = Memory::of(&child);
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        late = started.elapsed() > LONGEST_RUN;
        large = used.is_over(memory);
        if late || large {
            child.kill().unwrap();
            break child.wait().unwrap();
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    Ended {
        code: status.code(),
        stderr: String::from_utf8_lossy(&std::fs::read(errors.path()).unwrap()).into_owned(),
        late,
        large,
    }
}

impl Ended {
    fn died(&self) -> bool {
        self.late || self.large || !matches!(self.code, Some(0..=2))
    }
}

fn number(name: &str, default: u64) -> u64 {
    std::env::var(name).map_or(default, |value| value.parse().unwrap())
}

fn folders() -> Vec<PathBuf> {
    std::env::var_os("RASP_FUZZ_SEEDS").map_or_else(
        || vec![Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")],
        |folders| std::env::split_paths(&folders).collect(),
    )
}

struct Round<'a> {
    seeds: &'a Seeds,
    files: usize,
    dice: Dice,
}

impl Round<'_> {
    fn name(&mut self, kind: &str, index: usize) -> String {
        let folder = self.dice.below(8);
        kind.strip_prefix('*').map_or_else(
            || format!("d{folder}/{index}/{kind}"),
            |extension| format!("d{folder}/f{index}{extension}"),
        )
    }

    fn sources(&mut self) -> Vec<(String, String)> {
        let kinds: Vec<&String> = self
            .seeds
            .kinds
            .keys()
            .filter(|kind| kind.starts_with('*') || kind.ends_with("file"))
            .collect();
        (0..self.files)
            .map(|index| {
                let kind = (*self.dice.one(&kinds)).clone();
                let text = self.seeds.mutant(&kind, &mut self.dice);
                (self.name(&kind, index), text)
            })
            .collect()
    }

    fn configs(&mut self) -> Vec<(String, String)> {
        let kinds: Vec<&String> = self
            .seeds
            .kinds
            .keys()
            .filter(|kind| CONFIGS.contains(&kind.as_str()))
            .collect();
        if kinds.is_empty() {
            return Vec::new();
        }
        (0..=self.dice.below(3))
            .map(|_| {
                let kind = (*self.dice.one(&kinds)).clone();
                let text = self.seeds.mutant(&kind, &mut self.dice);
                (kind, text)
            })
            .collect()
    }

    fn locales(&mut self) -> Vec<(String, String)> {
        ["*.json", "*.yaml", "*.po", "*.xliff"]
            .into_iter()
            .filter(|kind| self.seeds.kinds.contains_key(*kind))
            .flat_map(|kind| {
                let text = self.seeds.mutant(kind, &mut self.dice);
                let other = mutate(&text, &text, &mut self.dice);
                [
                    (format!("locales/en{}", &kind[1..]), text),
                    (format!("locales/fr{}", &kind[1..]), other),
                ]
            })
            .collect()
    }
}

fn place(folder: &Path, files: &[(String, String)]) {
    for (name, text) in files {
        let path = folder.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
}

fn plain_manifest() -> (String, String) {
    (
        "package.json".to_owned(),
        "{\"name\":\"fuzz\",\"workspaces\":[\"d*\"]}\n".to_owned(),
    )
}

const COMMANDS: &[&[&str]] = &[
    &["lint", "."],
    &["fmt", "--check", "."],
    &["check", "."],
    &["spell", "."],
    &["loc", "."],
    &["schema", "validate", "--offline"],
    &["deadcode", "--lang", "js", "."],
    &["deadcode", "--lang", "python", "."],
    &["deadcode", "--lang", "rust", "."],
    &["i18n", "check"],
    &["audit", "web", ".", "--static-only"],
    &["lint", "--fix", "."],
    &["fmt", "."],
    &["fmt", "--check", "."],
];

#[derive(Default)]
struct Report {
    seen: BTreeMap<(String, String), usize>,
    files: usize,
    runs: usize,
}

impl Report {
    fn run(&mut self, files: &[(String, String)], arguments: &[&str], folder: &Path) {
        let ended = rasp(folder, arguments, "");
        self.runs += 1;
        let command = arguments.join(" ");
        for crash in crashes(&ended.stderr) {
            let text = std::fs::read(folder.join(&crash.file)).unwrap_or_default();
            self.found(
                &format!("{command}: {}", crash.engine),
                &crash.reason,
                &crash.file,
                &text,
            );
        }
        if ended.died() {
            let how = if ended.late {
                "runs without end"
            } else if ended.large {
                "uses too much memory"
            } else {
                "dies"
            };
            let saved = out().join(format!("run-{}", self.seen.len()));
            place(&saved, files);
            self.found(&command, how, "", ended.stderr.as_bytes());
        } else if ended.stderr.contains("rasp: thread ") {
            let saved = out().join(format!("run-{}", self.seen.len()));
            place(&saved, files);
            self.found(
                &command,
                "crashes without a file",
                "",
                ended.stderr.as_bytes(),
            );
        }
    }

    fn found(&mut self, engine: &str, reason: &str, file: &str, text: &[u8]) {
        let index = self.seen.len();
        let count = self
            .seen
            .entry((engine.to_owned(), reason.to_owned()))
            .or_insert(0);
        *count += 1;
        if *count > 3 {
            return;
        }
        println!("{engine}: {file}: {reason}");
        let name = file.rsplit('/').next().unwrap();
        let saved = out().join(format!("{index}-{count}-{name}"));
        std::fs::create_dir_all(out()).unwrap();
        std::fs::write(&saved, text).unwrap();
        println!("  kept in {}", saved.display());
    }
}

fn out() -> PathBuf {
    std::env::var_os("RASP_FUZZ_OUT").map_or_else(
        || Path::new(env!("CARGO_TARGET_TMPDIR")).join("fuzz-crashes"),
        PathBuf::from,
    )
}

fn scratch() -> tempfile::TempDir {
    std::env::var_os("RASP_FUZZ_DIR").map_or_else(
        || tempfile::tempdir().unwrap(),
        |folder| tempfile::tempdir_in(folder).unwrap(),
    )
}

#[test]
fn no_mutated_file_stops_a_run() {
    let first = number("RASP_FUZZ_SEED", 1);
    let limit = Duration::from_secs(number("RASP_FUZZ_SECONDS", 0));
    let files = usize::try_from(number("RASP_FUZZ_FILES", 100)).unwrap();
    let only = std::env::var("RASP_FUZZ_COMMAND").unwrap_or_default();
    let seeds = Seeds::collect(&folders(), &mut Dice(first));
    assert!(!seeds.kinds.is_empty(), "no seeds");
    let started = Instant::now();
    let mut report = Report::default();
    for seed in first.. {
        let mut round = Round {
            seeds: &seeds,
            files,
            dice: Dice(seed),
        };
        let mut sources = round.sources();
        sources.extend(round.locales());
        sources.push(plain_manifest());
        let folder = scratch();
        place(folder.path(), &sources);
        report.files += sources.len();
        for arguments in COMMANDS {
            if arguments.join(" ").starts_with(&only) {
                report.run(&sources, arguments, folder.path());
            }
        }
        for _ in 0..5 {
            let mut project = round.configs();
            let few = sources.len().min(12);
            project.extend(sources.iter().take(few).cloned());
            let folder = scratch();
            place(folder.path(), &project);
            report.files += project.len();
            let arguments = round.dice.one(COMMANDS);
            if arguments.join(" ").starts_with(&only) {
                report.run(&project, arguments, folder.path());
            }
        }
        if started.elapsed() >= limit {
            println!("the next seed is {}", seed + 1);
            break;
        }
    }
    println!(
        "{} files, {} runs, {:?}",
        report.files,
        report.runs,
        started.elapsed()
    );
    let found: Vec<String> = report
        .seen
        .iter()
        .map(|((engine, reason), count)| format!("{count} times {engine}: {reason}"))
        .collect();
    assert!(found.is_empty(), "{}", found.join("\n"));
}

#[test]
fn a_crash_of_every_command_is_seen() {
    let folder = tempfile::tempdir().unwrap();
    place(
        folder.path(),
        &[
            ("a.py", "x = 1\n"),
            ("a.js", "a;\n"),
            ("a.sql", "select 1\n"),
            ("a.css", "a {}\n"),
            ("package.json", "{\"main\":\"a.js\"}\n"),
        ]
        .map(|(name, text)| (name.to_owned(), text.to_owned())),
    );
    for (arguments, engine, file) in [
        (&["lint", "."][..], "ruff", "a.py"),
        (&["lint", "."], "oxlint", "a.js"),
        (&["lint", "."], "sqruff", "a.sql"),
        (&["fmt", "--check", "."], "the CSS formatter", "a.css"),
        (&["fmt", "--check", "."], "ruff format", "a.py"),
        (&["check", "."], "check", "a.css"),
        (&["spell", "."], "spell", "a.css"),
        (&["loc", "."], "the line counter", "a.css"),
        (&["deadcode", "--lang", "js", "."], "deadcode", "a.js"),
    ] {
        let ended = rasp(folder.path(), arguments, &format!("{engine}={file}"));
        let found = crashes(&ended.stderr);
        assert_eq!(found.len(), 1, "{engine}: {}", ended.stderr);
        assert_eq!(found[0].engine, engine);
        assert!(found[0].file.ends_with(file), "{found:?}");
        assert!(found[0].reason.contains("a planned crash"), "{found:?}");
        assert!(!ended.died());
    }
}

#[test]
fn a_run_that_uses_too_much_memory_is_seen() {
    let folder = tempfile::tempdir().unwrap();
    let line = "a{b:c;}\n".repeat(400_000);
    place(folder.path(), &[("a.css".to_owned(), line)]);
    let ended = rasp_within(folder.path(), &["fmt", "--check", "."], "", 8 * MIB);
    assert!(ended.large && ended.died(), "{}", ended.stderr);
}
