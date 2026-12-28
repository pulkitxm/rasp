use crate::stage::Stage;

const CI: [&str; 1] = ["ci"];

fn stage(files: &[(&str, &str)], config: &str, body: &str) -> Stage {
    let stage = Stage::new(files).tool("UNUSED_TOOL", "never)", body);
    let tool = stage.outside("tool").display().to_string();
    stage.write("rasp.toml", &config.replace("TOOL", &tool));
    stage
}

fn config(inputs: &str) -> String {
    format!(
        "[tasks.unit]\nrun = \"TOOL\"\ncache = true\ninputs = {inputs}\n\n[pipelines.ci]\ntasks = [\"unit\"]\n"
    )
}

fn is_forgotten(stage: &Stage, change: &str, back: &str, path: &str) {
    let during = stage.while_it_runs(&CI, change, back);
    assert!(during.contains("1 passed"), "{change}: {during}");
    let mut told = "unit is not cached: files it reads changed during the run (".to_owned();
    if cfg!(target_os = "linux") {
        told.push_str(path);
        told.push(')');
    }
    assert!(during.contains(&told), "{change}: {during}");
    assert_eq!(stage.runs(), 1);
    let after = stage.run(&CI);
    assert_eq!(stage.runs(), 1, "{change}: {after}");
    assert!(after.contains("1 failed"), "{change}: {after}");
}

#[test]
fn a_file_that_held_another_text_during_a_task_is_forgotten() {
    for inputs in ["[\"**\"]", "[\"src/*.txt\"]"] {
        let stage = stage(
            &[("src/a.txt", "bad\n")],
            &config(inputs),
            "grep -q good src/a.txt || exit 1",
        );
        is_forgotten(
            &stage,
            "echo good > src/a.txt",
            "echo bad > src/a.txt",
            "src/a.txt",
        );
    }
}

#[test]
fn a_file_that_was_there_only_during_a_task_is_forgotten() {
    for (path, change, back) in [
        ("src/b.txt", "echo > src/b.txt", "rm src/b.txt"),
        ("src/b.txt", "echo > src/b.txt", "mv src/b.txt ../b.txt"),
        (
            "src/new",
            "mkdir src/new; echo > src/new/b.txt",
            "rm -r src/new",
        ),
        (
            "src/new",
            "mkdir src/new; echo > src/new/b.txt",
            "rm src/new/b.txt",
        ),
    ] {
        let stage = stage(
            &[("src/a.txt", "")],
            &config("[\"src/**\"]"),
            "[ -e src/b.txt ] || [ -e src/new/b.txt ] || exit 1",
        );
        is_forgotten(&stage, change, back, path);
    }
}

#[test]
fn a_file_behind_a_link_or_above_the_folder_that_was_another_during_a_task_is_forgotten() {
    for (inputs, change, back, path) in [
        (
            "[\"src/**\"]",
            "echo good > ../shared/a.txt",
            "echo bad > ../shared/a.txt",
            "src/linked/a.txt",
        ),
        (
            "[\"src/**\"]",
            "echo good > ../shared/b.txt",
            "rm ../shared/b.txt",
            "src/linked",
        ),
        (
            "[\"../shared/**\"]",
            "echo good > ../shared/a.txt",
            "echo bad > ../shared/a.txt",
            "../shared/a.txt",
        ),
        (
            "[\"../shared\"]",
            "echo good > ../shared/b.txt",
            "rm ../shared/b.txt",
            "../shared/b.txt",
        ),
        (
            "[\"../shared/a.txt\"]",
            "echo good > ../shared/a.txt",
            "echo bad > ../shared/a.txt",
            "../shared/a.txt",
        ),
    ] {
        let stage = stage(
            &[("../shared/a.txt", "bad\n"), ("src/own.txt", "")],
            &config(inputs),
            "grep -rq good ../shared || exit 1",
        );
        stage.sh("ln -s ../../shared src/linked");
        is_forgotten(&stage, change, back, path);
    }
}

#[test]
fn a_task_may_write_a_file_once_that_has_two_names() {
    let stage = stage(
        &[("src/a.txt", "one\n")],
        &config("[\"**\"]"),
        "echo one > src/a.txt",
    );
    stage.sh("ln -s src linked");
    let is_told_of_each_write = cfg!(target_os = "linux");
    for expected in [1, usize::from(!is_told_of_each_write)] {
        let told = stage.run(&CI);
        assert_eq!(stage.runs(), expected, "{told}");
    }
}

