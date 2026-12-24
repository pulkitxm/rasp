#[cfg(unix)]
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn official(env: &str, name: &str) -> Option<PathBuf> {
    if let Some(path) = std::env::var_os(env) {
        return Some(PathBuf::from(path));
    }
    assert!(
        std::env::var_os("CI").is_none(),
        "{env} must point at the official {name} in CI"
    );
    None
}

fn rasp(rubocop: &Path, dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .env("RASP_RUBOCOP", rubocop)
        .env("RASP_NO_CACHE", "1")
        .env_remove("BUNDLE_GEMFILE")
        .current_dir(dir)
        .output()
        .unwrap()
}

#[test]
fn a_config_rubocop_refuses_is_reported_once() {
    let Some(rubocop) = official("RASP_PARITY_RUBOCOP", "rubocop") else {
        return;
    };
    let project = tempfile::tempdir().unwrap();
    let write = |name: &str, text: &str| std::fs::write(project.path().join(name), text).unwrap();
    write(".rubocop.yml", "Style/TrailingComma:\n  Enabled: false\n");
    write(
        "Gemfile.lock",
        "GEM\n  remote: https://rubygems.org/\n  specs:\n    rubocop (0.35.0)\n      rainbow (>= 1.99.1)\n",
    );
    for index in 0..9 {
        write(&format!("f{index}.rb"), "x  = 1\n");
    }
    let hint = "locked to RuboCop 0.35.0, which `bundle exec rasp` runs";

    let output = rasp(&rubocop, project.path(), &["fmt", "."]);
    let shown = String::from_utf8_lossy(&output.stdout) + String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(2), "{shown}");
    assert_eq!(shown.matches("has been removed").count(), 1, "{shown}");
    assert_eq!(shown.matches(hint).count(), 1, "{shown}");
    assert!(shown.contains("failed .rubocop.yml"), "{shown}");
    assert!(!shown.contains("f0.rb"), "{shown}");

    let output = rasp(&rubocop, project.path(), &["lint", "."]);
    let shown = String::from_utf8_lossy(&output.stdout) + String::from_utf8_lossy(&output.stderr);
    assert!(shown.contains(hint), "{shown}");
}

#[test]
fn a_nested_config_rubocop_refuses_stops_only_its_own_files() {
    let Some(rubocop) = official("RASP_PARITY_RUBOCOP", "rubocop") else {
        return;
    };
    let project = tempfile::tempdir().unwrap();
    let write = |name: &str, text: &str| std::fs::write(project.path().join(name), text).unwrap();
    write("Gemfile", "");
    write(".rubocop.yml", "AllCops:\n  NewCops: disable\n");
    std::fs::create_dir_all(project.path().join("a")).unwrap();
    write("a/.rubocop.yml", "Style/TrailingComma:\n  Enabled: false\n");
    for index in 0..40 {
        write(&format!("a/f{index}.rb"), "x  = 1\n");
        write(&format!("f{index}.rb"), "x  = 1\n");
    }

    let output = rasp(&rubocop, project.path(), &["fmt", "."]);
    let shown = String::from_utf8_lossy(&output.stdout) + String::from_utf8_lossy(&output.stderr);
    assert_eq!(shown.matches("has been removed").count(), 1, "{shown}");
    for index in 0..40 {
        let read = |name: String| std::fs::read_to_string(project.path().join(name)).unwrap();
        assert_eq!(read(format!("a/f{index}.rb")), "x  = 1\n", "{shown}");
        assert_eq!(read(format!("f{index}.rb")), "x = 1\n", "{shown}");
    }
}

#[test]
fn a_plugin_that_cannot_be_loaded_is_reported_once_and_tried_once() {
    let Some(rubocop) = official("RASP_PARITY_RUBOCOP", "rubocop") else {
        return;
    };
    for config in [".rubocop.yml", ".config/rubocop/config.yml"] {
        fails_once(&rubocop, config);
    }
}

fn fails_once(rubocop: &Path, config: &str) {
    let project = tempfile::tempdir().unwrap();
    let write = |name: &str, text: &str| std::fs::write(project.path().join(name), text).unwrap();
    write("Gemfile", "");
    std::fs::create_dir_all(project.path().join(".config/rubocop")).unwrap();
    let broken = project.path().join("broken.rb");
    write(
        config,
        &format!(
            "require:\n  - {}\n",
            broken.to_str().unwrap().replace('\\', "/")
        ),
    );
    write(
        "broken.rb",
        "File.write(File.join(__dir__, 'tries'), \"tried\\n\", mode: 'a')\nrequire 'rubocop-no-such-plugin'\n",
    );
    for index in 0..60 {
        let folder = project.path().join(format!("p{index}"));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("Gemfile"), "").unwrap();
        write(&format!("p{index}/f{index}.rb"), "x  = 1\n");
    }
    let tries = || {
        let text = std::fs::read_to_string(project.path().join("tries")).unwrap_or_default();
        text.lines().count()
    };
    let output = rasp(rubocop, project.path(), &["fmt", "."]);
    let shown = String::from_utf8_lossy(&output.stdout) + String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(2), "{shown}");
    assert_eq!(
        shown.matches("rubocop-no-such-plugin").count(),
        1,
        "{shown}"
    );
    assert!(
        shown
            .replace('\\', "/")
            .contains(&format!("failed {config}")),
        "{shown}"
    );
    assert!(!shown.contains("f7.rb"), "{shown}");
    let cores = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    assert!(tries() <= cores.max(4), "loaded {} times", tries());

    let before = tries();
    let output = rasp(rubocop, project.path(), &["lint", "."]);
    let shown = String::from_utf8_lossy(&output.stdout) + String::from_utf8_lossy(&output.stderr);
    assert!(shown.contains("incomplete"), "{shown}");
    assert!(shown.contains("rubocop-no-such-plugin"), "{shown}");
    assert!(
        tries() - before <= cores.max(4),
        "loaded {} times",
        tries() - before
    );
}

