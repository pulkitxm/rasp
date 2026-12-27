use std::path::Path;
use std::process::Command;

struct Run {
    code: Option<i32>,
    found: Vec<String>,
    failed: Vec<String>,
    stderr: String,
}

const USERS: &str = "syntax = \"proto3\";\n\npackage a.v1;\n\nmessage User {\n  string name = 1;\n  int32 age = 2;\n}\n";
const SMALL_USERS: &str =
    "syntax = \"proto3\";\n\npackage a.v1;\n\nmessage User {\n  string name = 1;\n}\n";
const TEAMS: &str =
    "syntax = \"proto3\";\n\npackage a.v1;\n\nmessage Team {\n  string name = 1;\n}\n";
const TEAM_IS_GONE: &str = "a/v1/team.proto:1 buf/FILE_NO_DELETE";
const AGE_IS_GONE: &str = "a/v1/user.proto:5 buf/FIELD_NO_DELETE";

fn folder() -> tempfile::TempDir {
    let named = tempfile::Builder::new().prefix("api").tempdir();
    named.unwrap()
}

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let project = folder();
    for (name, text) in files {
        let path = project.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    project
}

fn git(root: &Path, args: &[&str]) {
    let output = Command::new("git")
        .args(["-c", "user.name=demo", "-c", "user.email=demo@example.com"])
        .args(["-c", "protocol.file.allow=always"])
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .current_dir(root)
        .env_remove("GIT_DIR")
        .env_remove("GIT_INDEX_FILE")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "git {args:?}: {stderr}");
}

fn commit(root: &Path) {
    git(root, &["add", "-A"]);
    git(
        root,
        &[
            "commit",
            "-q",
            "--no-verify",
            "--allow-empty",
            "-m",
            "state",
        ],
    );
}

fn committed(files: &[(&str, &str)]) -> tempfile::TempDir {
    let project = project(files);
    git(project.path(), &["init", "-q", "-b", "main"]);
    commit(project.path());
    project
}

fn against(name: &str) -> String {
    format!("[lint.protobuf]\nagainst = \"{name}\"\n")
}

fn lint(root: &Path, args: &[&str], settings: &[(&str, &Path)]) -> Run {
    let tools = folder();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--output-format", "json"])
        .args(args)
        .env("RASP_CACHE_DIR", tools.path().join("cache"))
        .env("RASP_OFFLINE", "1")
        .env("PATH", tools.path())
        .env_remove("RASP_TFLINT")
        .env_remove("RASP_BUF")
        .env_remove("RASP_TERRAFORM")
        .envs(settings.iter().copied())
        .current_dir(root)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    let report: serde_json::Value =
        serde_json::from_slice(&output.stdout).unwrap_or_else(|_| panic!("{stderr}"));
    let list = |key: &str, show: &dyn Fn(&serde_json::Value) -> String| -> Vec<String> {
        let mut shown: Vec<String> = report[key].as_array().unwrap().iter().map(show).collect();
        shown.sort();
        shown
    };
    Run {
        code: output.status.code(),
        found: list("diagnostics", &|found| {
            format!(
                "{}:{} {}",
                found["path"].as_str().unwrap(),
                found["line"],
                found["rule"].as_str().unwrap()
            )
        }),
        failed: list("failed", &|failed| {
            failed["message"].as_str().unwrap().to_owned()
        }),
        stderr,
    }
}

fn compare(root: &Path, args: &[&str]) -> Run {
    let path = std::env::var_os("PATH").unwrap();
    lint(root, args, &[("PATH", Path::new(&path))])
}

fn users_and_teams(settings: &str) -> tempfile::TempDir {
    committed(&[
        ("rasp.toml", settings),
        ("buf.yaml", "version: v2\n"),
        ("a/v1/user.proto", USERS),
        ("a/v1/team.proto", TEAMS),
    ])
}

#[cfg(unix)]
fn script(folder: &Path, text: &str) -> std::path::PathBuf {
    use std::os::unix::fs::PermissionsExt as _;
    let path = folder.join("tool");
    std::fs::write(&path, format!("#!/bin/sh\n{text}")).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

#[test]
fn changes_that_break_others_are_found_when_the_config_names_a_commit() {
    let project = users_and_teams("");
    let root = project.path();
    git(root, &["tag", "v1"]);
    std::fs::write(root.join("a/v1/user.proto"), SMALL_USERS).unwrap();
    std::fs::remove_file(root.join("a/v1/team.proto")).unwrap();
    let run = compare(root, &["."]);
    assert_eq!(run.code, Some(0), "{:?} {}", run.found, run.stderr);
    for name in ["HEAD", "main", "v1"] {
        std::fs::write(root.join("rasp.toml"), against(name)).unwrap();
        let run = compare(root, &["."]);
        assert_eq!(run.code, Some(1), "{}", run.stderr);
        assert_eq!(run.found, [TEAM_IS_GONE, AGE_IS_GONE], "{name}");
        assert!(run.failed.is_empty(), "{:?}", run.failed);
    }
    std::fs::write(
        root.join("rasp.toml"),
        against("v1") + "[rules]\n\"buf/FIELD_NO_DELETE\" = \"off\"\n",
    )
    .unwrap();
    assert_eq!(compare(root, &["."]).found, [TEAM_IS_GONE]);
}

#[test]
fn a_moved_branch_changes_the_answer_at_once() {
    let project = users_and_teams(&against("main"));
    let root = project.path();
    git(root, &["checkout", "-q", "-b", "feature"]);
    std::fs::write(root.join("a/v1/user.proto"), SMALL_USERS).unwrap();
    commit(root);
    let config = "[tasks.lint]\nstep = \"lint\"\n";
    std::fs::write(root.join("rasp.toml"), against("feature") + config).unwrap();
    let run = |expected: i32| {
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["run", "lint"])
            .env("RASP_OFFLINE", "1")
            .env_remove("RASP_BUF")
            .env_remove("GITHUB_ACTIONS")
            .current_dir(root)
            .output()
            .unwrap();
        let shown = String::from_utf8_lossy(&output.stdout).into_owned();
        assert_eq!(output.status.code(), Some(expected), "{shown}");
        shown
    };
    assert_eq!(compare(root, &["."]).code, Some(0));
    assert!(run(0).contains("1 passed"));
    assert!(run(0).contains("1 cached"));
    git(root, &["branch", "-q", "-f", "old", "main"]);
    git(root, &["checkout", "-q", "--detach"]);
    git(root, &["branch", "-q", "-f", "feature", "main"]);
    assert_eq!(compare(root, &["."]).found, [AGE_IS_GONE]);
    assert!(run(1).contains("FIELD_NO_DELETE"));
}

