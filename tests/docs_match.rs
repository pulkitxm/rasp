use std::path::Path;

fn text(file: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(file);
    std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("{}: {error}", path.display()))
        .replace("\r\n", "\n")
}

#[test]
fn no_package_promises_a_type_checker() {
    for file in [
        "Cargo.toml",
        "npm/rasp/package.json",
        "packaging/aur/PKGBUILD",
        "packaging/chocolatey/rasp.nuspec",
        "packaging/homebrew/rasp.rb",
        "packaging/nfpm.yaml",
        "packaging/scoop/rasp.json",
        "packaging/snap/snapcraft.yaml",
        "packaging/winget/Pulkitxm.Rasp.locale.en-US.yaml",
        "scripts/build-wheels.py",
    ] {
        let words: Vec<String> = text(file).split_whitespace().map(str::to_owned).collect();
        assert!(!words.join(" ").contains("type checker"), "{file}");
    }
}

fn option(command: &str, name: &str) -> String {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(command.split(' '))
        .arg("--help")
        .env("NO_COLOR", "1")
        .output()
        .unwrap();
    let help = String::from_utf8(out.stdout).unwrap();
    let about: Vec<&str> = help
        .lines()
        .map(str::trim)
        .skip_while(|line| !line.split([' ', ',']).any(|word| word == name))
        .take_while(|line| !line.is_empty())
        .collect();
    about.join(" ")
}

#[test]
fn the_help_says_which_options_are_only_for_ruff() {
    let shared = [
        ("--exclude", "Python"),
        ("--extend-exclude", "ruff"),
        ("--force-exclude", "Python"),
        ("--respect-gitignore", "Python"),
        ("--isolated", "ruff"),
    ];
    let lint = [
        ("--explain", "ruff"),
        ("--show-fixes", "ruff"),
        ("--statistics", "ruff"),
        ("--exit-non-zero-on-fix", "ruff"),
    ];
    let fmt = [
        ("--config", "oxfmt"),
        ("--exit-non-zero-on-format", "Python"),
    ];
    for (command, own) in [("lint", &lint[..]), ("fmt", &fmt[..])] {
        for (name, engine) in shared.iter().chain(own) {
            let about = option(command, name);
            assert!(about.contains(engine), "{command} {name}: {about}");
        }
    }
}

#[test]
fn the_help_says_what_happens_without_a_list() {
    let agents = option("init", "--agents");
    assert!(agents.contains("config file or directory"), "{agents}");
    let from = option("ci import", "--from");
    assert!(from.contains("no job rasp can import"), "{from}");
}
