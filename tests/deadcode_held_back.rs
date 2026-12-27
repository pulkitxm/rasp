use std::path::Path;
use std::process::Command;

struct Project(tempfile::TempDir);

const PLAIN: (&str, &str) = (
    "package.json",
    "{ \"name\": \"a\", \"private\": true, \"main\": \"src/a.js\" }\n",
);
const FIX: &[&str] = &["--fix", "--allow-remove-files"];

impl Project {
    fn new(files: &[(&str, &str)]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        for (name, text) in files {
            write(&dir.path().join(name), text);
        }
        Self(dir)
    }

    fn deadcode(&self, args: &[&str]) -> (Option<i32>, String) {
        self.ran(
            Command::new(env!("CARGO_BIN_EXE_rasp"))
                .arg("deadcode")
                .args(args),
        )
    }

    fn ran(&self, rasp: &mut Command) -> (Option<i32>, String) {
        let output = rasp
            .current_dir(self.0.path())
            .env_remove("GITHUB_ACTIONS")
            .output()
            .unwrap();
        let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).replace('\\', "/");
        let said = format!("{}{}", text(&output.stdout), text(&output.stderr));
        (output.status.code(), said)
    }

    fn has(&self, name: &str) -> bool {
        self.0.path().join(name).exists()
    }

    fn read(&self, name: &str) -> String {
        std::fs::read_to_string(self.0.path().join(name)).unwrap()
    }
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

const NAMED: &[(&str, &str, &str)] = &[
    (
        "worker.js",
        "Dockerfile",
        "CMD [\"node\", \"/app/worker.js\"]\n",
    ),
    (
        "src/worker.js",
        "Dockerfile",
        "CMD [\"node\", \"/app/worker.js\"]\n",
    ),
    (
        "src/worker.ts",
        "Dockerfile",
        "CMD [\"node\", \"dist/worker\"]\n",
    ),
    ("src/worker.ts", "Procfile", "x: node dist/worker.js\n"),
    ("src/w/index.js", "Procfile", "x: node src/w\n"),
    ("s/my tool.js", "Makefile", "x:\n\tnode \"s/my tool.js\"\n"),
    ("s/[id].js", "Makefile", "x:\n\tnode \"s/[id].js\"\n"),
    ("s/run.js", "Makefile", "x:\n\tnode $(ROOT)/s/run.js\n"),
    ("s/run.js", "x.sh", "cd s\nnode run.js\n"),
    ("s/run.js", ".gitlab-ci.yml", "x: { script: node s/run }\n"),
    (
        "s/run.js",
        "CMakeLists.txt",
        "add_custom_command(COMMAND node s/run.js)\n",
    ),
    ("s/run.js", "src/a.js", "run(join(ROOT, \"run.js\"));\n"),
    ("src/used.js", "src/a.js", "import \"~/used.js\";\n"),
    (
        "web/app.ts",
        "web/index.html",
        "<script src=\"app.js\"></script>\n",
    ),
    (
        "handler.js",
        "serverless.yml",
        "functions:\n  a:\n    handler: handler.hello\n",
    ),
    ("lambda/main.js", "main.tf", "handler = \"main.run\"\n"),
];

#[test]
fn an_unused_file_that_another_file_names_is_kept_and_told() {
    for &(file, name, text) in NAMED {
        let mut files = vec![
            PLAIN,
            (file, "export {};\n"),
            (name, text),
            ("src/dead.js", "export {};\n"),
        ];
        if name != "src/a.js" {
            files.push(("src/a.js", "\n"));
        }
        let project = Project::new(&files);
        let (code, said) = project.deadcode(FIX);
        assert_eq!(code, Some(0), "{file} in {name}: {said}");
        assert!(project.has(file), "{file} in {name}: {said}");
        assert!(!project.has("src/dead.js"), "{file} in {name}: {said}");
        let told = format!("kept 1 unused file that other files name: {file}");
        assert!(said.contains(&told), "{file} in {name}: {said}");
    }
}

