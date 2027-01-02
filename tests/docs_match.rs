use std::path::Path;

fn text(file: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(file);
    std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("{}: {error}", path.display()))
        .replace("\r\n", "\n")
}

fn rules() -> Vec<serde_json::Value> {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["rules", "--json"])
        .output()
        .unwrap();
    serde_json::from_slice(&out.stdout).unwrap()
}

fn id(rule: &serde_json::Value) -> &str {
    rule["id"].as_str().unwrap()
}

#[test]
fn no_page_says_that_strict_turns_every_rule_on() {
    let rules = rules();
    assert!(rules.iter().any(|rule| rule["strict"] == "off"));
    let of = |prefix: &str| {
        let of_language = rules.iter().filter(|rule| id(rule).starts_with(prefix));
        of_language.partition::<Vec<_>, _>(|rule| rule["strict"] != "off")
    };
    let (json_on, json_off) = of("json-");
    assert!(json_on.iter().any(|rule| id(rule) == "json-syntax"));
    assert!(json_on.len() < json_off.len());
    for prefix in ["css-", "html-"] {
        let (on, off) = of(prefix);
        assert!(on.len() > off.len(), "{prefix}");
    }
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
        for rule in &json_on {
            let rule = id(rule);
            assert!(words.contains(rule), "{file} says nothing about {rule}");
        }
        assert!(words.contains("css and html") || words.contains("css, html"));
    }
}

#[test]
fn the_page_of_a_rule_for_a_language_names_its_level_in_strict() {
    let pages = text("site/src/data/rules.ts");
    let mut seen = 0;
    for rule in rules() {
        let name = id(&rule);
        let Some((_, page)) = pages.split_once(&format!("\n  \"{name}\": {{\n")) else {
            continue;
        };
        let page = page.split("\n  },\n").next().unwrap();
        let wanted = match rule["strict"].as_str().unwrap() {
            _ if rule["recommended"] != "off" => continue,
            _ if name.ends_with("-syntax") => "so this rule comes with them",
            "error" => "is off in the recommended preset and an error in strict",
            "warn" => "is off in the recommended preset and a warning in strict",
            _ => "is off in every preset",
        };
        if ["css-", "html-", "json-"]
            .iter()
            .any(|it| name.starts_with(it))
        {
            assert!(page.contains(wanted), "{name}: {wanted}");
            seen += 1;
        }
    }
    assert!(seen > 70, "{seen}");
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
