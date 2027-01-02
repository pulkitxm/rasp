use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

const TASK: &str = "[tasks.test]\nrun = \"git --version\"\ncache = true\n";

fn write(dir: &Path, path: &str, content: &str) {
    let path = dir.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, content).unwrap();
}

fn git(dir: &Path) {
    let output = Command::new("git")
        .args(["init", "-q"])
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
}

fn is_cached(dir: &Path) -> bool {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["run", "test"])
        .current_dir(dir)
        .env_remove("RASP_CACHE_DIR")
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&output.stdout) + String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{said}");
    said.contains("(1 cached)")
}

fn follows(name: &str, manifests: impl Fn(&Path) -> Vec<(&'static str, String)>) {
    let folder = tempfile::tempdir().unwrap();
    let top = dunce::canonicalize(folder.path()).unwrap();
    git(&top);
    write(&top, "app/rasp.toml", TASK);
    write(&top, "shared/a.txt", "1\n");
    write(&top, "other/a.txt", "1\n");
    for (path, content) in manifests(&top) {
        write(&top, path, &content);
    }
    let app = top.join("app");
    assert!(!is_cached(&app), "{name}: the first run");
    assert!(is_cached(&app), "{name}: nothing changed");
    write(&top, "shared/a.txt", "2\n");
    assert!(!is_cached(&app), "{name}: a far file changed");
    write(&top, "other/a.txt", "2\n");
    assert!(is_cached(&app), "{name}: another file changed");
}

#[test]
fn a_manifest_below_the_folder_it_speaks_for_counts_from_there() {
    follows("paths of Cargo", |_| {
        vec![
            ("app/Cargo.toml", "[package]\nname = \"app\"\n".to_owned()),
            (
                "app/.cargo/config.toml",
                "paths = [\"../shared\"]\n".to_owned(),
            ),
        ]
    });
    follows("a package of Xcode", |_| {
        vec![(
            "app/App.xcodeproj/project.pbxproj",
            "{\n  isa = XCLocalSwiftPackageReference;\n  relativePath = ../shared;\n}\n".to_owned(),
        )]
    });
}

#[test]
fn a_path_from_the_root_of_the_disk_counts() {
    follows("replace in go.mod", |top| {
        let shared = top.join("shared");
        vec![(
            "app/go.mod",
            format!("module a\n\nreplace b => {}\n", shared.display()),
        )]
    });
    follows("a crate", |top| {
        let shared = top.join("shared");
        vec![(
            "app/Cargo.toml",
            format!("[dependencies]\nb = {{ path = '{}' }}\n", shared.display()),
        )]
    });
    follows("pubspec.yaml", |top| {
        let shared = top.join("shared");
        vec![(
            "app/pubspec.yaml",
            format!("dependencies:\n  b:\n    path: {}\n", shared.display()),
        )]
    });
}

#[test]
fn a_name_with_a_star_inside_of_its_path_counts() {
    let paths = |up: &str| {
        format!("{{ \"compilerOptions\": {{ \"paths\": {{ \"@x/*\": [\"{up}*/src\"] }} }} }}\n")
    };
    let source = || {
        (
            "app/src/a.ts",
            "import { a } from \"@x/shared\";\n".to_owned(),
        )
    };
    let shared = || {
        (
            "shared/package.json",
            "{ \"name\": \"other\" }\n".to_owned(),
        )
    };
    follows("paths of the folder", |_| {
        vec![source(), shared(), ("app/tsconfig.json", paths("../"))]
    });
    follows("paths that are extended", |_| {
        vec![
            source(),
            shared(),
            ("tsconfig.base.json", paths("")),
            (
                "app/tsconfig.json",
                "{ \"extends\": \"../tsconfig.base.json\" }\n".to_owned(),
            ),
        ]
    });
}

#[test]
fn a_manifest_whose_values_grow_with_every_line_ends_soon() {
    let doubled = |start: &str, line: &dyn Fn(usize, usize) -> String, end: &str| {
        let lines: String = (1..64).map(|at| line(at, at - 1)).collect();
        format!("{start}{lines}{end}")
    };
    let hostile = [
        (
            "CMakeLists.txt",
            doubled(
                "set(V0 ../shared/)\n",
                &|at, last| format!("set(V{at} ${{V{last}}}${{V{last}}})\n"),
                "add_library(a ${V63})\n",
            ),
        ),
        (
            "a.csproj",
            doubled(
                "<Project><PropertyGroup><V00>../shared/</V00>",
                &|at, last| format!("<V{at:02}>$(V{last:02})$(V{last:02})</V{at:02}>\n"),
                "</PropertyGroup><Import Project=\"$(V63)\" /></Project>\n",
            ),
        ),
        (
            "Package.swift",
            doubled(
                "let v0 = \"../shared/\"\n",
                &|at, last| format!("let v{at} = v{last} + v{last}\n"),
                "let package = Package(name: \"a\")\n",
            ),
        ),
        (
            "Cargo.toml",
            format!("[{}]\npath = \"../shared\"\n", "a.".repeat(50_000) + "a"),
        ),
    ];
    for (name, content) in hostile {
        let folder = tempfile::tempdir().unwrap();
        let top = folder.path();
        git(top);
        write(top, "app/rasp.toml", TASK);
        write(top, "shared/a.txt", "1\n");
        write(top, &format!("app/{name}"), &content);
        let start = Instant::now();
        let _ = is_cached(&top.join("app"));
        let passed = start.elapsed();
        assert!(passed < Duration::from_secs(20), "{name}: {passed:?}");
    }
}

#[test]
fn names_of_one_settings_file_are_followed_over_every_step() {
    let folder = tempfile::tempdir().unwrap();
    let top = folder.path();
    git(top);
    let paths: Vec<String> = (0..4)
        .map(|at| format!("\"@x/l{at}\": [\"libs/l{at}/src/index.ts\"]"))
        .collect();
    write(
        top,
        "tsconfig.base.json",
        &format!(
            "{{ \"compilerOptions\": {{ \"paths\": {{ {} }} }} }}\n",
            paths.join(", ")
        ),
    );
    for at in 0..4 {
        let config = if at == 2 {
            "{}\n"
        } else {
            "{ \"extends\": \"../../tsconfig.base.json\" }\n"
        };
        write(top, &format!("libs/l{at}/tsconfig.json"), config);
        let text = format!("import \"@x/l{}\";\n", at + 1);
        write(top, &format!("libs/l{at}/src/index.ts"), &text);
    }
    write(top, "libs/l0/rasp.toml", TASK);
    let first = top.join("libs/l0");
    assert!(!is_cached(&first));
    assert!(is_cached(&first));
    for at in 1..4 {
        write(top, &format!("libs/l{at}/src/index.ts"), "export {};\n");
        assert!(!is_cached(&first), "l{at}");
        let text = format!("import \"@x/l{}\";\n", at + 1);
        write(top, &format!("libs/l{at}/src/index.ts"), &text);
        assert!(is_cached(&first), "l{at} as before");
    }
}

fn stays_cached(name: &str, at: &str, files: &[(&str, &str)]) {
    let folder = tempfile::tempdir().unwrap();
    let top = folder.path();
    git(top);
    for (path, content) in files {
        write(top, path, content);
    }
    write(top, &format!("{at}/rasp.toml"), TASK);
    let at = top.join(at);
    assert!(!is_cached(&at), "{name}: the first run");
    assert!(is_cached(&at), "{name}: nothing changed");
}

#[cfg(unix)]
#[test]
fn a_folder_of_the_system_does_not_count() {
    let temp = std::env::temp_dir();
    let temp = temp.display();
    stays_cached(
        "the folder for temporary files",
        "app",
        &[
            (
                "app/settings.gradle.kts",
                &format!("include(\":a\")\nproject(\":a\").projectDir = file(\"{temp}\")\n"),
            ),
            ("app/a.txt", "1\n"),
        ],
    );
    stays_cached(
        "headers of the system",
        "app",
        &[
            ("app/CMakeLists.txt", "add_subdirectory(../far far)\n"),
            (
                "far/CMakeLists.txt",
                "include_directories(/usr /tmp /etc ../../../../../../..)\nadd_library(far a.c)\n",
            ),
            ("far/a.c", "int a;\n"),
        ],
    );
}

#[test]
fn what_cannot_be_understood_above_or_of_another_system_keeps_the_cache() {
    stays_cached(
        "a project of Nx with a comment",
        "libs/a",
        &[
            ("nx.json", "{}\n"),
            ("package.json", "{ \"name\": \"top\" }\n"),
            (
                "libs/a/project.json",
                "{ // a comment\n  \"name\": \"a\" }\n",
            ),
            ("libs/a/package.json", "{ \"name\": \"a\" }\n"),
        ],
    );
    stays_cached(
        "a broken crate beside",
        "a",
        &[
            ("Cargo.toml", "[workspace]\nmembers = [\"a\", \"b\"]\n"),
            (
                "a/Cargo.toml",
                "[package]\nname = \"a\"\nversion = \"1.0.0\"\n",
            ),
            ("b/Cargo.toml", "[package\n"),
        ],
    );
    stays_cached(
        "the plugins of Flutter in the settings above",
        "android/app",
        &[
            (
                "android/settings.gradle",
                "pluginManagement {\n  def flutterSdkPath = {\n    return \"x\"\n  }\n  settings.ext.flutterSdkPath = flutterSdkPath()\n  includeBuild(\"${settings.ext.flutterSdkPath}/packages/flutter_tools/gradle\")\n  includeBuild(other)\n}\ninclude \":app\"\n",
            ),
            ("android/app/build.gradle", "android {}\n"),
        ],
    );
    stays_cached(
        "a project of Windows",
        "app",
        &[(
            "app/a.vcxproj",
            "<Project><ItemGroup><ProjectReference Include=\"$(ReactNativeWindowsDir)Common\\Common.vcxproj\" /></ItemGroup></Project>\n",
        )],
    );
}

#[test]
fn many_packages_that_share_their_aliases_are_planned_soon() {
    const COUNT: usize = 150;
    let folder = tempfile::tempdir().unwrap();
    let top = dunce::canonicalize(folder.path()).unwrap();
    git(&top);
    let named = (0..COUNT).map(|at| format!("\"@x/l{at}\": [\"libs/l{at}/src/index.ts\"]"));
    let paths = named.collect::<Vec<_>>().join(", ");
    write(
        &top,
        "tsconfig.base.json",
        &format!("{{ \"compilerOptions\": {{ \"baseUrl\": \".\", \"paths\": {{ {paths} }} }} }}\n"),
    );
    write(
        &top,
        "package.json",
        "{ \"private\": true, \"workspaces\": [\"libs/*\"] }\n",
    );
    write(&top, "rasp.toml", &format!("{TASK}workspaces = true\n"));
    for at in 0..COUNT {
        let lib = format!("libs/l{at}");
        write(
            &top,
            &format!("{lib}/package.json"),
            &format!("{{ \"name\": \"l{at}\" }}\n"),
        );
        write(
            &top,
            &format!("{lib}/tsconfig.json"),
            "{ \"extends\": \"../../tsconfig.base.json\" }\n",
        );
        let uses: Vec<String> = (1..4)
            .map(|step| format!("import \"@x/l{}\";\n", (at * 7 + step) % COUNT))
            .collect();
        write(&top, &format!("{lib}/src/index.ts"), &uses.concat());
    }
    let started = Instant::now();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["plan", "test"])
        .current_dir(&top)
        .output()
        .unwrap();
    let took = started.elapsed();
    assert!(output.status.success(), "{output:?}");
    assert!(took < Duration::from_secs(5), "{took:?}");
}
