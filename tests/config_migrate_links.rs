use std::path::PathBuf;
use std::process::Command;

struct Repo {
    _dir: tempfile::TempDir,
    root: PathBuf,
}

impl Repo {
    fn new(files: &[(&str, &str)]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("repo");
        std::fs::create_dir_all(&root).unwrap();
        let status = Command::new("git")
            .args(["init", "-q"])
            .current_dir(&root)
            .status()
            .unwrap();
        assert!(status.success());
        let pages = [
            ("README.md", "[a](/a.md) [b](/b.md)\n"),
            ("site/a.md", "# A\n"),
        ];
        for (path, text) in pages.iter().chain(files) {
            let path = root.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        Self { _dir: dir, root }
    }

    fn migrate(&self, options: &[&str]) -> String {
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["config", "migrate"])
            .args(options)
            .current_dir(&self.root)
            .env("NO_COLOR", "1")
            .env_remove("GIT_DIR")
            .output()
            .unwrap();
        let said = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(output.status.code(), Some(0), "{said}");
        said
    }

    fn read(&self, path: &str) -> String {
        std::fs::read_to_string(self.root.join(path)).unwrap()
    }

    fn links(&self) -> toml::Table {
        let config: toml::Table = self.read("rasp.toml").parse().unwrap();
        config["lint"]["links"].as_table().unwrap().clone()
    }
}

#[test]
fn a_lychee_config_moves_into_rasp_toml_and_goes() {
    let repo = Repo::new(&[(
        "lychee.toml",
        "verbose = \"info\"\noffline = false\nroot_dir = \"site\"\ntimeout = 5\nmax_cache_age = \"2d\"\n",
    )]);
    let said = repo.migrate(&["--remove-sources"]);
    let wanted = "max_cache_age = \"2d\"\nroot_dir = \"site\"\ntimeout = 5\n";
    assert_eq!(repo.links(), wanted.parse().unwrap(), "{said}");
    assert!(!repo.root.join("lychee.toml").exists(), "{said}");
    for line in [
        "lychee.toml -> [lint.links] in rasp.toml",
        "  left out verbose: it is about what lychee prints, and rasp has its own output",
        "`rasp lint` on links to files finds the same before and after [lint.links]: 1 finding",
        "removed lychee.toml",
    ] {
        assert!(said.lines().any(|said| said == line), "{line}\n{said}");
    }
}

#[test]
fn a_lychee_config_with_more_than_rasp_toml_can_say_stays() {
    let repo = Repo::new(&[
        (
            "lychee.toml",
            "root_dir = \"site\"\nexclude = [\"b\\\\.md\"]\n",
        ),
        ("rasp.toml", "[lint.links]\nonline = false\n"),
    ]);
    let said = repo.migrate(&["--remove-sources"]);
    let wanted = "online = false\nroot_dir = \"site\"\n";
    assert_eq!(repo.links(), wanted.parse().unwrap(), "{said}");
    assert!(repo.read("lychee.toml").contains("exclude"));
    for line in [
        "  not imported exclude: [lint.links] has no setting for it; rasp keeps reading it in lychee.toml",
        "`rasp lint` on links to files finds the same before and after [lint.links]: 0 findings",
        "kept lychee.toml: 1 setting not imported",
    ] {
        assert!(said.lines().any(|said| said == line), "{line}\n{said}");
    }
}

#[test]
fn the_settings_of_lychee_in_other_files_move_too() {
    let cargo = "[workspace]\nmembers = []\n\n[workspace.metadata.lychee]\nroot_dir = \"site\"\n";
    let python = "[project]\nname = \"a\"\nversion = \"1\"\n\n[tool.lychee]\nroot_dir = \"site\"\n";
    let package = "{\n  \"name\": \"a\",\n  \"lychee\": { \"root_dir\": \"site\" }\n}\n";
    for (file, text, shown, removed) in [
        (
            "Cargo.toml",
            cargo,
            "[workspace.metadata.lychee] in Cargo.toml",
            "removed [workspace.metadata.lychee] from Cargo.toml",
        ),
        (
            "pyproject.toml",
            python,
            "[tool.lychee] in pyproject.toml",
            "removed [tool.lychee] from pyproject.toml",
        ),
        (
            "package.json",
            package,
            "lychee in package.json",
            "removed `lychee` from package.json",
        ),
    ] {
        let repo = Repo::new(&[(file, text)]);
        let dry = repo.migrate(&["--dry-run"]);
        assert!(dry.contains("+root_dir = \"site\""), "{dry}");
        assert_eq!(repo.read(file), text);
        assert!(!repo.root.join("rasp.toml").exists());
        let said = repo.migrate(&["--remove-sources"]);
        let source = format!("{shown} -> [lint.links] in rasp.toml");
        assert!(said.lines().any(|line| line == source), "{said}");
        assert!(said.lines().any(|line| line == removed), "{said}");
        assert_eq!(repo.links(), "root_dir = \"site\"".parse().unwrap());
        assert!(!repo.read(file).contains("lychee"), "{}", repo.read(file));
    }
}

