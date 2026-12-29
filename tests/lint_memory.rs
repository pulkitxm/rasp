#![cfg(target_os = "linux")]

use std::fmt::Write as _;
use std::io::Read as _;
use std::os::unix::fs::PermissionsExt as _;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

const PIPE: usize = 64 * 1024;
const UNTRUSTED: Duration = Duration::from_millis(2_500);

struct Project {
    dir: tempfile::TempDir,
}

struct Measured {
    peak: u64,
    findings: usize,
}

impl Project {
    fn new(files: &[(&str, &str)]) -> Self {
        let project = Self {
            dir: tempfile::tempdir().unwrap(),
        };
        project.write("work/rasp.toml", "root = true\n");
        for (rel, text) in files {
            project.write(rel, text);
        }
        project
    }

    fn write(&self, rel: &str, text: &str) {
        let path = self.dir.path().join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn runs_of_the_tool(&self) -> usize {
        let ran = std::fs::read_to_string(self.dir.path().join("ran.txt")).unwrap_or_default();
        ran.lines().count()
    }

    fn lint(&self) -> Measured {
        let mut child = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["lint", "--output-format", "json", "."])
            .current_dir(self.dir.path().join("work"))
            .env("RASP_CACHE_DIR", self.dir.path().join("cache"))
            .env("RASP_CLANG_TIDY", self.dir.path().join("clang-tidy"))
            .env("RASP_NO_DAEMON", "1")
            .env("RAYON_NUM_THREADS", "2")
            .env_remove("RASP_NO_CACHE")
            .env_remove("GITHUB_ACTIONS")
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let mut report = child.stdout.take().unwrap();
        let (mut text, mut peak) = (Vec::new(), 0);
        loop {
            let before = text.len();
            let read = (&mut report)
                .take(PIPE as u64)
                .read_to_end(&mut text)
                .unwrap();
            peak = peak.max(high_water(&child).unwrap_or_default());
            if text.len() == before || read < PIPE {
                break;
            }
        }
        assert!(matches!(child.wait().unwrap().code(), Some(0 | 1)));
        assert!(text.len() > 2 * PIPE, "the report fits into the pipe");
        assert!(peak > 0, "the peak was never read");
        let report: serde_json::Value = serde_json::from_slice(&text).unwrap();
        Measured {
            peak,
            findings: report["diagnostics"].as_array().unwrap().len(),
        }
    }
}

fn high_water(child: &Child) -> Option<u64> {
    let status = std::fs::read_to_string(format!("/proc/{}/status", child.id())).ok()?;
    let line = status.lines().find(|line| line.starts_with("VmHWM:"))?;
    let kilobytes: u64 = line.split_whitespace().nth(1)?.parse().ok()?;
    Some(kilobytes * 1024)
}

fn bytes_for_each(few: &Measured, many: &Measured) -> u64 {
    let more = u64::try_from(many.findings - few.findings).unwrap();
    many.peak.saturating_sub(few.peak).div_ceil(more)
}

fn stays_small(name: &str, limit: u64, project: impl Fn(usize) -> (Project, usize)) {
    let (few, many) = (project(100), project(500));
    std::thread::sleep(UNTRUSTED);
    for run in ["without a cache", "from the cache"] {
        let [few, many] = [&few, &many].map(|(project, findings)| {
            let measured = project.lint();
            assert_eq!(measured.findings, *findings, "{name}, {run}");
            measured
        });
        let bytes = bytes_for_each(&few, &many);
        assert!(
            bytes <= limit,
            "{name}, {run}: {bytes} bytes for each finding, {limit} are allowed ({} for {}, {} for {})",
            few.peak,
            few.findings,
            many.peak,
            many.findings,
        );
    }
}

