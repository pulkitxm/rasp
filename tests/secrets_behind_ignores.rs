#[path = "support/project.rs"]
mod project;

use project::{Project, git};

const NOTHING: [&str; 0] = [];
const CONFIG: &str = "[rules]\ntrailing-whitespace = \"error\"\n";

fn key() -> String {
    let body: String = ('A'..='Z').step_by(3).chain('a'..='z').collect();
    let body = body.repeat(2);
    format!("-----BEGIN PRIVATE KEY-----\n{body}\n{body}\n-----END PRIVATE KEY-----\n")
}

fn with_ignored_keys(config: &str) -> Project {
    let project = Project::new(config);
    project.write(".gitignore", "*.pem\nprivate/\n");
    project.write("src/a.ts", "export const a = 1;\n");
    for name in ["kept.pem", "src/below.pem", "private/deep/inside.txt"] {
        project.write(name, &key());
        drop(project.git(&["add", "-f", name]));
    }
    project.write("local.pem", &key());
    project.write("private/local.txt", &key());
    project
}

fn found(project: &Project, args: &[&str]) -> Vec<String> {
    let mut command = vec!["check", "--format", "compact"];
    command.extend(args);
    let (_, said) = project.rasp(&command);
    let mut found: Vec<String> = said
        .lines()
        .filter(|line| line.contains("[secrets]"))
        .filter_map(|line| Some(line.split_once(':')?.0.replace('\\', "/")))
        .collect();
    found.sort();
    found
}

const TRACKED: [&str; 3] = ["kept.pem", "private/deep/inside.txt", "src/below.pem"];

#[test]
fn a_tracked_key_is_found_behind_an_ignore_file_and_an_untracked_one_is_not() {
    let project = with_ignored_keys(CONFIG);
    assert_eq!(found(&project, &[]), TRACKED);
    assert_eq!(found(&project, &[]), TRACKED);
    assert_eq!(found(&project, &["--rule", "secrets"]), TRACKED);
    drop(project.git(&["rm", "-q", "--cached", "kept.pem"]));
    assert_eq!(found(&project, &[]), TRACKED[1..]);
    drop(project.git(&["update-index", "--split-index"]));
    assert_eq!(found(&project, &[]), TRACKED[1..]);
}

#[test]
fn only_secrets_reads_what_an_ignore_file_leaves_out() {
    let project = with_ignored_keys(CONFIG);
    project.write("private/spaces.ts", "const a = 1;   \n");
    drop(project.git(&["add", "-f", "private/spaces.ts"]));
    let (_, said) = project.rasp(&["check", "--format", "compact"]);
    assert!(said.contains("[secrets]"), "{said}");
    assert!(!said.contains("trailing-whitespace"), "{said}");
    let said = project.passes(&["check", "--rule", "trailing-whitespace"]);
    assert!(!said.contains("private"), "{said}");
}

#[test]
fn what_the_project_leaves_out_itself_stays_out() {
    let excluded = with_ignored_keys("[files]\nexclude = [\"private/**\", \"src/below.pem\"]\n");
    assert_eq!(found(&excluded, &[]), ["kept.pem"]);

    let listed = with_ignored_keys(CONFIG);
    listed.write(".raspignore", "kept.pem\nprivate/deep\n");
    assert_eq!(found(&listed, &[]), ["src/below.pem"]);

    let off = with_ignored_keys("[rules]\nsecrets = \"off\"\n");
    assert_eq!(found(&off, &[]), NOTHING);

    let partly = with_ignored_keys(
        "[[overrides]]\nfiles = [\"private/**\"]\n\n[overrides.rules]\nsecrets = \"off\"\n",
    );
    assert_eq!(found(&partly, &[]), ["kept.pem", "src/below.pem"]);
}

#[test]
fn strict_reads_what_git_tracks_behind_an_ignore_file_unless_the_project_excludes_it() {
    let project = with_ignored_keys("preset = \"strict\"\n");
    assert_eq!(found(&project, &[]), TRACKED);
    let said = project.fails(&["check", "--format", "compact"], 1);
    assert!(
        !said.contains("local.pem") && !said.contains("local.txt"),
        "{said}"
    );

    project.write(
        "rasp.toml",
        "preset = \"strict\"\n\n[files]\nexclude = [\"private/**\", \"kept.pem\"]\n",
    );
    assert_eq!(found(&project, &[]), TRACKED[2..]);
    project.write(
        "rasp.toml",
        "preset = \"strict\"\n\n[files]\nexclude = [\"private/**\", \"*.pem\", \"src/*.pem\"]\n",
    );
    assert_eq!(found(&project, &[]), NOTHING);
}

