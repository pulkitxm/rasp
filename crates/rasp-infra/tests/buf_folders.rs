#![cfg(unix)]

use std::collections::BTreeMap;
use std::error::Error;
use std::fs;
use std::io;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use rasp_infra::buf::{Disk, Entry, Files, Inputs, Memory, Report, inputs, lint};

type Outcome = Result<(), Box<dyn Error>>;

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> io::Result<Self> {
        let path = std::env::temp_dir().join(format!("rasp-folders-{}-{name}", std::process::id()));
        _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path)?;
        Ok(Self(path))
    }

    fn write(&self, path: &str, text: impl AsRef<[u8]>) -> io::Result<()> {
        let path = self.0.join(path);
        fs::create_dir_all(path.parent().unwrap_or(&path))?;
        fs::write(path, text)
    }

    fn link(&self, target: impl AsRef<Path>, path: &str) -> io::Result<()> {
        let path = self.0.join(path);
        fs::create_dir_all(path.parent().unwrap_or(&path))?;
        symlink(target, path)
    }

    fn lint(&self, input: &str) -> Result<Report, String> {
        lint(&Disk::new(&self.0), input)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        _ = fs::remove_dir_all(&self.0);
    }
}

fn message(package: &str, name: &str) -> String {
    format!(
        "syntax = \"proto3\";\npackage {package};\nmessage {name} {{\n  string badName = 1;\n}}\n"
    )
}

fn found(report: &Report) -> Vec<String> {
    let findings = report.findings.iter();
    let mut found: Vec<String> = findings
        .filter(|finding| !finding.rule.starts_with("PACKAGE_"))
        .map(|finding| format!("{} {} {}", finding.path, finding.rule, finding.message))
        .collect();
    found.dedup();
    found
}

fn bad_name(path: &str) -> String {
    format!(
        "{path} FIELD_LOWER_SNAKE_CASE Field name \"badName\" should be lower_snake_case, such as \"bad_name\"."
    )
}

#[test]
fn a_package_linked_into_node_modules_is_no_second_declaration() -> Outcome {
    let folder = Folder::new("pnpm")?;
    folder.write("proto/a.proto", message("a", "A"))?;
    folder.link("../../proto", "node_modules/@acme/proto")?;
    let report = folder.lint(".")?;
    assert_eq!(found(&report), [bad_name("proto/a.proto")]);
    assert_eq!(report.files, 1);
    Ok(())
}

#[test]
fn every_linked_file_is_loaded_once_by_its_real_path() -> Outcome {
    let folder = Folder::new("once")?;
    folder.write("z/real.proto", message("z", "Z"))?;
    folder.link("../z", "a/link")?;
    folder.link("z/real.proto", "file.proto")?;
    for (user, import) in [("a", "a/link/real"), ("b", "file"), ("c", "z/real")] {
        folder.write(
            &format!("user/{user}.proto"),
            format!(
                "syntax = \"proto3\";\npackage user;\nimport \"{import}.proto\";\nmessage {} {{\n  z.Z z = 1;\n}}\n",
                user.to_uppercase()
            ),
        )?;
    }
    folder.write(
        "all.proto",
        "syntax = \"proto3\";\npackage all;\nimport \"user/a.proto\";\nimport \"user/b.proto\";\nimport \"user/c.proto\";\nmessage All {\n  user.A a = 1;\n  user.B b = 2;\n  user.C c = 3;\n}\n",
    )?;
    let report = folder.lint(".")?;
    assert_eq!(found(&report), [bad_name("z/real.proto")]);
    assert_eq!(report.files, 5);
    Ok(())
}

#[test]
fn cycles_of_links_end() -> Outcome {
    let folder = Folder::new("cycle")?;
    for name in ["one", "two", "three"] {
        folder.write(&format!("packages/{name}/{name}.proto"), message(name, "M"))?;
        for other in ["one", "two", "three"] {
            folder.link(
                format!("../../{other}"),
                &format!("packages/{name}/deps/{other}"),
            )?;
        }
    }
    folder.link("..", "packages/one/up")?;
    folder.link(".", "packages/two/self")?;
    folder.link("../../..", "packages/three/outside")?;
    let report = folder.lint(".")?;
    let expected =
        ["one", "three", "two"].map(|name| bad_name(&format!("packages/{name}/{name}.proto")));
    assert_eq!(found(&report), expected);
    assert_eq!(report.notices, []);
    assert_eq!(inputs(&Disk::new(&folder.0)), ["."]);
    Ok(())
}

#[test]
fn a_file_behind_a_link_alone_is_checked_there() -> Outcome {
    let folder = Folder::new("alone")?;
    folder.write("shared/a.proto", message("a", "A"))?;
    folder.write("m/buf.yaml", "version: v2\n")?;
    folder.link("../shared", "m/one")?;
    folder.link("../shared", "m/two")?;
    assert_eq!(found(&folder.lint("m")?), [bad_name("m/one/a.proto")]);
    Ok(())
}

