#![cfg(unix)]

use std::os::unix::fs::{PermissionsExt as _, symlink};
use std::path::{Path, PathBuf};
use std::process::Command;

const KEPT: [&str; 11] = [
    "basename", "cat", "chmod", "cp", "env", "git", "mkdir", "mv", "sh", "sleep", "test",
];

struct House {
    top: tempfile::TempDir,
}

struct Machine {
    bin: PathBuf,
}

struct Said {
    text: String,
    planned: String,
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn write(path: &Path, content: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, content).unwrap();
}

fn program(folder: &Path, name: &str, said: &str) {
    let path = folder.join(name);
    write(&path, &format!("#!/bin/sh\necho {name} {said}\n"));
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

impl Machine {
    fn has(&self, name: &str) -> bool {
        self.bin.join(name).exists()
    }

    fn with(self, name: &str, version: &str) -> Self {
        program(&self.bin, name, version);
        self
    }

    fn without(&self, name: &str) {
        std::fs::remove_file(self.bin.join(name)).unwrap();
    }
}

impl Said {
    fn line(&self, id: &str) -> &str {
        self.text
            .lines()
            .find(|line| line.split_whitespace().nth(1) == Some(id))
            .unwrap_or_else(|| panic!("no line for {id} in:\n{}", self.text))
    }

    fn is_cached(&self, id: &str) -> bool {
        let line = self.line(id);
        line.ends_with("cached") || line.ends_with("up to date")
    }

    fn is_as_planned(&self) {
        for line in self.planned.lines().filter(|line| line.starts_with("  ")) {
            let mut words = line.split_whitespace();
            let (id, state) = (words.next().unwrap(), words.next().unwrap());
            assert_eq!(
                self.is_cached(id),
                state == "cached",
                "{id}\n{}\n{}",
                self.planned,
                self.text
            );
        }
    }

    fn reused(&self, ids: &[&str]) {
        for id in ids {
            assert!(self.is_cached(id), "{id} ran:\n{}", self.text);
        }
        self.is_kept();
        self.is_as_planned();
    }

    fn ran(&self, ids: &[&str]) {
        for id in ids {
            assert!(!self.is_cached(id), "{id} did not run:\n{}", self.text);
        }
        self.is_kept();
        self.is_as_planned();
    }

    fn is_kept(&self) {
        assert!(!self.text.contains("is not cached"), "{}", self.text);
        assert!(!self.text.contains("failed, exit"), "{}", self.text);
    }
}

impl House {
    fn new(config: &str, files: &[(&str, &str)]) -> Self {
        let top = tempfile::tempdir().unwrap();
        let house = Self { top };
        let tools = house.at("tools");
        std::fs::create_dir_all(&tools).unwrap();
        for name in KEPT {
            let found = std::env::split_paths(&std::env::var_os("PATH").unwrap())
                .map(|folder| folder.join(name))
                .find(|path| path.is_file());
            symlink(found.unwrap(), tools.join(name)).unwrap();
        }
        std::fs::create_dir_all(house.at("shelf")).unwrap();
        house.write("rasp.toml", config);
        for (name, text) in files {
            house.write(name, text);
        }
        let made = Command::new("git")
            .args(["init", "-q"])
            .current_dir(house.project())
            .status()
            .unwrap();
        assert!(made.success(), "git init");
        house
    }

    fn with_film() -> Self {
        let house = Self::new(FILM, &[("install.sh", INSTALL), ("check.sh", CHECK)]);
        house.sells("ffmpeg", "7");
        house
    }

    fn at(&self, name: &str) -> PathBuf {
        self.top.path().join(name)
    }

    fn project(&self) -> PathBuf {
        self.at("project")
    }

    fn write(&self, name: &str, text: &str) {
        write(&self.project().join(name), text);
    }

    fn sells(&self, name: &str, version: &str) {
        program(&self.at("shelf"), name, version);
    }

    fn machine(&self, name: &str) -> Machine {
        let bin = self.at(name);
        std::fs::create_dir_all(&bin).unwrap();
        Machine { bin }
    }

    fn rasp(&self, machine: &Machine, args: &[&str]) -> String {
        let bin = self.at("bin");
        drop(std::fs::remove_file(&bin));
        symlink(&machine.bin, &bin).unwrap();
        let path = std::env::join_paths([&bin, &self.at("tools")]).unwrap();
        let out = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(args)
            .current_dir(self.project())
            .env("PATH", path)
            .env("HOME", self.at("home"))
            .env("SHELF", self.at("shelf"))
            .env("BIN", &bin)
            .env("NO_COLOR", "1")
            .env("RASP_NO_DAEMON", "1")
            .env_remove("GITHUB_ACTIONS")
            .env_remove("GITHUB_STEP_SUMMARY")
            .env_remove("RASP_CACHE_DIR")
            .output()
            .unwrap();
        text(&out.stdout) + &text(&out.stderr)
    }

    fn run(&self, machine: &Machine, target: &str) -> Said {
        let planned = self.rasp(machine, &["plan", target]);
        let text = self.rasp(machine, &["run", target]);
        Said { text, planned }
    }
}

const FILM: &str = r#"[tasks.tools]
setup = true
inputs = ["install.sh"]
run = "sh install.sh"

[tasks.check]
deps = ["tools"]
inputs = ["check.sh"]
run = "sh check.sh"
"#;
const INSTALL: &str = "command -v ffmpeg || cp $SHELF/ffmpeg $BIN/\n";
const CHECK: &str = "ffmpeg -version\n";

#[test]
fn a_task_behind_an_installing_task_is_reused_on_a_fresh_machine() {
    let house = House::with_film();
    let machine = house.machine("one");
    let first = house.run(&machine, "check");
    first.ran(&["tools", "check"]);
    assert!(first.text.contains("ffmpeg 7"), "{}", first.text);
    assert!(house.project().join(".rasp/cache").is_dir());
    for _ in 0..2 {
        machine.without("ffmpeg");
        let again = house.run(&machine, "check");
        again.reused(&["tools", "check"]);
        assert!(again.text.contains("ffmpeg 7"), "{}", again.text);
        assert!(!machine.has("ffmpeg"), "the setup task was started");
        let machine = house.machine("one").with("ffmpeg", "7");
        house.run(&machine, "check").reused(&["tools", "check"]);
    }
}

#[test]
fn what_one_machine_stored_is_reused_on_another() {
    let house = House::with_film();
    house
        .run(&house.machine("one"), "check")
        .ran(&["tools", "check"]);
    let other = house.machine("other");
    house.run(&other, "check").reused(&["tools", "check"]);
    assert!(!other.has("ffmpeg"), "the setup task was started");
}

#[test]
fn a_changed_install_script_runs_both_again() {
    let house = House::with_film();
    house
        .run(&house.machine("one"), "check")
        .ran(&["tools", "check"]);
    house.write("install.sh", &format!("{INSTALL}true 8\n"));
    let other = house.machine("other");
    house.run(&other, "check").ran(&["tools", "check"]);
    assert!(other.has("ffmpeg"));
    house
        .run(&house.machine("third"), "check")
        .reused(&["tools", "check"]);
}

#[test]
fn another_version_that_is_there_already_runs_the_task_again() {
    let house = House::with_film();
    house
        .run(&house.machine("one"), "check")
        .ran(&["tools", "check"]);
    let other = house.machine("other").with("ffmpeg", "6");
    let said = house.run(&other, "check");
    said.ran(&["tools", "check"]);
    assert!(said.text.contains("ffmpeg 6"), "{}", said.text);
}

#[test]
fn a_program_that_disappears_during_a_run_stores_nothing() {
    let house = House::with_film();
    let machine = house.machine("one");
    house.write("check.sh", "ffmpeg -version\nmv $BIN/ffmpeg $BIN/gone\n");
    for _ in 0..2 {
        let said = house.run(&machine, "check");
        assert!(!said.is_cached("check"), "{}", said.text);
        assert!(said.text.contains("check is not cached"), "{}", said.text);
    }
    let house = House::with_film();
    house.write("install.sh", "mv $BIN/ffmpeg $BIN/gone\n");
    house.write("check.sh", "ffmpeg -version || true\n");
    for _ in 0..2 {
        let machine = house.machine("one").with("ffmpeg", "7");
        let said = house.run(&machine, "check");
        assert!(!said.is_cached("check"), "{}", said.text);
        assert!(said.text.contains("tools is not cached"), "{}", said.text);
    }
}

#[test]
fn a_program_that_the_installing_task_exchanges_stores_nothing() {
    let house = House::with_film();
    house.write("install.sh", "cp $SHELF/ffmpeg $BIN/\n");
    for _ in 0..2 {
        let machine = house.machine("one").with("ffmpeg", "6");
        let said = house.run(&machine, "check");
        assert!(!said.is_cached("check"), "{}", said.text);
        assert!(said.text.contains("tools is not cached"), "{}", said.text);
    }
}

#[test]
fn one_of_two_installed_programs_may_be_there_before() {
    let house = House::with_film();
    house.sells("jq", "1");
    let install = "command -v jq || cp $SHELF/jq $BIN/\n";
    house.write("install.sh", &format!("{INSTALL}{install}"));
    house.write("check.sh", "ffmpeg -version\njq --version\n");
    let machine = |name: &str| house.machine(name).with("jq", "1");
    house.run(&machine("one"), "check").ran(&["tools", "check"]);
    house
        .run(&machine("other"), "check")
        .reused(&["tools", "check"]);
    let another = house.machine("third").with("jq", "2");
    house.run(&another, "check").ran(&["tools", "check"]);
    let bare = house.machine("fourth");
    house.run(&bare, "check").ran(&["tools", "check"]);
    assert!(bare.has("jq") && bare.has("ffmpeg"));
    house
        .run(&house.machine("fifth"), "check")
        .reused(&["tools", "check"]);
}

const CHAIN: &str = r#"[tasks.first]
setup = true
inputs = ["first.sh"]
run = "sh first.sh"

[tasks.second]
setup = true
deps = ["first"]
inputs = ["second.sh"]
run = "sh second.sh"

[tasks.check]
deps = ["second"]
inputs = ["check.sh"]
run = "sh check.sh"
"#;

#[test]
fn a_chain_of_installing_tasks_is_reused_and_every_link_counts() {
    let house = House::new(
        CHAIN,
        &[
            ("first.sh", "cp $SHELF/jq $BIN/\n"),
            ("second.sh", "jq . && cp $SHELF/ffmpeg $BIN/\n"),
            ("check.sh", "ffmpeg -version\n"),
        ],
    );
    house.sells("ffmpeg", "7");
    house.sells("jq", "1");
    let all = ["first", "second", "check"];
    house.run(&house.machine("one"), "check").ran(&all);
    let other = house.machine("other");
    house.run(&other, "check").reused(&all);
    assert!(!other.has("jq") && !other.has("ffmpeg"));
    house.write("first.sh", "cp $SHELF/jq $BIN/\ntrue 2\n");
    house.run(&house.machine("third"), "check").ran(&all);
    house.run(&house.machine("fourth"), "check").reused(&all);
}

#[test]
fn a_result_without_the_program_is_never_used_where_the_installation_works() {
    let house = House::with_film();
    std::fs::remove_file(house.at("shelf/ffmpeg")).unwrap();
    house.write("install.sh", "cp $SHELF/ffmpeg $BIN/ || true\n");
    house.write("check.sh", "command -v ffmpeg || echo without\n");
    let first = house.run(&house.machine("one"), "check");
    first.ran(&["tools", "check"]);
    assert!(first.text.contains("without"), "{}", first.text);
    house.sells("ffmpeg", "7");
    let works = house.machine("other");
    let said = house.run(&works, "check");
    said.ran(&["tools", "check"]);
    assert!(works.has("ffmpeg"));
    assert!(!said.text.contains("without"), "{}", said.text);
    house
        .run(&house.machine("third"), "check")
        .reused(&["tools", "check"]);
}

#[test]
fn a_setup_task_that_only_names_the_program_is_started_on_every_machine() {
    let house = House::with_film();
    house.write("install.sh", "echo 'run apt-get install -y ffmpeg'\n");
    house.write("check.sh", "command -v ffmpeg || echo without\n");
    let machine = house.machine("one");
    house.run(&machine, "check").ran(&["tools", "check"]);
    for _ in 0..2 {
        let said = house.run(&machine, "check");
        assert!(!said.is_cached("tools"), "{}", said.text);
        assert!(said.is_cached("check"), "{}", said.text);
        said.is_kept();
    }
}

#[test]
fn a_task_that_names_no_program_is_not_reused_where_the_installation_works() {
    let house = House::with_film();
    std::fs::remove_file(house.at("shelf/ffmpeg")).unwrap();
    house.write("install.sh", "cp $SHELF/ffmpeg $BIN/ || true\n");
    house.write("check.sh", "test -x \"$BIN/ff\"mpeg || echo without\n");
    let first = house.run(&house.machine("one"), "check");
    assert!(first.text.contains("without"), "{}", first.text);
    house.sells("ffmpeg", "7");
    let second = house.run(&house.machine("other"), "check");
    second.ran(&["tools", "check"]);
    assert!(!second.text.contains("without"), "{}", second.text);
    house
        .run(&house.machine("third"), "check")
        .reused(&["tools", "check"]);
}

#[test]
fn an_installation_that_would_bring_a_newer_version_is_not_started() {
    let house = House::with_film();
    house
        .run(&house.machine("one"), "check")
        .ran(&["tools", "check"]);
    house.sells("ffmpeg", "8");
    let said = house.run(&house.machine("other"), "check");
    said.reused(&["tools", "check"]);
    assert!(said.text.contains("ffmpeg 7"), "{}", said.text);
    house.write("check.sh", "ffmpeg -version\ntrue\n");
    let said = house.run(&house.machine("third"), "check");
    said.ran(&["tools", "check"]);
    assert!(said.text.contains("ffmpeg 8"), "{}", said.text);
}

#[test]
fn a_named_version_counts() {
    let house = House::new(
        &FILM.replace("run = \"sh i", "pass_env = [\"FILM\"]\nrun = \"sh i"),
        &[("install.sh", INSTALL), ("check.sh", CHECK)],
    );
    house.sells("ffmpeg", "7");
    house
        .run(&house.machine("one"), "check")
        .ran(&["tools", "check"]);
    house.write(
        "rasp.toml",
        &FILM.replace(
            "run = \"sh i",
            "env = { FILM = \"8\" }\npass_env = [\"FILM\"]\nrun = \"sh i",
        ),
    );
    house
        .run(&house.machine("other"), "check")
        .ran(&["tools", "check"]);
}

const APART: &str = r#"[tasks.tools]
setup = true
inputs = ["install.sh"]
run = "sh install.sh"

[tasks.other]
setup = true
inputs = ["other.sh"]
run = "sh other.sh"

[tasks.check]
deps = ["other"]
inputs = ["check.sh"]
run = "sh check.sh"

[tasks.film]
deps = ["tools"]
inputs = ["film.sh"]
run = "sh film.sh"

[pipelines.both]
tasks = ["check", "film"]
parallel = 1
"#;

#[test]
fn a_program_that_no_task_in_front_installs_is_plainly_missing() {
    let house = House::new(
        APART,
        &[
            ("install.sh", "cp $SHELF/ffmpeg $BIN/\n"),
            ("other.sh", "true\n"),
            ("check.sh", "command -v ffmpeg || echo without\n"),
            ("film.sh", "ffmpeg -version\n"),
        ],
    );
    house.sells("ffmpeg", "7");
    let machine = house.machine("one");
    let first = house.run(&machine, "check");
    assert!(first.text.contains("without"), "{}", first.text);
    first.ran(&["other", "check"]);
    house.run(&machine, "check").reused(&["other", "check"]);
    house.run(&machine, "film").ran(&["tools", "film"]);
    let said = house.run(&machine, "check");
    said.ran(&["check"]);
    assert!(!said.text.contains("without"), "{}", said.text);
    let other = house.machine("other");
    let said = house.run(&other, "check");
    said.reused(&["other", "check"]);
    assert!(said.text.contains("without"), "{}", said.text);
}

#[test]
fn what_a_task_beside_it_installed_is_not_taken_for_its_own_setup() {
    let house = House::new(
        APART,
        &[
            ("install.sh", "cp $SHELF/ffmpeg $BIN/\n"),
            ("other.sh", "echo 'ffmpeg is missing'\n"),
            ("check.sh", "command -v ffmpeg || echo without\n"),
            ("film.sh", "ffmpeg -version\n"),
        ],
    );
    house.sells("ffmpeg", "7");
    let swapped = APART.replace("\"check\", \"film\"", "\"film\", \"check\"");
    house.write("rasp.toml", &swapped);
    let both = house.rasp(&house.machine("one"), &["run", "both"]);
    assert!(both.contains("4 passed"), "{both}");
    let said = house.run(&house.machine("other"), "check");
    assert!(said.text.contains("without"), "{}", said.text);
    assert!(!said.is_cached("check"), "{}", said.text);
}

#[test]
fn both_of_two_tasks_that_name_the_program_count() {
    let config = CHAIN
        .replace("deps = [\"first\"]\n", "")
        .replace("deps = [\"second\"]", "deps = [\"first\", \"second\"]");
    let house = House::new(
        &config,
        &[
            ("first.sh", "echo 'ffmpeg comes later'\n"),
            ("second.sh", "cp $SHELF/ffmpeg $BIN/\n"),
            ("check.sh", "ffmpeg -version\n"),
        ],
    );
    house.sells("ffmpeg", "7");
    let all = ["first", "second", "check"];
    house.run(&house.machine("one"), "check").ran(&all);
    house.run(&house.machine("other"), "check").reused(&all);
    house.write("first.sh", "echo 'ffmpeg comes soon'\n");
    house.run(&house.machine("third"), "check").ran(&all);
    house.write("second.sh", "cp $SHELF/ffmpeg $BIN/\ntrue\n");
    house.run(&house.machine("fourth"), "check").ran(&all);
    house.run(&house.machine("fifth"), "check").reused(&all);
}

#[test]
fn a_program_that_was_there_and_one_that_was_installed_have_different_keys() {
    let house = House::with_film();
    let had = house.machine("one").with("ffmpeg", "7");
    house.run(&had, "check").ran(&["tools", "check"]);
    house
        .run(&house.machine("other"), "check")
        .ran(&["tools", "check"]);
    house
        .run(&house.machine("third"), "check")
        .reused(&["tools", "check"]);
    house.run(&had, "check").reused(&["tools", "check"]);
}

#[test]
fn every_task_behind_the_same_installing_task_is_reused() {
    let more = "\n[tasks.film]\ndeps = [\"tools\"]\ninputs = [\"film.sh\"]\nrun = \"sh film.sh\"\n\n[tasks.ci]\ndeps = [\"check\", \"film\"]\n";
    let house = House::new(
        &format!("{FILM}{more}"),
        &[
            ("install.sh", INSTALL),
            ("check.sh", CHECK),
            ("film.sh", "ffmpeg -i a.mp4\n"),
        ],
    );
    house.sells("ffmpeg", "7");
    let all = ["tools", "check", "film", "ci"];
    house
        .run(&house.machine("one"), "ci")
        .ran(&["tools", "check", "film"]);
    let other = house.machine("other");
    house.run(&other, "ci").reused(&all);
    assert!(!other.has("ffmpeg"), "the setup task was started");
    house.write("film.sh", "ffmpeg -i b.mp4\n");
    house.sells("ffmpeg", "8");
    let third = house.run(&house.machine("third"), "ci");
    assert!(!third.is_cached("film"), "{}", third.text);
    house
        .run(&house.machine("fourth"), "film")
        .reused(&["film"]);
}

#[test]
fn a_task_behind_an_installing_task_through_another_one_is_reused() {
    let config = FILM.replace(
        "[tasks.check]\ndeps = [\"tools\"]",
        "[tasks.build]\ndeps = [\"tools\"]\ninputs = [\"build.sh\"]\noutputs = [\"out.txt\"]\nrun = \"sh build.sh\"\n\n[tasks.check]\ndeps = [\"build\"]",
    );
    let house = House::new(
        &config,
        &[
            ("install.sh", INSTALL),
            ("build.sh", "ffmpeg -version > out.txt\n"),
            ("check.sh", "ffmpeg -version\n"),
            (".gitignore", "out.txt\n.rasp\n"),
        ],
    );
    house.sells("ffmpeg", "7");
    let all = ["tools", "build", "check"];
    house.run(&house.machine("one"), "check").ran(&all);
    std::fs::remove_file(house.project().join("out.txt")).unwrap();
    house.run(&house.machine("other"), "check").reused(&all);
    assert!(house.project().join("out.txt").is_file());
}

#[test]
fn a_failure_with_what_is_installed_now_removes_the_older_pass() {
    let house = House::with_film();
    house.write("check.sh", "test \"$(ffmpeg)\" = \"ffmpeg 7\"\n");
    house
        .run(&house.machine("one"), "check")
        .ran(&["tools", "check"]);
    house.sells("ffmpeg", "8");
    let forced = house.rasp(&house.machine("other"), &["run", "check", "--force"]);
    assert!(forced.contains("1 failed"), "{forced}");
    let said = house.rasp(&house.machine("third"), &["run", "check"]);
    assert!(said.contains("1 failed"), "{said}");
}

#[test]
fn a_program_of_any_name_counts_as_installed_where_the_command_starts_it() {
    let config = FILM.replace("sh check.sh", "teapot --brew");
    let install = "test -e $BIN/teapot || cp $SHELF/teapot $BIN/\n";
    let house = House::new(&config, &[("install.sh", install), ("check.sh", "")]);
    house.sells("teapot", "1");
    house
        .run(&house.machine("one"), "check")
        .ran(&["tools", "check"]);
    house
        .run(&house.machine("other"), "check")
        .reused(&["tools", "check"]);
    let another = house.machine("third").with("teapot", "2");
    let said = house.run(&another, "check");
    assert!(!said.is_cached("check"), "{}", said.text);
}

#[test]
fn a_setup_task_that_installs_nothing_on_the_path_is_still_not_started() {
    for (setup, unit) in [
        ("npm ci", "npm run ci"),
        ("npx playwright install chromium", "npx playwright test"),
        ("docker compose pull", "docker compose run unit"),
    ] {
        let config = FILM
            .replace("sh install.sh", setup)
            .replace("sh check.sh", unit);
        let house = House::new(&config, &[("install.sh", ""), ("check.sh", "")]);
        let machine = |name: &str| {
            let machine = house.machine(name);
            ["node", "npm", "npx", "docker"]
                .into_iter()
                .fold(machine, |machine, name| machine.with(name, "1"))
        };
        house.run(&machine("one"), "check").ran(&["tools", "check"]);
        house
            .run(&machine("other"), "check")
            .reused(&["tools", "check"]);
    }
}

#[test]
fn a_setup_task_that_is_up_to_date_installs_nothing_more() {
    let config = FILM.replace("run = \"sh i", "creates = [\"made\"]\nrun = \"sh i");
    let house = House::new(
        &config,
        &[
            (
                "install.sh",
                "echo 'ffmpeg is missing'\ntest -e made || mkdir made\n",
            ),
            ("check.sh", "command -v ffmpeg || echo without\n"),
        ],
    );
    let machine = house.machine("one");
    house.run(&machine, "check").ran(&["tools", "check"]);
    house.run(&machine, "check").reused(&["tools", "check"]);
}

#[test]
fn a_built_in_step_behind_an_installing_task_is_reused() {
    let config = FILM.replace(
        "inputs = [\"check.sh\"]\nrun = \"sh check.sh\"",
        "step = \"lint\"",
    ) + "\n[rules]\nshellcheck = \"off\"\n";
    let house = House::new(
        &config,
        &[
            ("install.sh", "#!/bin/sh\n\ncp \"$SHELF/ruby\" \"$BIN/\"\n"),
            ("tea.rb", "# frozen_string_literal: true\n"),
            (".gitignore", ".rasp\n"),
        ],
    );
    house.sells("ruby", "4");
    house
        .run(&house.machine("one"), "check")
        .ran(&["tools", "check"]);
    house
        .run(&house.machine("other"), "check")
        .reused(&["tools", "check"]);
    let another = house.machine("third").with("ruby", "3");
    let said = house.run(&another, "check");
    assert!(!said.is_cached("check"), "{}", said.text);
}
