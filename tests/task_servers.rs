#[path = "support/project.rs"]
mod project;

use project::{Project, serve, told};

fn with_server(run: &str, look: &str) -> (Project, String) {
    let project = Project::new("");
    let live = project.beside("live");
    std::fs::write(&live, "broken").unwrap();
    let address = serve(live.clone());
    let live = live.to_string_lossy().replace('\\', "/");
    let run = run.replace("LIVE", &live);
    project.write(".env", "TOKEN=hunter2hunter2\n");
    project.write(
        "rasp.toml",
        &format!(
            r#"
[tasks.serve]
run = """{run}"""
serves = "{address}"
env_file = ".env"
[tasks.look]
run = "{look}"
deps = ["serve"]
[pipelines.site]
tasks = ["look"]
"#
        ),
    );
    (project, live)
}

#[test]
fn a_server_runs_as_long_as_the_tasks_that_need_it() {
    let (project, live) = with_server(
        "echo serve $$ >> $LOG; echo ready > LIVE; exec sleep 300",
        "echo look >> $LOG",
    );
    let said = project.passes(&["run", "site"]);
    assert!(said.contains("✓ serve"), "{said}");
    let log = project.said();
    let mut lines = log.lines();
    let started = lines.next().unwrap().strip_prefix("serve ").unwrap();
    assert_eq!(lines.next(), Some("look"), "{log}");
    #[cfg(unix)]
    {
        let id = nix::unistd::Pid::from_raw(started.parse().unwrap());
        let is_there = nix::sys::signal::kill(id, None).is_ok();
        assert!(!is_there, "the server still runs");
    }
    #[cfg(windows)]
    assert!(!started.is_empty(), "{log}");
    std::fs::write(live, "broken").unwrap();
    let plan = project.passes(&["plan", "site"]);
    assert!(plan.contains("serve  uncached"), "{plan}");
    drop(project.passes(&["run", "site"]));
    assert_eq!(
        project.said().matches("serve").count(),
        2,
        "it is never cached"
    );
}

#[test]
fn a_server_that_something_else_answers_for_is_refused() {
    let (project, live) = with_server("echo serve >> $LOG", "echo look >> $LOG");
    std::fs::write(live, "another").unwrap();
    let said = project.fails(&["run", "site"], 1);
    assert!(said.contains("something answers at http://"), "{said}");
    assert_eq!(project.said(), "", "nothing ran");
}

#[test]
fn a_server_that_ends_early_is_a_failure() {
    let (project, _) = with_server("echo no port for $TOKEN; exit 3", "echo look >> $LOG");
    let said = project.fails(&["run", "site"], 1);
    assert!(said.contains("no port for ***"), "{said}");
    assert!(
        said.contains("it ended with exit 3 before http://"),
        "{said}"
    );
    assert_eq!(project.said(), "", "what needs it did not run");
}

#[test]
fn a_failure_shows_what_the_server_said_last() {
    let (project, _) = with_server(
        "echo asked by $TOKEN; echo ready > LIVE; exec sleep 300",
        "exit 1",
    );
    let out = project.command(&["run", "site"]).output().unwrap();
    let (code, said) = told(&out);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("last lines of the server serve"), "{said}");
    assert!(said.contains("asked by ***"), "{said}");
}