#[test]
fn a_script_in_an_old_encoding_and_a_long_one_count_too() {
    let start = b"node src/worker.js\n";
    let latin = [b"# \xe9\n", start.as_slice()].concat();
    let long = [vec![b'#'; 1_200_000], b"\n".to_vec(), start.to_vec()].concat();
    let wide: Vec<u8> = std::iter::once(0xfeff)
        .chain(start.iter().map(|&byte| u16::from(byte)))
        .flat_map(u16::to_le_bytes)
        .collect();
    for script in [latin, long, wide] {
        let project = Project::new(&[
            PLAIN,
            ("src/a.js", "export {};\n"),
            ("src/worker.js", "export {};\n"),
            ("src/dead.js", "export {};\n"),
        ]);
        std::fs::write(project.0.path().join("run.sh"), script).unwrap();
        let (code, said) = project.deadcode(FIX);
        assert_eq!(code, Some(0), "{said}");
        assert!(project.has("src/worker.js"), "{said}");
        assert!(!project.has("src/dead.js"), "{said}");
    }
}

#[cfg(unix)]
#[test]
fn nothing_is_removed_while_a_script_cannot_be_read() {
    use std::os::unix::fs::PermissionsExt as _;

    for (rules, folder) in [
        ("\n", false),
        ("\n", true),
        ("[files]\nexclude = [\"bin/run.sh\"]\n", false),
    ] {
        let project = Project::new(&[
            PLAIN,
            ("rasp.toml", rules),
            ("src/a.js", "export {};\n"),
            ("src/dead.js", "export {};\n"),
            ("bin/run.sh", "node src/dead.js\n"),
        ]);
        let script = project.0.path().join("bin/run.sh");
        let locked = if folder {
            script.parent().unwrap()
        } else {
            &script
        };
        let mode = |mode| std::fs::set_permissions(locked, std::fs::Permissions::from_mode(mode));
        mode(0o000).unwrap();
        let is_open = std::fs::read(&script).is_ok();
        let (code, said) = project.deadcode(FIX);
        mode(0o755).unwrap();
        if is_open {
            return;
        }
        let is_excluded = rules != "\n";
        assert_eq!(code, Some(if is_excluded { 0 } else { 2 }), "{said}");
        assert_eq!(project.has("src/dead.js"), !is_excluded, "{said}");
        assert_eq!(said.contains("cannot read bin"), !is_excluded, "{said}");
    }
}

#[test]
fn a_file_that_only_settings_and_prose_name_is_removed() {
    let project = Project::new(&[
        (
            "package.json",
            "{ \"name\": \"a\", \"main\": \"src/a.js\", \"private\": true, \"files\": [\"src/dead.js\"], \"scripts\": { \"x\": \"eslint src/**/*.js\" } }\n",
        ),
        (
            "tsconfig.json",
            "{ \"include\": [\"src/**/*\"], \"files\": [\"src/dead.js\"] }\n",
        ),
        ("README.md", "See src/dead.js.\n"),
        (".prettierignore", "src/dead.js\n"),
        ("lib/dead.js", "export {};\n"),
        ("src/a.js", "import \"../lib/dead.js\";\n"),
        ("src/dead.js", "import \"./also.js\";\n"),
        ("src/also.js", "import \"./dead.js\";\n"),
    ]);
    let (code, said) = project.deadcode(FIX);
    assert_eq!(code, Some(0), "{said}");
    assert!(!project.has("src/dead.js"), "{said}");
    assert!(!project.has("src/also.js"), "{said}");
    assert!(project.has("lib/dead.js"), "{said}");
    assert!(!said.contains("other files name"), "{said}");
}

#[test]
fn a_glob_that_only_covers_or_checks_code_keeps_nothing() {
    for (name, text) in [
        (
            "vite.config.ts",
            "export default { test: { coverage: { include: [\"src/**/*.js\"] } } };\n",
        ),
        (
            "lint-staged.config.js",
            "export default { \"src/**/*.{js,ts}\": \"x\" };\n",
        ),
        ("sonar-project.properties", "sonar.exclusions=src/**/*.js\n"),
    ] {
        let project = Project::new(&[
            PLAIN,
            ("src/a.js", "\n"),
            ("src/dead.js", "\n"),
            (name, text),
        ]);
        let (_, said) = project.deadcode(FIX);
        assert!(!project.has("src/dead.js"), "{name}: {said}");
    }
}

