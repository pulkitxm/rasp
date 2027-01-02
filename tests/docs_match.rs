use std::collections::BTreeSet;
use std::path::Path;

fn text(file: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(file);
    std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("{}: {error}", path.display()))
        .replace("\r\n", "\n")
}

#[test]
fn no_page_says_that_strict_turns_every_rule_on() {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["rules", "--json"])
        .output()
        .unwrap();
    let rules: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let rules = rules.as_array().unwrap();
    assert!(rules.iter().any(|rule| rule["strict"] == "off"));
    let of_a_language = |id: &&str| {
        ["css-", "html-", "json-"]
            .iter()
            .any(|it| id.starts_with(it))
    };
    let on: Vec<&str> = rules
        .iter()
        .filter(|rule| rule["strict"] != "off")
        .filter_map(|rule| rule["id"].as_str())
        .filter(of_a_language)
        .collect();
    assert!(on.contains(&"json-syntax"));
    for file in [
        "plugin/skills/rasp-config/SKILL.md",
        "site/src/pages/docs/configuration.astro",
        "site/src/pages/docs/maintaining-config.astro",
        "site/src/pages/docs/overview.astro",
        "site/src/pages/docs/rules/index.astro",
    ] {
        let page = text(file).to_lowercase();
        let words: Vec<&str> = page.split_whitespace().collect();
        let words = words.join(" ");
        for claim in [
            "turns every rule on",
            "turns every rule of",
            "almost every rule",
        ] {
            assert!(!words.contains(claim), "{file}: {claim}");
        }
        for rule in &on {
            assert!(words.contains(rule), "{file} says nothing about {rule}");
        }
    }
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

#[test]
fn the_pages_count_the_rules_with_options() {
    let count = text("site/src/data/rules.ts")
        .lines()
        .filter(|line| *line == "    options: [")
        .count();
    for (file, sentence) in [
        (
            "site/src/pages/docs/configuration.astro",
            "native rules take options",
        ),
        (
            "site/src/pages/docs/rules/index.astro",
            "rules take options",
        ),
    ] {
        let page = text(file);
        let words: Vec<&str> = page.split_whitespace().collect();
        let sentence = format!(" {count} {sentence}");
        assert!(words.join(" ").contains(&sentence), "{file}: {sentence}");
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
fn the_pages_name_every_setting_and_command_of_the_extension_for_vs_code() {
    let package: serde_json::Value =
        serde_json::from_str(&text("editors/vscode/package.json")).unwrap();
    let offered = &package["contributes"];
    let settings = offered["configuration"]["properties"].as_object().unwrap();
    let commands = offered["commands"].as_array().unwrap();
    let title = |command: &serde_json::Value| {
        let part = |name: &str| command[name].as_str().unwrap().to_owned();
        format!("{}: {}", part("category"), part("title"))
    };
    let names: Vec<String> = settings
        .keys()
        .cloned()
        .chain(commands.iter().map(title))
        .collect();
    assert!(names.len() >= 4, "{names:?}");
    for file in ["site/src/data/guides/lsp.ts", "editors/vscode/README.md"] {
        let page = text(file);
        for name in &names {
            assert!(page.contains(&format!("`{name}`")), "{file}: {name}");
        }
    }
}

#[test]
fn the_list_of_third_party_code_names_the_rules_of_biome() {
    let list = text("THIRD-PARTY.md");
    for folder in ["crates/rasp-biome-rules", "crates/rasp-oxc-linter"] {
        let row = list
            .lines()
            .find(|line| line.starts_with(&format!("| `{folder}`")))
            .unwrap_or_else(|| panic!("{folder} has no row"));
        assert!(row.contains("github.com/biomejs/biome"), "{row}");
    }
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
fn the_help_of_config_names_every_tool_it_imports() {
    let dir = tempfile::tempdir().unwrap();
    let git = std::process::Command::new("git")
        .args(["init", "-q"])
        .current_dir(dir.path())
        .status()
        .unwrap();
    assert!(git.success());
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["config", "migrate"])
        .current_dir(dir.path())
        .env("NO_COLOR", "1")
        .output()
        .unwrap();
    let told = String::from_utf8_lossy(&[out.stdout, out.stderr].concat()).into_owned();
    let (_, told) = told.split_once("Found no ").unwrap();
    let (names, _) = told.split_once(" config to migrate").unwrap();
    let names = names.replace(" or ", " and ");
    let help = std::process::Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["config", "--help"])
        .env("NO_COLOR", "1")
        .output()
        .unwrap();
    let help = String::from_utf8(help.stdout).unwrap();
    for page in [help, text("site/src/pages/docs/overview.astro")] {
        let words: Vec<&str> = page.split_whitespace().collect();
        let sentence = format!("settings of {names}");
        assert!(words.join(" ").contains(&sentence), "{sentence}");
    }
}

#[test]
fn the_help_says_what_happens_without_a_list() {
    let agents = option("init", "--agents");
    assert!(agents.contains("config file or directory"), "{agents}");
    let from = option("ci import", "--from");
    assert!(from.contains("no job rasp can import"), "{from}");
}

#[test]
fn the_pages_name_the_tables_of_actionlint_and_oxlint() {
    let languages = text("site/src/pages/docs/languages.astro");
    assert_eq!(
        languages.matches("actionlint.yaml").count(),
        languages.matches("`[lint.actions]`").count()
    );
    assert!(text("site/src/pages/docs/rules/index.astro").contains("[lint.javascript]"));
}

#[test]
fn the_pages_name_every_list_that_a_package_adds_to() {
    let configuration = text("site/src/pages/docs/configuration.astro");
    let (_, list) = configuration
        .split_once("These are combined instead")
        .unwrap();
    let (list, _) = list.split_once("The globs of").unwrap();
    let names: Vec<&str> = list
        .split("<code>")
        .skip(1)
        .filter_map(|part| part.split("</code>").next())
        .collect();
    assert!(names.contains(&"fmt.exclude") && names.contains(&"[spell]"));
    let monorepos = text("site/src/pages/docs/monorepos.astro");
    let sentence = monorepos
        .lines()
        .find(|line| line.contains("arrays are combined instead of replaced"))
        .unwrap();
    for name in names {
        assert!(sentence.contains(&format!("`{name}`")), "{name}");
    }
}

#[test]
fn the_page_says_for_every_table_which_config_decides() {
    let page = text("site/src/pages/docs/maintaining-config.astro");
    let (_, list) = page.split_once("Resolved for each file:").unwrap();
    let (list, _) = list.split_once("</ul>").unwrap();
    let schema: serde_json::Value = serde_json::from_str(&text("schema/rasp.schema.json")).unwrap();
    let tables = schema["properties"].as_object().unwrap().keys();
    for table in
        tables.filter(|name| !["$schema", "root", "preset", "check"].contains(&name.as_str()))
    {
        assert!(list.contains(&format!("[{table}]")), "{table}");
    }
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
