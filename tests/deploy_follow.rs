#[path = "support/project.rs"]
mod project;

use std::process::{Child, Stdio};
use std::time::{Duration, Instant};

use project::{Project, git};

fn wait_until(what: &str, is_so: impl Fn() -> bool) {
    let started = Instant::now();
    while !is_so() {
        assert!(started.elapsed() < Duration::from_secs(60), "{what}");
        std::thread::sleep(Duration::from_millis(30));
    }
}

fn following(run: &str) -> (Project, Child) {
    let project = Project::new(&format!("[deploy.site]\nrun = '{run}'\n"));
    drop(git(
        &project.beside(""),
        &["clone", "-q", "--bare", "project", "remote.git"],
    ));
    drop(project.git(&["remote", "add", "origin", "../remote.git"]));
    let said = std::fs::File::create(project.beside("said")).unwrap();
    let follower = project
        .command(&["deploy", "--follow", "--every", "1"])
        .stdout(said.try_clone().unwrap())
        .stderr(Stdio::from(said))
        .spawn()
        .unwrap();
    (project, follower)
}

fn said(project: &Project) -> String {
    std::fs::read_to_string(project.beside("said")).unwrap()
}

#[test]
fn a_remote_that_is_gone_is_told_once_with_the_reason() {
    let (project, mut follower) = following("echo out >> \"$LOG\"");
    wait_until("the first commit", || project.said() == "out\n");
    let (here, away) = (project.beside("remote.git"), project.beside("away.git"));
    wait_until("the remote is gone", || {
        std::fs::rename(&here, &away).is_ok()
    });
    wait_until("it is told", || said(&project).contains("cannot fetch"));
    std::thread::sleep(Duration::from_secs(3));
    std::fs::rename(&away, &here).unwrap();
    wait_until("it is back", || said(&project).contains("answers again"));
    follower.kill().unwrap();
    _ = follower.wait().unwrap();
    let said = said(&project);
    assert_eq!(said.matches("does not appear to be").count(), 1, "{said}");
    let (_, reason) = said.split_once("cannot fetch main").unwrap();
    assert!(reason.contains("does not appear to be"), "{said}");
}