#[test]
fn a_comparison_that_cannot_be_made_fails_the_run() {
    let project = users_and_teams(&against("no-such-branch"));
    let root = project.path();
    let fails = |parts: &[&str]| {
        for args in [&["."][..], &["a/v1/user.proto"]] {
            let run = compare(root, args);
            assert_eq!(run.code, Some(2), "{}", run.stderr);
            let [failed] = &run.failed[..] else {
                panic!("{:?}", run.failed)
            };
            for part in parts {
                assert!(failed.contains(part), "{failed}");
            }
        }
    };
    fails(&["`no-such-branch` is not a commit in this repository"]);
    std::fs::write(root.join("rasp.toml"), against("--all")).unwrap();
    fails(&["`--all` is not a git revision"]);
    std::fs::write(root.join("rasp.toml"), against("")).unwrap();
    fails(&["`` is not a git revision"]);

    std::fs::write(root.join("rasp.toml"), against("HEAD")).unwrap();
    std::fs::write(
        root.join("a/v1/team.proto"),
        "syntax = \"proto3\";\nmessage {\n",
    )
    .unwrap();
    commit(root);
    std::fs::write(root.join("a/v1/team.proto"), TEAMS).unwrap();
    fails(&["`HEAD`", "the old files do not compile: a/v1/team.proto:2"]);
    std::fs::remove_dir_all(root.join("a")).unwrap();
    std::fs::remove_dir_all(root.join(".git")).unwrap();
    let run = compare(root, &["."]);
    assert_eq!(run.code, Some(2), "{}", run.stderr);
    assert!(run.failed[0].contains("not inside a git work tree"));
}

#[test]
fn a_branch_that_only_the_remote_has_is_named() {
    let project = users_and_teams(&against("main"));
    let clone = folder();
    git(project.path(), &["checkout", "-q", "-b", "feature"]);
    let from = project.path().to_str().unwrap();
    git(clone.path(), &["clone", "-q", from, "copy"]);
    let run = compare(&clone.path().join("copy"), &["."]);
    assert_eq!(run.code, Some(2), "{}", run.stderr);
    assert!(
        run.failed[0].contains("but `origin/main` is"),
        "{:?}",
        run.failed
    );
}

#[test]
fn a_commit_without_protobuf_files_breaks_nothing() {
    let project = committed(&[
        ("rasp.toml", &against("HEAD")),
        ("buf.yaml", "version: v2\n"),
    ]);
    let root = project.path();
    std::fs::create_dir_all(root.join("a/v1")).unwrap();
    std::fs::write(root.join("a/v1/user.proto"), USERS).unwrap();
    let run = compare(root, &["."]);
    assert_eq!(run.code, Some(0), "{:?} {}", run.failed, run.stderr);
}

#[test]
fn deleted_files_are_reported_when_no_file_is_left_or_chosen() {
    let project = users_and_teams(&against("HEAD"));
    let root = project.path();
    std::fs::remove_file(root.join("a/v1/team.proto")).unwrap();
    let run = compare(root, &["a/v1/user.proto"]);
    assert!(run.found.is_empty(), "{:?}", run.found);
    let note = "the first in a/v1/team.proto:1 (buf/FILE_NO_DELETE)";
    assert!(run.stderr.contains(note), "{}", run.stderr);
    assert_eq!(compare(root, &["."]).found, [TEAM_IS_GONE]);
    std::fs::remove_file(root.join("a/v1/user.proto")).unwrap();
    let both = [TEAM_IS_GONE, "a/v1/user.proto:1 buf/FILE_NO_DELETE"];
    assert_eq!(compare(root, &["."]).found, both);
    std::fs::remove_file(root.join("buf.yaml")).unwrap();
    assert_eq!(compare(root, &["."]).found, both);
}

#[test]
fn changes_in_files_that_were_not_chosen_are_named() {
    let project = users_and_teams(&against("HEAD"));
    let root = project.path();
    std::fs::write(root.join("a/v1/user.proto"), SMALL_USERS).unwrap();
    let run = compare(root, &["a/v1/team.proto"]);
    assert_eq!(run.code, Some(0), "{:?}", run.found);
    let note = "the first in a/v1/user.proto:5 (buf/FIELD_NO_DELETE)";
    assert!(run.stderr.contains(note), "{}", run.stderr);
}

