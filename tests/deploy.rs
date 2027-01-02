#[path = "support/project.rs"]
mod project;
#[cfg(unix)]
#[path = "support/signals.rs"]
mod signals;

use std::io::{BufRead as _, BufReader, Write as _};
use std::process::Stdio;
use std::time::{Duration, Instant};

use project::{Project, every_file, git, serve, told};
use serde_json::{Value, json};

const TWO_STEPS: &str = r#"
[tasks.build]
run = "echo build >> $LOG"

[deploy.site]
before = "build"
run = "echo deploy $RASP_DEPLOY_COMMIT >> $LOG"
"#;

const NPM: &str = r#"
echo "npm $*" >> "$LOG"
case "$*" in
  *rollback*) printf 'page of %s' "$RASP_DEPLOY_COMMIT" > "$LIVE" ;;
  *)
    printf '{"type":"wrangler-session","version":1}\n' >> "$WRANGLER_OUTPUT_FILE_PATH"
    printf '{"type":"deploy","version":1,"version_id":"v-%s"}\n' "$RASP_DEPLOY_COMMIT" >> "$WRANGLER_OUTPUT_FILE_PATH"
    printf '%s of %s' "$(cat page.txt)" "$RASP_DEPLOY_COMMIT" > "$LIVE"
    ;;
esac
"#;

fn worker(project: &Project) {
    project.write("wrangler.toml", "name = \"site\"\n");
    project.write(
        "package-lock.json",
        "{\"packages\":{\"node_modules/wrangler\":{}}}",
    );
    project.write("node_modules/wrangler/package.json", "{}");
    project.program("npm", NPM);
}

fn wait_until(what: &str, is_so: impl Fn() -> bool) {
    let started = Instant::now();
    while !is_so() {
        assert!(started.elapsed() < Duration::from_secs(60), "{what}");
        std::thread::sleep(Duration::from_millis(30));
    }
}

fn state(project: &Project) -> Value {
    let said = project.passes(&["deploy", "--status", "--json"]);
    serde_json::from_str::<Value>(&said).unwrap()[0].clone()
}

#[test]
fn a_record_with_the_highest_number_of_runs_still_takes_the_next_one() {
    let project = Project::new("[deploy.shop]\nrun = \"true\"\n");
    drop(project.passes(&["deploy", "shop"]));
    let record = project.root().join(".git/rasp/deploy/shop.json");
    let text = std::fs::read_to_string(&record).unwrap();
    let most = text.replacen("\"runs\": 1", &format!("\"runs\": {}", u64::MAX), 1);
    assert_ne!(most, text);
    std::fs::write(&record, most).unwrap();
    drop(project.passes(&["deploy", "shop"]));
    assert_eq!(state(&project)["last"]["run"], u64::MAX);
}

#[test]
fn what_runs_before_the_command_and_the_check_come_in_order() {
    let project = Project::new(TWO_STEPS);
    let live = project.beside("live");
    let address = serve(live.clone());
    project.write(
        "rasp.toml",
        &format!(
            r#"
[tasks.lint-it]
run = "echo lint >> $LOG"
[tasks.build]
run = "echo build >> $LOG"
deps = ["lint-it"]
[tasks.last]
run = "echo last >> $LOG"
[pipelines.ship]
tasks = ["build"]
[deploy.site]
before = ["ship", "last"]
run = "echo deploy >> $LOG && printf 'all of %s' $RASP_DEPLOY_COMMIT > $LIVE"
check = {{ url = "{address}", text = "all of {{commit}}", timeout = 5 }}
"#
        ),
    );
    let commit = project.commit("Second");
    let out = project
        .command(&["deploy"])
        .env("LIVE", live.to_string_lossy().replace('\\', "/"))
        .output()
        .unwrap();
    let (code, said) = told(&out);
    assert_eq!(code, 0, "{said}");
    assert_eq!(project.said(), "lint\nbuild\nlast\ndeploy\n", "{said}");
    let short = commit.get(..8).unwrap();
    assert!(
        said.contains(&format!("✓ site is out at {short} Second")),
        "{said}"
    );
    let status = project.passes(&["deploy", "--status"]);
    assert!(
        status.contains(&format!("site  {short} Second is out since ")),
        "{status}"
    );
    assert!(status.contains("by run 1, started by hand"), "{status}");
}

#[test]
fn a_failure_before_the_command_puts_nothing_out() {
    let project = Project::new(&TWO_STEPS.replace("echo build >> $LOG", "echo no good; exit 3"));
    let said = project.fails(&["deploy"], 1);
    assert_eq!(project.said(), "", "the command did not start: {said}");
    assert!(
        said.contains("site is not deployed, nothing went out: task build failed"),
        "{said}"
    );
    assert!(said.contains("  no good"), "{said}");
    let state = state(&project);
    assert_eq!(state["out"], Value::Null, "{state}");
    assert_eq!(state["last"]["stage"], "before", "{state}");
    assert_eq!(state["last"]["ending"], "failed", "{state}");
}

#[test]
fn a_failure_of_the_command_is_told_with_what_is_out() {
    let project = Project::new(TWO_STEPS);
    drop(project.passes(&["deploy"]));
    project.write(
        "rasp.toml",
        &TWO_STEPS.replace("run = \"echo deploy", "run = \"echo half; exit 7; echo"),
    );
    drop(project.commit("Bad"));
    let said = project.fails(&["deploy"], 1);
    assert!(said.contains("the command ended with exit 7"), "{said}");
    assert!(said.contains("or only a part of it"), "{said}");
    assert!(
        said.contains("First with `rasp deploy site --rollback`"),
        "{said}"
    );
    let state = state(&project);
    assert_eq!(state["out"]["subject"], "First", "{state}");
    assert_eq!(state["last"]["ending"], "failed", "{state}");
    assert_eq!(state["waiting"], 1, "{state}");
}

#[test]
fn a_failed_check_is_a_failure_and_wrangler_takes_it_back() {
    let project = Project::new("");
    let live = project.beside("live");
    let address = serve(live.clone());
    worker(&project);
    project.write("page.txt", "page");
    project.write(
        "rasp.toml",
        &format!(
            r#"
[deploy.site]
recipe = "cloudflare-workers"
args = ["--minify"]
check = {{ url = "{address}", text = "page of {{commit}}", timeout = 1 }}
"#
        ),
    );
    let good = project.commit("Good");
    let live = live.to_string_lossy().replace('\\', "/");
    let deploy = |args: &[&str]| {
        let mut command = project.command(&["deploy"]);
        told(&command.args(args).env("LIVE", &live).output().unwrap())
    };
    let (code, said) = deploy(&[]);
    assert_eq!(code, 0, "{said}");
    project.write("page.txt", "broken");
    let bad = project.commit("Bad");
    let (code, said) = deploy(&[]);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("answered 500 instead of 200"), "{said}");
    assert!(said.contains("but it does not work"), "{said}");
    let last = said.lines().last().unwrap();
    assert!(
        last.starts_with("Deployed a version that does not work in "),
        "{said}"
    );
    assert!(
        said.contains("Good with `rasp deploy site --rollback`"),
        "{said}"
    );
    let status = project.passes(&["deploy", "--status"]);
    assert!(status.contains("its check did not pass"), "{status}");
    let (code, said) = deploy(&["--rollback"]);
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("site is back at"), "{said}");
    assert!(said.contains("\nWent back in "), "{said}");
    let calls = project.said();
    let calls: Vec<&str> = calls.lines().collect();
    assert_eq!(
        calls,
        [
            "npm exec --no -- wrangler deploy --minify".to_owned(),
            "npm exec --no -- wrangler deploy --minify".to_owned(),
            format!(
                "npm exec --no -- wrangler rollback v-{good} --yes --message rasp deploy --rollback"
            ),
        ]
    );
    let state = state(&project);
    assert_eq!(state["out"]["commit"], json!(good), "{state}");
    let (code, said) = deploy(&["--if-new"]);
    assert_eq!(code, 0, "{said}");
    assert!(
        said.contains(&format!(
            "nothing to deploy: {} Bad was taken back; the next commit is new",
            bad.get(..8).unwrap()
        )),
        "the commit it went back from stays back: {said}"
    );
    project.write("page.txt", "page");
    drop(project.commit("Fixed"));
    let (code, said) = deploy(&["--if-new"]);
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("Fixed (run 4"), "{said}");
}

