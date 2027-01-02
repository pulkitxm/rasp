use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::channel;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use serde_json::value::RawValue;

use super::{Kept, Known, Server, State};
use crate::daemon::place::Place;
use crate::daemon::wire::{Job, Shadow};
use crate::daemon::world::{self, World};

struct Scene {
    dir: tempfile::TempDir,
    top: PathBuf,
}

impl Scene {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let top = dir.path().canonicalize().unwrap();
        let scene = Self { dir, top };
        for name in [".git/index", "a.ts", "b.ts"] {
            scene.write(name);
        }
        scene
    }

    fn write(&self, name: &str) {
        let path = self.top.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "x").unwrap();
    }

    fn job(&self) -> Job {
        Job {
            key: "key".to_owned(),
            root: self.top.clone(),
            rules: Vec::new(),
        }
    }

    fn server(&self) -> Server {
        let world = World::build(&self.top, &self.top, 1).unwrap();
        let nowhere = self.dir.path().join("socket");
        Server {
            top: self.top.clone(),
            identity: world::identity(&self.top).unwrap(),
            place: Place {
                socket: nowhere.clone(),
                lock: nowhere,
            },
            socket: (0, 0),
            started: Instant::now(),
            state: Mutex::new(State {
                version: world.version(),
                world: Some(world),
                refused: None,
                refused_until: None,
                swept: None,
                pace: Duration::ZERO,
                slow: false,
                overdue: false,
                known: vec![Known {
                    job: self.job(),
                    used: Instant::now(),
                    kept: Kept::Wanted,
                }],
                asked: Instant::now(),
                served: 0,
                missed: 0,
                watching: false,
            }),
            events: Mutex::new(channel().0),
            signalled: AtomicBool::new(false),
            stopping: AtomicBool::new(false),
        }
    }

    fn shadow(&self, files: &[&str]) -> Shadow<Box<RawValue>> {
        Shadow {
            build: String::new(),
            key: "key".to_owned(),
            outcome: RawValue::from_string("{}".to_owned()).unwrap(),
            files: files.iter().map(|name| self.top.join(name)).collect(),
            dirs: vec![self.top.clone()],
            left_out: Vec::new(),
            unseen: Vec::new(),
            large: false,
            nested: false,
            reads_more: false,
        }
    }
}

fn version(server: &Server) -> u64 {
    let state = server.state.lock().unwrap_or_else(PoisonError::into_inner);
    state.world.as_ref().unwrap().version()
}

fn answered(server: &Server) -> bool {
    matches!(server.state().known.first().unwrap().kept, Kept::Answer(_))
}

fn away_and_back(path: &Path) {
    let aside = path.with_extension("aside");
    std::fs::rename(path, &aside).unwrap();
    std::fs::rename(&aside, path).unwrap();
}

#[test]
fn an_answer_of_a_quiet_tree_is_kept() {
    let scene = Scene::new();
    let server = scene.server();
    let begun = version(&server);
    assert!(server.keep(&scene.job(), Ok(scene.shadow(&["a.ts", "b.ts"])), begun));
    assert!(answered(&server));
}

#[test]
fn an_answer_is_not_kept_when_a_file_was_away_for_a_moment() {
    let scene = Scene::new();
    let server = scene.server();
    let begun = version(&server);
    away_and_back(&scene.top.join("b.ts"));
    assert!(!server.keep(&scene.job(), Ok(scene.shadow(&["a.ts"])), begun));
    assert!(!answered(&server));
    assert!(matches!(
        server.state().known.first().unwrap().kept,
        Kept::Wanted
    ));
}

#[test]
fn an_answer_is_not_kept_when_a_folder_above_had_rules_for_a_moment() {
    let mut scene = Scene::new();
    let above = scene.top.clone();
    scene.top = above.join("project");
    for name in [".git/index", "a.ts"] {
        scene.write(name);
    }
    let server = scene.server();
    let begun = version(&server);
    server.state().world.as_mut().unwrap().listen_above();
    std::fs::write(above.join(".gitignore"), "a.ts").unwrap();
    std::fs::remove_file(above.join(".gitignore")).unwrap();
    assert!(!server.keep(&scene.job(), Ok(scene.shadow(&["a.ts"])), begun));
    assert!(!answered(&server));
    server.state().world.as_mut().unwrap().listen_above();
    let begun = version(&server);
    std::fs::write(above.join("other"), "").unwrap();
    assert!(server.keep(&scene.job(), Ok(scene.shadow(&["a.ts"])), begun));
    assert!(answered(&server));
}

#[test]
fn a_file_that_was_only_there_for_a_moment_does_not_end_the_answers() {
    let scene = Scene::new();
    let server = scene.server();
    let begun = version(&server);
    scene.write(".a.ts.swp");
    std::fs::remove_file(scene.top.join(".a.ts.swp")).unwrap();
    let shadow = scene.shadow(&[".a.ts.swp", "a.ts", "b.ts"]);
    assert!(!server.keep(&scene.job(), Ok(shadow), begun));
    std::thread::sleep(super::QUIET * 2);
    assert!(server.state().sweep(Instant::now()));
    let begun = version(&server);
    assert!(server.keep(&scene.job(), Ok(scene.shadow(&["a.ts", "b.ts"])), begun));
    assert!(answered(&server));
}

#[test]
fn a_run_that_cannot_wait_for_the_comparison_counts_and_says_so() {
    let scene = Scene::new();
    let server = scene.server();
    let begun = version(&server);
    assert!(server.keep(&scene.job(), Ok(scene.shadow(&["a.ts", "b.ts"])), begun));
    let ask = |patience| {
        let arrived = Instant::now();
        let found = server
            .check(&scene.job(), server.identity, arrived, patience)
            .unwrap();
        assert_eq!(server.state().asked, arrived);
        found.is_some()
    };
    server.state().pace = Duration::from_millis(300);
    assert!(!ask(Duration::from_millis(250)));
    let status = server.status();
    assert_eq!((status.served, status.missed), (0, 1));
    assert_eq!(status.refused.as_deref(), Some(super::SLOW));
    assert!(ask(Duration::from_secs(20)));
    assert_eq!(server.status().refused, None);
}

#[test]
fn a_failed_run_in_the_background_is_tried_again_later() {
    let scene = Scene::new();
    let server = scene.server();
    let failed = |when| {
        let mut state = server.state();
        state.known.first_mut().unwrap().kept = Kept::Failed(1, when);
        state.want(scene.job());
        matches!(state.known.first().unwrap().kept, Kept::Wanted)
    };
    assert!(!failed(Instant::now()));
    assert!(failed(Instant::now().checked_sub(super::RETRY).unwrap()));
}

#[test]
fn an_answer_too_large_to_keep_is_not_asked_for_again_soon() {
    let scene = Scene::new();
    let server = scene.server();
    let version = server.state().version;
    let shadow = Shadow {
        large: true,
        ..scene.shadow(&["a.ts"])
    };
    assert!(server.keep(&scene.job(), Ok(shadow), version));
    assert_eq!(server.status().answers, 0);
    assert_eq!(server.status().refused.as_deref(), Some(super::LARGE));
    let wanted = |when| {
        let mut state = server.state();
        state.known.first_mut().unwrap().kept = Kept::Large(when);
        state.want(scene.job());
        matches!(state.known.first().unwrap().kept, Kept::Wanted)
    };
    assert!(!wanted(Instant::now().checked_sub(super::RETRY).unwrap()));
    assert!(wanted(Instant::now().checked_sub(super::REFUSED).unwrap()));
}
