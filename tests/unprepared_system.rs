#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn script(path: &Path, text: &str) {
    fs::write(path, text).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

fn rasp(root: &Path, args: &[&str], env: &[(&str, PathBuf)]) -> (Output, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(root.join("project"))
        .env("NO_COLOR", "1")
        .env("RASP_CACHE_DIR", root.join("cache"))
        .env("RASP_TOOLS_DIR", root.join("tools"))
        .env_remove("GITHUB_ACTIONS")
        .env_remove("XDG_CACHE_HOME")
        .envs(env.iter().map(|(key, value)| (key, value)))
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&output.stdout) + String::from_utf8_lossy(&output.stderr);
    let said = said.into_owned();
    (output, said)
}

#[test]
fn a_tool_that_cannot_start_does_not_stop_the_others() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let project = root.join("project");
    fs::create_dir_all(project.join(".git")).unwrap();
    for name in ["a.php", "b.php"] {
        fs::write(project.join(name), "<?php\necho 1;\n").unwrap();
    }
    fs::write(project.join("a.js"), "debugger;\nconst  a=1\n").unwrap();
    script(&root.join("mago"), "#!/nonexistent/loader\n");
    let env = [("RASP_MAGO", root.join("mago"))];

    let reason = "it cannot start here, because it was built for another system or the program in its first line is missing";
    let (output, said) = rasp(root, &["lint"], &env);
    assert_eq!(output.status.code(), Some(2), "{said}");
    assert!(said.contains("no-debugger"), "{said}");
    assert!(said.contains("incomplete: mago could not run"), "{said}");
    assert_eq!(said.matches(reason).count(), 1, "{said}");

    let (output, said) = rasp(root, &["lint", "--fix"], &env);
    assert_eq!(output.status.code(), Some(2), "{said}");
    assert_eq!(said.matches(reason).count(), 1, "{said}");

    for name in ["a.rb", "b.rb"] {
        fs::write(project.join(name), "a  =  1\n").unwrap();
    }
    fs::write(
        project.join(".rubocop.yml"),
        "require: rubocop-unknown-gem\n",
    )
    .unwrap();
    script(&root.join("formatter"), "#!/nonexistent/loader\n");
    let env = [("RASP_RUBOCOP", root.join("formatter"))];
    let (output, said) = rasp(root, &["fmt"], &env);
    assert_eq!(output.status.code(), Some(2), "{said}");
    assert!(said.contains(reason), "{said}");
    let formatted = fs::read_to_string(project.join("a.js")).unwrap();
    assert_eq!(formatted, "debugger;\nconst a = 1;\n", "{said}");
}

#[cfg(target_os = "linux")]
#[test]
fn a_tool_without_its_libraries_is_named_once_with_what_it_needs() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let project = root.join("project");
    fs::create_dir_all(project.join(".git")).unwrap();
    for name in ["a.c", "b.c"] {
        fs::write(project.join(name), "int main(void) { return 0; }\n").unwrap();
    }
    let tools = root.join("tools");
    for build in ["", "-musl", "-part"] {
        let folder = tools.join(format!("clang-tidy-23.1.7{build}/clang_tidy/data/bin"));
        fs::create_dir_all(&folder).unwrap();
        script(
            &folder.join("clang-tidy"),
            "#!/bin/sh\necho \"$0: error while loading shared libraries: libstdc++.so.6: cannot open shared object file: No such file or directory\" >&2\nexit 127\n",
        );
    }
    let (output, said) = rasp(root, &["lint"], &[("RASP_TOOLS_DIR", tools)]);
    assert_eq!(output.status.code(), Some(2), "{said}");
    let reason = "this system does not have libstdc++.so.6, which clang-tidy needs; install it or set RASP_CLANG_TIDY to a build for this system";
    assert_eq!(said.matches(reason).count(), 1, "{said}");
}

const OWN_CHECKSTYLE_OPTION: &str = r#"<?xml version="1.0"?>
<!DOCTYPE module PUBLIC "-//Checkstyle//DTD Checkstyle Configuration 1.3//EN"
  "https://checkstyle.org/dtds/configuration_1_3.dtd">
<module name="Checker">
  <module name="TreeWalker">
    <module name="JavadocMethod">
      <property name="violateExecutionOnNonTightHtml" value="true"/>
    </module>
  </module>
</module>
"#;