#[cfg(unix)]
#[test]
fn a_config_refused_in_one_folder_does_not_stop_the_files_of_another() {
    let Some(rubocop) = official("RASP_PARITY_RUBOCOP", "rubocop") else {
        return;
    };
    let tools = tempfile::tempdir().unwrap();
    let wrapper = tools.path().join("rubocop");
    let script = format!(
        "#!/bin/sh\ncase \"$PWD/\" in */legacy/*) export OLD_GEMS=1 ;; *) sleep 1 ;; esac\nexec '{}' \"$@\"\n",
        rubocop.display()
    );
    std::fs::write(&wrapper, script).unwrap();
    std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o755)).unwrap();
    let project = tempfile::tempdir().unwrap();
    let write = |name: &str, text: &str| {
        let path = project.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write(".rubocop.yml", "require:\n  - ./cops\n");
    write(
        "cops.rb",
        "raise LoadError, 'no cops here' if ENV['OLD_GEMS']\n",
    );
    write(
        "legacy/aa/.rubocop.yml",
        "inherit_from: ../../.rubocop.yml\n",
    );
    write("legacy/Gemfile", "");
    let cores = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    for part in 0..cores {
        write(&format!("legacy/aa/a{part}.rb"), "long  = 'name'\n");
        write(&format!("legacy/b{part}.rb"), "x  = 1\n");
    }
    let mut names: Vec<_> = (0..cores * 4).map(|n| format!("lib{n}/a.rb")).collect();
    for name in &names {
        write(&name.replace("a.rb", "Gemfile"), "");
        write(name, "x  = 1\n");
    }
    names.extend((0..cores).map(|part| format!("legacy/b{part}.rb")));
    let output = rasp(&wrapper, project.path(), &["fmt", "."]);
    let shown = String::from_utf8_lossy(&output.stdout) + String::from_utf8_lossy(&output.stderr);
    assert!(shown.contains("no cops here"), "{shown}");
    assert!(shown.contains("failed legacy/aa/.rubocop.yml"), "{shown}");
    for name in names {
        let text = std::fs::read_to_string(project.path().join(&name)).unwrap();
        assert_eq!(text, "x = 1\n", "{name}: {shown}");
    }
    for part in 0..cores {
        let text = std::fs::read_to_string(project.path().join(format!("legacy/aa/a{part}.rb")));
        assert_eq!(text.unwrap(), "long  = 'name'\n", "{part}: {shown}");
    }
}

#[test]
fn a_ruby_version_rubocop_does_not_know_stops_only_the_files_of_its_folder() {
    let Some(rubocop) = official("RASP_PARITY_RUBOCOP", "rubocop") else {
        return;
    };
    let project = tempfile::tempdir().unwrap();
    let write = |name: &str, text: &str| {
        let path = project.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write("Gemfile", "");
    write(
        ".config/rubocop/config.yml",
        "AllCops:\n  NewCops: disable\n",
    );
    write(
        "a/b/.config/rubocop/config.yml",
        "AllCops:\n  NewCops: disable\n",
    );
    write("a/b/.ruby-version", "1.8.7\n");
    write("a/b/x.rb", "x  = 1\n");
    write("c/.ruby-version", "1.8.7\n");
    write("c/repo/.git/HEAD", "");
    write("c/repo/x.rb", "x  = 1\n");
    let mut names = vec!["a/a.rb".to_owned(), "c/a.rb".to_owned()];
    for index in 0..12 {
        write(&format!("p{index}/Gemfile"), "");
        names.push(format!("p{index}/a.rb"));
    }
    for name in &names {
        write(name, "x  = 1\n");
    }
    let expected: Vec<String> = names
        .iter()
        .map(|name| {
            let alone = Command::new(&rubocop)
                .args([
                    "--fix-layout",
                    "--stderr",
                    "--format=quiet",
                    "--stdin",
                    name,
                ])
                .current_dir(project.path())
                .stdin(std::fs::File::open(project.path().join(name)).unwrap())
                .output()
                .unwrap();
            String::from_utf8(alone.stdout).unwrap()
        })
        .collect();
    let one_thread = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "."])
        .env("RASP_RUBOCOP", &rubocop)
        .env("RASP_NO_CACHE", "1")
        .env("RAYON_NUM_THREADS", "1")
        .env_remove("BUNDLE_GEMFILE")
        .current_dir(project.path())
        .output()
        .unwrap();
    let shown =
        String::from_utf8_lossy(&one_thread.stdout) + String::from_utf8_lossy(&one_thread.stderr);
    for (name, expected) in names.iter().zip(expected) {
        assert_eq!(expected, "x = 1\n", "{name}");
        let text = std::fs::read_to_string(project.path().join(name)).unwrap();
        assert_eq!(text, expected, "{name}: {shown}");
    }
}
