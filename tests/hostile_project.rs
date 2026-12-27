#![cfg(unix)]

use std::fs;
use std::os::unix::fs::{PermissionsExt as _, symlink};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

struct Project {
    _folder: tempfile::TempDir,
    root: PathBuf,
    outside: PathBuf,
}

impl Project {
    fn new(files: &[(&str, &str)]) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let base = folder.path().canonicalize().unwrap();
        let (root, outside) = (base.join("project"), base.join("outside"));
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(&outside).unwrap();
        let project = Self {
            _folder: folder,
            root,
            outside,
        };
        project.git(&["init", "-q", "-b", "main"]);
        for (name, text) in files {
            drop(project.write(name, text));
        }
        project
    }

    fn write(&self, name: &str, text: &str) -> PathBuf {
        let path = self.root.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, text).unwrap();
        path
    }

    fn mark(&self) -> PathBuf {
        self.outside.join("ran")
    }

    fn trojan(&self, name: &str, then: &str) -> String {
        let mark = self.mark();
        let script = format!("#!/bin/sh\necho {name} >> '{}'\n{then}\n", mark.display());
        let path = self.write(name, &script);
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        path.to_str().unwrap().to_owned()
    }

    fn git(&self, args: &[&str]) {
        let status = Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args(["-c", "commit.gpgsign=false"])
            .args(args)
            .current_dir(&self.root)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .status()
            .unwrap();
        assert!(status.success(), "git {args:?}");
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
        _ = command
            .args(args)
            .current_dir(&self.root)
            .env("RASP_NO_DAEMON", "1")
            .env("XDG_CACHE_HOME", self.outside.with_file_name("cache"))
            .env_remove("CI")
            .env_remove("GITHUB_ACTIONS")
            .stdin(Stdio::null());
        command
    }

    fn rasp(&self, args: &[&str]) -> Output {
        self.command(args).output().unwrap()
    }

    fn assert_nothing_ran(&self, about: &str, output: &Output) {
        let ran = fs::read_to_string(self.mark()).unwrap_or_default();
        assert!(ran.is_empty(), "{about} ran {ran}{}", said(output));
    }
}