#[test]
fn a_project_in_a_folder_of_the_repository_is_compared_with_that_folder() {
    let settings = against("HEAD");
    let project = committed(&[
        ("other/a/v1/user.proto", USERS),
        ("api folder/rasp.toml", &settings),
        (
            "api folder/buf.yaml",
            "version: v2\nlint:\n  except: [FILE_LOWER_SNAKE_CASE]\n",
        ),
        ("api folder/a/v1/\u{fc}ser one.proto", USERS),
    ]);
    std::fs::remove_dir_all(project.path().join("other")).unwrap();
    let root = project.path().join("api folder");
    assert_eq!(compare(&root, &["."]).code, Some(0));
    std::fs::write(root.join("a/v1/\u{fc}ser one.proto"), SMALL_USERS).unwrap();
    let run = compare(&root, &["."]);
    let found = "a/v1/\u{fc}ser one.proto:5 buf/FIELD_NO_DELETE";
    assert_eq!(run.found, [found], "{}", run.stderr);
}

#[test]
fn files_that_a_sparse_checkout_leaves_out_are_not_deleted() {
    let project = users_and_teams(&against("HEAD"));
    let root = project.path();
    let sparse = [
        "sparse-checkout",
        "set",
        "--no-cone",
        "/*",
        "!/a/v1/team.proto",
    ];
    git(root, &sparse);
    assert!(!root.join("a/v1/team.proto").exists());
    let run = compare(root, &["."]);
    assert_eq!(run.code, Some(0), "{:?}", run.found);
    let note = "1 file is left out of this checkout and not compared, the first is a/v1/team.proto";
    assert!(run.stderr.contains(note), "{}", run.stderr);
    std::fs::remove_file(root.join("a/v1/user.proto")).unwrap();
    let found = compare(root, &["."]).found;
    assert_eq!(found, ["a/v1/user.proto:1 buf/FILE_NO_DELETE"]);
}

#[test]
fn files_that_git_ignores_now_are_not_deleted() {
    let project = users_and_teams(&against("HEAD"));
    let root = project.path();
    std::fs::write(root.join(".gitignore"), "team.proto\n").unwrap();
    assert_eq!(compare(root, &["."]).code, Some(0));
    std::fs::remove_file(root.join("a/v1/team.proto")).unwrap();
    assert_eq!(compare(root, &["."]).code, Some(0));
    std::fs::rename(root.join(".gitignore"), root.join(".ignore")).unwrap();
    assert_eq!(compare(root, &["."]).code, Some(0));
    std::fs::remove_file(root.join(".ignore")).unwrap();
    assert_eq!(compare(root, &["."]).found, [TEAM_IS_GONE]);
}

#[test]
fn each_module_without_a_config_is_compared_by_its_own_folder() {
    let uses = "syntax = \"proto3\";\npackage c;\nimport \"c/base.proto\";\nmessage C {\n  Base base = 1;\n}\n";
    let base = "syntax = \"proto3\";\npackage c;\nmessage Base {}\n";
    let project = committed(&[
        ("rasp.toml", &against("HEAD")),
        ("one/c/c.proto", uses),
        ("one/c/base.proto", base),
    ]);
    let root = project.path();
    let run = compare(root, &["."]);
    let breaking = |run: &Run| {
        let found = run
            .found
            .iter()
            .filter(|found| found.contains("_NO_DELETE"));
        found.cloned().collect::<Vec<_>>()
    };
    assert!(
        breaking(&run).is_empty() && run.failed.is_empty(),
        "{:?}",
        run.failed
    );
    std::fs::remove_dir_all(root.join("one")).unwrap();
    let run = compare(root, &["."]);
    assert!(run.failed.is_empty(), "{:?}", run.failed);
    let gone = [
        "one/c/base.proto:1 buf/FILE_NO_DELETE",
        "one/c/c.proto:1 buf/FILE_NO_DELETE",
    ];
    assert_eq!(breaking(&run), gone);
}

#[cfg(unix)]
#[test]
fn links_and_submodules_are_read_at_the_commit() {
    let library = committed(&[("lib/v1/base.proto", USERS)]);
    let project = committed(&[
        ("rasp.toml", &against("HEAD")),
        (
            "buf.yaml",
            "version: v2\nmodules:\n  - path: proto\n  - path: third\n",
        ),
        ("shared/team.proto", TEAMS),
        ("proto/a/v1/user.proto", USERS),
    ]);
    let root = project.path();
    std::os::unix::fs::symlink(
        "../../../shared/team.proto",
        root.join("proto/a/v1/team.proto"),
    )
    .unwrap();
    let from = library.path().to_str().unwrap();
    git(root, &["submodule", "--quiet", "add", from, "third"]);
    commit(root);
    let run = compare(root, &["proto", "third"]);
    assert!(run.failed.is_empty(), "{:?} {}", run.failed, run.stderr);
    std::fs::write(root.join("third/lib/v1/base.proto"), SMALL_USERS).unwrap();
    std::fs::write(
        root.join("shared/team.proto"),
        TEAMS.replace("string name", "bytes name"),
    )
    .unwrap();
    let run = compare(root, &["proto", "third"]);
    assert!(run.failed.is_empty(), "{:?}", run.failed);
    let found = |line: &str| run.found.iter().any(|found| found == line);
    assert!(
        found("third/lib/v1/base.proto:5 buf/FIELD_NO_DELETE"),
        "{:?}",
        run.found
    );
    assert!(
        run.stderr.contains("team.proto:6 (buf/FIELD_SAME_TYPE)")
            || run
                .found
                .iter()
                .any(|found| found.contains("team.proto:6 buf/FIELD_SAME_TYPE")),
        "{:?} {}",
        run.found,
        run.stderr
    );
    std::fs::remove_dir_all(root.join("third/.git")).unwrap_or_else(|_| {
        std::fs::remove_file(root.join("third/.git")).unwrap();
    });
    let run = compare(root, &["proto", "third"]);
    assert!(run.stderr.contains("the submodule third"), "{}", run.stderr);
}

