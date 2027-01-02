use std::path::Path;
use std::process::Command;

const KETTLE: &str = "rasp-test-kettle";

struct Project {
    dir: tempfile::TempDir,
    bin: tempfile::TempDir,
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn project(config: &str) -> Project {
    let (dir, bin) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    write(&dir.path().join("rasp.toml"), config);
    write(&dir.path().join("src/a.txt"), "one\n");
    let program = format!("{KETTLE}{}", std::env::consts::EXE_SUFFIX);
    write(&bin.path().join(program), "a program\n");
    std::thread::sleep(std::time::Duration::from_secs(3));
    Project { dir, bin }
}

impl Project {
    fn root(&self) -> &Path {
        self.dir.path()
    }

    fn rasp(&self, args: &[&str], off: bool) -> String {
        let path = std::env::var_os("PATH").unwrap_or_default();
        let path =
            std::iter::once(self.bin.path().to_path_buf()).chain(std::env::split_paths(&path));
        let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
        let _ = command
            .args(args)
            .current_dir(self.root())
            .env("PATH", std::env::join_paths(path).unwrap())
            .env("NO_COLOR", "1")
            .env_remove("GITHUB_ACTIONS")
            .env_remove("GITHUB_STEP_SUMMARY")
            .env_remove("RASP_NO_CACHE")
            .env_remove("RASP_CACHE_DIR");
        if off {
            let _ = command.env("RASP_NO_CACHE", "1");
        }
        let out = command.output().unwrap();
        let shown = String::from_utf8_lossy(&out.stdout).into_owned();
        assert!(out.status.success(), "{shown}");
        shown
    }

    fn key(&self) -> String {
        let plan = self.rasp(&["plan", "tea", "--json"], false);
        let plan: serde_json::Value = serde_json::from_str(&plan).unwrap();
        plan["nodes"][0]["key"].as_str().unwrap().to_owned()
    }

    fn learned(&self) -> Option<std::path::PathBuf> {
        let entries = std::fs::read_dir(self.root().join(".rasp/cache")).ok()?;
        let mut paths = entries.map(|entry| entry.unwrap().path());
        paths.find(|path| {
            let name = path.file_name().unwrap().to_string_lossy();
            name.starts_with("tools-")
        })
    }
}

fn config(rest: &str) -> String {
    format!("[tasks.tea]\nrun = \"true {KETTLE}\"\n{rest}")
}

#[test]
fn the_first_plan_keeps_what_it_learned_about_the_tools() {
    let project = project(&config("inputs = [\"src/**\"]\n"));
    let first = project.key();
    let file = project.learned().expect("kept by the first plan");
    let kept = std::fs::read_to_string(&file).unwrap();
    let tools: std::collections::BTreeMap<String, String> = serde_json::from_str(&kept).unwrap();
    let (_, digest) = tools
        .iter()
        .find(|(name, _)| name.contains(KETTLE))
        .unwrap();
    assert_eq!(project.key(), first, "the key stays the same");
    std::fs::write(&file, kept.replace(digest.as_str(), "kept")).unwrap();
    assert_ne!(project.key(), first, "the program was read again");
    let cache = project.root().join(".rasp/cache");
    assert_eq!(
        std::fs::read_to_string(cache.join(".gitignore")).unwrap(),
        "*\n"
    );
    let has_names = std::fs::read_dir(&cache).unwrap().any(|entry| {
        let name = entry.unwrap().file_name();
        name.to_string_lossy().starts_with("names-")
    });
    assert!(has_names, "the names in the files are kept too");
}

#[test]
fn the_first_run_keeps_what_it_learned_about_the_tools() {
    let project = project(&config("inputs = [\"src/**\"]\n"));
    let shown = project.rasp(&["run", "tea"], false);
    assert!(shown.contains("(0 cached)"), "{shown}");
    assert!(project.learned().is_some(), "kept by the first run");
    let shown = project.rasp(&["run", "tea"], false);
    assert!(shown.contains("(1 cached)"), "{shown}");
}

#[test]
fn a_project_with_nothing_to_cache_gets_no_files() {
    let project = project(&config(""));
    let none = || assert!(!project.root().join(".rasp").exists());
    drop(project.rasp(&["plan", "tea"], false));
    none();
    drop(project.rasp(&["run", "tea"], false));
    none();
    write(
        &project.root().join("rasp.toml"),
        &config("inputs = [\"src/**\"]\n"),
    );
    drop(project.rasp(&["run", "tea", "--no-cache"], false));
    none();
    drop(project.rasp(&["plan", "tea"], true));
    none();
}