#[test]
fn a_temporary_folder_that_cannot_be_used_stops_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let project = root.join("project");
    fs::create_dir_all(project.join(".git")).unwrap();
    fs::write(project.join("checkstyle.xml"), OWN_CHECKSTYLE_OPTION).unwrap();
    fs::write(project.join("A.java"), "class A {}\n").unwrap();
    script(
        &root.join("formatter"),
        "#!/bin/sh\ncase \"$*\" in *--version*) exit ;; esac\ncat > /dev/null\necho 'a = 1'\necho '====================' >&2\n",
    );
    let used = root.join("used");
    script(
        &root.join("java"),
        &format!(
            "#!/bin/sh\ncase \" $* \" in *\" -version \"*) echo 'openjdk version \"21.0.1\"' >&2; exit 0 ;; esac\nfound=\nfor file in \"$@\"; do\n  case \"$file\" in\n    /*/checkstyle.xml) grep -q TreeWalker \"$file\" || {{ echo \"$file\" > '{}'; found=\"<file name=\\\"$PWD/A.java\\\">\n</file>\n\"; }} ;;\n  esac\ndone\necho '<?xml version=\"1.0\"?>'\necho \"<checkstyle version=\\\"14.5.0\\\">\n$found</checkstyle>\"\n",
            used.display()
        ),
    );
    fs::write(root.join("checkstyle.jar"), "").unwrap();
    let closed = root.join("closed");
    fs::create_dir_all(&closed).unwrap();
    fs::set_permissions(&closed, fs::Permissions::from_mode(0o500)).unwrap();
    for temp in [root.join("missing"), root.join("formatter"), closed] {
        fs::write(project.join("a.rb"), "a  =  1\n").unwrap();
        let env = [
            ("RASP_RUBOCOP", root.join("formatter")),
            ("RASP_JAVA", root.join("java")),
            ("RASP_CHECKSTYLE", root.join("checkstyle.jar")),
            ("RASP_NO_CACHE", PathBuf::from("1")),
            ("TMPDIR", temp.clone()),
        ];
        let (output, said) = rasp(root, &["fmt"], &env);
        assert_eq!(output.status.code(), Some(0), "{temp:?}: {said}");
        let formatted = fs::read_to_string(project.join("a.rb")).unwrap();
        assert_eq!(formatted, "a = 1\n", "{temp:?}: {said}");
        let (output, said) = rasp(root, &["lint", "A.java"], &env);
        assert_eq!(output.status.code(), Some(0), "{temp:?}: {said}");
        fs::remove_file(&used).unwrap();
    }
}

#[test]
fn every_tool_gets_a_cache_folder_it_can_write() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let project = root.join("project");
    fs::create_dir_all(project.join(".git")).unwrap();
    fs::write(project.join("a.sh"), "#!/bin/sh\necho 1\n").unwrap();
    fs::write(root.join("home"), "not a folder").unwrap();
    script(
        &root.join("shellcheck"),
        "#!/bin/sh\nmkdir -p \"${XDG_CACHE_HOME:-$HOME/.cache}/tool\" || exit 9\necho '{\"comments\":[]}'\n",
    );
    let env = [
        ("RASP_SHELLCHECK", root.join("shellcheck")),
        ("HOME", root.join("home")),
    ];
    let (output, said) = rasp(root, &["lint"], &env);
    assert_eq!(output.status.code(), Some(0), "{said}");
    assert!(root.join("cache/tool-caches/tool").is_dir(), "{said}");
}

#[test]
fn init_without_a_network_gives_a_short_list_of_what_is_missing() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let project = root.join("project");
    fs::create_dir_all(project.join(".git")).unwrap();
    fs::write(project.join("a.sh"), "#!/bin/sh\necho 1\n").unwrap();
    fs::write(project.join("a.php"), "<?php\necho 1;\n").unwrap();
    fs::write(project.join("a.md"), "a\n").unwrap();
    let env = [
        ("HTTPS_PROXY", PathBuf::from("http://127.0.0.1:9")),
        ("https_proxy", PathBuf::from("http://127.0.0.1:9")),
    ];
    let (output, said) = rasp(root, &["init"], &env);
    assert_eq!(output.status.code(), Some(2), "{said}");
    for tool in ["markdown: lychee ", "shell: shellcheck ", "php: mago "] {
        assert_eq!(said.matches(tool).count(), 1, "{said}");
    }
    assert!(said.contains(" from github.com"), "{said}");
    assert!(!said.contains("https://"), "{said}");
    assert!(
        said.contains("3 tools are missing, so rasp cannot check every file here; run `rasp init` again when the reasons above are solved, or set a variable such as RASP_LYCHEE to your own copy"),
        "{said}"
    );
}

#[test]
fn a_task_names_the_shell_that_is_missing() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let project = root.join("project");
    fs::create_dir_all(project.join(".git")).unwrap();
    fs::write(
        project.join("rasp.toml"),
        "[tasks.say]\nrun = \"echo hi\"\n",
    )
    .unwrap();
    let (output, said) = rasp(root, &["run", "say"], &[("PATH", root.join("nothing"))]);
    assert_eq!(output.status.code(), Some(1), "{said}");
    assert!(
        said.contains("cannot start the task with sh: No such file"),
        "{said}"
    );
}
