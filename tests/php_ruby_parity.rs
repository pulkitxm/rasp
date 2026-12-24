use std::collections::{BTreeMap, BTreeSet};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

type Key = (String, u64, u64, String);

fn official(env: &str, name: &str) -> Option<PathBuf> {
    if let Some(path) = std::env::var_os(env) {
        return Some(PathBuf::from(path));
    }
    assert!(
        std::env::var_os("CI").is_none(),
        "{env} must point at the official {name} in CI"
    );
    None
}

fn project(files: &[(&str, &str)]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    _ = Command::new("git")
        .args(["init", "-q"])
        .current_dir(&root)
        .status()
        .unwrap();
    for (rel, text) in files {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    (dir, root)
}

fn rasp(root: &Path, args: &[&str], env: &[(&str, &Path)]) -> std::process::Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
    _ = command
        .args(args)
        .current_dir(root)
        .env_remove("RASP_MAGO")
        .env_remove("GITHUB_ACTIONS");
    for (key, value) in env {
        _ = command.env(key, value);
    }
    command.output().unwrap()
}

fn rasp_findings(root: &Path, env: &[(&str, &Path)]) -> BTreeSet<Key> {
    let output = rasp(root, &["lint", "--output-format", "json", "."], env);
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap_or_else(|e| {
        panic!(
            "rasp lint printed invalid JSON ({e}): {}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
    });
    value["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| {
            (
                d["path"].as_str().unwrap().to_owned(),
                d["line"].as_u64().unwrap(),
                d["column"].as_u64().unwrap(),
                d["rule"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

fn piped(program: &Path, args: &[&str], dir: &Path, text: &str) -> String {
    let mut child = Command::new(program)
        .args(args)
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(text.as_bytes())
        .unwrap();
    String::from_utf8(child.wait_with_output().unwrap().stdout).unwrap()
}

const PHP: &[(&str, &str)] = &[
    (
        "mago.toml",
        "[formatter]\nprint-width = 80\n\n[linter.rules]\nno-empty = { enabled = true }\n",
    ),
    (
        "src/Cart.php",
        "<?php\nnamespace App;\nclass Cart{private array $items=array();\npublic function add($item){ if($item == null){return;} $this->items[]=$item; }\npublic function total(){return count($this->items);}}\n",
    ),
    (
        "src/helpers.php",
        "<?php\nfunction money($v){return \"$\".number_format($v,2);}\n$unused = array(1,2,3);\n",
    ),
];

#[test]
fn php_matches_mago() {
    let Some(mago) = official("RASP_PARITY_MAGO", "mago") else {
        return;
    };
    let (_dir, root) = project(PHP);
    let output = Command::new(&mago)
        .args(["lint", "--reporting-format", "json"])
        .args(["src/Cart.php", "src/helpers.php"])
        .current_dir(&root)
        .output()
        .unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let want: BTreeSet<Key> = report["issues"]
        .as_array()
        .unwrap()
        .iter()
        .map(|issue| {
            let span = &issue["annotations"][0]["span"];
            (
                span["file_id"]["name"].as_str().unwrap().replace('\\', "/"),
                span["start"]["line"].as_u64().unwrap(),
                span["start"]["column"].as_u64().unwrap(),
                format!("mago/{}", issue["code"].as_str().unwrap()),
            )
        })
        .collect();
    assert!(want.len() >= 3, "{want:?}");
    assert_eq!(rasp_findings(&root, &[]), want);

    let output = rasp(&root, &["fmt", "."], &[]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    for (rel, original) in PHP.iter().filter(|(rel, _)| rel.ends_with("php")) {
        let want = piped(
            &mago,
            &["fmt", "--stdin-input", &format!("--stdin-filepath={rel}")],
            &root,
            original,
        );
        let got = std::fs::read_to_string(root.join(rel)).unwrap();
        assert_ne!(got, *original, "{rel} was reformatted");
        assert_eq!(got, want, "{rel} differs from mago fmt");
    }

    let (_fixed_dir, fixed) = project(PHP);
    drop(rasp(&fixed, &["lint", "--fix", "."], &[]));
    let (_expected_dir, expected) = project(PHP);
    _ = Command::new(&mago)
        .args(["lint", "--fix", "src/Cart.php", "src/helpers.php"])
        .current_dir(&expected)
        .status()
        .unwrap();
    let mut changed = 0;
    for (rel, original) in PHP {
        let got = std::fs::read_to_string(fixed.join(rel)).unwrap();
        changed += usize::from(got != *original);
        assert_eq!(
            got,
            std::fs::read_to_string(expected.join(rel)).unwrap(),
            "{rel} differs from mago lint --fix"
        );
    }
    assert!(changed > 0, "mago fixed something");
}

const PHP_TREE: &[(&str, &str)] = &[
    PHP[1],
    PHP[2],
    (
        "src/crlf.php",
        "<?php\r\nfunction a($x){return $x;}\r\n// note\r\n$y=[1,2,3];\r\n",
    ),
    (
        "src/page.php",
        "<html>\n<? if($x): ?>\n  <p><?=$x?></p>\n<? endif ?>\n<?php foreach($a as $b){ echo $b ;} ?>\n</html>\n",
    ),
    (
        "src/chain.php",
        "<?php\nuse B\\C;use A\\B;\n$x=$query->where('name','=',$name)->orWhere('email','=',$email)->orderBy('created_at','desc')->first();\n$s=<<<EOT\n  Hello {$name}\n  EOT;\n$f=fn(int|null $v):?string=>$v===null?null:(string)$v;\nfinal class K{const A=1;abstract protected static function z(?int $a=null,string ...$r):void;}\n",
    ),
    ("extra/lib.php", "<?php\n$a=array(1,2);\n"),
    ("mixed/gen/out.php", "<?php\n$a=array(1,2);\n"),
];

type Files = &'static [(&'static str, &'static str)];

const ANOTHER_WORKSPACE: &str = "another workspace";

const PHP_CONFIGS: &[(&str, Files)] = &[
    ("no config", &[]),
    ("an empty config", &[("mago.toml", "")]),
    (
        "the PER-CS preset",
        &[("mago.toml", "[formatter]\npreset = \"per-cs\"\n")],
    ),
    (
        "the Laravel preset with an override",
        &[(
            "mago.toml",
            "[formatter]\npreset = \"laravel\"\nprint-width = 60\n",
        )],
    ),
    (
        "the Drupal preset for an older PHP",
        &[(
            "mago.toml",
            "php-version = \"8.1\"\n[formatter]\npreset = \"drupal\"\n",
        )],
    ),
    (
        "tabs and double quotes",
        &[(
            "mago.toml",
            "[formatter]\nuse-tabs = true\nsingle-quote = false\n",
        )],
    ),
    (
        "a YAML config",
        &[("mago.yaml", "formatter:\n  tab-width: 3\n")],
    ),
    (
        "a JSON config",
        &[("mago.json", "{\"formatter\": {\"tab-width\": 6}}\n")],
    ),
    (
        "a dist config",
        &[("mago.dist.toml", "[formatter]\ntab-width = 2\n")],
    ),
    (
        "a config beside a dist config",
        &[
            ("mago.toml", "[formatter]\nprint-width = 50\n"),
            ("mago.dist.toml", "[formatter]\ntab-width = 2\n"),
        ],
    ),
    (
        "a config that extends another",
        &[
            (
                "mago.toml",
                "extends = \"base/mago.yaml\"\n[formatter]\nprint-width = 70\nexcludes = [\"mixed\"]\n",
            ),
            (
                "base/mago.yaml",
                "formatter:\n  tab-width: 2\n  print-width: 40\n  excludes: [extra]\n",
            ),
        ],
    ),
    (
        "excluded paths and globs",
        &[(
            "mago.toml",
            "[source]\nexcludes = [\"extra\"]\n[formatter]\nexcludes = [\"**/gen/**\", \"./src/c*.php\"]\n",
        )],
    ),
    (
        "a list of configs that share one",
        &[
            (
                "mago.toml",
                "extends = [\"one.toml\", \"two\"]\n[formatter]\nprint-width = 90\n",
            ),
            (
                "one.toml",
                "extends = \"common.json\"\n[formatter]\ntab-width = 2\nexcludes = [\"extra\"]\n",
            ),
            (
                "two/mago.yaml",
                "formatter:\n  tab-width: 3\n  excludes: [mixed]\n",
            ),
            ("common.json", "{\"formatter\": {\"use-tabs\": true}}\n"),
        ],
    ),
    (
        "two configs that extend the same one",
        &[
            ("mago.toml", "extends = [\"one.toml\", \"two.toml\"]\n"),
            (
                "one.toml",
                "extends = \"common.toml\"\n[formatter]\ntab-width = 2\n",
            ),
            (
                "two.toml",
                "extends = \"common.toml\"\n[formatter]\nprint-width = 60\n",
            ),
            ("common.toml", "[formatter]\nuse-tabs = true\n"),
        ],
    ),
    (
        "a config that extends itself",
        &[("mago.toml", "extends = \"mago.toml\"\n")],
    ),
    (
        "folders that are only read",
        &[(
            "mago.toml",
            "[source]\npaths = [\"src\"]\nincludes = [\"extra\"]\n",
        )],
    ),
    (
        ANOTHER_WORKSPACE,
        &[(
            "mago.toml",
            "[source]\nworkspace = \"src\"\nexcludes = [\"helpers.php\"]\n[formatter]\ntab-width = 7\n",
        )],
    ),
    (
        "short tags switched off",
        &[("mago.toml", "[parser]\nenable-short-tags = false\n")],
    ),
    (
        "a matching version pin",
        &[(
            "mago.toml",
            "version = \"1.66\"\n[formatter]\ntab-width = 5\n",
        )],
    ),
    (
        "a version pin that does not match",
        &[("mago.toml", "version = \"2\"\n")],
    ),
    (
        "an unknown option",
        &[("mago.toml", "[formatter]\nno-such-option = true\n")],
    ),
    (
        "a file with a syntax error",
        &[("src/broken.php", "<?php\nfunction ( { $a = ;\n")],
    ),
];

fn php_files(root: &Path) -> BTreeMap<PathBuf, String> {
    let mut pending = vec![root.to_path_buf()];
    let mut files = BTreeMap::new();
    while let Some(dir) = pending.pop() {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                if !path.ends_with(".git") {
                    pending.push(path);
                }
            } else {
                let text = std::fs::read_to_string(&path).unwrap();
                drop(files.insert(path.strip_prefix(root).unwrap().to_path_buf(), text));
            }
        }
    }
    files
}

fn php_layout(
    mago: &Path,
    name: &str,
    config: Files,
    shared: Files,
    variables: &[(&str, &str)],
) -> String {
    let files = [PHP_TREE, config].concat();
    let home = tempfile::tempdir().unwrap();
    for (rel, text) in shared {
        let path = home.path().join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let run = |program: &Path, before: &[&str], root: &Path| {
        Command::new(program)
            .args(before)
            .args(["fmt", "."])
            .current_dir(root)
            .env("HOME", home.path())
            .env("USERPROFILE", home.path())
            .env("RASP_NO_CACHE", "1")
            .env("RASP_MAGO", home.path().join("missing"))
            .env_remove("XDG_CONFIG_HOME")
            .envs(variables.iter().copied())
            .output()
            .unwrap()
    };
    let configured = config.iter().any(|(file, _)| file.contains("mago.")) || !variables.is_empty();
    let (_expected_dir, expected) = project(&files);
    let official = run(
        mago,
        if configured {
            &[]
        } else {
            &["--php-version=7.4", "--allow-unsupported-php-version"]
        },
        &expected,
    );
    let (_got_dir, got) = project(&files);
    let ours = run(Path::new(env!("CARGO_BIN_EXE_rasp")), &[], &got);
    assert_eq!(
        ours.status.success(),
        official.status.success(),
        "{name}: {}{}\nmago: {}",
        String::from_utf8_lossy(&ours.stdout),
        String::from_utf8_lossy(&ours.stderr),
        String::from_utf8_lossy(&official.stderr)
    );
    let want = php_files(&expected);
    let workspace = if name == ANOTHER_WORKSPACE { "src" } else { "" };
    for (rel, text) in php_files(&got) {
        if rel.starts_with(workspace) && rel.extension().is_some_and(|ext| ext == "php") {
            assert_eq!(text, want[&rel], "{name}: {} differs", rel.display());
        }
    }
    want[Path::new("src/chain.php")].clone()
}

#[test]
fn php_configs_match_mago() {
    let Some(mago) = official("RASP_PARITY_MAGO", "mago") else {
        return;
    };
    let layouts: BTreeSet<String> = PHP_CONFIGS
        .iter()
        .map(|(name, config)| php_layout(&mago, name, config, &[], &[]))
        .collect();
    assert!(layouts.len() >= 11, "{} layouts", layouts.len());
}

type Case = (&'static str, Files, Files, Files);

#[test]
fn php_settings_from_outside_the_project_match_mago() {
    let Some(mago) = official("RASP_PARITY_MAGO", "mago") else {
        return;
    };
    let narrow: Files = &[(".config/mago.toml", "[formatter]\nprint-width = 50\n")];
    let wide: Files = &[("mago.toml", "[formatter]\ntab-width = 2\n")];
    let old: Files = &[("mago.toml", "php-version = \"7.4\"\n")];
    let pinned: Files = &[(
        "mago.toml",
        "version = \"1.2\"\nversion-drift-fail-level = \"minor\"\n",
    )];
    let cases: &[Case] = &[
        ("a shared config", &[], narrow, &[]),
        ("a shared config beside a project config", wide, narrow, &[]),
        ("a PHP version that mago refuses", old, &[], &[]),
        (
            "a PHP version from the environment",
            old,
            &[],
            &[("MAGO_PHP_VERSION", "8.2")],
        ),
        (
            "a PHP version the environment allows",
            old,
            &[],
            &[("MAGO_ALLOW_UNSUPPORTED_PHP_VERSION", "true")],
        ),
        ("a pin with a drift level", pinned, &[], &[]),
        (
            "a pin the environment ignores",
            pinned,
            &[],
            &[("MAGO_NO_VERSION_CHECK", "1")],
        ),
    ];
    for (name, config, shared, variables) in cases {
        drop(php_layout(&mago, name, config, shared, variables));
    }
}

const RUBY: &[(&str, &str)] = &[
    (
        ".rubocop.yml",
        "AllCops:\n  NewCops: enable\n  SuggestExtensions: false\nStyle/StringLiterals:\n  EnforcedStyle: double_quotes\n",
    ),
    (
        "lib/cart.rb",
        "class Cart\n  def initialize( items )\n      @items=items\n  end\n  def total\n    return @items.map { |i| i.price }.sum\n  end\nend\n",
    ),
    ("Gemfile", "source 'https://rubygems.org'\ngem 'rake'\n"),
];

#[test]
fn ruby_matches_rubocop() {
    let Some(rubocop) = official("RASP_PARITY_RUBOCOP", "rubocop") else {
        return;
    };
    let env: &[(&str, &Path)] = &[("RASP_RUBOCOP", &rubocop)];
    let (_dir, root) = project(RUBY);
    let output = Command::new(&rubocop)
        .args([
            "--format=json",
            "--force-exclusion",
            "lib/cart.rb",
            "Gemfile",
        ])
        .current_dir(&root)
        .output()
        .unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let mut want = BTreeSet::new();
    for file in report["files"].as_array().unwrap() {
        for offense in file["offenses"].as_array().unwrap() {
            _ = want.insert((
                file["path"].as_str().unwrap().to_owned(),
                offense["location"]["start_line"].as_u64().unwrap(),
                offense["location"]["start_column"].as_u64().unwrap(),
                format!("rubocop/{}", offense["cop_name"].as_str().unwrap()),
            ));
        }
    }
    assert!(
        want.iter().any(|k| k.3 == "rubocop/Style/StringLiterals"),
        "config applies: {want:?}"
    );
    assert_eq!(rasp_findings(&root, env), want);

    let output = rasp(&root, &["fmt", "."], env);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    for (rel, original) in RUBY.iter().filter(|(rel, _)| !rel.starts_with('.')) {
        let want = piped(
            &rubocop,
            &["--fix-layout", "--stderr", "--format=quiet", "--stdin", rel],
            &root,
            original,
        );
        let want = if cfg!(windows) {
            want.replace("\r\n", "\n")
        } else {
            want
        };
        assert_eq!(
            std::fs::read_to_string(root.join(rel)).unwrap(),
            want,
            "{rel} differs from rubocop --fix-layout"
        );
    }
    assert_ne!(
        std::fs::read_to_string(root.join("lib/cart.rb")).unwrap(),
        RUBY[1].1,
        "lib/cart.rb was reformatted"
    );

    let (_fixed_dir, fixed) = project(RUBY);
    drop(rasp(&fixed, &["lint", "--fix", "."], env));
    let (_expected_dir, expected) = project(RUBY);
    _ = Command::new(&rubocop)
        .args(["--autocorrect", "--format=quiet", "lib/cart.rb", "Gemfile"])
        .current_dir(&expected)
        .status()
        .unwrap();
    for (rel, _) in RUBY {
        let want = std::fs::read_to_string(expected.join(rel)).unwrap();
        let want = if cfg!(windows) {
            want.replace("\r\n", "\n")
        } else {
            want
        };
        assert_eq!(
            std::fs::read_to_string(fixed.join(rel)).unwrap(),
            want,
            "{rel} differs from rubocop --autocorrect"
        );
    }
}