#[test]
fn only_chosen_deleted_files_are_errors() {
    let project = users_and_teams(&against("HEAD~1"));
    let root = project.path();
    std::fs::write(root.join("notes.txt"), "one\n").unwrap();
    commit(root);
    std::fs::remove_file(root.join("a/v1/team.proto")).unwrap();
    std::fs::write(root.join("notes.txt"), "two\n").unwrap();
    git(root, &["add", "notes.txt"]);
    let run = compare(root, &["--staged"]);
    assert_eq!(run.code, Some(0), "{:?} {:?}", run.found, run.failed);
    assert_eq!(compare(root, &["--changed"]).found, [TEAM_IS_GONE]);
    git(root, &["add", "-A"]);
    assert_eq!(compare(root, &["--staged"]).found, [TEAM_IS_GONE]);
    commit(root);
    std::fs::write(root.join("notes.txt"), "three\n").unwrap();
    let run = compare(root, &["--changed", "HEAD"]);
    assert_eq!(run.code, Some(0), "{:?} {:?}", run.found, run.failed);
    std::fs::write(root.join("rasp.toml"), against("HEAD~2")).unwrap();
    let run = compare(root, &["--changed", "HEAD~1"]);
    assert_eq!(run.found, [TEAM_IS_GONE], "{}", run.stderr);
}

#[test]
fn a_folder_that_the_commit_does_not_have_is_named() {
    let project = committed(&[
        ("old/rasp.toml", &against("HEAD")),
        ("old/a/v1/user.proto", USERS),
    ]);
    let root = project.path();
    git(root, &["mv", "old", "new"]);
    std::fs::write(root.join("new/a/v1/user.proto"), SMALL_USERS).unwrap();
    let run = compare(&root.join("new"), &["."]);
    let note = "`HEAD` has no .proto files in this folder, so no change is reported";
    assert!(run.stderr.contains(note), "{}", run.stderr);
}

#[test]
fn a_checkout_without_any_protobuf_file_is_named() {
    let project = users_and_teams(&against("HEAD"));
    let root = project.path();
    git(
        root,
        &["sparse-checkout", "set", "--no-cone", "/*", "!*.proto"],
    );
    assert!(!root.join("a/v1/team.proto").exists());
    let run = compare(root, &["."]);
    assert_eq!(run.code, Some(0), "{:?}", run.found);
    let note = "2 files are left out of this checkout and not compared";
    assert!(run.stderr.contains(note), "{}", run.stderr);
}

#[cfg(unix)]
#[test]
fn strange_folder_names_are_compared() {
    for name in [":(top)x", "a[b]", "p*", "a \"b\"\nc"] {
        let project = committed(&[
            (&*format!("{name}/rasp.toml"), &against("HEAD")),
            (&format!("{name}/a/v1/user.proto"), USERS),
        ]);
        let root = project.path().join(name);
        std::fs::write(root.join("a/v1/user.proto"), SMALL_USERS).unwrap();
        let run = compare(&root, &["."]);
        assert_eq!(run.found, [AGE_IS_GONE], "{name} {}", run.stderr);
    }
}

#[cfg(unix)]
#[test]
fn files_behind_new_links_are_named_or_read() {
    use std::os::unix::fs::symlink;
    let project = users_and_teams(&against("HEAD"));
    let root = project.path();
    let outside = folder();
    std::fs::rename(root.join("a/v1"), outside.path().join("v1")).unwrap();
    symlink(outside.path().join("v1"), root.join("a/v1")).unwrap();
    std::fs::write(outside.path().join("v1/user.proto"), SMALL_USERS).unwrap();
    let run = compare(root, &["."]);
    let note = "2 files are behind a link now and not compared at the old path, the first is a/v1/team.proto";
    assert!(run.stderr.contains(note), "{}", run.stderr);

    let project = users_and_teams(&against("HEAD"));
    let root = project.path();
    let file = root.join("a/v1/user.proto");
    std::fs::rename(&file, root.join("a/v1/user.txt")).unwrap();
    symlink("user.txt", &file).unwrap();
    let run = compare(root, &["."]);
    assert_eq!(run.code, Some(0), "{:?} {:?}", run.found, run.failed);
    commit(root);
    let run = compare(root, &["."]);
    let note = "a/v1/user.proto was a link at `HEAD` and led to no .proto file";
    assert!(run.stderr.contains(note), "{}", run.stderr);
}