#[test]
fn a_config_that_only_names_the_folder_of_code_keeps_nothing() {
    for (name, text) in [
        (
            ".github/dependabot.yml",
            "updates:\n  - directory: \"/src\"\n",
        ),
        (
            ".github/workflows/a.yml",
            "on: push\njobs:\n  a:\n    working-directory: src\n",
        ),
        (
            "tsconfig.json",
            "{ \"compilerOptions\": { \"rootDir\": \"src\" } }\n",
        ),
        ("vercel.json", "{ \"outputDirectory\": \"src\" }\n"),
        (
            ".github/workflows/b.yml",
            "on:\n  push:\n    paths: ['src/**/*.js']\n",
        ),
        (
            "codegen.ts",
            "export default { documents: [\"src/**/*.js\"] };\n",
        ),
        ("Makefile", "x:\n\tnodemon --watch 'src/**/*.js' lib/b.js\n"),
        (
            ".github/workflows/c.yml",
            "on:\n  push:\n    paths: ['src/**', 'package.json']\n",
        ),
        (
            ".github/workflows/d.yml",
            "key: v1-${{ hashFiles('src/**/*.js') }}\n",
        ),
        (
            "codecov.yml",
            "# run on src/** changes\nignore: ['src/**/*.js', test]\n",
        ),
    ] {
        let project = Project::new(&[
            PLAIN,
            ("src/a.js", "\n"),
            ("src/dead.js", "\n"),
            (name, text),
        ]);
        let (_, said) = project.deadcode(FIX);
        assert!(!project.has("src/dead.js"), "{name}: {said}");
    }
}

#[test]
fn the_whole_repository_is_searched_for_names() {
    let project = Project::new(&[
        (".git/HEAD", "ref: refs/heads/main\n"),
        ("web/package.json", PLAIN.1),
        ("web/src/a.js", "\n"),
        ("web/s/one.js", "export {};\n"),
        ("web/s/two.js", "export {};\n"),
        ("web/s/dead.js", "export {};\n"),
        ("Makefile", "x:\n\tcd web && node s/two.js\n"),
        (
            ".github/workflows/ci.yml",
            "on: push\njobs:\n  x:\n    runs-on: u\n    steps:\n      - run: node $DIR/web/s/one.js\n",
        ),
    ]);
    let (_, said) = project.deadcode(FIX);
    assert!(project.has("web/s/one.js"), "{said}");
    assert!(project.has("web/s/two.js"), "{said}");
    assert!(!project.has("web/s/dead.js"), "{said}");
}

#[test]
fn an_import_in_one_package_names_no_file_of_another() {
    let project = Project::new(&[
        (
            "package.json",
            "{ \"name\": \"r\", \"private\": true, \"workspaces\": [\"p/*\"] }\n",
        ),
        ("p/one/package.json", PLAIN.1),
        ("p/one/src/a.js", "import \"@/part/x.js\";\n"),
        ("p/one/part/x.js", "export {};\n"),
        (
            "p/two/package.json",
            "{ \"name\": \"b\", \"private\": true, \"main\": \"src/a.js\" }\n",
        ),
        ("p/two/src/a.js", "\n"),
        ("p/two/part/x.js", "export {};\n"),
    ]);
    let (_, said) = project.deadcode(FIX);
    assert!(project.has("p/one/part/x.js"), "{said}");
    assert!(!project.has("p/two/part/x.js"), "{said}");
}

#[test]
fn a_script_that_git_tracks_in_an_ignored_folder_counts() {
    let project = Project::new(&[
        PLAIN,
        ("src/a.js", "\n"),
        ("src/tool.js", "\n"),
        ("src/dead.js", "\n"),
        (".gitignore", "own/\n"),
        ("own/run.sh", "node ../src/tool.js\n"),
    ]);
    for args in [&["init", "-q"][..], &["add", "-f", "own/run.sh"]] {
        let done = Command::new("git")
            .args(args)
            .current_dir(project.0.path())
            .status();
        assert!(done.unwrap().success(), "git {args:?}");
    }
    let (_, said) = project.deadcode(FIX);
    assert!(project.has("src/tool.js"), "{said}");
    assert!(!project.has("src/dead.js"), "{said}");
}

