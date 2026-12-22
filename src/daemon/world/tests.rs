use std::fs;
use std::path::{Path, PathBuf};

use super::{World, now};

type Step = fn(&Scene);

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
        }
        for rules in &mut world.rules {
            rules.loose = false;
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
    scene.write("src/b.ts", "c");
    assert!(world.sweep());
    assert_eq!(scene.touched(&world, version), ["src/b.ts"]);
    assert_eq!(scene.touched(&world, world.version()), Vec::<String>::new());
}

#[test]
fn a_file_stays_touched_until_its_last_change_is_old() {
    let scene = Scene::new();
    let mut world = scene.world();
    for _ in 0..3 {
        let version = world.version();
        assert!(world.sweep());
        assert_eq!(scene.touched(&world, version), ["a.ts", "src/b.ts"]);
    }
    let later = now() + super::SETTLE_NANOS;
    for file in &mut world.files {
        assert!(file.sweep(later, 90));
        assert!(!file.loose);
        assert!(file.sweep(later, 91));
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
        ("link target", |s| {
            fs::rename(s.top.join("../target"), s.top.join("../gone")).unwrap();
        }),
    ];
    for (what, step) in steps {
        let scene = Scene::new();
        scene.write("../target", "");
        std::os::unix::fs::symlink("../target", scene.top.join("link")).unwrap();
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
    assert!(refused.contains("relative path"), "{refused}");
}