#[cfg(feature = "python")]
#[test]
fn a_finding_of_ruff_takes_little_memory() {
    stays_small("ruff", 700, |files| {
        let project = Project::new(&[("work/ruff.toml", "")]);
        for file in 0..files {
            let mut text = String::new();
            for line in 0..200 {
                writeln!(text, "import module_{file}_{line}").unwrap();
            }
            project.write(&format!("work/part{file}.py"), &text);
        }
        (project, files * 200)
    });
}

#[test]
fn a_finding_of_checkstyle_takes_little_memory() {
    const RULES: &str = "<?xml version=\"1.0\"?>\n<!DOCTYPE module PUBLIC \"-//Checkstyle//DTD Checkstyle Configuration 1.3//EN\" \"https://checkstyle.org/dtds/configuration_1_3.dtd\">\n<module name=\"Checker\"><module name=\"TreeWalker\"><module name=\"MagicNumber\"/></module></module>\n";
    stays_small("checkstyle", 700, |files| {
        let project = Project::new(&[
            ("work/checkstyle.xml", RULES),
            (
                "work/rasp.toml",
                "root = true\n[lint.java]\nengine = \"checkstyle\"\nconfig = \"checkstyle.xml\"\n",
            ),
        ]);
        for file in 0..files {
            let mut text = format!("class Part{file} {{\n");
            for line in 0..200 {
                writeln!(
                    text,
                    "    int m{line}(int a) {{ return a + {}; }}",
                    100 + file + line
                )
                .unwrap();
            }
            text.push_str("}\n");
            project.write(&format!("work/Part{file}.java"), &text);
        }
        (project, files * 200)
    });
}

fn tidied(sources: usize) -> Project {
    const HEADER_FINDINGS: usize = 4_000;
    let project = Project::new(&[("work/include/all.h", "int all;\n")]);
    let mut told = String::new();
    for line in 1..=HEADER_FINDINGS {
        writeln!(
            told,
            "{}:{line}:7: warning: variable 'value_{line}' is not initialized [cppcoreguidelines-init-variables]",
            project.dir.path().join("work/include/all.h").display()
        )
        .unwrap();
    }
    project.write("told.txt", &told);
    let tool = project.dir.path().join("clang-tidy");
    project.write(
        "read.txt",
        &format!(
            " \"clang\" \"-fdebug-compilation-dir={work}\"\n#include <...> search starts here:\nEnd of search list.\n. {work}/include/all.h\n",
            work = project.dir.path().join("work").display()
        ),
    );
    let [told, read, ran] =
        ["told.txt", "read.txt", "ran.txt"].map(|name| project.dir.path().join(name));
    let script = format!(
        "#!/bin/sh\ncase \"$*\" in *--version*) echo 'LLVM version 22.1.0'; exit 0 ;; esac\necho run >> '{}'\ncat '{}' >&2\ncat '{}'\n",
        ran.display(),
        read.display(),
        told.display()
    );
    std::fs::write(&tool, script).unwrap();
    std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
    for file in 0..sources {
        project.write(
            &format!("work/part{file}.cpp"),
            &format!("#include \"include/all.h\"\nint part{file};\n"),
        );
    }
    project
}

#[test]
fn a_header_that_many_files_include_takes_the_memory_of_one() {
    let (few, many) = (tidied(10), tidied(110));
    std::thread::sleep(UNTRUSTED);
    let mut runs_before = [0; 2];
    for run in ["without a cache", "from the cache", "once more"] {
        runs_before = [few.runs_of_the_tool(), many.runs_of_the_tool()];
        let (few, many) = (few.lint(), many.lint());
        assert_eq!((few.findings, many.findings), (4_000, 4_000), "{run}");
        let more = many.peak.saturating_sub(few.peak);
        assert!(
            more < 40 * 1024 * 1024,
            "{run}: {more} bytes more for a hundred files that include the same header"
        );
    }
    assert_eq!(
        runs_before,
        [few.runs_of_the_tool(), many.runs_of_the_tool()],
        "the cache was not used"
    );
}