#[cfg(unix)]
#[test]
fn programs_that_a_repository_names_do_not_run() {
    let project = users_and_teams(&against("HEAD"));
    let root = project.path();
    let mark = root.join("ran");
    let tool = script(root, &format!("touch '{}'\nexit 1\n", mark.display()));
    let tool = tool.to_str().unwrap();
    for name in [
        "core.fsmonitor",
        "core.sshCommand",
        "remote.origin.uploadpack",
        "core.gitProxy",
    ] {
        git(root, &["config", name, tool]);
    }
    std::fs::remove_file(root.join("a/v1/team.proto")).unwrap();
    assert_eq!(compare(root, &["."]).found, [TEAM_IS_GONE]);
    assert!(!mark.exists());

    git(root, &["config", "remote.origin.url", "file:///nowhere"]);
    git(root, &["config", "remote.origin.promisor", "true"]);
    git(
        root,
        &["config", "remote.origin.partialclonefilter", "blob:none"],
    );
    git(root, &["config", "core.repositoryformatversion", "1"]);
    let id = Command::new("git")
        .args(["rev-parse", "HEAD:a/v1/user.proto"])
        .current_dir(root)
        .output()
        .unwrap();
    let id = String::from_utf8(id.stdout).unwrap();
    let (folder, name) = id.trim().split_at(2);
    std::fs::remove_file(root.join(".git/objects").join(folder).join(name)).unwrap();
    let run = compare(root, &["."]);
    assert_eq!(run.code, Some(2), "{:?}", run.found);
    let failed = run.failed.join("\n");
    assert!(
        failed.contains("git fetch --refetch --no-filter"),
        "{failed}"
    );
    assert!(!mark.exists());
}

#[test]
fn a_program_that_git_cannot_be_kept_from_stops_the_comparison() {
    let project = users_and_teams(&against("main"));
    let found = compare(project.path(), &[]);
    assert_eq!(found.code, Some(0), "{}", found.stderr);
    let config = project.path().join(".git/config");
    let text = std::fs::read_to_string(&config).unwrap();
    std::fs::write(
        &config,
        format!("{text}[filter \"a=b\"]\n\tclean = touch made\n"),
    )
    .unwrap();
    let found = compare(project.path(), &[]);
    assert_eq!(found.code, Some(2), "{}", found.stderr);
    assert!(
        found
            .failed
            .iter()
            .any(|reason| reason.contains("`filter.a=b.clean`, which rasp cannot turn off")),
        "{:?}",
        found.failed
    );
}

#[test]
fn a_bare_repository_inside_a_repository_is_not_trusted() {
    let project = folder();
    git(project.path(), &["init", "-q", "--bare", "inner"]);
    let root = project.path().join("inner");
    let config = "[core]\n\trepositoryformatversion = 0\n\tbare = false\n\tworktree = .\n";
    std::fs::write(root.join("config"), config).unwrap();
    std::fs::write(root.join("rasp.toml"), against("HEAD")).unwrap();
    std::fs::write(root.join("a.proto"), USERS).unwrap();
    let run = compare(&root, &["."]);
    assert_eq!(run.code, Some(2), "{:?} {}", run.found, run.stderr);
    assert_ne!(run.failed, [""; 0]);
}

#[test]
fn folders_outside_of_the_current_one_are_projects_of_their_own() {
    let message = |package: &str| {
        format!("syntax = \"proto3\";\npackage {package};\nmessage M {{\n  string a = 1;\n}}\n")
    };
    let project = project(&[
        ("here/rasp.toml", "[lint.protobuf]\nagainst = \"HEAD\"\n"),
        ("x/rasp.toml", &against("HEAD")),
        ("y/rasp.toml", &against("HEAD")),
        ("x/a/v1/a.proto", &message("a.v1")),
        ("x/a/v1/b.proto", &message("a.v1").replace('M', "N")),
        ("y/a/v1/a.proto", &message("a.v1")),
    ]);
    let here = project.path().join("here");
    let missing = compare(&here, &["../x", "../y"]);
    assert_eq!(missing.failed.len(), 2, "{:?}", missing.failed);
    for name in ["x", "y"] {
        let root = project.path().join(name);
        git(&root, &["init", "-q", "-b", "main", "."]);
        commit(&root);
    }
    let run = compare(&here, &["../x", "../y"]);
    assert_eq!((run.found, run.failed), (Vec::new(), Vec::new()));
    std::fs::remove_file(project.path().join("x/a/v1/b.proto")).unwrap();
    let run = compare(&here, &["../x", "../y"]);
    assert_eq!(run.found.len(), 1, "{:?}", run.found);
    assert!(run.found[0].ends_with("x/a/v1/b.proto:1 buf/FILE_NO_DELETE"));
    std::fs::remove_file(project.path().join("x/a/v1/a.proto")).unwrap();
    let run = compare(&here, &["../x"]);
    assert_eq!(run.found.len(), 2, "{:?}", run.found);
}

#[test]
fn a_file_whose_name_is_a_folder_now_is_deleted() {
    let text = "syntax = \"proto3\";\npackage a.v1;\nmessage M {}\n";
    let project = committed(&[
        ("rasp.toml", "[lint.protobuf]\nagainst = \"HEAD\"\n"),
        ("a/v1/a.proto", text),
        ("a/v1/b.proto", &text.replace('M', "N")),
    ]);
    let file = project.path().join("a/v1/b.proto");
    std::fs::remove_file(&file).unwrap();
    std::fs::create_dir_all(&file).unwrap();
    let run = compare(project.path(), &["."]);
    assert_eq!(run.found, ["a/v1/b.proto:1 buf/FILE_NO_DELETE"]);
}