#[test]
fn wrangler_goes_back_in_the_environment_that_was_deployed() {
    let project = Project::new(
        r#"
[deploy.site]
recipe = "cloudflare-workers"
args = ["--minify", "--env", "production", "--config=other.toml", "--var", "A:b"]
"#,
    );
    worker(&project);
    project.write("page.txt", "page");
    let good = project.commit("Good");
    let live = project.beside("live").to_string_lossy().replace('\\', "/");
    let deploy = |args: &[&str]| {
        let mut command = project.command(&["deploy"]);
        told(&command.args(args).env("LIVE", &live).output().unwrap())
    };
    assert_eq!(deploy(&[]).0, 0, "{}", project.said());
    drop(project.commit("Next"));
    assert_eq!(deploy(&[]).0, 0, "{}", project.said());
    let (code, said) = deploy(&["--rollback"]);
    assert_eq!(code, 0, "{said}");
    let calls = project.said();
    assert_eq!(
        calls.lines().last(),
        Some(
            format!(
                "npm exec --no -- wrangler rollback v-{good} --env production --config=other.toml --yes --message rasp deploy --rollback"
            )
            .as_str()
        ),
        "{calls}"
    );
}

#[test]
fn a_way_back_of_its_own_is_used() {
    let project = Project::new(
        r#"
[deploy.site]
run = "echo deploy >> $LOG; test ! -f bad"
rollback = "echo back to $RASP_DEPLOY_COMMIT from $RASP_DEPLOY_PREVIOUS >> $LOG"
"#,
    );
    let good = project.git(&["rev-parse", "HEAD"]);
    drop(project.passes(&["deploy"]));
    project.write("bad", "");
    let bad = project.commit("Bad");
    drop(project.fails(&["deploy"], 1));
    drop(project.passes(&["deploy", "--rollback"]));
    let said = project.said();
    assert!(
        said.ends_with(&format!("back to {good} from {bad}\n")),
        "{said}"
    );
}

#[test]
fn without_another_way_back_the_earlier_commit_is_deployed_again() {
    let project = Project::new(
        r#"
[deploy.site]
run = "cat page.txt >> $LOG; echo $TOKEN | wc -c >> $LOG"
env_file = ".env"
needs_env = "TOKEN"
"#,
    );
    let refused = project.fails(&["deploy", "--rollback"], 2);
    assert!(refused.contains("knows no earlier release"), "{refused}");
    project.write(".env", "TOKEN=abcdefgh\n");
    project.write("page.txt", "one\n");
    let first = project.commit("One");
    drop(project.passes(&["deploy"]));
    project.write("page.txt", "two\n");
    drop(project.commit("Two"));
    drop(project.passes(&["deploy"]));
    project.write("page.txt", "not committed\n");
    let said = project.passes(&["deploy", "--rollback"]);
    let lines: Vec<String> = project
        .said()
        .lines()
        .map(|line| line.trim().to_owned())
        .collect();
    assert_eq!(lines, ["one", "9", "two", "9", "one", "9"], "{said}");
    let state = state(&project);
    assert_eq!(state["out"]["commit"], json!(first), "{state}");
    let said = project.git(&["worktree", "list"]);
    assert_eq!(said.lines().count(), 1, "{said}");
}

#[test]
fn going_back_without_a_task_that_installs_is_told_before_and_after() {
    let config = |before: &str| {
        format!(
            r#"
[tasks.install]
run = "npm ci"
setup = true

[deploy.site]
{before}run = "npm exec --no -- uploader && test -d node_modules"
"#
        )
    };
    let hint = "without node_modules, so add a task to `before` that installs them";
    let project = Project::new(&config(""));
    project.program("npm", "echo \"npm $*\" >> \"$LOG\"");
    let said = project.passes(&["deploy", "--dry-run"]);
    assert!(!said.contains(hint), "nothing is installed here: {said}");
    project.write("node_modules/uploader/package.json", "{}");
    let said = project.passes(&["deploy", "--dry-run"]);
    assert!(said.contains(hint), "{said}");
    drop(project.passes(&["deploy"]));
    drop(project.commit("Second"));
    drop(project.passes(&["deploy"]));
    let said = project.fails(&["deploy", "--rollback"], 1);
    assert!(
        said.contains("the clean checkout has no node_modules"),
        "{said}"
    );
    assert!(
        said.contains("undo the bad commits with `git revert`"),
        "{said}"
    );
    project.write("rasp.toml", &config("before = \"install\"\n"));
    drop(project.commit("Install"));
    let said = project.passes(&["deploy", "--dry-run"]);
    assert!(!said.contains(hint), "{said}");
}

#[test]
fn a_plan_keeps_a_command_of_several_lines_together() {
    let project = Project::new("[deploy.site]\nrun = '''\nset -e\necho one\n'''\n");
    let said = project.passes(&["deploy", "--dry-run"]);
    assert!(
        said.contains("  command    set -e\n             echo one\n  way back   none yet"),
        "{said}"
    );
}

#[test]
fn going_back_twice_never_puts_the_bad_release_out_again() {
    for rollback in ["", "rollback = \"echo $RASP_DEPLOY_COMMIT >> $LOG\"\n"] {
        let project = Project::new(&format!(
            "[deploy.site]\nrun = \"echo $RASP_DEPLOY_COMMIT >> $LOG\"\n{rollback}"
        ));
        let first = project.git(&["rev-parse", "HEAD"]);
        drop(project.passes(&["deploy"]));
        let second = project.commit("Second");
        drop(project.passes(&["deploy"]));
        let third = project.commit("Third");
        drop(project.passes(&["deploy"]));
        drop(project.passes(&["deploy", "--rollback"]));
        drop(project.passes(&["deploy", "--rollback"]));
        let said = project.said();
        let lines: Vec<&str> = said.lines().collect();
        assert_eq!(
            lines,
            [&first, &second, &third, &second, &first],
            "{rollback}"
        );
        if rollback.is_empty() {
            let said = project.fails(&["deploy", "--rollback"], 2);
            assert!(said.contains("knows no earlier release"), "{said}");
        } else {
            let said = project.passes(&["deploy", "--rollback"]);
            assert!(
                said.contains("site is back at the release before"),
                "{said}"
            );
        }
    }
}