#[test]
fn a_table_of_rasp_toml_with_other_settings_is_kept() {
    let own = "[lint.links]\nroot_dir = \"docs\"\n";
    let repo = Repo::new(&[("lychee.toml", "root_dir = \"site\"\n"), ("rasp.toml", own)]);
    let said = repo.migrate(&["--remove-sources"]);
    assert!(
        said.contains("rasp.toml already has a [lint.links] table with other settings"),
        "{said}"
    );
    assert_eq!(repo.read("rasp.toml"), own);
    assert!(repo.root.join("lychee.toml").exists());
}

#[test]
fn settings_of_lychee_below_the_top_folder_are_named() {
    for (name, text) in [
        ("lychee.toml", "timeout = 5\n"),
        ("package.json", "{ \"lychee\": { \"timeout\": 5 } }\n"),
        ("pyproject.toml", "[tool.lychee]\ntimeout = 5\n"),
        ("Cargo.toml", "[workspace.metadata.lychee]\ntimeout = 5\n"),
    ] {
        let path = format!("docs/{name}");
        let said = Repo::new(&[(&path, text)]).migrate(&[]);
        assert!(said.contains(&format!("not read {path}: only")), "{said}");
    }
}

#[test]
fn a_config_of_lychee_stays_while_it_hides_another_one() {
    let python = "[project]\nname = \"a\"\nversion = \"1\"\n\n[tool.lychee]\nexclude = [\".\"]\n";
    let cargo = "[workspace]\nmembers = []\n\n[workspace.metadata.lychee]\nexclude = [\".\"]\n";
    for (file, text, hidden) in [
        ("pyproject.toml", python, "[tool.lychee] in pyproject.toml"),
        (
            "Cargo.toml",
            cargo,
            "[workspace.metadata.lychee] in Cargo.toml",
        ),
    ] {
        let repo = Repo::new(&[("lychee.toml", "timeout = 20\n"), (file, text)]);
        let said = repo.migrate(&["--remove-sources"]);
        assert_eq!(repo.read("lychee.toml"), "timeout = 20\n", "{said}");
        let line = format!(
            "  not imported {hidden}: rasp passes it over now and would read it without lychee.toml"
        );
        assert!(said.lines().any(|said| said == line), "{line}\n{said}");
    }
    let python = python.replace("exclude = [\".\"]\n", "");
    let repo = Repo::new(&[
        ("lychee.toml", "timeout = 20\n"),
        ("pyproject.toml", &python),
    ]);
    let said = repo.migrate(&["--remove-sources"]);
    assert!(!repo.root.join("lychee.toml").exists(), "{said}");
}

#[test]
fn a_setting_without_a_value_in_package_json_stops_nothing() {
    let package =
        "{ \"name\": \"a\", \"lychee\": { \"timeout\": null, \"root_dir\": \"site\" } }\n";
    let repo = Repo::new(&[("package.json", package)]);
    let said = repo.migrate(&[]);
    assert_eq!(
        repo.links(),
        "root_dir = \"site\"".parse().unwrap(),
        "{said}"
    );
    for package in [
        "{ \"name\": \"a\", \"lychee\": null }\n",
        "{ \"lychee\": { \"hosts\": { \"a.dev\": { \"concurrency\": null } } } }\n",
    ] {
        let repo = Repo::new(&[
            ("package.json", package),
            ("typos.toml", "[default.extend-words]\nteh = \"teh\"\n"),
        ]);
        let said = repo.migrate(&[]);
        assert!(repo.root.join("rasp.toml").exists(), "{package}{said}");
    }
}

#[test]
fn a_package_that_would_lose_a_setting_for_the_web_stops_the_move() {
    let lychee = "timeout = 1\nmax_retries = 0\n";
    let repo = Repo::new(&[
        ("lychee.toml", lychee),
        ("pkg/rasp.toml", "root = true\n"),
        ("pkg/README.md", "[a](https://example.com/)\n"),
    ]);
    let said = repo.migrate(&["--remove-sources"]);
    assert_eq!(repo.read("lychee.toml"), lychee, "{said}");
    assert!(!repo.root.join("rasp.toml").exists(), "{said}");
    assert!(
        said.contains("  only before: setting for links in pkg/README.md: timeout = 1"),
        "{said}"
    );
}