#[test]
fn a_config_above_a_package_that_was_another_during_a_step_is_forgotten() {
    let config =
        "[tasks.lint]\nstep = \"lint\"\nworkspaces = true\n\n[pipelines.ci]\ntasks = [\"lint\"]\n";
    for (change, back) in [
        ("echo good > .shellcheckrc", "echo bad > .shellcheckrc"),
        ("echo good > b/file.sh", "echo bad > b/file.sh"),
        ("echo good > b/new.sh", "rm b/new.sh"),
    ] {
        let stage = Stage::new(&[
            ("package.json", "{\"workspaces\": [\"a\", \"b\"]}"),
            ("a/package.json", "{\"name\": \"a\"}"),
            ("a/run.sh", "echo\n"),
            ("b/package.json", "{\"name\": \"b\"}"),
            ("b/file.sh", "bad\n"),
            (".shellcheckrc", "bad\n"),
            ("rasp.toml", config),
        ])
        .tool(
            "RASP_SHELLCHECK",
            "*--version*) echo 'version: 0.11.0';",
            "echo '{\"comments\":[]}'",
        );
        let during = stage.while_it_runs(&["run", "lint#a"], change, back);
        assert!(during.contains("1 passed"), "{change}: {during}");
        assert!(
            during.contains("lint#a is not cached: files it reads changed during the run"),
            "{change}: {during}"
        );
    }
}

#[test]
fn settings_below_a_task_with_inputs_that_were_others_during_a_step_are_forgotten() {
    let config = "[tasks.lint]\nstep = \"lint\"\ninputs = [\"**/*.sh\"]\n\n[pipelines.ci]\ntasks = [\"lint\"]\n";
    for name in [".raspignore", "a/.raspignore", "a/rasp.toml"] {
        let stage = Stage::new(&[
            ("a/run.sh", "echo\n"),
            ("a/rasp.toml", "# own\n"),
            (".raspignore", "bad\n"),
            ("a/.raspignore", "bad\n"),
            ("rasp.toml", config),
        ])
        .tool(
            "RASP_SHELLCHECK",
            "*--version*) echo 'version: 0.11.0';",
            "echo '{\"comments\":[]}'",
        );
        let change = format!("cp {name} ../kept; echo '# other' >> {name}");
        let during = stage.while_it_runs(&["run", "lint"], &change, &format!("cp ../kept {name}"));
        assert!(during.contains("1 passed"), "{name}: {during}");
        assert!(
            during.contains("lint is not cached: files it reads changed during the run"),
            "{name}: {during}"
        );
    }
}

#[test]
fn the_files_that_a_lint_step_compares_with_are_watched() {
    let lint = "[lint.protobuf]\nagainst = \"../old\"\n\n[tasks.lint]\nstep = \"lint\"\n\n[pipelines.ci]\ntasks = [\"lint\"]\n";
    let [old, new] = ["int32", "string"].map(|kind| {
        format!("syntax = \"proto3\";\n\npackage a.v1;\n\nmessage A {{\n  {kind} a = 1;\n}}\n")
    });
    let stage = Stage::new(&[
        ("../old/a/v1/a.proto", &old),
        ("a/v1/a.proto", &new),
        ("rasp.toml", lint),
    ]);
    let change = "cp ../old/a/v1/a.proto ../kept; cp a/v1/a.proto ../old/a/v1/a.proto";
    let back = "cp ../kept ../old/a/v1/a.proto";
    let during = stage.between(["comparing", "compared"], &["run", "lint"], change, back);
    assert!(during.contains("1 passed"), "{during}");
    assert!(during.contains("lint is not cached"), "{during}");
    let after = stage.run(&["run", "lint"]);
    assert!(after.contains("1 failed"), "{after}");
}

#[test]
fn a_file_that_was_gone_during_a_task_is_forgotten() {
    let stage = stage(
        &[("src/a.txt", "")],
        &config("[\"src/**\"]"),
        "[ ! -e src/a.txt ] || exit 1",
    );
    is_forgotten(
        &stage,
        "mv src/a.txt src/a.old",
        "mv src/a.old src/a.txt",
        "src/a.txt",
    );
}

#[test]
fn settings_of_rasp_that_were_others_during_a_task_are_forgotten() {
    let stage = stage(
        &[("src/a.txt", "")],
        &config("[\"src/**\"]"),
        "grep -q other rasp.toml || exit 1",
    );
    is_forgotten(
        &stage,
        "cp rasp.toml ../kept; echo '# other' >> rasp.toml",
        "cp ../kept rasp.toml",
        "rasp.toml",
    );
}