#[test]
fn a_selection_of_deleted_files_needs_the_commit() {
    let project = committed(&[
        ("rasp.toml", &against("nope")),
        ("package.json", r#"{"name": "all", "workspaces": ["pk/*"]}"#),
        ("pk/a/package.json", r#"{"name": "a"}"#),
        ("pk/a/a/v1/user.proto", USERS),
        ("pk/a/a/v1/team.proto", TEAMS),
    ]);
    git(project.path(), &["rm", "-q", "pk/a/a/v1/team.proto"]);
    for args in [
        &["--staged"][..],
        &["--changed", "HEAD"],
        &["--affected", "HEAD"],
    ] {
        let run = compare(project.path(), args);
        assert_eq!(run.code, Some(2), "{args:?}: {}", run.stderr);
        assert!(
            run.failed[0].contains("`nope` is not a commit"),
            "{:?}",
            run.failed
        );
    }
    std::fs::write(project.path().join("rasp.toml"), against("HEAD")).unwrap();
    for args in [&["--staged"][..], &["--affected", "HEAD"]] {
        let run = compare(project.path(), args);
        let gone = "pk/a/a/v1/team.proto:1 buf/FILE_NO_DELETE";
        assert!(
            run.found.iter().any(|found| found == gone),
            "{:?}",
            run.found
        );
    }
}

#[test]
fn a_hook_of_one_repository_does_not_change_what_another_one_is_compared_with() {
    let user = |name: &str| format!("syntax = \"proto3\";\npackage b.v1;\nmessage {name} {{}}\n");
    let project = project(&[
        ("here/rasp.toml", &against("HEAD")),
        ("here/a/v1/a.proto", &user("A").replace("b.v1", "a.v1")),
        ("x/rasp.toml", &against("HEAD")),
        ("x/b/v1/b.proto", &user("B")),
        ("x/b/v1/c.proto", &user("C")),
    ]);
    let (here, other) = (project.path().join("here"), project.path().join("x"));
    for root in [&here, &other] {
        git(root, &["init", "-q", "-b", "main", "."]);
        commit(root);
    }
    std::fs::remove_file(other.join("b/v1/c.proto")).unwrap();
    let path = std::env::var_os("PATH").unwrap();
    let settings: [(&str, &Path); 4] = [
        ("PATH", Path::new(&path)),
        ("GIT_DIR", &here.join(".git")),
        ("GIT_WORK_TREE", &here),
        ("GIT_INDEX_FILE", &here.join(".git/index")),
    ];
    for count in [1, 2, 4] {
        let run = lint(&here, &["../x"], &settings[..count]);
        assert_eq!(run.failed, Vec::<String>::new(), "{count}");
        assert_eq!(run.found.len(), 1, "{count}: {:?}", run.found);
        assert!(run.found[0].ends_with("x/b/v1/c.proto:1 buf/FILE_NO_DELETE"));
    }
}

#[test]
fn a_folder_can_hold_the_older_version() {
    let project = users_and_teams("");
    let root = project.path();
    let settings = "version: v2\nmodules:\n  - path: .\n    excludes: [before]\n";
    let write = |name: &str, text: &str| {
        let path = root.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write("buf.yaml", settings);
    write("before/buf.yaml", "version: v2\n");
    write("before/a/v1/user.proto", USERS);
    write("before/a/v1/team.proto", TEAMS);
    write("a/v1/user.proto", SMALL_USERS);
    std::fs::remove_file(root.join("a/v1/team.proto")).unwrap();
    let whole = root.join("before");
    write(".ignore", "before\n");
    write("rasp.toml", "");
    assert_eq!(compare(root, &["."]).code, Some(0));
    for name in ["./before", whole.to_str().unwrap()] {
        let settings = format!("[lint.protobuf]\nagainst = {name:?}\n");
        write("rasp.toml", &settings);
        let run = compare(root, &["."]);
        assert_eq!(
            run.found,
            [TEAM_IS_GONE, AGE_IS_GONE],
            "{name} {}",
            run.stderr
        );
        assert_eq!(run.code, Some(1), "{:?}", run.failed);
    }
    write("rasp.toml", &against("./nowhere"));
    let run = compare(root, &["."]);
    assert_eq!(run.code, Some(2), "{:?}", run.found);
    assert!(
        run.failed[0].contains("there is no such folder"),
        "{:?}",
        run.failed
    );
}

#[test]
fn a_nested_config_is_compared_when_its_files_are_gone() {
    let project = committed(&[
        ("rasp.toml", ""),
        ("api/rasp.toml", &against("HEAD")),
        ("api/a/v1/user.proto", USERS),
        ("b/v1/other.proto", &USERS.replace("a.v1", "b.v1")),
    ]);
    let root = project.path();
    std::fs::remove_dir_all(root.join("api/a")).unwrap();
    std::fs::remove_dir_all(root.join("b")).unwrap();
    let gone = ["api/a/v1/user.proto:1 buf/FILE_NO_DELETE"];
    for args in [&["."][..], &["api"]] {
        let run = compare(root, args);
        assert_eq!(run.found, gone, "{args:?} {:?} {}", run.failed, run.stderr);
    }
}

#[test]
fn a_cached_lint_step_sees_the_folder_that_it_is_compared_with() {
    let project = project(&[
        ("before/a/v1/user.proto", SMALL_USERS),
        ("now/a/v1/user.proto", SMALL_USERS),
        (
            "now/rasp.toml",
            "[tasks.lint]\nstep = \"lint\"\n[lint.protobuf]\nagainst = \"../before\"\n",
        ),
    ]);
    let run = || {
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["run", "lint"])
            .env("RASP_OFFLINE", "1")
            .env_remove("GITHUB_ACTIONS")
            .current_dir(project.path().join("now"))
            .output()
            .unwrap();
        (
            output.status.code(),
            String::from_utf8_lossy(&output.stdout).into_owned(),
        )
    };
    assert_eq!(run().0, Some(0), "{}", run().1);
    assert!(run().1.contains("1 cached"));
    std::fs::write(project.path().join("before/a/v1/user.proto"), USERS).unwrap();
    let (code, shown) = run();
    assert_eq!(code, Some(1), "{shown}");
    assert!(shown.contains("FIELD_NO_DELETE"), "{shown}");
}

#[test]
fn deleted_files_of_a_module_that_cannot_be_compared_are_reported() {
    let project = committed(&[
        ("rasp.toml", &against("HEAD")),
        ("buf.yaml", "version: v1\n"),
        ("b/v1/other.proto", &USERS.replace("a.v1", "b.v1")),
        ("proto/a/v1/user.proto", USERS),
        ("proto/a/v1/team.proto", TEAMS),
    ]);
    let root = project.path();
    std::fs::write(root.join("proto/buf.yaml"), "version: v1\n").unwrap();
    std::fs::remove_file(root.join("proto/a/v1/team.proto")).unwrap();
    let run = compare(root, &["."]);
    assert_eq!(run.code, Some(2), "{:?}", run.found);
    assert!(
        run.failed[0].contains("could not lint proto"),
        "{:?}",
        run.failed
    );
    let gone = "proto/a/v1/team.proto:1 buf/FILE_NO_DELETE";
    let count = run.found.iter().filter(|found| *found == gone).count();
    assert_eq!(count, 1, "{:?} {:?}", run.found, run.failed);
}

#[test]
fn a_change_that_only_the_rules_of_another_module_forbid_is_reported() {
    let project = committed(&[
        ("rasp.toml", &against("HEAD")),
        ("buf.work.yaml", "version: v1\ndirectories: [one, two]\n"),
        ("one/buf.yaml", "version: v1\nbreaking:\n  use: [WIRE]\n"),
        ("two/buf.yaml", "version: v1\nbreaking:\n  use: [FILE]\n"),
        ("one/a/v1/user.proto", USERS),
        (
            "two/b/v1/q.proto",
            "syntax = \"proto3\";\n\npackage b.v1;\n\nimport \"a/v1/user.proto\";\n\nmessage Q {\n  a.v1.User u = 1;\n}\n",
        ),
    ]);
    let root = project.path();
    let renamed = USERS.replace("string name", "string nick");
    std::fs::write(root.join("one/a/v1/user.proto"), renamed).unwrap();
    let run = compare(root, &["."]);
    let want = [
        "one/a/v1/user.proto:6 buf/FIELD_SAME_JSON_NAME",
        "one/a/v1/user.proto:6 buf/FIELD_SAME_NAME",
    ];
    assert_eq!(run.found, want, "{:?} {}", run.failed, run.stderr);
    std::fs::write(root.join("one/a/v1/user.proto"), SMALL_USERS).unwrap();
    std::fs::write(root.join("one/buf.yaml"), "version: v1\n").unwrap();
    let run = compare(root, &["."]);
    let gone = format!("one/{AGE_IS_GONE}");
    assert_eq!(run.found, [gone], "{:?} {}", run.failed, run.stderr);
}

#[test]
fn a_config_above_the_folder_of_the_settings_counts() {
    let project = committed(&[
        ("buf.yaml", "version: v2\nbreaking:\n  use: [WIRE]\n"),
        ("api/rasp.toml", &against("HEAD")),
        ("api/a/v1/user.proto", &USERS.replace("a.v1", "api.a.v1")),
        (
            "api/a/v1/q.proto",
            "syntax = \"proto3\";\n\npackage api.a.v1;\n\nimport \"api/a/v1/user.proto\";\n\nmessage Q {\n  User u = 1;\n}\n",
        ),
        ("other/b.proto", "syntax = \"proto3\";\n"),
    ]);
    let root = project.path();
    std::fs::remove_file(root.join("other/b.proto")).unwrap();
    let user = root.join("api/a/v1/user.proto");
    let text = std::fs::read_to_string(&user).unwrap();
    std::fs::write(&user, text.replace("string name", "string nick")).unwrap();
    let run = compare(root, &["."]);
    let clean: (Vec<String>, Vec<String>) = (Vec::new(), Vec::new());
    assert_eq!((run.found, run.failed), clean, "{}", run.stderr);
    std::fs::write(&user, text.replace("string name", "int32 name")).unwrap();
    let run = compare(root, &["."]);
    let want = ["api/a/v1/user.proto:6 buf/FIELD_WIRE_COMPATIBLE_TYPE"];
    assert_eq!(run.found, want, "{:?} {}", run.failed, run.stderr);
}

#[test]
fn the_old_name_of_a_workspace_is_read_at_the_commit() {
    let other = USERS.replace("a.v1", "b.v1");
    let project = committed(&[
        ("rasp.toml", &against("HEAD")),
        ("buf.work", "version: v1\ndirectories:\n  - one\n  - two\n"),
        ("one/a/v1/user.proto", USERS),
        ("two/b/v1/user.proto", &other),
    ]);
    let run = compare(project.path(), &["."]);
    let clean: (Vec<String>, Vec<String>) = (Vec::new(), Vec::new());
    assert_eq!((run.found, run.failed), clean, "{}", run.stderr);
    std::fs::write(project.path().join("one/a/v1/user.proto"), SMALL_USERS).unwrap();
    let run = compare(project.path(), &["."]);
    let gone = format!("one/{AGE_IS_GONE}");
    assert_eq!(run.found, [gone], "{:?} {}", run.failed, run.stderr);
}

#[test]
fn a_file_that_a_dependency_brings_now_is_not_deleted() {
    let date =
        "syntax = \"proto3\";\n\npackage google.type;\n\nmessage Date {\n  int32 year = 1;\n}\n";
    let user = "syntax = \"proto3\";\n\npackage a.v1;\n\nimport \"google/type/date.proto\";\n\nmessage User {\n  google.type.Date born = 1;\n}\n";
    let project = committed(&[
        ("rasp.toml", &against("HEAD")),
        ("buf.yaml", "version: v2\n"),
        ("google/type/date.proto", date),
        ("google/type/time.proto", &date.replace("Date", "Time")),
        ("a/v1/user.proto", user),
    ]);
    let root = project.path();
    std::fs::remove_dir_all(root.join("google")).unwrap();
    let settings = "version: v2\ndeps: [buf.build/googleapis/googleapis]\n";
    std::fs::write(root.join("buf.yaml"), settings).unwrap();
    let run = compare(root, &["."]);
    let want = ["google/type/time.proto:1 buf/FILE_NO_DELETE"];
    assert_eq!(run.found, want, "{:?} {}", run.failed, run.stderr);
}

#[test]
fn a_folder_is_not_compared_with_itself() {
    let project = users_and_teams(&against("."));
    let run = compare(project.path(), &["."]);
    assert_eq!(run.code, Some(2), "{:?}", run.found);
    assert!(
        run.failed[0].contains("cannot be compared with `.`: it is the folder itself"),
        "{:?}",
        run.failed
    );
}

#[cfg(unix)]
#[test]
fn an_older_version_behind_a_link_is_compared() {
    use std::os::unix::fs::symlink;
    let project = project(&[
        ("now/rasp.toml", &against("../before")),
        ("now/a/v1/user.proto", SMALL_USERS),
        ("shared/a/v1/user.proto", USERS),
        ("before/a/v1/team.proto", TEAMS),
        ("now/a/v1/team.proto", TEAMS),
    ]);
    let root = project.path();
    std::fs::rename(
        root.join("before/a/v1/team.proto"),
        root.join("shared/a/v1/team.proto"),
    )
    .unwrap();
    std::fs::remove_dir_all(root.join("before/a")).unwrap();
    symlink("../shared/a", root.join("before/a")).unwrap();
    symlink("nowhere", root.join("before/broken")).unwrap();
    symlink("ring", root.join("before/ring")).unwrap();
    symlink("../before", root.join("before/again")).unwrap();
    let run = compare(&root.join("now"), &["."]);
    assert_eq!(run.found, [AGE_IS_GONE], "{:?} {}", run.failed, run.stderr);
    assert_eq!(run.code, Some(1));
}

#[cfg(unix)]
#[test]
fn a_file_name_in_a_warning_does_not_reach_the_terminal_raw() {
    let project = users_and_teams(&against("HEAD"));
    let root = project.path();
    let name = "a/v1/x\u{1b}[31m\u{7}\n::error::b.proto";
    std::fs::write(root.join(name), USERS.replace("User", "Other")).unwrap();
    commit(root);
    std::fs::remove_file(root.join(name)).unwrap();
    let run = compare(root, &["a/v1/user.proto"]);
    assert!(
        run.stderr.contains("files that were not chosen"),
        "{}",
        run.stderr
    );
    assert!(
        !run.stderr.contains(['\u{1b}', '\u{7}']),
        "{:?}",
        run.stderr
    );
    assert!(!run.stderr.contains("\n::error"), "{:?}", run.stderr);
}

#[test]
fn a_cached_lint_step_sees_that_a_sparse_checkout_ended() {
    let settings = against("HEAD") + "[tasks.lint]\nstep = \"lint\"\n";
    let project = users_and_teams(&settings);
    let root = project.path();
    let run = || {
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["run", "lint"])
            .env("RASP_OFFLINE", "1")
            .env_remove("GITHUB_ACTIONS")
            .current_dir(root)
            .output()
            .unwrap();
        let shown = String::from_utf8_lossy(&output.stdout).into_owned();
        (output.status.code(), shown)
    };
    let team = "a/v1/team.proto";
    git(root, &["update-index", "--skip-worktree", team]);
    std::fs::remove_file(root.join(team)).unwrap();
    assert_eq!(run().0, Some(0), "{}", run().1);
    git(root, &["update-index", "--no-skip-worktree", team]);
    let (code, shown) = run();
    assert_eq!(code, Some(1), "{shown}");
    assert!(shown.contains("FILE_NO_DELETE"), "{shown}");
}
