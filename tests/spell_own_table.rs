use std::path::{Path, PathBuf};
use std::process::Command;

const RASP: &str = env!("CARGO_BIN_EXE_rasp");

struct Project {
    _dir: tempfile::TempDir,
    root: PathBuf,
}

fn wrong() -> [String; 3] {
    [["t", "eh"], ["recie", "ve"], ["wier", "dly"]].map(|parts| parts.concat())
}

impl Project {
    fn new(files: &[(&str, &str)]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("shop");
        std::fs::create_dir_all(&root).unwrap();
        let status = Command::new("git")
            .args(["init", "-q"])
            .current_dir(&root)
            .status()
            .unwrap();
        assert!(status.success());
        let project = Self { _dir: dir, root };
        let [the, receive, weirdly] = wrong();
        project.write("notes.md", &format!("We found {the} box.\n"));
        project.write("src/cart.py", &format!("{receive}_order = 1\n"));
        project.write("web/page.md", &format!("It is {weirdly} blue.\n"));
        for (path, text) in files {
            project.write(path, text);
        }
        project
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.root.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn run(&self, args: &[&str]) -> (Option<i32>, String, String) {
        let output = Command::new(RASP)
            .args(args)
            .current_dir(&self.root)
            .env("NO_COLOR", "1")
            .env_remove("GIT_DIR")
            .output()
            .unwrap();
        (
            output.status.code(),
            String::from_utf8(output.stdout).unwrap(),
            String::from_utf8(output.stderr).unwrap(),
        )
    }

    fn found(&self, paths: &[&str]) -> (Vec<String>, String) {
        let (_, out, err) = self.run(&[&["spell", "--format", "json"][..], paths].concat());
        let report: serde_json::Value =
            serde_json::from_str(&out).unwrap_or_else(|error| panic!("{error}: {out}{err}"));
        let mut found: Vec<String> = report["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item["path"].as_str().unwrap().to_owned())
            .collect();
        found.sort();
        (found, err)
    }
}

const ALL: [&str; 3] = ["notes.md", "src/cart.py", "web/page.md"];

#[test]
fn every_key_of_the_table_does_what_it_says() {
    let [the, receive, weirdly] = wrong();
    for (table, left) in [
        ("strict = true".to_owned(), &ALL[..]),
        (format!("words = [\"{the}\"]"), &ALL[1..]),
        (
            format!("words = [\"{receive}\"]"),
            &["notes.md", "web/page.md"],
        ),
        (
            format!("identifiers = [\"{receive}_order\"]"),
            &["notes.md", "web/page.md"],
        ),
        ("exclude = [\"src/\", \"*.md\"]".to_owned(), &[]),
        ("ignore_patterns = [\"We found.*\"]".to_owned(), &ALL[1..]),
        (
            format!("ignore_word_patterns = [\"^{weirdly}$\"]"),
            &ALL[..2],
        ),
        (
            "ignore_identifier_patterns = [\"_order$\"]".to_owned(),
            &["notes.md", "web/page.md"],
        ),
        ("check_text = false".to_owned(), &[]),
        (
            "types = { py = { check_text = false } }".to_owned(),
            &["notes.md", "web/page.md"],
        ),
        (
            "types = { notes = { files = [\"notes.md\"], check_text = false } }".to_owned(),
            &ALL[1..],
        ),
        (
            "corrections = { blue = \"green\" }".to_owned(),
            &["notes.md", "src/cart.py", "web/page.md", "web/page.md"],
        ),
    ] {
        let shop = Project::new(&[("rasp.toml", &format!("[spell]\n{table}\n"))]);
        let (found, err) = shop.found(&[]);
        assert_eq!(found, left, "{table}: {err}");
        assert!(!err.contains("no longer read"), "{table}: {err}");
    }
}

#[test]
fn a_locale_and_hidden_files_can_be_chosen() {
    let shop = Project::new(&[
        (
            "rasp.toml",
            "[spell]\nlocale = \"en-us\"\nexclude = [\"src\", \"web\", \"notes.md\"]\n",
        ),
        ("paint.md", "The colour is new.\n"),
        (".notes/paint.md", "The colour is new.\n"),
    ]);
    assert_eq!(shop.found(&[]).0, ["paint.md"]);
    shop.write(
        "rasp.toml",
        "[spell]\nlocale = \"en-us\"\nhidden = true\nexclude = [\"src\", \"web\", \"notes.md\"]\n",
    );
    assert_eq!(shop.found(&[]).0, [".notes/paint.md", "paint.md"]);
}

#[test]
fn the_table_wins_and_the_old_file_is_named_once() {
    let [the, ..] = wrong();
    let old = format!("[default.extend-words]\n{the} = \"{the}\"\n");
    let shop = Project::new(&[("_typos.toml", &old)]);
    assert_eq!(shop.found(&[]).0, ALL[1..]);
    shop.write("rasp.toml", "[spell]\nstrict = true\n");
    let (found, err) = shop.found(&[]);
    assert_eq!(found, ALL[1..]);
    assert!(!err.contains("no longer read"), "{err}");
    shop.write("rasp.toml", "[spell]\nexclude = [\"web/**\"]\n");
    let (found, err) = shop.found(&["notes.md", "src", "web"]);
    assert_eq!(found, ALL[..2]);
    assert_eq!(
        err.matches("_typos.toml is no longer read, because rasp.toml has spelling settings")
            .count(),
        1,
        "{err}"
    );
}

#[test]
fn a_nested_config_adds_its_words_for_its_folder() {
    let [the, receive, weirdly] = wrong();
    let shop = Project::new(&[
        ("rasp.toml", &format!("[spell]\nwords = [\"{the}\"]\n")),
        (
            "web/rasp.toml",
            &format!("[spell]\nwords = [\"{weirdly}\"]\n"),
        ),
        ("web/more.md", &format!("It is {the} box, {weirdly}.\n")),
        ("web/other.md", &format!("They {receive} it.\n")),
        ("deep/web/page.md", &format!("It is {weirdly} blue.\n")),
    ]);
    assert_eq!(
        shop.found(&[]).0,
        ["deep/web/page.md", "src/cart.py", "web/other.md"]
    );
    assert_eq!(shop.found(&["web"]).0, ["web/other.md"]);
    shop.write("web/rasp.toml", "[spell]\nexclude = [\"/page.md\"]\n");
    assert_eq!(
        shop.found(&[]).0,
        [
            "deep/web/page.md",
            "src/cart.py",
            "web/more.md",
            "web/other.md"
        ]
    );
}

#[test]
fn a_nested_config_adds_to_the_lists_of_a_file_type() {
    let [the, _, weirdly] = wrong();
    let shop = Project::new(&[
        (
            "rasp.toml",
            &format!("[spell.types.md]\nwords = [\"{the}\"]\n"),
        ),
        (
            "web/rasp.toml",
            &format!("[spell.types.md]\nwords = [\"{weirdly}\"]\n"),
        ),
        ("web/more.md", &format!("It is {the} box, {weirdly}.\n")),
    ]);
    assert!(!shop.found(&[]).0.contains(&"web/more.md".to_owned()));
}

#[test]
fn a_mistake_in_the_table_is_named() {
    for (table, error) in [
        ("[spell]\nword = [\"a\"]\n", "unknown field `word`"),
        (
            "[spell]\nignore_patterns = [\"(\"]\n",
            "invalid pattern in ignore_patterns in [spell]",
        ),
        (
            "[spell.types.shopql]\ncheck_text = false\n",
            "unknown file type `shopql` in [spell.types]; list its files with `files = [\"*.shopql\"]`",
        ),
        ("[spell]\nlocale = \"en-nz\"\n", "unknown variant `en-nz`"),
        (
            "[spell.types.notes]\nfiles = [\"docs/*.{md,txt}\"]\ncheck_text = false\n",
            "`files` in [spell.types.notes] matches the names of files, so `docs/*.{md,txt}` with a `/` never matches",
        ),
        (
            "[spell.types.notes]\nfiles = [\"docs/*.md\"]\ncheck_text = false\n",
            "`files` in [spell.types.notes] matches the names of files, so `docs/*.md` with a `/` never matches",
        ),
    ] {
        let shop = Project::new(&[("rasp.toml", table)]);
        let (code, _, err) = shop.run(&["spell"]);
        assert_eq!(code, Some(2), "{table}: {err}");
        assert!(err.contains(error), "{table}: {err}");
    }
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap()
}

#[test]
fn typos_settings_move_into_rasp_toml_and_find_the_same() {
    let [the, receive, _] = wrong();
    let old = format!(
        "[files]\nextend-exclude = [\"web/\"]\nignore-hidden = false\n\n[default]\nlocale = \"en-us\"\nextend-ignore-re = ['box\\.$']\n\n[default.extend-words]\n{the} = \"{the}\"\nblue = \"green\"\n\n[default.extend-identifiers]\n{receive}_order = \"{receive}_order\"\n\n[type.po]\nextend-glob = [\"*.po\"]\ncheck-file = false\n"
    );
    let shop = Project::new(&[
        ("_typos.toml", &old),
        ("rasp.toml", "[spell]\nstrict = true\n"),
        (".notes/a.md", &format!("They {receive} blue it.\n")),
        ("de.po", &format!("{receive}\n")),
    ]);
    let before = shop.found(&[]).0;
    assert_eq!(before, [".notes/a.md", ".notes/a.md"]);
    let (code, out, err) = shop.run(&["config", "migrate", "--remove-sources"]);
    assert_eq!(code, Some(0), "{out}{err}");
    assert!(
        out.contains("`rasp spell` finds the same before and after [spell]"),
        "{out}{err}"
    );
    assert!(out.contains("removed _typos.toml"), "{out}{err}");
    assert!(!shop.root.join("_typos.toml").exists());
    assert_eq!(shop.found(&[]).0, before);
    assert_eq!(
        read(&shop.root.join("rasp.toml")),
        format!(
            "[spell]\nstrict = true\nexclude = [\"web/\"]\nhidden = true\nidentifiers = [\"{receive}_order\"]\nignore_patterns = ['box\\.$']\nlocale = \"en-us\"\nwords = [\"{the}\"]\n\n[spell.corrections]\nblue = \"green\"\n\n[spell.types.po]\ncheck_text = false\nfiles = [\"*.po\"]\n"
        )
    );
}

#[test]
fn what_cannot_be_said_keeps_the_old_file() {
    let [the, ..] = wrong();
    let old = format!(
        "[tool.typos.files]\nextend-exclude = [\"*.md\", \"!notes.md\"]\n\n[tool.typos.default.extend-words]\n{the} = \"{the}\"\n"
    );
    let shop = Project::new(&[
        ("pyproject.toml", &old),
        ("other.md", &format!("We found {the} box, too.\n")),
    ]);
    let (code, out, err) = shop.run(&["config", "migrate", "--remove-sources"]);
    assert_eq!(code, Some(0), "{out}{err}");
    assert!(
        out.contains("not imported files.extend-exclude \"!notes.md\""),
        "{out}{err}"
    );
    assert_eq!(read(&shop.root.join("pyproject.toml")), old);
}

#[test]
fn a_file_type_glob_that_starts_in_any_folder_still_matches_names() {
    let [the, _, _] = wrong();
    let shop = Project::new(&[(
        "typos.toml",
        &format!(
            "[type.notes]\nextend-glob = [\"**/*.md\"]\nextend-words = {{ {the} = \"{the}\" }}\n"
        ),
    )]);
    let before = shop.found(&[]).0;
    assert_eq!(before, ALL[1..]);
    let (code, out, err) = shop.run(&["config", "migrate", "--remove-sources"]);
    assert_eq!(code, Some(0), "{out}{err}");
    assert!(!shop.root.join("typos.toml").exists(), "{out}{err}");
    let (after, err) = shop.found(&[]);
    assert_eq!(after, before, "{err}");
    let rasp = read(&shop.root.join("rasp.toml"));
    assert!(rasp.contains("\"**/*.md\""), "{rasp}");
}