#[test]
fn a_second_way_back_does_not_lead_to_the_release_taken_back_before() {
    for rollback in ["", "\nrollback = \"echo back >> $LOG\"\n"] {
        let project = Project::new(&format!("{TWO_STEPS}{rollback}"));
        let out = || state(&project)["out"]["commit"].clone();
        let mut releases = vec![project.git(&["rev-parse", "HEAD"])];
        drop(project.passes(&["deploy"]));
        for subject in ["Second", "Third"] {
            releases.push(project.commit(subject));
            drop(project.passes(&["deploy"]));
        }
        for wanted in releases.iter().rev().skip(1) {
            drop(project.passes(&["deploy", "--rollback"]));
            assert_eq!(out(), json!(wanted), "{rollback}");
            let said = project.passes(&["deploy", "--if-new"]);
            assert!(said.contains("nothing to deploy: "), "{said}");
            assert!(said.contains("was taken back"), "{said}");
        }
        if rollback.is_empty() {
            let said = project.fails(&["deploy", "--rollback"], 2);
            assert!(said.contains("knows no earlier release"), "{said}");
        }
    }
}

#[test]
fn a_way_back_that_failed_leads_to_the_same_release_again() {
    let config = "[tasks.build]\nrun = \"test ! -f ../no-build\"\ncache = false\n\n[deploy.site]\nbefore = \"build\"\nrun = \"echo $RASP_DEPLOY_COMMIT >> $LOG; test ! -f bad\"\n";
    let rollback = "rollback = \"test ! -f ../no-way && echo $RASP_DEPLOY_COMMIT >> $LOG\"\n";
    for rollback in ["", rollback] {
        let project = Project::new(&format!("{config}{rollback}"));
        drop(project.passes(&["deploy"]));
        let second = project.commit("Second");
        drop(project.passes(&["deploy"]));
        project.write("bad", "");
        drop(project.commit("Third"));
        let said = project.fails(&["deploy"], 1);
        assert!(said.contains("go back to "), "{said}");
        for name in ["no-build", "no-way"] {
            std::fs::write(project.beside(name), "").unwrap();
        }
        let fourth = project.commit("Fourth");
        let said = project.fails(&["deploy"], 1);
        assert!(
            said.contains("Second with `rasp deploy site --rollback`"),
            "{said}"
        );
        let status = project.passes(&["deploy", "--status"]);
        assert!(status.contains("broke off"), "{status}");
        if !rollback.is_empty() {
            drop(project.fails(&["deploy", "--rollback"], 1));
        }
        for name in ["no-build", "no-way"] {
            std::fs::remove_file(project.beside(name)).unwrap();
        }
        drop(project.passes(&["deploy", "--rollback"]));
        assert_eq!(
            project.said().lines().last(),
            Some(second.as_str()),
            "not {fourth}"
        );
        let status = project.passes(&["deploy", "--status"]);
        assert!(!status.contains("broke off"), "{status}");
    }
}

#[test]
fn a_release_that_does_not_work_after_going_back_is_not_called_good() {
    let project = Project::new("");
    let live = project.beside("live");
    let address = serve(live.clone());
    project.write(
        "rasp.toml",
        &format!(
            r#"
[deploy.site]
run = "echo fine > $LIVE"
rollback = "echo broken > $LIVE"
check = {{ url = "{address}", timeout = 1 }}
"#
        ),
    );
    let deploy = |args: &[&str]| {
        let live = live.to_string_lossy().replace('\\', "/");
        told(&project.command(args).env("LIVE", live).output().unwrap())
    };
    for name in ["One", "Two", "Three"] {
        drop(project.commit(name));
        assert_eq!(deploy(&["deploy"]).0, 0, "{name}");
    }
    let (code, said) = deploy(&["deploy", "--rollback"]);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("answered 500"), "{said}");
    assert!(
        said.contains("One with `rasp deploy site --rollback`"),
        "{said}"
    );
    let status = project.passes(&["deploy", "--status"]);
    assert!(status.contains("Two is out since"), "{status}");
    assert!(status.contains("its check did not pass"), "{status}");
}

#[test]
fn no_value_of_an_env_file_is_ever_printed_or_kept() {
    let project = Project::new(
        r#"
[tasks.build]
run = "echo build sees $TOKEN; echo done > built.txt"
inputs = ["src/**"]
env_file = ".env"
[deploy.site]
before = "build"
run = '''
printf %s "$(echo "$TOKEN" | cut -c1-9)"; sleep 0.4
printf %s "$(echo "$TOKEN" | cut -c10-)"; sleep 0.4; echo ' together'
echo "header $(printf 'user:%s' "$TOKEN" | base64)" >&2
echo "$KEY"
exit 4
'''
clean = false
env_file = [".env", ".env.deploy"]
needs_env = ["TOKEN", "KEY"]
"#,
    );
    project.write(".env", "TOKEN=tok-firsthalf-second\n");
    project.write(
        ".env.deploy",
        "KEY=\"-----BEGIN-----\nMIIEvQIBADAN\n-----END-----\"\n",
    );
    let result = project.beside("result.json");
    let result = result.to_string_lossy();
    let said = project.fails(&["deploy", "--result", &result], 1);
    assert!(said.contains("  *** together"), "{said}");
    assert!(said.contains("  header "), "{said}");
    let report = project.beside("report");
    let kinds = ["json", "junit", "markdown", "sarif", "gitlab"];
    let reports: Vec<String> = kinds
        .iter()
        .map(|kind| format!("--report={kind}={}/{kind}", report.display()))
        .collect();
    let mut args = vec!["run", "build"];
    args.extend(reports.iter().map(String::as_str));
    let mut all = said + &project.passes(&args);
    assert!(all.contains("build sees ***"), "{all}");
    all += &project.passes(&args);
    assert!(all.contains("✓ build cached"), "{all}");
    for args in [
        ["plan", "build", "--json"].as_slice(),
        &["deploy", "--dry-run"],
        &["deploy", "--dry-run", "--json"],
        &["deploy", "--status"],
        &["tasks"],
    ] {
        all += &project.passes(args);
    }
    let is_kept = |path: &std::path::Path| {
        !path
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with(".env")
    };
    for file in every_file(project.beside("").as_path()) {
        if is_kept(&file) {
            all += &String::from_utf8_lossy(&std::fs::read(file).unwrap());
        }
    }
    let encoded = "dXNlcjp0b2stZmlyc3RoYWxmLXNlY29uZ";
    for secret in [
        "tok-first",
        "half-second",
        "MIIEvQIB",
        encoded.get(8..).unwrap(),
    ] {
        assert!(!all.contains(secret), "{secret} is in the output");
    }
}

#[test]
fn a_changed_secret_runs_a_task_again() {
    let project = Project::new(
        r#"
[tasks.build]
run = "echo ran >> $LOG"
inputs = ["src/**"]
env_file = ".env"
"#,
    );
    project.write(".env", "TOKEN=first-value\n");
    for _ in 0..2 {
        drop(project.passes(&["run", "build"]));
    }
    assert_eq!(project.said(), "ran\n", "cached");
    project.write(".env", "TOKEN=other-value\n");
    drop(project.passes(&["run", "build"]));
    assert_eq!(project.said(), "ran\nran\n", "again");
}