#[test]
fn a_tracked_key_in_an_output_folder_is_found_and_one_of_a_foreign_package_is_not() {
    let project = Project::new(CONFIG);
    let kept = [
        ".next/server/page.js",
        "dist/index.js",
        "packages/web/dist/app/main.js",
        "packages/web/storybook-static/page.js",
    ];
    for name in kept {
        project.write(name, &format!("const a = `{}`;   \n", key()));
    }
    for name in [
        "node_modules/acme/key.pem",
        "dist/node_modules/acme/key.pem",
        "dist/vendor/acme/key.pem",
        "bower_components/acme/key.pem",
        ".venv/lib/key.pem",
    ] {
        project.write(name, &key());
    }
    drop(project.git(&["add", "-A", "-f"]));
    project.write("dist/local.js", &key());
    assert_eq!(found(&project, &[]), kept);
    assert_eq!(found(&project, &[]), kept);
    assert_eq!(found(&project, &["packages"]), kept[2..]);
    assert_eq!(found(&project, &["--staged"]), kept);
    project.write("dist/index.js.map", "{}\n");
    drop(project.git(&["add", "-A", "-f", "dist/index.js.map"]));
    let (_, said) = project.rasp(&["check"]);
    assert!(!said.contains("trailing-whitespace"), "{said}");
    assert!(!said.contains("Skipped"), "{said}");

    project.write(".gitignore", "dist/\n");
    assert_eq!(found(&project, &[]), kept);
    project.write(".raspignore", "/dist/\n.next/\n");
    assert_eq!(found(&project, &[]), kept[2..]);
    project.write("rasp.toml", "[files]\nexclude = [\"**/dist/**\"]\n");
    assert_eq!(found(&project, &[]), kept[3..]);
}

#[test]
fn a_key_in_a_minified_file_or_a_source_map_is_found_and_nothing_else_there() {
    let project = Project::new(CONFIG);
    let body = key().replace('\n', "\\n");
    let kept = ["dist/app.js.map", "dist/app.min.js", "public/shop.min.js"];
    for name in kept {
        project.write(name, &format!("{{\"text\":\"{body}\"}}   \n"));
    }
    project.write("public/a.snap", &key());
    drop(project.git(&["add", "-A", "-f"]));
    assert_eq!(found(&project, &[]), kept);
    assert_eq!(found(&project, &["--rule", "secrets"]), kept);
    let (_, said) = project.rasp(&["check"]);
    assert!(!said.contains("trailing-whitespace"), "{said}");
    assert!(
        said.contains("Skipped 2 files: 1 generated, 1 minified"),
        "{said}"
    );
    project.write("rasp.toml", "[rules]\nsecrets = \"off\"\n");
    assert_eq!(found(&project, &[]), NOTHING);
}

#[test]
fn a_folder_or_a_file_by_name_is_looked_at_alone() {
    let project = with_ignored_keys(CONFIG);
    assert_eq!(found(&project, &["src"]), ["src/below.pem"]);
    assert_eq!(found(&project, &["kept.pem"]), ["kept.pem"]);
    assert_eq!(found(&project, &["local.pem"]), ["local.pem"]);
    assert_eq!(found(&project, &["src/a.ts"]), NOTHING);
}

#[test]
fn a_run_below_the_top_of_the_repository_finds_them_too() {
    let project = with_ignored_keys(CONFIG);
    project.write("src/rasp.toml", CONFIG);
    let mut command = project.command(&["check", "--format", "compact"]);
    let (_, said) = project::told(
        &command
            .current_dir(project.root().join("src"))
            .output()
            .unwrap(),
    );
    assert!(said.contains("below.pem:1:1"), "{said}");
    assert!(!said.contains("kept.pem"), "{said}");
}

#[test]
fn staged_and_changed_files_are_found_behind_an_ignore_file() {
    let project = with_ignored_keys(CONFIG);
    assert_eq!(found(&project, &["--staged"]), TRACKED);
    drop(project.git(&["commit", "-q", "-m", "Keys"]));
    assert_eq!(found(&project, &["--staged"]), NOTHING);
    assert_eq!(found(&project, &["--changed"]), NOTHING);
    project.write("kept.pem", &format!("\n{}", key()));
    assert_eq!(found(&project, &["--changed"]), ["kept.pem"]);
    assert_eq!(found(&project, &["--staged"]), NOTHING);
    drop(project.git(&["add", "-f", "kept.pem"]));
    assert_eq!(found(&project, &["--staged"]), ["kept.pem"]);
}

#[test]
fn without_git_an_ignored_key_stays_unread() {
    let project = with_ignored_keys(CONFIG);
    std::fs::remove_dir_all(project.root().join(".git")).unwrap();
    assert_eq!(found(&project, &[]), NOTHING);
}

#[test]
fn a_submodule_is_asked_for_its_own_files() {
    let project = with_ignored_keys(CONFIG);
    let library = project.beside("library");
    std::fs::create_dir_all(&library).unwrap();
    std::fs::write(library.join(".gitignore"), "*.key\n").unwrap();
    std::fs::write(library.join("own.key"), key()).unwrap();
    for args in [
        vec!["init", "-q", "-b", "main"],
        vec!["config", "user.email", "dev@example.com"],
        vec!["config", "user.name", "Dev"],
        vec!["config", "commit.gpgsign", "false"],
        vec!["add", "-A", "-f"],
        vec!["commit", "-q", "-m", "Library"],
    ] {
        drop(git(&library, &args));
    }
    drop(project.git(&[
        "-c",
        "protocol.file.allow=always",
        "submodule",
        "add",
        "-q",
        "../library",
        "library",
    ]));
    std::fs::write(project.root().join("library/local.key"), key()).unwrap();
    let mut wanted = vec!["kept.pem", "library/own.key"];
    wanted.extend(&TRACKED[1..]);
    assert_eq!(found(&project, &[]), wanted);
}
