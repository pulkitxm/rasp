use std::fs;

use rasp_write::refuse_outside;

#[test]
fn a_full_path_into_the_project_is_not_outside_of_it() {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path().join("project");
    fs::create_dir(&root).unwrap();
    for (named, is_in) in [
        (root.join("out"), true),
        (root.join("new/folder/file.json"), true),
        (root.join("new/../../project/out"), true),
        (root.join("../beside"), false),
        (folder.path().join("beside"), false),
    ] {
        let judged = refuse_outside(&root, named.to_str().unwrap(), "output");
        assert_eq!(judged.is_ok(), is_in, "{named:?} {judged:?}");
    }
}

#[cfg(unix)]
mod links {
    use std::fs;
    use std::os::unix::fs::symlink;

    use rasp_write::{note_followed, refuse_outside, stay_in_the_project};

    #[test]
    fn a_full_path_may_lead_through_a_link_to_the_project() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().join("project");
        fs::create_dir(&root).unwrap();
        let other = folder.path().join("other");
        symlink(&root, &other).unwrap();
        for name in ["out", "new/folder/file.json"] {
            let named = other.join(name);
            refuse_outside(&root, named.to_str().unwrap(), "output").unwrap();
            refuse_outside(&other, root.join(name).to_str().unwrap(), "output").unwrap();
        }
    }

    #[test]
    fn what_a_link_led_to_is_left_alone_in_every_spelling() {
        let folder = tempfile::tempdir().unwrap();
        let base = folder.path().canonicalize().unwrap();
        let root = base.join("project");
        fs::create_dir_all(root.join(".git")).unwrap();
        fs::create_dir(base.join("outside")).unwrap();
        fs::write(base.join("outside/a.ts"), "a").unwrap();
        symlink(base.join("outside"), base.join("other")).unwrap();
        symlink(base.join("outside"), root.join("link")).unwrap();
        symlink(root.join("later"), root.join("missing")).unwrap();
        note_followed(&root.join("link"));
        for name in ["outside/a.ts", "other/a.ts", "other/new.ts"] {
            let judged = stay_in_the_project(&base.join(name));
            assert!(judged.is_err(), "{name}");
        }
        stay_in_the_project(&root.join("missing")).unwrap();
    }
}