#[test]
fn imports_from_folders_that_are_left_out_are_found() -> Outcome {
    let folder = Folder::new("left-out")?;
    folder.write("node_modules/dep/dep.proto", message("dep", "Dep"))?;
    folder.write("vendor/dep/other.proto", message("other", "Other"))?;
    folder.write("excluded/x.proto", message("excluded", "X"))?;
    folder.write(
        "buf.yaml",
        "version: v2\nmodules:\n  - path: proto\n  - path: vendor\n  - path: .\n    includes: [node_modules]\n",
    )?;
    folder.write(
        "proto/a.proto",
        "syntax = \"proto3\";\npackage a;\nimport \"dep/other.proto\";\nimport \"node_modules/dep/dep.proto\";\nmessage A {\n  dep.Dep dep = 1;\n  other.Other other = 2;\n}\n",
    )?;
    let disk = Disk::new(&folder.0)
        .showing(|path, _| !path.starts_with("vendor") && !path.starts_with("node_modules"));
    let report = lint(&disk, ".")?;
    assert_eq!(found(&report), Vec::<String>::new());
    assert_eq!(report.files, 1);
    folder.write(
        "buf.yaml",
        "version: v2\nmodules:\n  - path: .\n    excludes: [excluded]\n",
    )?;
    folder.write(
        "proto/a.proto",
        "syntax = \"proto3\";\npackage a;\nimport \"excluded/x.proto\";\n",
    )?;
    assert_eq!(
        found(&lint(&disk, ".")?),
        ["proto/a.proto COMPILE imported file does not exist"]
    );
    Ok(())
}

#[test]
fn an_error_in_a_left_out_file_is_the_cause_and_no_finding() -> Outcome {
    let folder = Folder::new("hidden-error")?;
    folder.write(
        "vendor/v.proto",
        "syntax = \"proto3\";\nmessage V {\n  int32 a = ;\n}\n",
    )?;
    folder.write(
        "a.proto",
        "syntax = \"proto3\";\npackage a;\nimport \"vendor/v.proto\";\n",
    )?;
    folder.write("b.proto", message("a", "B"))?;
    let disk = Disk::new(&folder.0).showing(|path, _| path != "vendor");
    let report = lint(&disk, ".")?;
    assert_eq!(found(&report), [bad_name("b.proto")]);
    let [unchecked] = report.unchecked.as_slice() else {
        panic!("{:?}", report.unchecked)
    };
    assert_eq!(
        (
            unchecked.path.as_str(),
            unchecked.cause.as_str(),
            unchecked.line
        ),
        ("a.proto", "vendor/v.proto", 3)
    );
    Ok(())
}

#[test]
fn unreadable_folders_and_files_hide_nothing() -> Outcome {
    let folder = Folder::new("unreadable")?;
    folder.write("good/a.proto", message("a", "A"))?;
    folder.write("closed/b.proto", message("b", "B"))?;
    folder.write("odd/c.proto", b"syntax = \"proto3\";\n// \xff\n")?;
    folder.write(
        "odd/uses.proto",
        "syntax = \"proto3\";\nimport \"odd/c.proto\";\n",
    )?;
    let closed = folder.0.join("closed");
    fs::set_permissions(&closed, fs::Permissions::from_mode(0o0))?;
    let is_closed = fs::read_dir(&closed).is_err();
    let report = folder.lint(".")?;
    fs::set_permissions(&closed, fs::Permissions::from_mode(0o755))?;
    let mut expected = vec![
        bad_name("good/a.proto"),
        "odd/c.proto COMPILE input appears to be encoded with UTF-8, but found invalid byte"
            .to_owned(),
    ];
    if is_closed {
        assert_eq!(report.notices.len(), 1);
        assert_eq!(
            report.notices.first().map(|notice| notice.path.as_str()),
            Some("closed")
        );
    } else {
        expected.insert(0, bad_name("closed/b.proto"));
    }
    assert_eq!(found(&report), expected);
    Ok(())
}

#[test]
fn an_empty_module_does_not_hide_the_others() -> Outcome {
    let folder = Folder::new("empty-module")?;
    folder.write("one/a.proto", message("a", "A"))?;
    folder.write("two/readme.md", "")?;
    folder.write(
        "buf.yaml",
        "version: v2\nmodules:\n  - path: one\n  - path: two\n",
    )?;
    let report = folder.lint(".")?;
    assert_eq!(found(&report), [bad_name("one/a.proto")]);
    assert_eq!(
        report.notices.first().map(|notice| notice.path.as_str()),
        Some("two")
    );
    Ok(())
}

