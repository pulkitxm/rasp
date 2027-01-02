use std::collections::BTreeSet;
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

fn downloads_section() -> String {
    let page = text("site/src/pages/docs/languages.astro");
    let (_, section) = page
        .split_once("title: \"What rasp still downloads\"")
        .unwrap();
    section.split("\n    title: ").next().unwrap().to_owned()
}

fn rust_files(folder: &Path, found: &mut Vec<String>) {
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            rust_files(&path, found);
        } else if path.extension().is_some_and(|end| end == "rs") {
            found.push(std::fs::read_to_string(&path).unwrap());
        }
    }
}

#[test]
fn the_site_names_every_tool_that_rasp_downloads() {
    let mut files = Vec::new();
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/tools");
    rust_files(&folder, &mut files);
    let field = |tool: &str, name: &str| {
        let (_, rest) = tool.split_once(&format!("{name}: \"")).unwrap();
        rest.split('"').next().unwrap().to_owned()
    };
    let downloaded: BTreeSet<String> = files
        .iter()
        .flat_map(|file| file.split(": Tool = Tool {").skip(1))
        .map(|tool| format!("{} {}", field(tool, "name"), field(tool, "version")))
        .collect();
    assert!(!downloaded.is_empty());
    let section = downloads_section();
    let named: BTreeSet<String> = section
        .split('"')
        .filter(|cell| {
            let mut words = cell.split(' ');
            let version = words.nth(1).unwrap_or_default();
            words.next().is_none()
                && version.contains('.')
                && version.starts_with(|first: char| first.is_ascii_digit())
        })
        .map(str::to_lowercase)
        .collect();
    assert_eq!(named, downloaded);
}

#[test]
fn the_site_names_the_checkstyle_rules_that_rasp_lacks() {
    let origin = text("crates/rasp-java/ORIGIN.md");
    let (_, table) = origin.split_once("\n## Modules\n").unwrap();
    let built_in: BTreeSet<&str> = table
        .lines()
        .filter(|line| line.contains("https://checkstyle.org/"))
        .filter_map(|line| line.split('|').nth(1).map(str::trim))
        .collect();
    let modules = text("crates/rasp-java/data/modules.txt");
    let lacking: BTreeSet<&str> = modules
        .lines()
        .filter_map(|line| line.split(' ').next())
        .filter(|name| !built_in.contains(name))
        .collect();
    let section = downloads_section();
    let (_, rest) = section
        .split_once("It does not have these rules yet: ")
        .unwrap();
    let named: BTreeSet<&str> = rest
        .split('"')
        .next()
        .unwrap()
        .split('`')
        .skip(1)
        .step_by(2)
        .collect();
    assert_eq!(named, lacking);
}