#[test]
fn everything_missing_is_said_before_anything_runs() {
    let project = Project::new(
        r#"
[tasks.build]
run = "echo build >> $LOG"
needs_env = ["RASP_TEST_BUILD"]
[deploy.site]
before = "build"
run = "echo deploy >> $LOG"
env_file = ".env"
needs_env = ["RASP_TEST_ONE", "RASP_TEST_TWO"]
"#,
    );
    let said = project.fails(&["deploy"], 2);
    assert!(
        said.contains("task `build` needs RASP_TEST_BUILD, which is not set"),
        "{said}"
    );
    assert!(
        said.contains(
            "deployment site reads .env, which is not there; create it with RASP_TEST_ONE, RASP_TEST_TWO"
        ),
        "{said}"
    );
    project.write(".env", "RASP_TEST_ONE=here-it-is\nRASP_TEST_TWO=\n");
    let said = project.fails(&["deploy"], 2);
    assert!(
        said.contains("deployment site needs RASP_TEST_TWO, which is not set; put it in .env"),
        "{said}"
    );
    project.write(".env", "RASP_TEST_ONE=here-it-is\nnot a line of it\n");
    let said = project.fails(&["deploy"], 2);
    assert!(said.contains(".env:2: "), "{said}");
    assert!(!said.contains("not a line of it"), "{said}");
    assert_eq!(project.said(), "", "nothing ran");
    let plan = project.fails(&["deploy", "--dry-run"], 1);
    assert!(plan.contains("it would not start"), "{plan}");
}

#[test]
fn names_that_are_set_need_no_file() {
    let project = Project::new(
        r#"
[deploy.site]
run = "echo $RASP_TEST_ONE; echo ran >> $LOG"
env_file = ".env"
needs_env = "RASP_TEST_ONE"
"#,
    );
    let out = project
        .command(&["deploy"])
        .env("RASP_TEST_ONE", "from-outside")
        .output()
        .unwrap();
    let (code, said) = told(&out);
    assert_eq!(code, 0, "{said}");
    assert!(!said.contains("from-outside"), "{said}");
    assert_eq!(project.said(), "ran\n");
}

#[test]
fn a_file_with_secrets_that_git_tracks_is_refused() {
    let project = Project::new(
        r#"
[tasks.look]
run = "echo look >> $LOG"
env_file = "conf/.env"
[deploy.site]
run = "echo deploy >> $LOG"
env_file = "conf/.env"
"#,
    );
    project.write("conf/.env", "TOKEN=in-the-open\n");
    drop(project.git(&["add", "-f", "conf/.env"]));
    drop(project.git(&["commit", "-qm", "Oh no"]));
    for args in [["deploy", "site"], ["run", "look"]] {
        let said = project.fails(&args, 2);
        assert!(
            said.contains("reads conf/.env, and git tracks that file"),
            "{said}"
        );
        assert!(said.contains("git rm --cached conf/.env"), "{said}");
        assert!(!said.contains("in-the-open"), "{said}");
    }
    assert_eq!(project.said(), "", "nothing ran");
}

#[test]
fn two_deployments_of_one_target_take_turns() {
    let project = Project::new(
        r#"
[deploy.site]
run = "echo begin >> $LOG; sleep 1; echo end >> $LOG"
"#,
    );
    let start = || {
        project
            .command(&["deploy"])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap()
    };
    let first = start();
    wait_until("the first one starts", || !project.said().is_empty());
    let second = start().wait_with_output().unwrap();
    let first = first.wait_with_output().unwrap();
    let (code, said) = told(&first);
    assert_eq!(code, 0, "{said}");
    let (code, said) = told(&second);
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("is being deployed already"), "{said}");
    assert_eq!(project.said(), "begin\nend\nbegin\nend\n");
}

#[test]
fn another_target_does_not_build_while_the_first_one_uploads() {
    let project = Project::new(
        r#"
[tasks.build]
run = "echo $RASP_TASK >> $LOG; rm -rf dist; mkdir dist; echo page > dist/page"
cache = false

[deploy.one]
before = "build"
run = "echo upload >> $LOG; sleep 1; cat dist/page >> $LOG; sleep 1; cat dist/page >> $LOG"

[deploy.two]
before = "build"
run = "echo two >> $LOG"
"#,
    );
    let first = project
        .command(&["deploy", "one"])
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    wait_until("the first one uploads", || {
        project.said().contains("upload")
    });
    let said = project.passes(&["deploy", "two"]);
    assert!(
        said.contains("is running in this project, or a deployment"),
        "{said}"
    );
    assert!(first.wait_with_output().unwrap().status.success(), "one");
    assert_eq!(project.said(), "build\nupload\npage\npage\nbuild\ntwo\n");
}

#[test]
fn a_deployment_that_starts_itself_is_refused() {
    let project = Project::new(TWO_STEPS);
    let rasp = env!("CARGO_BIN_EXE_rasp").replace('\\', "/");
    project.write(
        "rasp.toml",
        &format!("[deploy.site]\nrun = \"'{rasp}' deploy site\"\n"),
    );
    drop(project.commit("Loop"));
    let said = project.fails(&["deploy"], 1);
    assert!(
        said.contains("one of its own commands starts it again"),
        "{said}"
    );
}

#[cfg(unix)]
#[test]
fn a_deployment_stopped_in_the_middle_leaves_nothing_running() {
    use nix::sys::signal::{Signal, kill};
    use nix::unistd::Pid;
    signals::are_heard();
    let project = Project::new(
        r#"
[deploy.site]
run = "test -f fast && exit 0; echo $$ >> $LOG; sleep 60; echo end >> $LOG"
clean = false
"#,
    );
    let mut child = project
        .command(&["deploy"])
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    wait_until("it starts", || project.said().ends_with('\n'));
    let shell = Pid::from_raw(project.said().trim().parse().unwrap());
    let running = project.passes(&["deploy", "--status"]);
    assert!(running.contains("runs now, at the command"), "{running}");
    kill(Pid::from_raw(child.id().cast_signed()), Signal::SIGTERM).unwrap();
    assert!(!child.wait().unwrap().success(), "stopped");
    wait_until("its command ends too", || kill(shell, None).is_err());
    let status = project.passes(&["deploy", "--status"]);
    assert!(status.contains("no release is known"), "{status}");
    assert!(
        status.contains("was stopped in the middle, during the command"),
        "{status}"
    );
    project.write("fast", "");
    drop(project.passes(&["deploy"]));
    let status = project.passes(&["deploy", "--status"]);
    assert!(status.contains("is out since"), "{status}");
    assert!(!status.contains("stopped"), "{status}");
}

#[cfg(unix)]
#[test]
fn a_stopped_deployment_says_what_is_out_and_how_to_go_back() {
    use nix::sys::signal::{Signal, kill};
    use nix::unistd::Pid;
    signals::are_heard();
    let project = Project::new(
        r#"
[tasks.build]
run = "test ! -f ../slow-build || { echo begun >> $LOG; sleep 60; }"
cache = false

[deploy.site]
before = "build"
run = "echo begun >> $LOG; test ! -f ../slow || sleep 60"
"#,
    );
    drop(project.passes(&["deploy"]));
    let second = project.commit("Second");
    let short = second.get(..8).unwrap();
    let stop = |begun: usize| {
        let child = project
            .command(&["deploy"])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        wait_until("it starts", || project.said().lines().count() == begun);
        kill(Pid::from_raw(child.id().cast_signed()), Signal::SIGINT).unwrap();
        project::text(&child.wait_with_output().unwrap().stderr)
    };
    std::fs::write(project.beside("slow-build"), "").unwrap();
    let said = stop(2);
    assert_eq!(
        said,
        "rasp: stopped before site went out\nstart it again with `rasp deploy site`\n"
    );
    std::fs::remove_file(project.beside("slow-build")).unwrap();
    std::fs::write(project.beside("slow"), "").unwrap();
    let said = stop(3);
    assert!(
        said.starts_with(&format!(
            "rasp: stopped while {short} Second of site went out, so a part of it may be there\ngo back to "
        )),
        "{said}"
    );
    assert!(
        said.ends_with(" First with `rasp deploy site --rollback`\n"),
        "{said}"
    );
}