#[cfg(unix)]
#[test]
fn nothing_is_removed_while_git_cannot_tell_what_it_tracks() {
    let project = Project::new(&[
        PLAIN,
        ("src/a.js", "\n"),
        ("src/dead.js", "\n"),
        ("programs/git", "not a program\n"),
    ]);
    let made = Command::new("git")
        .args(["init", "-q"])
        .current_dir(project.0.path())
        .status();
    assert!(made.unwrap().success());
    let (code, said) = project.ran(
        Command::new(env!("CARGO_BIN_EXE_rasp"))
            .arg("deadcode")
            .args(FIX)
            .env("PATH", project.0.path().join("programs")),
    );
    assert_eq!(code, Some(2), "{said}");
    assert!(project.has("src/dead.js"), "{said}");
}

#[cfg(unix)]
#[test]
fn a_file_that_a_link_leads_to_is_kept() {
    let project = Project::new(&[
        PLAIN,
        ("src/a.js", "\n"),
        ("src/main-app.js", "\n"),
        ("src/dead.js", "\n"),
        ("public/index.html", "<script src=\"./app.js\"></script>\n"),
    ]);
    std::os::unix::fs::symlink("../src/main-app.js", project.0.path().join("public/app.js"))
        .unwrap();
    let (_, said) = project.deadcode(FIX);
    assert!(project.has("src/main-app.js"), "{said}");
    assert!(!project.has("src/dead.js"), "{said}");
}

#[test]
fn files_that_the_user_excludes_are_never_changed() {
    let manifest = "{\n  \"name\": \"v\",\n  \"dependencies\": { \"left-pad\": \"1\" }\n}\n";
    for (name, text) in [
        ("rasp.toml", "[files]\nexclude = [\"vendor/**\"]\n"),
        (".raspignore", "vendor/\n"),
    ] {
        let project = Project::new(&[
            (
                "package.json",
                "{ \"name\": \"a\", \"main\": \"src/a.js\", \"workspaces\": [\"vendor/v\"] }\n",
            ),
            (name, text),
            ("src/a.js", "import \"../vendor/x.js\";\n"),
            ("src/dead.js", "export {};\n"),
            ("vendor/x.js", "export const x = 1;\n"),
            ("vendor/v/package.json", manifest),
            ("vendor/v/dead.js", "export {};\n"),
            (
                "node_modules/left-pad/package.json",
                "{ \"name\": \"left-pad\" }\n",
            ),
        ]);
        let (_, said) = project.deadcode(FIX);
        assert!(project.has("vendor/v/dead.js"), "{name}: {said}");
        assert!(!project.has("src/dead.js"), "{name}: {said}");
        assert_eq!(project.read("vendor/v/package.json"), manifest, "{said}");
        assert_eq!(
            project.read("vendor/x.js"),
            "export const x = 1;\n",
            "{said}"
        );
    }
}

#[test]
fn a_file_that_stays_keeps_what_it_uses() {
    let manifest = "{\n  \"name\": \"a\",\n  \"main\": \"src/a.js\",\n  \"dependencies\": {\n    \"left-pad\": \"1\",\n    \"right-pad\": \"1\"\n  }\n}\n";
    let user = "import pad from \"left-pad\";\nimport { b } from \"../src/b.js\";\nimport \"./part.js\";\n\npad(b);\n";
    for (rules, script) in [
        ("[files]\nexclude = [\"tools/run.js\"]\n", "\n"),
        ("\n", "x:\n\tnode tools/run.js\n"),
    ] {
        for args in [FIX, &["--fix"]] {
            let project = Project::new(&[
                ("package.json", manifest),
                ("rasp.toml", rules),
                ("Makefile", script),
                (
                    "src/a.js",
                    "import { a } from \"./b.js\";\nimport { c } from \"./c.js\";\n\na(c);\n",
                ),
                ("src/b.js", "export const a = 1;\nexport const b = 2;\n"),
                ("src/c.js", "export const c = 1;\nexport const d = 2;\n"),
                ("tools/run.js", user),
                ("tools/part.js", "export {};\n"),
                ("tools/dead.js", "export {};\n"),
                (
                    "node_modules/left-pad/package.json",
                    "{ \"name\": \"left-pad\" }\n",
                ),
                (
                    "node_modules/right-pad/package.json",
                    "{ \"name\": \"right-pad\" }\n",
                ),
            ]);
            let (_, said) = project.deadcode(args);
            assert!(project.has("tools/run.js"), "{said}");
            assert!(project.has("tools/part.js"), "{said}");
            assert_eq!(project.has("tools/dead.js"), args != FIX, "{said}");
            let kept = "export const a = 1;\nexport const b = 2;\n";
            assert_eq!(project.read("src/b.js"), kept, "{said}");
            let cut = "export const c = 1;\nconst d = 2;\n";
            assert_eq!(project.read("src/c.js"), cut, "{said}");
            let now = project.read("package.json");
            assert!(now.contains("left-pad"), "{now}{said}");
            assert!(!now.contains("right-pad"), "{now}{said}");
        }
    }
}