#[test]
fn an_output_of_another_task_that_changed_during_a_task_is_forgotten() {
    for back in ["true", "echo bad > built.txt"] {
        let config = "[tasks.build]\nrun = \"cp a.txt built.txt\"\ncache = true\ninputs = [\"a.txt\"]\noutputs = [\"built.txt\"]\n\n[tasks.unit]\nrun = \"TOOL\"\ndeps = [\"build\"]\ncache = true\ninputs = [\"other.txt\"]\n\n[pipelines.ci]\ntasks = [\"build\", \"unit\"]\n";
        let stage = stage(
            &[("a.txt", "bad\n")],
            config,
            "grep -q good built.txt || exit 1",
        );
        let during = stage.while_it_runs(&CI, "echo good > built.txt", back);
        assert!(during.contains("2 passed"), "{during}");
        let after = stage.run(&CI);
        assert_eq!(stage.runs(), 2, "{after}");
        assert!(after.contains("1 failed"), "{after}");
    }
}

#[test]
fn a_setup_over_files_that_were_others_meanwhile_runs_again() {
    let config = "[tasks.install]\nrun = \"TOOL\"\nsetup = true\ninputs = [\"lock.txt\"]\ncreates = [\"made.txt\"]\n\n[tasks.unit]\nrun = \"echo unit\"\ndeps = [\"install\"]\n\n[pipelines.ci]\ntasks = [\"unit\"]\n";
    let stage = stage(
        &[("lock.txt", "one\n")],
        config,
        "[ -e made.txt ] || cp lock.txt made.txt",
    );
    drop(stage.while_it_runs(&CI, "echo two > lock.txt", "echo one > lock.txt"));
    assert_eq!(stage.runs(), 1);
    for expected in [1, 0] {
        let again = stage.run(&CI);
        assert_eq!(stage.runs(), expected, "{again}");
    }
}

#[test]
fn what_an_ordinary_task_leaves_and_takes_away_keeps_its_answer() {
    let left = "\
        mkdir -p .tool_cache build; echo '*' > .tool_cache/.gitignore; echo > .tool_cache/x\n\
        echo > build/x; echo line >> own.log\n";
    let taken_away = "\
        echo > tmp.log; rm tmp.log\n\
        cat a.txt > a.copy; cat a.copy > a.txt; rm a.copy\n\
        cp b.txt b.txt.123; mv b.txt.123 b.txt\n\
        sed -i s/x/x/ c.txt\n\
        echo > .a.txt.swp; rm .a.txt.swp";
    let mut body = left.to_owned();
    if cfg!(target_os = "linux") {
        body.push_str(taken_away);
    }
    let stage = stage(
        &[
            ("a.txt", "a\n"),
            ("b.txt", "b\n"),
            ("c.txt", "c\n"),
            (".gitignore", "*.log\nbuild/\n*.copy\n"),
        ],
        &config("[\"**\"]"),
        &body,
    );
    stage.sh("git init -q");
    let first = stage.run(&CI);
    assert!(first.contains("1 passed"), "{first}");
    assert!(!first.contains("is not cached"), "{first}");
    let second = stage.run(&CI);
    assert!(second.contains("1 cached"), "{second}");
    assert_eq!(stage.runs(), 1);
}

#[test]
fn a_config_above_a_step_that_was_another_meanwhile_is_forgotten() {
    let config =
        "[tasks.unit]\nstep = \"lint\"\ncwd = \"pk/a\"\n\n[pipelines.ci]\ntasks = [\"unit\"]\n";
    for path in [".shellcheckrc", "pk/.shellcheckrc", "lib/names.sh"] {
        let stage = Stage::new(&[("pk/a/main.sh", "echo 1\n"), (path, "# quiet\n")]).tool(
            "RASP_SHELLCHECK",
            "*--version*) echo 'version: 0.11.0';",
            "echo '{\"comments\":[]}'",
        );
        stage.write("rasp.toml", config);
        stage.sh("mkdir .git");
        let change = format!("cp {path} ../kept; echo '# other' > {path}");
        let during = stage.while_it_runs(&CI, &change, &format!("cp ../kept {path}"));
        assert!(during.contains("1 passed"), "{path}: {during}");
        assert!(
            during.contains("unit is not cached: files it reads changed during the run ("),
            "{path}: {during}"
        );
        let after = stage.run(&CI);
        assert!(!after.contains("(1 cached)"), "{path}: {after}");
        let last = stage.run(&CI);
        assert!(last.contains("(1 cached)"), "{path}: {last}");
    }
}
