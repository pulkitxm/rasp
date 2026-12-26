use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::{Clock, World};

type Step = fn(&Scene);

fn since_epoch() -> Duration {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap()
}

struct Scene {
    dir: tempfile::TempDir,
    top: PathBuf,
}

impl Scene {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let top = dir.path().canonicalize().unwrap().join("top");
        let scene = Self { dir, top };
        scene.write(".git/info/exclude", "");
        scene.write("a.ts", "a");
        scene.write("src/b.ts", "b");
        scene
    }

    fn write(&self, name: &str, text: &str) {
        let path = self.top.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn world(&self) -> World {
        World::build(&self.top, &self.top, 1).unwrap()
    }

    fn settled(&self) -> World {
        let mut world = self.world();
        for file in &mut world.files {
            file.loose = false;
        }
        for dir in &mut world.dirs {
            dir.loose = false;
            dir.moved = 0;
        }
        for rules in &mut world.rules {
            rules.loose = false;
            rules.moved = 0;
        }
        world
    }

    fn touched(&self, world: &World, version: u64) -> Vec<String> {
        world
            .touched_since(version)
            .filter_map(|index| world.path(index))
            .map(|path| {
                let name = path.strip_prefix(&self.top).unwrap();
                name.to_string_lossy().into_owned()
            })
            .collect()
    }
}

#[test]
fn a_settled_tree_is_unchanged_and_an_edit_touches_one_file() {
    let scene = Scene::new();
    let mut world = scene.settled();
    let version = world.version();
    assert!(world.sweep());
    assert_eq!(scene.touched(&world, version), Vec::<String>::new());
    scene.write("src/b.ts", "longer");
    assert!(world.sweep());
    assert_eq!(scene.touched(&world, version), ["src/b.ts"]);
    assert_eq!(scene.touched(&world, world.version()), Vec::<String>::new());
}

#[test]
fn a_file_stays_touched_until_its_last_change_is_old() {
    let scene = Scene::new();
    let mut world = scene.world();
    scene.write("a.ts", "new");
    scene.write("src/b.ts", "new");
    for _ in 0..3 {
        let version = world.version();
        assert!(world.sweep());
        assert_eq!(scene.touched(&world, version), ["a.ts", "src/b.ts"]);
    }
    let later = Clock::at(since_epoch() + super::COARSE + super::YOUNG);
    for file in &mut world.files {
        assert!(file.sweep(&later, 90));
        assert!(!file.loose);
        assert!(file.sweep(&later, 91));
        assert_eq!(file.touched, 90);
    }
}

#[test]
fn every_change_of_structure_is_seen() {
    let steps: [(&str, Step); 12] = [
        ("new file", |s| s.write("src/c.ts", "")),
        ("deleted file", |s| {
            fs::remove_file(s.top.join("a.ts")).unwrap();
        }),
        ("renamed file", |s| {
            fs::rename(s.top.join("a.ts"), s.top.join("c.ts")).unwrap();
        }),
        ("new folder", |s| {
            fs::create_dir_all(s.top.join("src/deep")).unwrap();
        }),
        ("new ignore file", |s| s.write("src/.gitignore", "")),
        ("exclude", |s| s.write(".git/info/exclude", "a.ts")),
        ("worktree above", |s| s.write("../.git", "gitdir: /x")),
        ("parent ignore", |s| s.write("../.raspignore", "a.ts")),
        ("file to folder", |s| {
            fs::remove_file(s.top.join("a.ts")).unwrap();
            fs::create_dir_all(s.top.join("a.ts")).unwrap();
        }),
        ("file to link", |s| {
            fs::remove_file(s.top.join("a.ts")).unwrap();
            std::os::unix::fs::symlink("src/b.ts", s.top.join("a.ts")).unwrap();
        }),
        ("moved top", |s| {
            fs::rename(&s.top, s.top.with_file_name("moved")).unwrap();
        }),
        ("replaced top", |s| {
            fs::rename(&s.top, s.top.with_file_name("moved")).unwrap();
            for name in [".git/info/exclude", "a.ts", "src/b.ts"] {
                s.write(name, "");
            }
        }),
    ];
    for (what, step) in steps {
        let scene = Scene::new();
        let mut world = scene.settled();
        assert!(world.sweep(), "{what}: before");
        step(&scene);
        assert!(!world.sweep(), "{what}");
        assert!(scene.dir.path().exists());
    }
}

#[test]
fn an_ignore_file_with_new_content_ends_the_world_and_a_touch_does_not() {
    let scene = Scene::new();
    scene.write("src/.gitignore", "x");
    let mut world = scene.settled();
    scene.write("src/.gitignore", "x");
    assert!(world.sweep(), "the same rules");
    scene.write("src/.gitignore", "b.ts");
    assert!(!world.sweep(), "other rules");
}

#[test]
fn ignored_folders_and_git_are_left_out() {
    let scene = Scene::new();
    scene.write(".gitignore", "node_modules\n");
    scene.write("node_modules/x/index.js", "");
    scene.write(".github/ci.yml", "");
    let world = scene.world();
    assert_eq!(world.len(), 4);
    assert!(world.file(&scene.top.join(".github/ci.yml")).is_some());
    assert!(!world.has_dir(&scene.top.join("node_modules")));
    assert!(!world.has_dir(&scene.top.join(".git")));
    assert!(world.has_dir(&scene.top));
    assert!(!world.has_dir(Path::new("/")));
}