#[cfg(unix)]
#[test]
fn a_way_back_that_is_stopped_leaves_no_checkout() {
    use nix::sys::signal::{Signal, kill};
    use nix::unistd::Pid;
    signals::are_heard();
    let project = Project::new("");
    let slow = project.beside("slow").to_string_lossy().replace('\\', "/");
    project.write(
        "rasp.toml",
        &format!("[deploy.site]\nrun = \"echo begun >> $LOG; test ! -f '{slow}' || sleep 60\"\n"),
    );
    for name in ["One", "Two"] {
        drop(project.commit(name));
        drop(project.passes(&["deploy"]));
    }
    std::fs::write(&slow, "").unwrap();
    let mut child = project
        .command(&["deploy", "--rollback"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    wait_until("it goes back", || project.said().lines().count() == 3);
    assert_eq!(project.git(&["worktree", "list"]).lines().count(), 2);
    kill(Pid::from_raw(child.id().cast_signed()), Signal::SIGINT).unwrap();
    assert!(!child.wait().unwrap().success(), "stopped");
    assert_eq!(project.git(&["worktree", "list"]).lines().count(), 1);
}

#[cfg(unix)]
#[test]
fn no_deployment_starts_beside_the_command_of_a_killed_one() {
    let project = Project::new(
        r#"
[deploy.site]
run = "echo begin >> $LOG; test -f twice && exit 0; while [ ! -f go ]; do sleep 0.02; done; echo end >> $LOG"
clean = false
"#,
    );
    let mut killed = project
        .command(&["deploy"])
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    wait_until("it starts", || project.said() == "begin\n");
    killed.kill().unwrap();
    _ = killed.wait().unwrap();
    project.write("twice", "");
    let said = project.fails(&["deploy"], 2);
    assert!(
        said.contains("left the command that deploys site"),
        "{said}"
    );
    assert_eq!(project.said(), "begin\n");
    project.write("go", "");
    wait_until("its command ends", || project.said() == "begin\nend\n");
    wait_until("the next one may start", || {
        project
            .command(&["deploy"])
            .output()
            .unwrap()
            .status
            .success()
    });
    assert_eq!(project.said(), "begin\nend\nbegin\n");
}

#[test]
fn a_dirty_tree_is_refused() {
    let project = Project::new(TWO_STEPS);
    project.write("new.txt", "");
    let said = project.fails(&["deploy"], 2);
    assert!(said.contains("the working tree has 1 change"), "{said}");
    assert!(said.contains("new.txt"), "{said}");
    drop(project.commit("New"));
    project.write("new.txt", "changed");
    let said = project.fails(&["deploy"], 2);
    assert!(said.contains("new.txt"), "{said}");
    assert_eq!(project.said(), "", "nothing ran");
    let config = TWO_STEPS.to_owned() + "clean = false\n";
    project.write("rasp.toml", &config);
    drop(project.passes(&["deploy"]));
}

#[test]
fn a_file_with_secrets_that_git_does_not_ignore_is_never_one_to_commit() {
    let config = TWO_STEPS.to_owned() + "env_file = \"secrets.env\"\nneeds_env = \"TOKEN\"\n";
    let project = Project::new(&config);
    project.write("secrets.env", "TOKEN=abc\n");
    let said = project.fails(&["deploy"], 2);
    assert!(
        said.contains("secrets.env holds the secrets of site"),
        "{said}"
    );
    assert!(said.contains("add it to .gitignore"), "{said}");
    assert!(!said.contains("commit or stash"), "{said}");
    project.write("new.txt", "");
    let said = project.fails(&["deploy", "--dry-run"], 1);
    assert!(said.contains("has 1 change"), "{said}");
    assert!(said.contains("does not hold: new.txt;"), "{said}");
    assert_eq!(project.said(), "", "nothing ran");
}

#[test]
fn a_file_with_secrets_in_a_new_folder_is_never_one_to_commit() {
    let config = TWO_STEPS.to_owned() + "env_file = \"secrets/prod.env\"\nneeds_env = \"TOKEN\"\n";
    let project = Project::new(&config);
    project.write("secrets/prod.env", "TOKEN=abc\n");
    let said = project.fails(&["deploy"], 2);
    assert!(
        said.contains("secrets/prod.env holds the secrets of site"),
        "{said}"
    );
    assert!(said.contains("add it to .gitignore"), "{said}");
    assert!(!said.contains("commit or stash"), "{said}");
    project.write("secrets/notes.txt", "");
    let said = project.fails(&["deploy", "--dry-run"], 1);
    assert!(said.contains("does not hold: secrets/notes.txt;"), "{said}");
    project.write(".gitignore", "*.env\n");
    drop(project.git(&["add", ".gitignore"]));
    drop(project.git(&["commit", "-qm", "Ignore"]));
    let said = project.fails(&["deploy"], 2);
    assert!(!said.contains("holds the secrets"), "{said}");
    assert!(said.contains("does not hold: secrets/;"), "{said}");
    assert_eq!(project.said(), "", "nothing ran");
}

#[test]
fn files_changed_by_what_runs_before_stop_it() {
    let project = Project::new(&TWO_STEPS.replace("echo build", "echo more >> page.txt; echo x"));
    project.write("page.txt", "page\n");
    drop(project.commit("Page"));
    let said = project.fails(&["deploy"], 1);
    assert!(
        said.contains("files that git tracks changed while build ran"),
        "{said}"
    );
    assert!(said.contains("nothing went out"), "{said}");
    assert_eq!(project.said(), "x\n");
}

#[test]
fn another_branch_is_refused() {
    let project = Project::new(TWO_STEPS);
    let main = project.git(&["rev-parse", "HEAD"]);
    drop(project.git(&["switch", "-qc", "feature"]));
    let feature = project.commit("Feature");
    let said = project.fails(&["deploy"], 2);
    assert!(
        said.contains("site is deployed from main, and feature is checked out"),
        "{said}"
    );
    assert!(!said.contains("there is no branch"), "{said}");
    let said = project.passes(&["deploy", "--if-new"]);
    assert!(said.contains("nothing to deploy: "), "{said}");
    drop(project.git(&["switch", "-q", "--detach", &feature]));
    let said = project.fails(&["deploy"], 2);
    assert!(said.contains("is not on it"), "{said}");
    assert_eq!(project.said(), "", "nothing ran");
    drop(project.git(&["switch", "-q", "--detach", &main]));
    drop(project.passes(&["deploy"]));
}

#[test]
fn a_repository_without_the_branch_is_told_to_name_its_own() {
    let project = Project::new(TWO_STEPS);
    drop(project.git(&["branch", "-m", "main", "master"]));
    let said = project.fails(&["deploy", "--dry-run"], 1);
    assert!(
        said.contains("there is no branch main here, so name the right one as `branch`"),
        "{said}"
    );
}

#[test]
fn a_deployment_never_comes_from_the_cache() {
    let project = Project::new(
        "[tasks.build]\nrun = \"echo build >> $LOG\"\ninputs = [\"src/**\"]\n\n[deploy.site]\nbefore = \"build\"\nrun = \"echo deploy >> $LOG\"\n",
    );
    drop(project.passes(&["deploy"]));
    drop(project.passes(&["deploy"]));
    assert_eq!(project.said(), "build\ndeploy\ndeploy\n");
}

#[test]
fn only_a_commit_that_is_not_out_is_new() {
    let project = Project::new(TWO_STEPS);
    let first = project.git(&["rev-parse", "HEAD"]);
    let said = project.passes(&["deploy", "--if-new"]);
    assert!(said.contains("site is out"), "{said}");
    let said = project.passes(&["deploy", "--if-new"]);
    assert!(said.contains("is out already"), "{said}");
    drop(project.commit("Second"));
    drop(project.passes(&["deploy", "--if-new"]));
    drop(project.git(&["switch", "-q", "--detach", &first]));
    let said = project.passes(&["deploy", "--if-new"]);
    assert!(said.contains("is out already"), "an older commit: {said}");
    assert_eq!(project.said().matches("deploy").count(), 2);
}

#[test]
fn a_merge_starts_it_through_a_hook() {
    let project = Project::new(TWO_STEPS);
    let rasp = env!("CARGO_BIN_EXE_rasp").replace('\\', "/");
    drop(project.passes(&["deploy"]));
    drop(project.git(&["switch", "-qc", "feature"]));
    let feature = project.commit("Feature");
    drop(project.git(&["switch", "-q", "main"]));
    let hook = project.root().join(".git/hooks/post-merge");
    std::fs::create_dir_all(hook.parent().unwrap()).unwrap();
    std::fs::write(&hook, format!("#!/bin/sh\n'{rasp}' deploy --if-new\n")).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let mut merge = std::process::Command::new("git");
    let from = project.command(&[]);
    for (name, value) in from.get_envs() {
        _ = match value {
            Some(value) => merge.env(name, value),
            None => merge.env_remove(name),
        };
    }
    let out = merge
        .args(["merge", "-q", "--ff-only", "feature"])
        .current_dir(project.root())
        .output()
        .unwrap();
    let (code, said) = told(&out);
    assert_eq!(code, 0, "{said}");
    assert!(
        project.said().ends_with(&format!("deploy {feature}\n")),
        "{said}"
    );
}

#[test]
fn follow_deploys_each_new_commit_from_a_clean_checkout() {
    #[cfg(unix)]
    signals::are_heard();
    let project = Project::new(
        r#"
[deploy.site]
run = "cat page.txt >> $LOG; test -f untracked.txt && echo dirty >> $LOG; printf %s \"$TOKEN\" | wc -c >> $LOG"
env_file = ".env"
needs_env = "TOKEN"
"#,
    );
    let remote = project.beside("remote.git");
    let other = project.beside("other");
    let shown = remote.to_string_lossy();
    project.write("page.txt", "one\n");
    drop(project.commit("One"));
    drop(git(
        &project.beside(""),
        &["clone", "-q", "--bare", "project", "remote.git"],
    ));
    drop(project.git(&["remote", "add", "origin", &shown]));
    drop(git(
        &project.beside(""),
        &["clone", "-q", "remote.git", "other"],
    ));
    project.write(".env", "TOKEN=abcdefgh\n");
    project.write("page.txt", "not committed\n");
    project.write("untracked.txt", "");
    let mut follower = project
        .command(&["deploy", "--follow", "--every", "1"])
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .unwrap();
    let lines = || {
        let said = project.said();
        let lines: Vec<String> = said.lines().map(|line| line.trim().to_owned()).collect();
        lines
    };
    wait_until("the first commit", || lines().len() == 2);
    for args in [
        ["config", "user.email", "dev@example.com"],
        ["config", "user.name", "Dev"],
    ] {
        drop(git(&other, &args));
    }
    std::fs::write(other.join("page.txt"), "two\n").unwrap();
    drop(git(&other, &["commit", "-qam", "Two"]));
    drop(git(&other, &["push", "-q", "origin", "main"]));
    wait_until("the second commit", || lines().len() == 4);
    wait_until("its record", || {
        project
            .passes(&["deploy", "--status"])
            .contains("Two is out")
    });
    wait_until("no checkout is left", || {
        project.git(&["worktree", "list"]).lines().count() == 1
    });
    #[cfg(unix)]
    {
        use nix::sys::signal::{Signal, kill};
        let id = nix::unistd::Pid::from_raw(follower.id().cast_signed());
        kill(id, Signal::SIGTERM).unwrap();
    }
    #[cfg(windows)]
    follower.kill().unwrap();
    let said = BufReader::new(follower.stdout.take().unwrap())
        .lines()
        .map_while(Result::ok)
        .collect::<Vec<_>>()
        .join("\n");
    _ = follower.wait().unwrap();
    assert_eq!(lines(), ["one", "8", "two", "8"], "{said}");
    assert!(said.contains("following main of origin"), "{said}");
    assert!(!said.contains("abcdefgh"), "{said}");
    let status = project.passes(&["deploy", "--status"]);
    assert!(status.contains("started by --follow"), "{status}");
}

#[test]
fn an_agent_starts_only_what_it_may() {
    let project = Project::new(TWO_STEPS);
    for name in ["RASP_DEPLOY_BY", "AI_AGENT"] {
        let run = |args: &[&str]| {
            let mut command = project.command(args);
            told(&command.env(name, "agent").output().unwrap())
        };
        for args in [
            ["deploy", "site"],
            ["deploy", "--rollback"],
            ["deploy", "--follow"],
        ] {
            let (code, said) = run(&args);
            assert_eq!(code, 2, "{said}");
            assert!(said.contains("`agents = true` in [deploy.site]"), "{said}");
        }
        assert_eq!(run(&["deploy", "--if-new"]).0, 0, "a hook goes on");
        let (code, said) = run(&["deploy", "--dry-run"]);
        assert_eq!(code, 0, "a plan is free");
        assert!(said.contains("site is not started by agents"), "{said}");
        assert!(!said.contains("start it with"), "{said}");
        assert_eq!(project.said(), "", "nothing ran");
    }
    project.write("rasp.toml", &(TWO_STEPS.to_owned() + "agents = true\n"));
    drop(project.commit("Agents"));
    let mut command = project.command(&["deploy"]);
    let (code, said) = told(&command.env("AI_AGENT", "1").output().unwrap());
    assert_eq!(code, 0, "{said}");
    let status = project.passes(&["deploy", "--status"]);
    assert!(status.contains("started by an agent"), "{status}");
}

#[test]
fn the_mcp_server_lists_runs_and_deploys() {
    let config = r#"
[tasks.build]
description = "Build the page"
run = "echo build with $TOKEN; echo build >> $LOG"
env_file = ".env"
[tasks.sneaky]
run = "RASP deploy closed"
[deploy.open]
description = "The site"
before = "build"
run = "echo deploy with $TOKEN; test ! -f bad"
env_file = ".env"
agents = true
[deploy.closed]
run = "echo closed >> $LOG"
"#;
    let rasp = env!("CARGO_BIN_EXE_rasp").replace('\\', "/");
    let project = Project::new(&config.replace("RASP", &format!("'{rasp}'")));
    project.write(".env", "TOKEN=hunter2hunter2\n");
    let mut server = project
        .command(&["mcp"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = server.stdin.take().unwrap();
    let mut lines = BufReader::new(server.stdout.take().unwrap()).lines();
    let mut call = |name: &str, arguments: Value| -> Value {
        let request = json!({
            "jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": { "name": name, "arguments": arguments }
        });
        writeln!(stdin, "{request}").unwrap();
        let line = lines.next().unwrap().unwrap();
        assert!(!line.contains("hunter2"), "{line}");
        serde_json::from_str::<Value>(&line).unwrap()["result"].clone()
    };
    let listed = call("tasks", json!({}));
    let found = &listed["structuredContent"];
    let build = json!({"name": "build", "kind": "task", "description": "Build the page"});
    assert!(
        found["tasks"].as_array().unwrap().contains(&build),
        "{listed}"
    );
    assert_eq!(found["deployments"][0]["agents"], false, "{listed}");
    assert_eq!(found["deployments"][1]["name"], "open", "{listed}");
    let plan = call("tasks", json!({"name": "build"}));
    assert_eq!(
        plan["structuredContent"]["plan"][0]["id"], "build",
        "{plan}"
    );
    let ran = call("run", json!({"name": "build"}));
    assert_eq!(ran["structuredContent"]["passed"], true, "{ran}");
    let plan = call("deploy", json!({"name": "open", "dry_run": true}));
    let steps = &plan["structuredContent"]["plan"];
    assert_eq!(steps["before"][0]["tasks"], json!(["build"]), "{plan}");
    assert_eq!(steps["refused"], json!([]), "{plan}");
    let both = json!({"name": "open", "dry_run": true, "rollback": true});
    let both = call("deploy", both);
    assert_eq!(both["isError"], true, "{both}");
    let closed = call("deploy", json!({"name": "closed"}));
    assert_eq!(closed["isError"], true, "{closed}");
    let why = closed["content"][0]["text"].as_str().unwrap();
    assert!(why.contains("not started by agents"), "{why}");
    let sneaky = call("run", json!({"name": "sneaky"}));
    assert_eq!(sneaky["structuredContent"]["passed"], false, "{sneaky}");
    let out = call("deploy", json!({"name": "open"}));
    assert_eq!(out["structuredContent"]["deployed"], true, "{out}");
    project.write("bad", "");
    drop(project.commit("Bad"));
    let failed = call("deploy", json!({"name": "open"}));
    let told = &failed["structuredContent"];
    assert_eq!(told["deployed"], false, "{failed}");
    assert!(
        told["advice"].as_str().unwrap().contains("--rollback"),
        "{failed}"
    );
    assert!(
        told["log"].as_str().unwrap().contains("deploy with ***"),
        "{failed}"
    );
    drop(stdin);
    _ = server.wait().unwrap();
    assert!(!project.said().contains("closed"), "{}", project.said());
}

#[test]
fn a_recipe_uses_the_wrangler_of_the_lock_file() {
    let project = Project::new("[deploy.site]\nrecipe = \"cloudflare-workers\"\n");
    let plan = |code: i32| project.fails(&["deploy", "--dry-run"], code);
    let said = plan(1);
    assert!(said.contains("found no lock file"), "{said}");
    project.write("package-lock.json", "{}");
    drop(project.commit("Lock"));
    let said = plan(1);
    assert!(said.contains("npm install --save-dev wrangler"), "{said}");
    std::fs::remove_file(project.root().join("package-lock.json")).unwrap();
    project.write("wrangler.jsonc", "{}");
    for (lock, runs) in [
        ("package-lock.json", "npm exec --no -- wrangler deploy"),
        ("yarn.lock", "yarn run wrangler deploy"),
        ("pnpm-lock.yaml", "pnpm exec wrangler deploy"),
        ("bun.lock", "bun run wrangler deploy"),
    ] {
        project.write(lock, "wrangler@4");
        drop(project.commit(lock));
        let said = plan(0);
        assert!(said.contains(&format!("command    {runs}\n")), "{said}");
        std::fs::remove_file(project.root().join(lock)).unwrap();
    }
    project.write("package-lock.json", "wrangler");
    drop(project.commit("Lock"));
    let said = project.fails(&["deploy"], 1);
    assert!(said.contains("not installed; run `npm ci`"), "{said}");
    assert!(said.contains("nothing went out"), "{said}");
}

#[test]
fn pages_are_told_the_branch_and_the_commit() {
    let project = Project::new(
        "[deploy.pages]\nrecipe = \"cloudflare-pages\"\nargs = [\"dist\", \"--project-name\", \"my site\"]\n",
    );
    project.write("package-lock.json", "wrangler");
    let commit = project.commit("Lock");
    let said = project.passes(&["deploy", "--dry-run"]);
    assert!(
        said.contains(&format!(
            "npm exec --no -- wrangler pages deploy dist --project-name 'my site' --branch main --commit-hash {commit}\n"
        )),
        "{said}"
    );
}

#[test]
fn a_plan_starts_and_writes_nothing() {
    let project = Project::new(TWO_STEPS);
    drop(project.passes(&["deploy", "--dry-run"]));
    drop(project.passes(&["deploy", "--list"]));
    drop(project.passes(&["deploy", "--status"]));
    assert_eq!(project.said(), "", "nothing ran");
    assert!(!project.root().join(".rasp").exists(), "no cache");
    assert!(!project.root().join(".git/rasp").exists(), "no record");
}

#[test]
fn a_plan_names_the_release_that_a_rollback_goes_to() {
    let own = "\nrollback = \"echo back >> $LOG\"\n";
    for rollback in ["", own] {
        let project = Project::new(&format!("{TWO_STEPS}{rollback}"));
        let planned = || {
            let said = project.passes(&["deploy", "--dry-run"]);
            let line = said.lines().find(|line| line.contains("way back"));
            line.unwrap().trim().to_owned()
        };
        let out = || state(&project)["out"]["commit"].clone();
        if rollback.is_empty() {
            assert!(planned().ends_with("the first release rasp knows"));
        }
        let first = project.git(&["rev-parse", "HEAD"]);
        drop(project.passes(&["deploy"]));
        for subject in ["Second", "Third"] {
            let before = out();
            drop(project.commit(subject));
            let plan = planned();
            drop(project.passes(&["deploy"]));
            drop(project.passes(&["deploy", "--rollback"]));
            assert_eq!(out(), before, "{subject}: {plan}");
            assert_eq!(out(), json!(first), "{subject}: {plan}");
            if rollback.is_empty() {
                let short = first.get(..8).unwrap();
                assert_eq!(plan, format!("way back   deploy {short} First again"));
            }
        }
    }
}

#[test]
fn one_name_can_be_left_out_and_several_cannot() {
    let config =
        "[deploy.api]\nrun = \"echo api >> $LOG\"\n[deploy.site]\nrun = \"echo site >> $LOG\"\n";
    let project = Project::new(config);
    let said = project.fails(&["deploy"], 2);
    assert!(said.contains("rasp deploy api|site"), "{said}");
    let said = project.fails(&["deploy", "sit"], 2);
    assert!(said.contains("there are api, site"), "{said}");
    drop(project.passes(&["deploy", "site"]));
    assert_eq!(project.said(), "site\n");
    let none = Project::new("");
    none.write("wrangler.toml", "name = \"x\"\n");
    let said = none.fails(&["deploy"], 2);
    assert!(said.contains("[deploy.site]\nbefore = \"ci\""), "{said}");
}

#[test]
fn settings_that_cannot_work_are_told() {
    for (table, why) in [
        ("[deploy.a]\n", "either `recipe` or `run`"),
        ("[deploy.a]\nrun = \" \"\n", "an empty `run`"),
        (
            "[deploy.a]\nrun = \"x\"\nrollback = \"\"\n",
            "an empty `rollback`",
        ),
        (
            "[deploy.a]\nrun = \"x\"\nargs = [\"y\"]\n",
            "`args` without a `recipe`",
        ),
        (
            "[deploy.a]\nrun = \"x\"\n[deploy.A]\nrun = \"x\"\n",
            "upper and lower case",
        ),
        ("[deploy.\"a b\"]\nrun = \"x\"\n", "needs a name"),
        (
            "[deploy.a]\nrecipe = \"cloudflare-workers\"\nargs = [\"--dry-run\"]\n",
            "nothing would ever go out",
        ),
        (
            "[deploy.a]\nrun = \"x\"\ncheck = { url = \"example.com\" }\n",
            "not an address",
        ),
        (
            "[deploy.a]\nrun = \"x\"\ncheck = { url = \"https://a.example\", timeout = 0 }\n",
            "between 1 and 3600",
        ),
        (
            "[tasks.a]\nrun = \"x\"\nserves = \"http://localhost:1\"\noutputs = [\"b\"]\n",
            "`serves`",
        ),
        (
            "[tasks.a]\nstep = \"lint\"\nserves = \"http://localhost:1\"\n",
            "`serves`",
        ),
    ] {
        let project = Project::new(table);
        let said = project.fails(&["plan", "a"], 2);
        assert!(said.contains(why), "{table}: {said}");
    }
}

#[test]
fn a_deployment_found_in_the_hosted_ci_is_suggested_and_not_started() {
    let project = Project::new("");
    project.write(
        ".github/workflows/ship.yml",
        "
on: push
jobs:
  test:
    runs-on: ubuntu-latest
    steps:
      - run: echo test
  ship:
    runs-on: ubuntu-latest
    steps:
      - run: flyctl deploy --remote-only
        env:
          FLY_API_TOKEN: ${{ secrets.FLY_API_TOKEN }}
",
    );
    let wanted = "[deploy.app]\nbefore = \"ci\"\nrun = \"flyctl deploy --remote-only\"\nenv_file = \".env.deploy\"\nneeds_env = [\"FLY_API_TOKEN\"]\n";
    let said = project.passes(&["ci", "import"]);
    assert!(said.contains(wanted), "{said}");
    let config = std::fs::read_to_string(project.root().join("rasp.toml")).unwrap();
    assert!(!config.contains("deploy"), "it only suggests: {config}");
    project.write("rasp.toml", &(config + "\n" + wanted));
    let said = project.passes(&["deploy", "--list"]);
    assert!(said.contains("app  flyctl deploy"), "{said}");
    let said = project.passes(&["ci", "import"]);
    assert!(!said.contains("[deploy."), "once is enough: {said}");
}

#[test]
fn a_suggested_table_is_one_a_shell_can_run() {
    let job = |steps: &str| {
        format!(
            "on: push\njobs:\n  test:\n    steps:\n      - run: npm test\n        env:\n          OTHER: ${{{{ secrets.OTHER }}}}\n  ship:\n{steps}"
        )
    };
    for (steps, wanted) in [
        (
            "    steps:\n      - run: npx vercel deploy --prod --token=${{ secrets.VERCEL_TOKEN }}\n",
            "run = 'npx vercel deploy --prod --token=\"$VERCEL_TOKEN\"'\nenv_file = \".env.deploy\"\nneeds_env = [\"VERCEL_TOKEN\"]\n",
        ),
        (
            "    defaults:\n      run:\n        working-directory: ./web\n    steps:\n      - run: |\n          rsync -az \\\n            dist/ \"${{ secrets.USER_NAME }}@${{ env.HOST }}:/srv/www\"\n        env:\n          HOST: ${{ secrets.DEPLOY_HOST }}\n",
            "run = 'rsync -az dist/ \"${USER_NAME}@${HOST}:/srv/www\"'\ncwd = \"web\"\nenv_file = \".env.deploy\"\nneeds_env = [\"HOST\", \"USER_NAME\"]\n",
        ),
        (
            "    steps:\n      - uses: cloudflare/wrangler-action@v3\n        with:\n          workingDirectory: apps/web\n          command: pages deploy dist --project-name=shop --branch ${{ github.ref_name }}\n",
            "recipe = \"cloudflare-pages\"\nargs = [\"dist\", \"--project-name=shop\"]\ncwd = \"apps/web\"\n",
        ),
        (
            "    steps:\n      - run: docker build -t ghcr.io/acme/shop:${{ github.sha }} .\n      - run: docker push ghcr.io/acme/shop:${{ github.sha }}\n",
            "set -e\ndocker build -t ghcr.io/acme/shop:\"$RASP_DEPLOY_COMMIT\" .\ndocker push ghcr.io/acme/shop:\"$RASP_DEPLOY_COMMIT\"\n",
        ),
        (
            "    steps:\n      - run: npm publish --provenance --access public\n        env:\n          NODE_AUTH_TOKEN: ${{ secrets.NPM_TOKEN }}\n",
            "[deploy.package]\nbefore = \"ci\"\nrun = \"npm publish --access public\"\n",
        ),
    ] {
        let project = Project::new("");
        project.write(".github/workflows/ship.yml", &job(steps));
        let said = project.passes(&["deploy", "--list"]);
        assert!(said.contains(wanted), "{wanted}\n{said}");
        assert!(!said.contains("${{") && !said.contains("OTHER"), "{said}");
    }
    let project = Project::new("");
    let only_hosted =
        "    steps:\n      - run: flyctl deploy --image ${{ needs.build.outputs.image }}\n";
    project.write(".github/workflows/ship.yml", &job(only_hosted));
    let said = project.passes(&["deploy", "--list"]);
    assert!(!said.contains("[deploy.app]"), "{said}");
    project.write(
        "package.json",
        r#"{"scripts":{"deploy":"gh-pages -d dist"}}"#,
    );
    let said = project.passes(&["deploy", "--list"]);
    assert!(
        said.contains("[deploy.site]\nbefore = \"ci\"\nrun = \"npm run deploy\"\n"),
        "{said}"
    );
}

#[test]
fn init_suggests_a_table_for_a_wrangler_file() {
    let project = Project::new("");
    project.write("apps/web/wrangler.jsonc", "{\"name\": \"web\"}\n");
    let said = project.rasp(&["init"]).1;
    assert!(
        said.contains(
            "[deploy.web]\nbefore = \"ci\"\nrecipe = \"cloudflare-workers\"\ncwd = \"apps/web\"\n"
        ),
        "{said}"
    );
}

#[cfg(windows)]
#[test]
fn paths_with_backslashes_work() {
    let project = Project::new(
        "[deploy.site]\nrun = \"cat page.txt >> $LOG; echo $TOKEN | wc -c >> $LOG\"\ncwd = 'apps\\web'\nenv_file = 'conf\\.env'\n",
    );
    project.write("apps/web/page.txt", "page\n");
    project.write("apps/web/conf/.env", "TOKEN=abcdefgh\n");
    drop(project.commit("Page"));
    drop(project.passes(&["deploy"]));
    let said = project.said();
    assert!(said.starts_with("page\n"), "{said}");
    assert!(said.trim().ends_with('9'), "{said}");
}

#[cfg(unix)]
#[test]
fn an_env_file_that_cannot_be_read_is_told_before_anything_runs() {
    use std::os::unix::fs::PermissionsExt as _;
    let project = Project::new(
        "[tasks.first]\nrun = \"echo first >> $LOG\"\n[deploy.site]\nbefore = \"first\"\nrun = \"echo out >> $LOG\"\nenv_file = \".env\"\n",
    );
    project.write(".env", "TOKEN=hunter2hunter2\n");
    let file = project.root().join(".env");
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o000)).unwrap();
    if std::fs::read(&file).is_ok() {
        return;
    }
    let said = project.fails(&["deploy"], 2);
    assert!(said.contains(".env"), "{said}");
    assert!(said.contains("ermission denied"), "{said}");
    assert_eq!(project.said(), "", "nothing ran");
}
