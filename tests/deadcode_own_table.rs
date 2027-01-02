use std::path::{Path, PathBuf};
use std::process::Command;

const RASP: &str = env!("CARGO_BIN_EXE_rasp");

struct Project {
    _dir: tempfile::TempDir,
    root: PathBuf,
}

impl Project {
    fn new(files: &[(&str, &str)]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("shop");
        std::fs::create_dir_all(root.join(".git")).unwrap();
        let project = Self { _dir: dir, root };
        for (path, text) in SHOP.iter().chain(files) {
            project.write(path, text);
        }
        project
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.root.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn run(&self, below: &str, args: &[&str]) -> (Option<i32>, String, String) {
        let output = Command::new(RASP)
            .args(args)
            .current_dir(self.root.join(below))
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

    fn found(&self, below: &str) -> (Vec<String>, Vec<String>) {
        let (_, out, err) = self.run(below, &["deadcode", "--reporter", "json"]);
        let report: serde_json::Value =
            serde_json::from_str(&out).unwrap_or_else(|error| panic!("{error}: {out}{err}"));
        let issues = report
            .pointer("/js/issues")
            .unwrap_or_else(|| &report["issues"]);
        let mut names: Vec<String> = issues
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|issue| {
                ["files", "exports", "types", "dependencies"].map(|kind| issue[kind].as_array())
            })
            .flatten()
            .flatten()
            .map(|item| item["name"].as_str().unwrap().to_owned())
            .collect();
        names.sort();
        let warnings = err
            .lines()
            .filter_map(|line| line.strip_prefix("warning: ").map(str::to_owned))
            .collect();
        (names, warnings)
    }
}

const SHOP: &[(&str, &str)] = &[
    (
        "package.json",
        "{\"name\":\"shop\",\"private\":true,\"main\":\"src/index.ts\",\"dependencies\":{\"left-pad\":\"1.3.0\"}}\n",
    ),
    (
        "src/index.ts",
        "import { price } from './price';\n\nconsole.log(price);\n",
    ),
    (
        "src/price.ts",
        "export const price = 1;\n\nexport const tax = 2;\n\nexport interface Item {\n  tax: number;\n}\n\nexport const item = tax;\n\nconsole.log(item);\n",
    ),
    ("src/old/cart.ts", "export const cart = 1;\n"),
];

const EVERYTHING: [&str; 5] = ["Item", "item", "left-pad", "src/old/cart.ts", "tax"];

fn without(names: &[&str]) -> Vec<String> {
    EVERYTHING
        .iter()
        .filter(|name| !names.contains(name))
        .map(|name| (*name).to_owned())
        .collect()
}

#[test]
fn every_list_of_the_table_leaves_out_what_it_names() {
    for (table, gone) in [
        ("", &[][..]),
        ("ignore = [\"src/old/**\"]\n", &["src/old/cart.ts"]),
        ("ignore_files = [\"src/old/**\"]\n", &["src/old/cart.ts"]),
        (
            "entry = [\"src/index.ts\", \"src/old/*.ts\"]\n",
            &["src/old/cart.ts"],
        ),
        ("project = [\"src/*.ts\"]\n", &["src/old/cart.ts"]),
        ("ignore_dependencies = [\"left-*\"]\n", &["left-pad"]),
        ("ignore_used_in_file = true\n", &["item", "tax"]),
        ("ignore_used_in_file = [\"function\"]\n", &[]),
        (
            "exclude = [\"exports\", \"types\"]\n",
            &["Item", "item", "tax"],
        ),
        (
            "include = [\"files\", \"dependencies\"]\n",
            &["Item", "item", "tax"],
        ),
        ("rules = { types = \"off\" }\n", &["Item"]),
        (
            "ignore_issues = { \"src/pr*.ts\" = [\"exports\"] }\n",
            &["item", "tax"],
        ),
    ] {
        let table = format!("[deadcode]\n{table}");
        let shop = Project::new(&[("rasp.toml", &table)]);
        assert_eq!(shop.found(""), (without(gone), Vec::new()), "{table}");
    }
}

#[test]
fn the_table_wins_and_the_other_files_are_named_once() {
    let shop = Project::new(&[
        ("knip.json", "{\"ignore\":[\"src/old/**\"]}\n"),
        (".depcheckrc.json", "{\"ignores\":[\"left-pad\"]}\n"),
    ]);
    assert_eq!(shop.found("").0, without(&["src/old/cart.ts"]));
    shop.write("rasp.toml", "[files]\nexclude = [\"dist/**\"]\n");
    assert_eq!(shop.found("").0, without(&["src/old/cart.ts"]));
    shop.write("rasp.toml", "[deadcode]\nexclude = [\"types\"]\n");
    assert_eq!(
        shop.found(""),
        (
            without(&["Item"]),
            vec![
                "knip.json is no longer read, because rasp.toml has a [deadcode] table".to_owned(),
                ".depcheckrc.json is no longer read, because rasp.toml has a [deadcode] table"
                    .to_owned(),
            ]
        )
    );
    let (_, out, _) = shop.run("", &["deadcode", "--config", "knip.json"]);
    assert!(!out.contains("cart.ts"), "{out}");
}

const WORKSPACES: &[(&str, &str)] = &[
    (
        "package.json",
        "{\"name\":\"shop\",\"private\":true,\"main\":\"src/index.ts\",\"workspaces\":[\"packages/*\"]}\n",
    ),
    (
        "packages/cart/package.json",
        "{\"name\":\"cart\",\"main\":\"index.ts\",\"dependencies\":{\"right-pad\":\"1.0.0\"}}\n",
    ),
    ("packages/cart/index.ts", "console.log(1);\n"),
    ("packages/cart/spare.ts", "console.log(2);\n"),
];

#[test]
fn a_workspace_has_a_table_of_its_own() {
    let shop = Project::new(WORKSPACES);
    let names = shop.found("").0;
    assert!(names.contains(&"right-pad".to_owned()), "{names:?}");
    assert!(
        names.contains(&"packages/cart/spare.ts".to_owned()),
        "{names:?}"
    );
    shop.write(
        "rasp.toml",
        "[deadcode.workspaces.\"packages/*\"]\nentry = [\"*.ts\"]\nignore_dependencies = [\"right-pad\"]\n",
    );
    let names = shop.found("").0;
    assert!(!names.contains(&"right-pad".to_owned()), "{names:?}");
    assert!(
        !names.contains(&"packages/cart/spare.ts".to_owned()),
        "{names:?}"
    );
    shop.write("packages/cart/rasp.toml", "[deadcode]\n");
    assert_eq!(
        shop.found("").1,
        [
            "the [deadcode] table in packages/cart/rasp.toml is not read, because the project starts further up; put its settings under [deadcode.workspaces.\"packages/cart\"] there"
        ]
    );
}

#[test]
fn a_project_in_a_folder_follows_the_table_above_it() {
    let shop = Project::new(&[
        ("rasp.toml", "[deadcode]\nignore = [\"web/spare.ts\"]\n"),
        (
            "web/package.json",
            "{\"name\":\"web\",\"main\":\"index.ts\"}\n",
        ),
        ("web/index.ts", "console.log(1);\n"),
        ("web/spare.ts", "console.log(2);\n"),
        ("web/more.ts", "console.log(3);\n"),
    ]);
    std::fs::remove_file(shop.root.join("package.json")).unwrap();
    assert_eq!(shop.found("web"), (vec!["more.ts".to_owned()], Vec::new()));
    shop.write("web/knip.json", "{\"ignore\":[\"more.ts\"]}\n");
    assert_eq!(shop.found("web"), (vec!["spare.ts".to_owned()], Vec::new()));
    shop.write(
        "rasp.toml",
        "[deadcode.workspaces.web]\nignore = [\"spare.ts\"]\n",
    );
    let (names, warnings) = shop.found("web");
    assert_eq!(names, ["more.ts"]);
    assert_eq!(
        warnings,
        ["knip.json is no longer read, because rasp.toml has a [deadcode] table"]
    );
}

#[test]
fn a_glob_with_a_wildcard_reaches_a_project_further_down() {
    let shop = Project::new(&[
        (
            "packages/web/package.json",
            "{\"name\":\"web\",\"main\":\"index.ts\"}\n",
        ),
        ("packages/web/index.ts", "console.log(1);\n"),
        ("packages/web/made/spare.ts", "console.log(2);\n"),
    ]);
    std::fs::remove_file(shop.root.join("package.json")).unwrap();
    for (table, left) in [
        ("ignore = [\"packages/*/made/**\"]", &[][..]),
        ("ignore_files = [\"packages/w*/made/*.ts\"]", &[]),
        ("ignore = [\"packages/**\"]", &[]),
        ("entry = [\"packages/*/{index,made/spare}.ts\"]", &[]),
        (
            "ignore_issues = { \"packages/*/made/**\" = [\"files\"] }",
            &[],
        ),
        ("ignore = [\"**/web/made/**\"]", &[]),
        ("ignore = [\"packages/**/web/made/**\"]", &[]),
        ("ignore = [\"packages/**/made/**\"]", &[]),
        ("ignore = [\"**/api/made/**\"]", &["made/spare.ts"]),
        ("ignore = [\"packages/a*/made/**\"]", &["made/spare.ts"]),
    ] {
        shop.write("rasp.toml", &format!("[deadcode]\n{table}\n"));
        assert_eq!(shop.found("packages/web").0, left, "{table}");
    }
}

#[test]
fn globs_of_a_named_file_start_in_the_folder_of_that_file() {
    let shop = Project::new(&[
        (
            "packages/web/package.json",
            "{\"name\":\"web\",\"main\":\"index.ts\"}\n",
        ),
        ("packages/web/index.ts", "console.log(1);\n"),
        ("packages/web/made/spare.ts", "console.log(2);\n"),
        (
            "team.toml",
            "[deadcode]\nignore = [\"packages/web/made/**\"]\n",
        ),
    ]);
    std::fs::remove_file(shop.root.join("package.json")).unwrap();
    let (code, out, err) = shop.run("packages/web", &["deadcode", "--config", "../../team.toml"]);
    assert_eq!(code, Some(0), "{out}{err}");
    assert!(!out.contains("spare.ts"), "{out}{err}");
}

#[test]
fn a_workspace_with_two_wildcards_is_found_from_its_parent() {
    let shop = Project::new(&[
        (
            "packages/web/package.json",
            "{\"name\":\"web\",\"main\":\"index.ts\",\"workspaces\":[\"plugins/*\"]}\n",
        ),
        ("packages/web/index.ts", "console.log(1);\n"),
        (
            "packages/web/plugins/a/package.json",
            "{\"name\":\"a\",\"main\":\"index.ts\"}\n",
        ),
        ("packages/web/plugins/a/index.ts", "console.log(1);\n"),
        ("packages/web/plugins/a/spare.ts", "console.log(2);\n"),
        (
            "rasp.toml",
            "[deadcode.workspaces.\"packages/*/plugins/*\"]\nignore = [\"spare.ts\"]\n",
        ),
    ]);
    std::fs::remove_file(shop.root.join("package.json")).unwrap();
    assert_eq!(shop.found("packages/web").0, Vec::<String>::new());
}

#[test]
fn a_mistake_in_the_table_is_named() {
    for (table, error) in [
        ("[deadcode]\nentryy = []\n", "unknown field `entryy`"),
        (
            "[deadcode.plugins]\nvitst = false\n",
            "unknown plugin `vitst` in [deadcode.plugins] (did you mean `vitest`?)",
        ),
        (
            "[deadcode.rules]\nexport = \"off\"\n",
            "unknown variant `export`",
        ),
        (
            "[deadcode.workspaces.\".\"]\nentry = [\"a.ts\"]\n",
            "put its settings directly under [deadcode]",
        ),
        (
            "[deadcode]\nignore_used_in_file = 1\n",
            "expected true, false or a list of export kinds",
        ),
    ] {
        let shop = Project::new(&[("rasp.toml", table)]);
        for command in [&["deadcode"][..], &["check"]] {
            let (code, _, err) = shop.run("", command);
            assert_eq!(code, Some(2), "{command:?} {table}: {err}");
            assert!(err.contains(error), "{command:?} {table}: {err}");
        }
    }
}

fn migrated(shop: &Project, args: &[&str]) -> String {
    let status = Command::new("git")
        .args(["init", "-q"])
        .current_dir(&shop.root)
        .status()
        .unwrap();
    assert!(status.success());
    let (code, out, err) = shop.run("", &[&["config", "migrate"][..], args].concat());
    assert_eq!(code, Some(0), "{out}{err}");
    format!("{out}{err}")
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap()
}

#[test]
fn knip_settings_move_into_rasp_toml_and_find_the_same() {
    let shop = Project::new(&[
        (
            "knip.json",
            "{\"$schema\":\"https://unpkg.com/knip@6/schema.json\",\"entry\":\"src/index.ts\",\"ignoreFiles\":[\"src/old/**\"],\"ignoreExportsUsedInFile\":{\"interface\":true},\"rules\":{\"dependencies\":\"warn\"},\"vitest\":false,\"workspaces\":{\".\":{\"ignoreDependencies\":[\"left-pad\"]}}}\n",
        ),
        ("rasp.toml", "[files]\nexclude = [\"dist/**\"]\n"),
    ]);
    let before = shop.found("");
    let out = migrated(&shop, &["--remove-sources"]);
    assert!(
        out.contains("`rasp deadcode` finds the same before and after [deadcode]"),
        "{out}"
    );
    assert!(out.contains("removed knip.json"), "{out}");
    assert!(!shop.root.join("knip.json").exists());
    assert_eq!(shop.found(""), before);
    assert_eq!(
        read(&shop.root.join("rasp.toml")),
        "[files]\nexclude = [\"dist/**\"]\n\n[deadcode]\nentry = [\"src/index.ts\"]\nignore_dependencies = [\"left-pad\"]\nignore_files = [\"src/old/**\"]\nignore_used_in_file = [\"interface\"]\n\n[deadcode.plugins]\nvitest = false\n\n[deadcode.rules]\ndependencies = \"warn\"\n"
    );
}

#[test]
fn an_old_config_stays_when_something_in_it_has_no_place() {
    let shop = Project::new(&[(
        "knip.json",
        "{\"ignore\":[\"src/old/**\"],\"tags\":[\"-internal\"]}\n",
    )]);
    let out = migrated(&shop, &["--remove-sources"]);
    assert!(
        out.contains("not imported tags: rasp has no setting for it"),
        "{out}"
    );
    assert!(
        out.contains("kept knip.json: 1 setting not imported"),
        "{out}"
    );
    assert!(shop.root.join("knip.json").exists());
    let again = migrated(&shop, &[]);
    assert!(!again.contains("with other settings"), "{again}");
}

#[test]
fn a_table_with_other_settings_is_never_replaced() {
    let table = "[deadcode]\nignore = [\"src/new/**\"]\n";
    let shop = Project::new(&[
        ("knip.json", "{\"ignore\":[\"src/old/**\"]}\n"),
        ("rasp.toml", table),
    ]);
    let out = migrated(&shop, &["--remove-sources"]);
    assert!(
        out.contains("rasp.toml already has a [deadcode] table with other settings"),
        "{out}"
    );
    assert!(shop.root.join("knip.json").exists());
    assert_eq!(read(&shop.root.join("rasp.toml")), table);
}

#[test]
fn a_second_run_can_delete_what_the_first_one_imported() {
    let shop = Project::new(&[(
        "package.json",
        "{\n  \"name\": \"shop\",\n  \"main\": \"src/index.ts\",\n  \"knip\": { \"ignore\": [\"src/old/**\"] }\n}\n",
    )]);
    let out = migrated(&shop, &["--dry-run"]);
    assert!(out.contains("+[deadcode]"), "{out}");
    assert!(!shop.root.join("rasp.toml").exists());
    let out = migrated(&shop, &[]);
    assert!(out.contains("rerun with --remove-sources"), "{out}");
    assert!(read(&shop.root.join("package.json")).contains("knip"));
    drop(migrated(&shop, &["--remove-sources"]));
    assert!(!read(&shop.root.join("package.json")).contains("knip"));
    assert_eq!(
        read(&shop.root.join("rasp.toml")),
        "[deadcode]\nignore = [\"src/old/**\"]\n"
    );
}