#[test]
fn a_git_worktree_follows_the_exclude_file_of_its_main_checkout() {
    let scene = Scene::new();
    let main = scene.top.with_file_name("main/.git");
    scene.write("../main/.git/info/exclude", "");
    scene.write("../main/.git/worktrees/top/commondir", "../..\n");
    fs::remove_dir_all(scene.top.join(".git")).unwrap();
    scene.write(
        ".git",
        &format!("gitdir: {}\n", main.join("worktrees/top").display()),
    );
    let mut world = scene.settled();
    assert!(world.sweep());
    scene.write("../main/.git/info/exclude", "a.ts\n");
    assert!(!world.sweep());
    scene.write(".git", "gitdir: ../main/.git/worktrees/top\n");
    let refused = World::build(&scene.top, &scene.top, 1).unwrap_err();
    assert!(matches!(refused, super::Refusal::Never(_)), "{refused:?}");
}

#[test]
fn what_went_and_came_back_counts_as_moved() {
    let steps: [(&str, Step); 4] = [
        ("nothing", |_| {}),
        ("a file", |s| {
            fs::rename(s.top.join("a.ts"), s.top.join("../aside")).unwrap();
            fs::rename(s.top.join("../aside"), s.top.join("a.ts")).unwrap();
        }),
        ("an ignore file", |s| {
            s.write(".gitignore", "a.ts\n");
            s.write(".gitignore", "x\n");
        }),
        ("the exclude file", |s| {
            s.write(".git/info/exclude", "a.ts\n");
            s.write(".git/info/exclude", "");
        }),
    ];
    for (what, step) in steps {
        let scene = Scene::new();
        scene.write(".gitignore", "x\n");
        let mut world = scene.settled();
        let version = world.version();
        step(&scene);
        assert!(world.sweep(), "{what}");
        assert_eq!(world.moved_since(version), what != "nothing", "{what}");
        assert!(!world.moved_since(world.version()), "{what}");
    }
}

#[test]
fn a_new_project_is_read_until_it_is_quiet() {
    let scene = Scene::new();
    let world = scene.world();
    assert!(world.dirs.iter().all(|dir| !dir.loose));
}

#[test]
fn a_write_that_leaves_no_trace_in_the_times_is_seen_for_a_minute() {
    let scene = Scene::new();
    let mut world = scene.settled();
    let version = world.version();
    scene.write("a.ts", "b");
    let silent = super::Stamp::at(&scene.top.join("a.ts")).unwrap();
    for file in &mut world.files {
        if super::plain(&file.path).ends_with("a.ts") {
            file.stamp = silent;
        }
    }
    assert!(world.sweep());
    assert_eq!(scene.touched(&world, version), ["a.ts"]);
}

#[test]
fn a_date_far_in_the_future_is_fine() {
    let scene = Scene::new();
    let far = UNIX_EPOCH + Duration::from_hours(24 * 365 * 400);
    fs::File::options()
        .write(true)
        .open(scene.top.join("a.ts"))
        .unwrap()
        .set_modified(far)
        .unwrap();
    assert!(scene.world().sweep());
}

#[test]
fn folders_that_only_rasp_looks_into_are_part_of_the_world() {
    let scene = Scene::new();
    scene.write(".gitignore", "target/\nenv/\n");
    scene.write(".ignore", "!target/\n");
    scene.write(".raspignore", "!env/\na.ts\n");
    scene.write("target/x.ts", "");
    scene.write("env/pyvenv.cfg", "");
    let world = scene.world();
    for file in ["a.ts", "target/x.ts", "env/pyvenv.cfg"] {
        assert!(world.file(&scene.top.join(file)).is_some(), "{file}");
    }
}

#[test]
fn an_ignore_file_written_without_a_trace_in_the_times_is_seen_for_a_minute() {
    let scene = Scene::new();
    scene.write("src/.gitignore", "x");
    let mut world = scene.settled();
    assert!(world.sweep());
    let path = scene.top.join("src/.gitignore");
    scene.write("src/.gitignore", "y");
    for rules in &mut world.rules {
        if rules.path.ends_with("src/.gitignore") {
            rules.stamp = super::Stamp::at(&path);
            rules.loose = false;
        }
    }
    assert!(!world.sweep());
}

#[test]
#[cfg(target_os = "linux")]
fn the_project_is_followed_when_no_thread_can_start() {
    const NAME: &str = "daemon::world::tests::the_project_is_followed_when_no_thread_can_start";
    const LARGER_THAN_MEMORY: &str = "281474976710656";
    const MANY: usize = 2_100;
    if std::env::var_os("RUST_MIN_STACK").is_none_or(|size| size != LARGER_THAN_MEMORY) {
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", NAME, "--test-threads=1", "--nocapture"])
            .env("RUST_MIN_STACK", LARGER_THAN_MEMORY)
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success() && text.contains("1 passed"),
            "{text}{}",
            String::from_utf8_lossy(&output.stderr)
        );
        return;
    }
    drop(rasp_write::can_start(1).unwrap_err());
    let scene = Scene::new();
    scene.write(".gitignore", "out\n");
    scene.write("out/c.ts", "c");
    for number in 0..MANY {
        scene.write(&format!("many/{number}.ts"), "");
    }
    let mut world = scene.settled();
    assert_eq!(world.len(), MANY + 3);
    assert!(world.file(&scene.top.join("src/b.ts")).is_some());
    assert!(world.file(&scene.top.join("out/c.ts")).is_none());
    let version = world.version();
    scene.write("many/7.ts", "changed");
    assert!(world.sweep());
    assert_eq!(scene.touched(&world, version), ["many/7.ts"]);
}