struct Closed(Memory);

impl Files for Closed {
    fn read(&self, path: &str) -> io::Result<Option<Vec<u8>>> {
        if path == "odd.proto" {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        self.0.read(path)
    }

    fn list(&self, dir: &str) -> io::Result<Vec<Entry>> {
        if dir == "closed" {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        self.0.list(dir)
    }
}

#[test]
fn a_folder_without_permission_is_named() -> Outcome {
    let files = [
        ("closed/b.proto", message("b", "B")),
        ("good/a.proto", message("a", "A")),
        ("odd.proto", message("odd", "Odd")),
    ];
    let files = Closed(files.into_iter().collect());
    let report = lint(&files, ".")?;
    assert_eq!(
        found(&report),
        [
            bad_name("good/a.proto"),
            "odd.proto COMPILE the file cannot be read: permission denied".to_owned()
        ]
    );
    let [notice] = report.notices.as_slice() else {
        panic!("{:?}", report.notices)
    };
    assert_eq!(notice.path, "closed");
    assert_eq!(
        notice.message,
        "This folder was not searched: permission denied."
    );
    Ok(())
}

#[derive(Default)]
struct Counted {
    texts: BTreeMap<String, String>,
    closed: Option<String>,
    reads: AtomicUsize,
}

impl Files for Counted {
    fn read(&self, path: &str) -> io::Result<Option<Vec<u8>>> {
        self.reads.fetch_add(1, Ordering::Relaxed);
        if self.closed.as_deref() == Some(path) {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        Ok(self.texts.get(path).map(|text| text.as_bytes().to_vec()))
    }

    fn list(&self, _dir: &str) -> io::Result<Vec<Entry>> {
        Ok(Vec::new())
    }
}

#[test]
fn each_config_is_read_once_to_place_all_folders() {
    let ignored: Vec<String> = (0..3000)
        .map(|at| format!("    - old{at}/a-b/c\n"))
        .collect();
    let mut files = Counted::default();
    _ = files.texts.insert(
        "buf.yaml".to_owned(),
        format!("version: v2\nlint:\n  ignore:\n{}", ignored.concat()),
    );
    let start = Instant::now();
    let mut inputs = Inputs::new(&files);
    for at in 0..3000 {
        assert_eq!(inputs.of(&format!("p{at}/v1")).as_deref(), Some("."));
    }
    let reads = files.reads.into_inner();
    assert!(reads < 30_000, "{reads}");
    assert!(start.elapsed().as_secs() < 60, "{:?}", start.elapsed());
}

#[test]
fn a_config_that_cannot_be_read_is_still_the_config() {
    let mut files = Counted {
        closed: Some("a/buf.yaml".to_owned()),
        ..Counted::default()
    };
    _ = files
        .texts
        .insert("buf.yaml".to_owned(), "version: v2\n".to_owned());
    let mut inputs = Inputs::new(&files);
    assert_eq!(inputs.of("a/b/v1").as_deref(), Some("a"));
    assert_eq!(inputs.of("c").as_deref(), Some("."));
}

#[test]
fn paths_inside_other_paths_are_found_in_linear_time() {
    let ignoring = |paths: &[String]| {
        let lines: Vec<String> = paths.iter().map(|path| format!("    - {path}\n")).collect();
        let mut files = Counted::default();
        _ = files.texts.insert(
            "buf.yaml".to_owned(),
            format!("version: v2\nlint:\n  ignore:\n{}", lines.concat()),
        );
        lint(&files, ".").err().unwrap_or_default()
    };
    let own = |paths: &[&str]| {
        let paths: Vec<String> = paths.iter().map(|path| (*path).to_owned()).collect();
        ignoring(&paths)
    };
    let inside =
        |inner, outer| format!("\"{inner}\" is within ignore \"{outer}\" which is not allowed");
    assert!(own(&["a/v1", "b", "a"]).contains(&inside("a/v1", "a")));
    assert!(own(&["a/b", "a-c", "a", "a/d"]).contains(&inside("a/b", "a")));
    assert!(!own(&["b", "a", "b"]).contains("duplicate"));
    assert!(!own(&["a-b", "a/b", "ab"]).contains("ignore"));
    let start = Instant::now();
    let mut many: Vec<String> = (0..30_000).map(|at| format!("p{at}/x")).collect();
    many.extend(["z/a".to_owned(), "z".to_owned()]);
    assert!(ignoring(&many).contains(&inside("z/a", "z")));
    let deep = format!("{}c", "b/".repeat(50_000));
    assert!(!own(&["a", &deep]).contains("is within"));
    assert!(start.elapsed().as_secs() < 60, "{:?}", start.elapsed());
}
