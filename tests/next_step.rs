#[path = "support/project.rs"]
mod project;

use project::Project;

#[test]
fn a_name_that_is_not_there_comes_with_the_next_step() {
    let project = Project::new("[deploy.site]\nrun = 'echo out'\n");
    let said = project.fails(&["run", "build"], 2);
    let told = "to add it, put `run = \"...\"` under [tasks.build] in rasp.toml";
    assert!(said.contains(told), "{said}");
    let said = project.fails(&["run", "site"], 2);
    assert!(said.contains("start it with `rasp deploy site`"), "{said}");
}

#[test]
fn a_deployment_without_git_says_how_to_go_on() {
    let project = Project::new("[deploy.site]\nrun = 'echo out'\n");
    let said = project.fails(&["deploy", "--follow"], 2);
    assert!(said.contains("git remote add origin ADDRESS"), "{said}");
    std::fs::rename(project.root().join(".git"), project.beside("gone")).unwrap();
    let said = project.fails(&["deploy"], 2);
    assert!(said.contains("make one with `git init`"), "{said}");
}

#[test]
fn a_deployment_that_is_not_there_comes_with_the_next_step() {
    let project = Project::new("[tasks.build]\nrun = 'echo built'\n");
    for said in [
        project.passes(&["deploy", "--list"]),
        project.fails(&["deploy"], 2),
    ] {
        assert!(
            said.contains("no [deploy.NAME] table; add one that says what to run: https://"),
            "{said}"
        );
    }
    let project = Project::new("[deploy.site]\nrun = 'echo out'\n");
    let said = project.fails(&["deploy", "shop"], 2);
    assert!(said.contains("named `shop`; there is site"), "{said}");
}