#[cfg(unix)]
#[test]
fn a_broken_link_in_place_of_settings_is_named_and_nothing_is_removed() {
    for name in ["tsconfig.json", "p/x/package.json", "requirements.txt"] {
        let project = Project::new(&[
            ("src/a.js", "import \"~/b\";\n"),
            ("src/dead.js", "export {};\n"),
            ("p/x/index.js", "export {};\n"),
            ("a.py", "import requests\n\nprint(requests)\n"),
            (
                "package.json",
                "{ \"name\": \"a\", \"main\": \"src/a.js\", \"workspaces\": [\"p/*\"] }\n",
            ),
        ]);
        std::os::unix::fs::symlink("nowhere", project.0.path().join(name)).unwrap();
        let (code, said) = project.deadcode(FIX);
        assert_eq!(code, Some(2), "{name}: {said}");
        assert!(
            said.contains(&format!("cannot read {name}")),
            "{name}: {said}"
        );
        assert!(project.has("src/dead.js"), "{name}: {said}");
        assert!(project.has("p/x/index.js"), "{name}: {said}");
    }
}

fn notebook(cells: &[&str]) -> String {
    let cells: Vec<String> = cells
        .iter()
        .map(|code| format!("{{\"cell_type\":\"code\",\"source\":[\"{code}\"]}}"))
        .collect();
    format!("{{\"cells\":[{}]}}\n", cells.join(","))
}

#[test]
fn a_notebook_with_the_syntax_of_ipython_is_read() {
    let text = notebook(&[
        "%%bash\\nls -l | wc",
        "%%time\\nimport requests",
        "requests?",
        "files = !ls",
        "if files:\\n    !ls",
        "%matplotlib inline",
    ]);
    let project = Project::new(&[
        ("requirements.txt", "requests\n"),
        ("a.py", "print(1)\n"),
        ("n.ipynb", &text),
    ]);
    let (code, said) = project.deadcode(&[]);
    assert_eq!(code, Some(0), "{said}");
}

#[test]
fn a_notebook_that_does_not_parse_is_named() {
    for text in ["{", &notebook(&["import requests", "x = = 1"])] {
        let project = Project::new(&[
            ("requirements.txt", "requests\n"),
            ("a.py", "print(1)\n"),
            ("n.ipynb", text),
        ]);
        let (code, said) = project.deadcode(&[]);
        assert_eq!(code, Some(2), "{text}: {said}");
        let named = "cannot check n.ipynb: it does not parse";
        assert!(said.contains(named), "{text}: {said}");
        assert_eq!(said.contains("DEP002"), text == "{", "{text}: {said}");
    }
}

#[test]
fn a_path_for_vulture_that_does_not_exist_is_named() {
    let project = Project::new(&[
        (
            "pyproject.toml",
            "[tool.vulture]\npaths = [\"gone\", \"a.py\"]\n",
        ),
        ("a.py", "def unused():\n    return 1\n"),
    ]);
    let (code, said) = project.deadcode(&[]);
    assert_eq!(code, Some(2), "{said}");
    let named = "`paths` in [tool.vulture] names gone, which does not exist";
    assert!(said.contains(named), "{said}");
    assert!(said.contains("unused"), "{said}");
}