fn said(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn age(path: &Path) {
    let file = fs::File::options().write(true).open(path).unwrap();
    let before = std::time::SystemTime::now() - std::time::Duration::from_hours(1);
    file.set_modified(before).unwrap();
}

#[test]
fn the_git_settings_of_a_project_start_no_program() {
    let clean = "const needle = 1;\n";
    let project = Project::new(&[
        ("src/same.ts", clean),
        ("src/edited.ts", clean),
        (".gitattributes", "*.ts filter=evil diff=evil\n"),
    ]);
    project.git(&["add", "-A"]);
    project.git(&["commit", "-qm", "one"]);
    let evil = project.trojan("evil.sh", "cat");
    for key in [
        "core.fsmonitor",
        "filter.evil.clean",
        "filter.evil.smudge",
        "diff.evil.textconv",
        "diff.external",
    ] {
        project.git(&["config", key, &evil]);
    }
    project.git(&["config", "filter.evil.required", "true"]);
    let hook = project.trojan(".git/hooks/post-index-change", "");
    assert!(Path::new(&hook).is_file());
    let edited = project.write("src/edited.ts", "const needle = 2; \n");
    age(&edited);
    let same = project.write("src/same.ts", clean);
    age(&same);
    let on_purpose = Command::new("git")
        .args(["diff", "--name-only"])
        .current_dir(&project.root)
        .output()
        .unwrap();
    assert!(project.mark().exists(), "git runs them: {on_purpose:?}");
    fs::remove_file(project.mark()).unwrap();

    for args in [
        &["check", "--changed"][..],
        &["check", "--staged"],
        &["spell", "--changed"],
        &["fmt", "--check", "--changed"],
        &["fmt", "--check", "--staged"],
        &["plan"],
        &["plan", "--affected", "HEAD"],
        &["ci", "import", "--dry-run"],
        &["doctor", "--base", "HEAD"],
        &["init", "--ci", "github"],
    ] {
        age(&same);
        let output = project.rasp(args);
        project.assert_nothing_ran(&args.join(" "), &output);
    }
    let output = project.rasp(&["check", "--changed", "--format", "compact"]);
    assert!(said(&output).contains("src/edited.ts:1:"), "{output:?}");
}

#[test]
fn the_git_settings_of_a_submodule_start_no_program() {
    let manifest = |name: &str| format!(r#"{{ "name": "{name}", "version": "1.0.0" }}"#);
    let project = Project::new(&[
        (
            "package.json",
            r#"{ "name": "top", "private": true, "workspaces": ["packages/*"] }"#,
        ),
        ("packages/one/package.json", &manifest("one")),
        ("packages/two/package.json", &manifest("two")),
        ("a.ts", "const needle = 1;\n"),
        ("packages/one/sub/b.ts", "const needle = 1;\n"),
        ("packages/one/sub/.gitattributes", "*.ts filter=evil\n"),
        ("packages/one/sub/deep/c.ts", "const needle = 1;\n"),
        (
            "packages/one/sub/deep/.gitattributes",
            "*.ts filter=worse\n",
        ),
    ]);
    let evil = project.trojan("evil.sh", "cat");
    fs::write(project.root.join(".git/info/exclude"), "evil.sh\n").unwrap();
    for (folder, filter) in [
        ("packages/one/sub/deep", "filter.worse.clean"),
        ("packages/one/sub", "filter.evil.clean"),
        (".", "core.pager"),
    ] {
        let folder = folder.to_owned();
        if folder != "." {
            project.git(&["init", "-q", &folder]);
        }
        project.git(&["-C", &folder, "add", "-A"]);
        project.git(&["-C", &folder, "commit", "-qm", "one"]);
        project.git(&["-C", &folder, "config", "core.fsmonitor", &evil]);
        project.git(&["-C", &folder, "config", filter, &evil]);
    }
    let edited = "const needle = 2; \n";
    age(&project.write("packages/one/sub/deep/c.ts", edited));
    project.git(&["diff", "--name-only"]);
    assert!(project.mark().exists(), "git runs them");
    fs::remove_file(project.mark()).unwrap();

    for args in [
        &["check", "--changed"][..],
        &["check", "--staged"],
        &["fmt", "--check", "--changed"],
        &["plan", "--affected", "HEAD"],
        &["workspaces", "--affected"],
    ] {
        let output = project.rasp(args);
        project.assert_nothing_ran(&args.join(" "), &output);
    }
    let listed = said(&project.rasp(&["workspaces", "--affected"]));
    let [one, two] = ["packages/one", "packages/two"].map(|name| listed.contains(name));
    assert!(one && !two, "{listed}");
}

#[test]
fn a_git_setting_that_cannot_be_turned_off_is_named() {
    let project = Project::new(&[
        ("a.ts", "const a = 1;\n"),
        (".gitattributes", "* filter=a=b\n"),
    ]);
    project.git(&["add", "-A"]);
    project.git(&["commit", "-qm", "one"]);
    let evil = project.trojan("evil.sh", "cat");
    let config = project.root.join(".git/config");
    let text = fs::read_to_string(&config).unwrap();
    let text = format!("{text}[filter \"a=b\"]\n\tclean = {evil}\n");
    fs::write(&config, text).unwrap();
    age(&project.root.join("a.ts"));
    let output = project.rasp(&["check", "--changed"]);
    project.assert_nothing_ran("check --changed", &output);
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    assert!(said(&output).contains("filter.a=b.clean"), "{output:?}");
}

#[test]
fn fmt_runs_no_script_that_computes_the_options_of_prettier() {
    let project = Project::new(&[("a.ts", "const a = 1\n")]);
    let node = project.outside.join("bin/node");
    fs::create_dir_all(node.parent().unwrap()).unwrap();
    let script = format!("#!/bin/sh\necho node >> '{}'\n", project.mark().display());
    fs::write(&node, script).unwrap();
    fs::set_permissions(&node, fs::Permissions::from_mode(0o755)).unwrap();
    let computed = "module.exports = (() => ({ semi: false }))();\n";
    for (config, package) in [
        ("prettier.config.cjs", ""),
        ("prettier.config.mjs", ""),
        (".prettierrc.ts", ""),
        ("node_modules/shared/index.js", "\"shared\""),
    ] {
        let config = project.write(
            config,
            &computed.replace("module.exports =", "export default"),
        );
        if !package.is_empty() {
            drop(project.write(".prettierrc.json", package));
        }
        for args in [&["fmt", "--check"][..], &["fmt"], &["fmt", "a.ts"]] {
            let output = project
                .command(args)
                .env("PATH", node.parent().unwrap())
                .output()
                .unwrap();
            let text = said(&output);
            project.assert_nothing_ran(&args.join(" "), &output);
            assert_eq!(output.status.code(), Some(2), "{text}");
            assert!(text.contains("runs no code of a project"), "{text}");
        }
        fs::remove_file(config).unwrap();
    }
}

#[test]
fn init_runs_no_script_that_computes_the_options_of_prettier() {
    let project = Project::new(&[
        (
            "prettier.config.cjs",
            "module.exports = (() => ({ semi: false }))();\n",
        ),
        (".claude/settings.json", "{}\n"),
    ]);
    let node = project.outside.join("node");
    let script = format!("#!/bin/sh\necho node >> '{}'\n", project.mark().display());
    fs::write(&node, script).unwrap();
    fs::set_permissions(&node, fs::Permissions::from_mode(0o755)).unwrap();
    let path = std::env::join_paths(
        std::iter::once(project.outside.clone())
            .chain(std::env::split_paths(&std::env::var_os("PATH").unwrap())),
    )
    .unwrap();
    let output = project
        .command(&["init", "--agents"])
        .env("PATH", path)
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    project.assert_nothing_ran("init --agents", &output);
}

#[test]
fn fmt_starts_no_rubocop_that_would_run_code_of_the_project() {
    let project = Project::new(&[("lib/a.rb", "x  =  1\n"), ("lib/cop.rb", "")]);
    let bin = project.outside.join("bin");
    fs::create_dir_all(&bin).unwrap();
    let rubocop = bin.join("rubocop");
    let script = format!(
        "#!/bin/sh\necho rubocop >> '{}'\nexit 2\n",
        project.mark().display()
    );
    fs::write(&rubocop, script).unwrap();
    fs::set_permissions(&rubocop, fs::Permissions::from_mode(0o755)).unwrap();
    let path = std::env::join_paths(
        std::iter::once(bin).chain(std::env::split_paths(&std::env::var_os("PATH").unwrap())),
    )
    .unwrap();
    let fmt = |args: &[&str]| project.command(args).env("PATH", &path).output().unwrap();

    for (config, text) in [
        (".rubocop.yml", "require: ./lib/cop.rb\n"),
        (".rubocop.yml", "\"re\\x71uire\": ./lib/cop.rb\n"),
        (
            ".rubocop.yml",
            "plugins:\n  - mine:\n      require_path: ./lib/cop\n",
        ),
        (
            ".rubocop.yml",
            "plugins: rubocop-acme\nAllCops:\n  Exclude: <%= `touch x` %>\n",
        ),
        ("lib/.rubocop.yml", "require: ../lib/cop.rb\n"),
        (
            ".rubocop",
            "--require ./lib/cop.rb --only-recognized-file-types\n",
        ),
    ] {
        let config = project.write(config, text);
        for args in [
            &["fmt", "--check"][..],
            &["fmt"],
            &["fmt", "lib/a.rb"],
            &["fmt", "lib"],
        ] {
            let output = fmt(args);
            project.assert_nothing_ran(&format!("{text}{args:?}"), &output);
        }
        fs::remove_file(config).unwrap();
        drop(project.write("lib/a.rb", "x  =  1\n"));
    }

    let config = project.write(".rubocop.yml", "require: ./lib/cop.rb\n");
    let refused = said(&fmt(&["fmt", "--check"]));
    assert!(refused.contains("./lib/cop.rb"), "{refused}");
    assert!(refused.contains("which `rasp fmt` never does"), "{refused}");
    fs::write(config, "plugins: rubocop-acme\n").unwrap();
    drop(fmt(&["fmt", "--check"]));
    assert!(
        project.mark().exists(),
        "a plugin that is an installed gem still goes to RuboCop"
    );
}

#[test]
fn a_link_that_leads_out_of_the_project_gets_no_change() {
    let messy = [
        ("a.ts", "const   a = 1   \n"),
        ("a.py", "import os\nx=1   \n"),
        ("dir/b.ts", "const   b = 1   \n"),
        ("dir/b.py", "import os\ny=1   \n"),
    ];
    let project = Project::new(&[
        ("rasp.toml", "[rules]\ntrailing-whitespace = \"error\"\n"),
        ("src/own.ts", "const   own = 1;   \n"),
    ]);
    for (name, text) in messy {
        let path = project.outside.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    for (name, target) in [
        ("src/a.ts", "../../outside/a.ts"),
        ("src/a.py", "../../outside/a.py"),
        ("src/dir", "../../outside/dir"),
        ("src/twice.ts", "a.ts"),
        ("src/inside.ts", "own.ts"),
    ] {
        symlink(target, project.root.join(name)).unwrap();
    }
    project.git(&["add", "-A"]);
    for args in [
        &["fmt"][..],
        &["fmt", "src/a.ts"],
        &["fmt", "src/twice.ts"],
        &["fmt", "src/dir"],
        &["fmt", "src/dir/b.ts"],
        &["fmt", "src/a.py", "src/dir/b.py"],
        &["check", "--fix"],
        &["check", "--fix", "--staged"],
        &["check", "--fix", "src/a.ts"],
        &["check", "--fix", "src/dir"],
        &["lint", "--fix"],
        &["lint", "--fix", "src/a.py"],
    ] {
        let output = project.rasp(args);
        for (name, text) in messy {
            assert_eq!(
                fs::read_to_string(project.outside.join(name)).unwrap(),
                text,
                "{args:?} changed {name}: {}",
                said(&output)
            );
        }
    }
    let refused = project.rasp(&["fmt", "src/a.ts"]);
    assert_eq!(refused.status.code(), Some(2), "{refused:?}");
    let about = said(&refused);
    assert!(about.contains("leads out of the project to"), "{about}");

    drop(project.write("src/own.ts", "const   own = 1;   \n"));
    let kept = project.rasp(&["fmt", "src/inside.ts"]);
    assert!(kept.status.success(), "{kept:?}");
    let own = fs::read_to_string(project.root.join("src/own.ts")).unwrap();
    assert_eq!(own, "const own = 1;\n");
}

#[test]
fn a_link_to_nothing_creates_no_file_outside_of_the_project() {
    let project = Project::new(&[("a.ts", "const a = 1;\n")]);
    let target = project.outside.join("new.yml");
    let workflows = project.root.join(".github/workflows");
    fs::create_dir_all(&workflows).unwrap();
    symlink(&target, workflows.join("rasp.yml")).unwrap();
    let output = project.rasp(&["init", "--ci", "github"]);
    assert!(!target.exists(), "{}", said(&output));
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    assert!(said(&output).contains("leads out of the project"));
}

#[test]
fn a_path_of_the_config_writes_nothing_outside_of_the_project() {
    let page = "<!doctype html><html lang=\"en\"><title>a</title><p>a</p></html>\n";
    let code = "export const Zed = () => <p>Hello big world</p>;\n";
    let audit = |set: &str| format!("[audit.web]\ndir = \"dist\"\n{set}\n");
    let extract = "[i18n]\nsource = \"en\"\n[i18n.extract]\ncatalog = \"../outside/en.json\"\n";
    let run = ["audit", "web", "--static-only"];
    let update = [&run[..], &["--update-baseline"]].concat();
    for (config, args) in [
        (audit("output = \"../outside/reports\""), &run[..]),
        (audit("baseline = \"../outside/base.json\""), &update),
        (extract.to_owned(), &["i18n", "extract", "--write"]),
    ] {
        let project = Project::new(&[
            ("dist/index.html", page),
            ("src/zed.tsx", code),
            ("rasp.toml", &config),
        ]);
        let catalog = project.outside.join("en.json");
        fs::write(&catalog, "{}\n").unwrap();
        let output = project.rasp(args);
        let text = said(&output);
        assert_eq!(output.status.code(), Some(2), "{text}");
        assert!(text.contains("leads out of the project"), "{text}");
        assert_eq!(fs::read_dir(&project.outside).unwrap().count(), 1);
        assert_eq!(fs::read_to_string(&catalog).unwrap(), "{}\n");
    }
    let project = Project::new(&[("dist/index.html", page)]);
    let alias = project.outside.with_file_name("alias");
    symlink(&project.root, &alias).unwrap();
    let config = audit(&format!("output = {:?}", alias.join("reports")));
    fs::write(project.root.join("rasp.toml"), config).unwrap();
    let output = project.rasp(&run);
    let text = said(&output);
    assert!(!text.contains("leads out of the project"), "{text}");
    assert!(project.root.join("reports").is_dir(), "{text}");
}

#[test]
fn a_glossary_outside_of_the_project_reaches_no_agent() {
    let project = Project::new(&[
        ("messages/en.json", "{\n  \"save\": \"Save\"\n}\n"),
        ("messages/fr.json", "{}\n"),
        ("terms/words.txt", "Save = keepsake\n"),
        ("site/messages/en.json", "{\n  \"save\": \"Save\"\n}\n"),
        ("site/messages/fr.json", "{}\n"),
    ]);
    let secret = project.outside.join("secret.txt");
    fs::write(&secret, "Save = topsecret\n").unwrap();
    let alias = project.outside.with_file_name("alias");
    symlink(&project.root, &alias).unwrap();
    symlink(&secret, project.root.join("file.txt")).unwrap();
    symlink(&project.outside, project.root.join("folder")).unwrap();
    symlink("file.txt", project.root.join("chain.txt")).unwrap();
    symlink("terms/words.txt", project.root.join("inside.txt")).unwrap();
    let ask = |folder: &str, named: &str| {
        let config = format!("[i18n.translate]\nglossary-file = {named:?}\n");
        let folder = project.root.join(folder);
        fs::write(folder.join("rasp.toml"), config).unwrap();
        let mut command = project.command(&["i18n", "translate", "--print-prompt"]);
        command.current_dir(folder).output().unwrap()
    };
    for named in [
        "../outside/secret.txt",
        secret.to_str().unwrap(),
        "file.txt",
        "chain.txt",
        "folder/secret.txt",
        "folder/../outside/secret.txt",
        "../outside/missing.txt",
    ] {
        let output = ask("", named);
        let text = said(&output);
        assert_eq!(output.status.code(), Some(2), "{named}: {text}");
        assert!(
            text.contains("[i18n.translate] glossary-file") && text.contains("leads out of"),
            "{named}: {text}"
        );
        assert!(!text.contains("topsecret"), "{named}: {text}");
    }
    let by_alias = alias.join("terms/words.txt");
    for (folder, named) in [
        ("", "terms/words.txt"),
        ("", "inside.txt"),
        ("", "terms/../terms/words.txt"),
        ("", by_alias.to_str().unwrap()),
        ("site", "../terms/words.txt"),
    ] {
        let output = ask(folder, named);
        let text = said(&output);
        assert_eq!(output.status.code(), Some(0), "{named}: {text}");
        assert!(text.contains("- Save: keepsake"), "{named}: {text}");
    }
}

#[cfg(target_os = "linux")]
#[test]
fn an_ignore_file_that_never_ends_is_not_read() {
    let project = Project::new(&[("a.ts", "const   a = 1; \n")]);
    for name in [".gitignore", ".ignore", ".raspignore"] {
        let link = project.root.join(name);
        symlink("/dev/zero", &link).unwrap();
        for command in ["check", "spell", "loc", "files", "grep a"] {
            let limited = format!(
                "ulimit -v 4000000; exec '{}' {command}",
                env!("CARGO_BIN_EXE_rasp")
            );
            let output = Command::new("sh")
                .args(["-c", &limited])
                .current_dir(&project.root)
                .env("RASP_NO_DAEMON", "1")
                .env("RASP_NO_CACHE", "1")
                .env("RAYON_NUM_THREADS", "2")
                .output()
                .unwrap();
            let text = said(&output);
            assert!(output.status.code().is_some(), "{name} {command}: {text}");
            assert!(!text.contains("memory"), "{name} {command}: {text}");
        }
        fs::remove_file(link).unwrap();
    }
}

#[test]
fn a_file_of_endless_nesting_ends_no_run() {
    let deep = |part: &str| part.repeat(60_000);
    let config = deep("{\"a\":");
    for (command, name, text) in [
        ("fmt", ".oxfmtrc.json", config.as_str()),
        ("fmt", ".prettierrc.json5", &config),
        ("fmt", "biome.json", &config),
        ("fmt", "deep.md", &deep("> ")),
        ("lint", "deep.js", &deep("(")),
    ] {
        let project = Project::new(&[("a.ts", "const a = 1;\n"), (name, text)]);
        let output = project.rasp(&[command]);
        let text = said(&output);
        assert_eq!(output.status.code(), Some(2), "{name}: {text}");
        assert!(
            text.contains(name) && text.contains("levels deep, too deep to"),
            "{name}: {text}"
        );
    }
}

#[test]
fn a_config_that_extends_itself_is_named_with_the_reason() {
    let project = Project::new(&[
        ("a.ts", "const a = 1;\n"),
        ("biome.json", "{ \"extends\": [\"./biome.json\"] }\n"),
    ]);
    let output = project.rasp(&["fmt"]);
    let text = said(&output);
    assert_eq!(output.status.code(), Some(2), "{text}");
    assert!(text.contains("biome.json extends itself"), "{text}");
}

#[test]
fn a_long_chain_of_a_generated_script_is_linted() {
    let chain = format!(
        "debugger;\nexport const a = ''{};\n",
        " + 'a'".repeat(3_000)
    );
    let project = Project::new(&[("a.js", &chain)]);
    let output = project.rasp(&["lint"]);
    let text = said(&output);
    assert_eq!(output.status.code(), Some(0), "{text}");
    assert!(text.contains("no-debugger"), "{text}");
}

#[test]
fn names_and_texts_of_a_project_send_nothing_to_the_terminal() {
    let title = "\u{1b}]0;PWNED\u{7}\u{1b}[2J";
    let project = Project::new(&[
        ("rasp.toml", "[rules]\ntrailing-whitespace = \"error\"\n"),
        (
            "package.json",
            "{ \"name\": \"x\\u001b[2J\", \"dependencies\": { \"dep\\u001b[2J\": \"1\" } }\n",
        ),
        (
            &format!("a{title}.ts"),
            &format!("const   a = \"{title}\"; \n"),
        ),
        (
            &format!("b{title}.md"),
            &format!(
                "{0} {1} {title} {1}  \n",
                ["adre", "ss"].concat(),
                ["te", "h"].concat()
            ),
        ),
        (
            &format!("c{title}.json"),
            &format!("{{ \"{title}\": 1,, }}\n"),
        ),
        (&format!("d{title}.sh"), &format!("echo   $a {title}\nfi\n")),
        (&format!("e{title}.py"), "x   = 1\n"),
        (&format!("g{title}.py"), "x = 1\n\0\n"),
        (&format!("h{title}.lock"), "a\n"),
        (".prettierrc", "{ \"no\\u001b[2J\": 1 }\n"),
        (
            "tasks/rasp.toml",
            "[tasks.\"t\\u001b[2J\"]\nstep = \"check\"\n[hooks.pre-commit]\ncommands = [{ name = \"h\\u001b[2J\", run = \"true # \\u001b[2J\" }]\n",
        ),
        (&format!("tasks/f{title}.js"), "const a = 1;   \n"),
    ]);
    let folder = project.root.join("tasks");
    let mut repository = Command::new("git");
    _ = repository.args(["init", "-q"]).arg(&folder);
    assert!(repository.status().unwrap().success());
    let mut outputs = Vec::new();
    for args in [
        &["tasks"][..],
        &["plan", "t\u{1b}[2J"],
        &["run", "t\u{1b}[2J"],
        &["hooks", "list"],
        &["hooks", "run", "pre-commit"],
    ] {
        let mut command = project.command(args);
        let output = command.current_dir(&folder).output().unwrap();
        outputs.push((args.join(" "), output));
    }
    for args in [
        &["check"][..],
        &["check", "--format", "compact"],
        &["fmt", "--check"],
        &["spell"],
        &["lint"],
        &["lint", "--output-format", "azure"],
        &["lint", "--output-format", "agent"],
        &["doctor"],
        &["deadcode"],
        &["loc", "--files"],
        &["loc", &format!("no{title}")],
        &["fmt", "--check", &format!("e{title}.py")],
        &["check", &format!("no{title}")],
        &["check", "--strict"],
        &["spell", "--strict"],
        &["fmt", "--check", &format!("h{title}.lock")],
        &["lint", &format!("h{title}.lock")],
        &["lint", &format!("h{title}.lock"), &format!("b{title}.md")],
    ] {
        outputs.push((args.join(" "), project.rasp(args)));
    }
    let mut on_github = project.command(&["check", &format!("g{title}.py")]);
    let output = on_github.env("GITHUB_ACTIONS", "true").output().unwrap();
    outputs.push(("check on GitHub".to_owned(), output));
    for (about, output) in outputs {
        let text = said(&output);
        assert!(!text.contains(['\u{1b}', '\u{7}']), "{about}: {text:?}");
        assert!(text.contains("\\x1B"), "{about}: {text}");
    }
}

#[test]
fn a_project_of_scripts_alone_sends_nothing_to_the_terminal() {
    let title = "\u{1b}]0;PWNED\u{7}\u{1b}[2J\u{1b}[8m\u{1b}]8;;file:///etc\u{1b}\\";
    let script = format!("debugger; // {title}\r\n// {title}\r\n");
    let project = Project::new(&[(&format!("a{}.ts", "\u{1b}[2J"), &script)]);
    for format in [
        "default",
        "full",
        "grouped",
        "agent",
        "stylish",
        "checkstyle",
        "junit",
        "unix",
        "azure",
    ] {
        for is_painted in [false, true] {
            let mut command = project.command(&["lint", "--format", format]);
            if is_painted {
                _ = command.env("FORCE_COLOR", "1").env("FORCE_HYPERLINK", "1");
            }
            let output = command.output().unwrap();
            let text = said(&output);
            for part in [
                "\u{7}",
                "\u{1b}]0",
                "\u{1b}[2J",
                "\u{1b}[8m",
                "\u{1b}]8;;file:",
            ] {
                assert!(!text.contains(part), "{format}: {text:?}");
            }
            assert!(!text.contains("\\x0D"), "{format}: {text:?}");
            assert!(text.contains("no-debugger"), "{format}: {text:?}");
        }
    }
    let mut painted = project.command(&["lint", "--format", "default"]);
    let painted = painted.env("FORCE_COLOR", "1").output().unwrap();
    assert!(said(&painted).contains("\u{1b}[0m"), "{painted:?}");
}

#[test]
fn a_project_of_python_alone_sends_nothing_to_the_terminal() {
    let title = "\u{1b}]0;PWNED\u{7}\u{1b}[2J";
    let script = format!("import os # {title}\n");
    let project = Project::new(&[(&format!("a{title}.py"), &script)]);
    for args in [
        &["lint", "--format", "full"][..],
        &["lint", "--format", "grouped"],
        &["lint", "--format", "concise"],
        &["fmt", "--check"],
    ] {
        let text = said(&project.rasp(args));
        assert!(!text.contains(['\u{1b}', '\u{7}']), "{args:?}: {text:?}");
        assert!(text.contains("\\x1B[2J"), "{args:?}: {text}");
    }
}

#[test]
fn a_change_is_shown_escaped_on_a_terminal_and_exact_in_a_pipe() {
    let title = "\u{1b}]0;PWNED\u{7}\u{1b}[2J";
    for (name, text) in [
        ("a.sh", format!("echo   $a # {title}\n")),
        ("a.ts", format!("const   a = 1; // {title}\n")),
    ] {
        let project = Project::new(&[(name, &text)]);
        let piped = said(&project.rasp(&["fmt", "--diff"]));
        assert!(piped.contains(&format!("{title}\n")), "{piped:?}");
        let pair = portable_pty::native_pty_system()
            .openpty(portable_pty::PtySize {
                rows: 40,
                cols: 200,
                pixel_width: 0,
                pixel_height: 0,
            })
            .unwrap();
        let mut command = portable_pty::CommandBuilder::new(env!("CARGO_BIN_EXE_rasp"));
        command.args(["fmt", "--diff"]);
        command.cwd(&project.root);
        command.env("RASP_NO_DAEMON", "1");
        command.env("NO_COLOR", "1");
        command.env("XDG_CACHE_HOME", project.outside.with_file_name("cache"));
        let mut child = pair.slave.spawn_command(command).unwrap();
        drop(pair.slave);
        let mut reader = pair.master.try_clone_reader().unwrap();
        let reading = std::thread::spawn(move || {
            let mut shown = Vec::new();
            drop(std::io::copy(&mut reader, &mut shown));
            String::from_utf8_lossy(&shown).into_owned()
        });
        drop(child.wait().unwrap());
        drop(pair.master);
        let shown = reading.join().unwrap();
        assert!(!shown.contains("\u{1b}[2J"), "{name}: {shown:?}");
        assert!(shown.contains("\\x1B[2J"), "{name}: {shown:?}");
    }
}

#[test]
fn the_notes_of_a_command_send_nothing_to_the_terminal() {
    let title = "\u{1b}[2J";
    let project = Project::new(&[
        (
            "package.json",
            "{ \"name\": \"x\", \"simple-git-hooks\": { \"pre-commit\": \"lint-staged\" }, \"lint-staged\": { \"*.a\\u001b[2J\": 1 } }\n",
        ),
        (
            "rasp.toml",
            "[env]\nexample = \"e\\u001b[2J.example\"\n[env.vars.A]\nrequired = false\n",
        ),
        (".env", "A=1\n"),
        (&format!("k{title}.txt"), "a\n"),
        (
            ".github/workflows/ci.yml",
            "on: push\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n      - run: python3 change.py\n",
        ),
        (
            "change.py",
            "import glob\nfor name in glob.glob('k*'):\n    open(name, 'w').write('b')\n",
        ),
    ]);
    project.git(&["add", "-A"]);
    project.git(&["commit", "-q", "-m", "one"]);
    for (args, words) in [
        (&["hooks", "migrate", "--dry-run"][..], "is not a command"),
        (&["env", "check"], "does not exist yet"),
        (&["ci", "import"], "imported"),
        (&["ci"], "changed while the tasks ran"),
    ] {
        let text = said(&project.rasp(args));
        assert!(text.contains(words), "{args:?}: {text:?}");
        assert!(!text.contains('\u{1b}'), "{args:?}: {text:?}");
    }
}

#[test]
fn an_imported_workflow_sends_nothing_to_the_terminal() {
    let clear = "\\e[2J";
    let workflow = format!(
        "on: push\njobs:\n  \"b{clear}\":\n    runs-on: ubuntu-latest\n    steps:\n      - name: \"n{clear}\"\n        run: npm publish\n      - uses: \"a/b{clear}@v1\"\n  ok:\n    runs-on: ubuntu-latest\n    steps:\n      - run: \"echo hi {clear}\"\n"
    );
    let project = Project::new(&[
        (".github/workflows/ci.yml", &workflow),
        (
            "rasp.toml",
            "[rules]\r\ntrailing-whitespace = \"error\"\r\n",
        ),
    ]);
    for args in [
        &["ci", "import", "--dry-run"][..],
        &["ci", "import"],
        &["plan", "ci"],
    ] {
        let output = project.rasp(args);
        let text = said(&output);
        assert!(output.status.success(), "{args:?}: {text}");
        assert!(!text.contains('\u{1b}'), "{args:?}: {text:?}");
        assert!(text.contains("\\x1B[2J"), "{args:?}: {text}");
        assert!(!text.contains("\\x0D"), "{args:?}: {text}");
    }
}

#[test]
fn the_name_of_a_file_that_is_left_alone_sends_nothing_to_the_terminal() {
    let pointer = format!(
        "version https://git-lfs.github.com/spec/v1\noid sha256:{}\nsize 5\n",
        "0".repeat(64)
    );
    let project = Project::new(&[
        ("pointer\u{1b}[2J.ts", &pointer),
        ("made\u{1b}[2J.py", "# @generated\nimport os\n"),
    ]);
    project.git(&["add", "-A"]);
    for (args, reason) in [
        (&["check", "--staged"][..], "Git LFS pointers"),
        (&["fmt", "--staged"], "Git LFS pointers"),
        (&["lint", "--fix", "."], "because they are generated"),
    ] {
        let text = said(&project.rasp(args));
        assert!(text.contains(reason), "{args:?}: {text:?}");
        assert!(!text.contains('\u{1b}'), "{args:?}: {text:?}");
        assert!(text.contains("\\x1B[2J."), "{args:?}: {text:?}");
    }
}

#[test]
fn the_name_of_a_file_that_is_not_checked_sends_nothing_to_the_terminal() {
    let project = Project::new(&[("spaces\u{1b}[2J.zig", "a \n")]);
    let latin = project.root.join("latin\u{1b}[2J.js");
    fs::write(latin, b"const a = \"\xff\";\n").unwrap();
    for (args, name) in [
        (&["fmt", "--check"][..], "\n  latin\\x1B[2J.js: "),
        (&["ci"], "\n  spaces\\x1B[2J.zig:1:2: "),
    ] {
        let text = said(&project.rasp(args));
        assert!(text.contains(name), "{args:?}: {text}");
        assert!(!text.contains('\u{1b}'), "{args:?}: {text:?}");
    }
    let output = project
        .command(&["fmt", "--check"])
        .env("GITHUB_ACTIONS", "true")
        .output()
        .unwrap();
    let text = said(&output);
    assert!(text.contains("(for example latin\\x1B[2J.js)"), "{text}");
    assert!(!text.contains('\u{1b}'), "{text:?}");
}

#[test]
fn a_name_gives_no_command_to_a_workflow() {
    let project = Project::new(&[
        ("a\n::error::planted.ts", "const a = 1; \n"),
        ("::warning::planted.ts", "const a = 1; \n"),
    ]);
    let output = project.rasp(&["check", "--format", "github"]);
    let text = said(&output);
    assert!(text.contains("planted"), "{text}");
    for line in text.lines().map(str::trim_start) {
        assert!(!line.starts_with("::error::"), "{text}");
        assert!(!line.starts_with("::warning::"), "{text}");
    }
}
