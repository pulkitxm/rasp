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
            paths: Vec::new(),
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
