use std::path::{Path, PathBuf};
use std::process::Command;

type Files<'a> = &'a [(&'a str, &'a str)];

const QUIET: &str = "AllCops:\n  NewCops: disable\n  SuggestExtensions: false\nLayout/EndOfLine:\n  Enabled: false\n";
const UGLY: &str = "# frozen_string_literal: true\n\nx  =  1\nputs  x\n";
const SOURCES: Files<'_> = &[
    ("a.rb", UGLY),
    ("no newline.rb", "x  =  1"),
    ("empty.rb", ""),
    ("crlf.rb", "x  =  1\r\nputs  x\r\n"),
    ("mark.rb", "\u{feff}x  =  1\n"),
    ("bytes.rb", "x  =  '\u{e9}\u{1f600}'  \n"),
    ("two words/b.rb", "def  f\nx   = 1\n  x\nend\n"),
    ("told.rb", "x  =  1 # rubocop:disable GraphQL/Foo\n"),
];

fn official() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("RASP_PARITY_RUBOCOP") {
        return Some(PathBuf::from(path));
    }
    assert!(
        std::env::var_os("CI").is_none(),
        "RASP_PARITY_RUBOCOP must point at the official rubocop in CI"
    );
    None
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

struct Project {
    _dir: tempfile::TempDir,
    root: PathBuf,
    rubocop: PathBuf,
}

struct Shown {
    text: String,
    code: Option<i32>,
}

impl Project {
    fn new(files: &[Files<'_>]) -> Option<Self> {
        let rubocop = official()?;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap().join("a project");
        std::fs::create_dir_all(root.join(".git")).unwrap();
        for (rel, text) in files.concat() {
            write(&root.join(rel), text);
        }
        Some(Self {
            _dir: dir,
            root,
            rubocop,
        })
    }

    fn rasp(&self, args: &[&str]) -> Shown {
        self.rasp_with(args, &[])
    }

    fn rasp_with(&self, args: &[&str], variables: &[(&str, &str)]) -> Shown {
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(args)
            .current_dir(&self.root)
            .env("RASP_RUBOCOP", &self.rubocop)
            .env("RASP_NO_CACHE", "1")
            .env("NO_COLOR", "1")
            .env("RAYON_NUM_THREADS", "1")
            .env_remove("BUNDLE_GEMFILE")
            .env_remove("GITHUB_ACTIONS")
            .envs(variables.iter().copied())
            .output()
            .unwrap();
        let text = [&output.stdout, &output.stderr]
            .map(|part| String::from_utf8_lossy(part))
            .concat();
        Shown {
            text,
            code: output.status.code(),
        }
    }

    fn piped(&self, args: &[&str], text: &str) -> Shown {
        use std::io::Write as _;

        let mut child = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(args)
            .current_dir(&self.root)
            .env("RASP_RUBOCOP", &self.rubocop)
            .env("NO_COLOR", "1")
            .env("RAYON_NUM_THREADS", "1")
            .env_remove("BUNDLE_GEMFILE")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let mut stdin = child.stdin.take().unwrap();
        stdin.write_all(text.as_bytes()).unwrap();
        drop(stdin);
        let output = child.wait_with_output().unwrap();
        let text = [&output.stdout, &output.stderr]
            .map(|part| String::from_utf8_lossy(part))
            .concat();
        Shown {
            text,
            code: output.status.code(),
        }
    }

    fn read(&self, rel: &str) -> String {
        std::fs::read_to_string(self.root.join(rel)).unwrap()
    }

    fn sources(&self) -> Vec<String> {
        SOURCES.iter().map(|(rel, _)| self.read(rel)).collect()
    }
}

fn with(config: &str) -> Option<Project> {
    Project::new(&[&[(".rubocop.yml", config)], SOURCES])
}

fn as_written() -> Vec<String> {
    SOURCES.iter().map(|(_, text)| (*text).to_owned()).collect()
}

const OTHER_CONFIGS: [(&str, &str); 2] = [
    (
        "inherit_gem:\n  rubocop-no-such-style: rubocop.yml\n",
        "rubocop-no-such-style",
    ),
    (
        "plugins: rubocop-md\nLayout/LineLength:\n  Enabled: true\n",
        "rubocop-md",
    ),
];

#[test]
fn a_config_that_an_option_names_is_asked_about_missing_gems() {
    for (config, gem) in OTHER_CONFIGS {
        let other = format!("{config}{QUIET}");
        let named = "--config other.yml\n";
        for (dotfile, variables) in [
            (named, [("RASP_NO_CACHE", "1")]),
            ("", [("RUBOCOP_OPTS", "-c other.yml")]),
        ] {
            let Some(project) = Project::new(&[
                &[
                    (".rubocop.yml", QUIET),
                    ("other.yml", &other),
                    (".rubocop", dotfile),
                ],
                SOURCES,
            ]) else {
                return;
            };
            let shown = project.rasp_with(&["fmt", "."], &variables);
            assert_eq!(shown.code, Some(2), "{config}{dotfile}{}", shown.text);
            assert!(shown.text.contains(gem), "{}", shown.text);
            assert_eq!(project.sources(), as_written(), "{config}{dotfile}");
        }
        let project = Project::new(&[&[
            (".rubocop.yml", QUIET),
            ("other.yml", &other),
            (".rubocop", named),
        ]])
        .unwrap();
        let shown = project.piped(&["fmt", "--stdin-filename", "a.rb"], UGLY);
        assert_eq!(shown.code, Some(2), "{config}{}", shown.text);
    }
}

#[test]
fn an_option_that_asks_for_corrections_never_makes_lint_write() {
    for option in [
        "-a",
        "-A",
        "-x",
        "--autocorrect",
        "--autocorrect-all",
        "--fix-layout",
    ] {
        for (dotfile, variable) in [(option, ""), ("", option)] {
            for config in ["", "plugins: rubocop-graphql\n"] {
                let config = format!("{config}{QUIET}");
                let Some(project) =
                    Project::new(&[&[(".rubocop.yml", &config), (".rubocop", dotfile)], SOURCES])
                else {
                    return;
                };
                let shown = project.rasp_with(&["lint", "."], &[("RUBOCOP_OPTS", variable)]);
                assert_eq!(project.sources(), as_written(), "{option}{}", shown.text);
                assert!(
                    shown.text.contains("Layout/SpaceAroundOperators"),
                    "{option}{}",
                    shown.text
                );
            }
        }
    }
}

#[test]
fn no_option_of_a_project_makes_rasp_write_another_file() {
    for option in [
        "--auto-gen-config",
        "--auto-gen-config --exclude-limit 5 --no-offense-counts",
        "--regenerate-todo",
        "--init",
        "-f progress --out x.txt",
        "-o x.txt",
        "\\-A",
    ] {
        for command in ["lint", "fmt"] {
            let Some(project) = Project::new(&[&[
                (".rubocop.yml", QUIET),
                ("a.rb", UGLY),
                (".rubocop", option),
            ]]) else {
                return;
            };
            let shown = project.rasp(&[command, "."]);
            let mut names: Vec<_> = std::fs::read_dir(&project.root)
                .unwrap()
                .map(|entry| entry.unwrap().file_name().into_string().unwrap())
                .collect();
            names.sort();
            let wanted = [".git", ".rubocop", ".rubocop.yml", "a.rb"];
            assert_eq!(names, wanted, "{command} {option}{}", shown.text);
            assert_eq!(project.read(".rubocop.yml"), QUIET, "{command} {option}");
            if command == "lint" {
                assert_eq!(project.read("a.rb"), UGLY, "{option}");
            }
        }
    }
}

#[test]
fn a_config_that_stops_both_lint_and_fix_is_told_once() {
    let config = format!("{QUIET}Metrics/LineLength:\n  Max: 100\n");
    let Some(project) = Project::new(&[&[(".rubocop.yml", &config), ("a.rb", UGLY)]]) else {
        return;
    };
    let shown = project.rasp(&["lint", "--fix", "."]);
    let told = shown.text.matches("has been moved to").count();
    assert_eq!(told, 1, "{}", shown.text);
    assert_eq!(shown.code, Some(2), "{}", shown.text);
}

#[test]
fn a_file_of_a_plugin_is_not_taken_for_a_gem() {
    let config = format!("require:\n  - rubocop-rails/extra\n  - rubocop-graphql\n{QUIET}");
    let Some(project) = with(&config) else {
        return;
    };
    for args in [["lint", "."], ["fmt", "."]] {
        let shown = project.rasp(&args);
        assert!(shown.text.contains("rubocop-rails/extra"), "{}", shown.text);
        assert!(
            !shown.text.contains("rubocop-rails-extra"),
            "{}",
            shown.text
        );
        assert_eq!(shown.code, Some(2), "{}", shown.text);
    }
}

#[test]
fn a_plugin_that_loaded_is_not_called_missing_for_a_cop_it_does_not_have() {
    let cop = "module RuboCop\n  module Cop\n    module I18n\n      module GetText\n        class Here < Base\n        end\n      end\n    end\n  end\nend\n";
    for name in ["GetText/DecorateString", "I18n/Typo"] {
        let config = format!("require: ./cop.rb\n{name}:\n  Enabled: false\n{QUIET}");
        let Some(project) =
            Project::new(&[&[(".rubocop.yml", &config), ("cop.rb", cop), ("a.rb", UGLY)]])
        else {
            return;
        };
        let shown = project.rasp(&["lint", "."]);
        assert!(shown.text.contains(name), "{}", shown.text);
        assert!(shown.text.contains("unrecognized cop"), "{}", shown.text);
        assert!(!shown.text.contains("did not load"), "{}", shown.text);
        assert_eq!(shown.code, Some(2), "{}", shown.text);
    }
}

const CLEAN: &str = "def one\n  1\nend\n";

const WIDER: &str =
    "RuboCop::ConfigLoader.default_configuration['Layout/IndentationWidth']['Width'] = 6\n";

struct Cached {
    project: Project,
    gems: PathBuf,
    variables: Vec<(&'static str, String)>,
}

impl Cached {
    fn new(files: Files<'_>) -> Option<Self> {
        let project = Project::new(&[files])?;
        let gems = project.root.with_file_name("gems");
        let cache = project.root.with_file_name("cache");
        let inherited = std::env::var_os("GEM_PATH").unwrap_or_default();
        let paths = std::iter::once(gems.clone()).chain(std::env::split_paths(&inherited));
        let paths = std::env::join_paths(paths).unwrap();
        let variables = vec![
            ("GEM_PATH", paths.into_string().unwrap()),
            (
                "RASP_CACHE_DIR",
                cache.into_os_string().into_string().unwrap(),
            ),
            ("RASP_NO_CACHE", String::new()),
        ];
        let then = std::time::SystemTime::now() - std::time::Duration::from_secs(7200);
        for (rel, _) in files.iter().filter(|(rel, _)| rel.ends_with("a.rb")) {
            let mut writable = std::fs::File::options();
            let source = writable.write(true).open(project.root.join(rel)).unwrap();
            source.set_modified(then).unwrap();
        }
        Some(Self {
            project,
            gems,
            variables,
        })
    }

    fn spec(&self, version: &str) -> PathBuf {
        let name = format!("specifications/acme-style-{version}.gemspec");
        self.gems.join(name)
    }

    fn install(&self, version: &str, width: usize) {
        let text = format!(
            "Gem::Specification.new do |s|\n  s.name = 'acme-style'\n  s.version = '{version}'\n  s.summary = 'style'\n  s.authors = ['acme']\nend\n"
        );
        write(&self.spec(version), &text);
        let config = format!("gems/acme-style-{version}/rubocop.yml");
        let width = format!("{QUIET}Layout/IndentationWidth:\n  Width: {width}\n");
        write(&self.gems.join(config), &width);
    }

    fn rasp(&self, args: &[&str]) -> Shown {
        let variables = self.variables.iter();
        let variables: Vec<_> = variables.map(|(name, value)| (*name, &**value)).collect();
        self.project.rasp_with(args, &variables)
    }

    fn check(&self, file: &str, code: i32) {
        let shown = self.rasp(&["fmt", "--check", file]);
        assert_eq!(shown.code, Some(code), "{}", shown.text);
    }
}

const ACME: &str = "inherit_gem:\n  acme-style: rubocop.yml\n";

#[test]
fn a_cached_result_ends_when_a_gem_is_installed_updated_or_removed() {
    let Some(cached) = Cached::new(&[("sub/.rubocop.yml", ACME), ("sub/a.rb", CLEAN)]) else {
        return;
    };
    cached.check(".", 2);
    cached.install("1.0.0", 2);
    cached.check(".", 0);
    cached.check(".", 0);
    cached.install("1.1.0", 6);
    cached.check(".", 1);
    for version in ["1.0.0", "1.1.0"] {
        std::fs::remove_file(cached.spec(version)).unwrap();
    }
    cached.check(".", 2);
}

#[test]
fn a_cached_result_ends_when_the_code_of_the_project_changes() {
    const MINE: &str = "require 'lint_roller'\n\nclass Mine < LintRoller::Plugin\n  def about\n    LintRoller::About.new(name: 'mine', version: '1', homepage: '', description: '')\n  end\n\n  def supported?(_context)\n    true\n  end\n\n  def rules(_context)\n    LintRoller::Rules.new(type: :object, config_format: :rubocop, value: {})\n  end\nend\n";
    const DEEP: &str = "require_relative 'deep/width'\n";
    for (named, edited) in [
        ("require: ./lib/mine\n", "lib/mine.rb"),
        ("require:\n  - ./lib/mine\n", "lib/deep/width.rb"),
        ("require: ./beside\n", "lib/deep/width.rb"),
        (
            "plugins:\n  - mine:\n      plugin_class_name: Mine\n      require_path: ./lib/mine\n",
            "lib/mine.rb",
        ),
    ] {
        let config = format!("{named}{QUIET}");
        let mine = format!("{MINE}{DEEP}");
        let files = [
            (".rubocop.yml", &*config),
            ("lib/mine.rb", &*mine),
            ("lib/deep/width.rb", ""),
            ("beside.rb", "require_relative 'lib/mine'\n"),
            ("a.rb", CLEAN),
        ];
        let Some(cached) = Cached::new(&files) else {
            return;
        };
        cached.check("a.rb", 0);
        let before = cached.project.read(edited);
        let edited = cached.project.root.join(edited);
        write(&edited, &format!("{before}{WIDER}"));
        cached.check("a.rb", 1);
    }
}

#[cfg(unix)]
#[test]
fn a_cached_result_ends_when_the_ruby_of_a_folder_gets_another_gem() {
    use std::os::unix::fs::PermissionsExt as _;

    let Some(mut cached) = Cached::new(&[
        ("sub/.rubocop.yml", ACME),
        ("sub/.ruby-version", "3.4.0\n"),
        ("sub/a.rb", CLEAN),
    ]) else {
        return;
    };
    let (_, gems) = cached.variables.remove(0);
    let chosen = cached.project.root.with_file_name("rubocop");
    let script = format!(
        "#!/bin/sh\nif [ -f .ruby-version ]; then export GEM_PATH='{gems}'; fi\nexec '{}' \"$@\"\n",
        cached.project.rubocop.display()
    );
    write(&chosen, &script);
    std::fs::set_permissions(&chosen, std::fs::Permissions::from_mode(0o755)).unwrap();
    cached.project.rubocop = chosen;
    cached.install("1.0.0", 2);
    cached.check(".", 0);
    cached.install("1.1.0", 6);
    cached.check(".", 1);
}

#[test]
fn a_config_that_cannot_be_followed_gets_no_cached_result() {
    let wide = format!("{QUIET}Layout/IndentationWidth:\n  Width: 6\n");
    for (config, options, edited, after) in [
        ("inherit_from: conf/*.yml\n", "", "conf/x.yml", &*wide),
        ("", "--config conf/x.yml\n", "conf/x.yml", &wide),
        ("", "--require ./lib/w.rb\n", "lib/w.rb", WIDER),
        (
            "Layout/LineLength:\n  Max: 90\nLayout/LineLength:\n  Max: 90\nrequire: ./lib/w.rb\n",
            "",
            "lib/w.rb",
            WIDER,
        ),
    ] {
        let config = format!("{config}{QUIET}");
        let Some(cached) = Cached::new(&[
            (".rubocop.yml", &config),
            (".rubocop", options),
            ("conf/x.yml", QUIET),
            ("lib/w.rb", ""),
            ("a.rb", CLEAN),
        ]) else {
            return;
        };
        cached.check("a.rb", 0);
        write(&cached.project.root.join(edited), after);
        cached.check("a.rb", 1);
    }
}

#[test]
fn an_edit_to_code_that_a_loader_beside_the_config_finds_ends_the_cached_result() {
    let cop = |body: &str| {
        format!(
            "module RuboCop\n  module Cop\n    module Layout\n      class Mine < Base\n        extend AutoCorrector\n        MSG = 'no'.freeze\n        def on_new_investigation\n          {body}\n        end\n      end\n    end\n  end\nend\n"
        )
    };
    let fixes = "comment = processed_source.comments.first\n          comment && add_offense(comment) { |corrector| corrector.remove(comment) }";
    let globs = "Dir[File.join(__dir__, 'cop', '*.rb')].each { |file| require file }\n";
    for (place, loader) in [
        (
            "rubocop_ext.rb",
            "Dir[File.join(__dir__, 'cops', '*.rb')].each { |file| require file }\n",
        ),
        (
            "rubocop_ext.rb",
            "require File.expand_path('cops/one', __dir__)\n",
        ),
        (
            "rubocop_ext.rb",
            "%w[cops/one].each { |name| require_relative name }\n",
        ),
        ("rubocop_ext.rb", "load 'cops/one.rb'\n"),
        (
            "rubocop_ext.rb",
            "$LOAD_PATH.unshift('cops')\nrequire 'one'\n",
        ),
        ("rubocop/ext.rb", "require './cops/one'\n"),
        (
            "rubocop/ext.rb",
            "Dir['cops/*.rb'].each { |file| require File.expand_path(file) }\n",
        ),
        ("rubocop/ext.rb", globs),
    ] {
        let config = format!("require: ./{place}\n{QUIET}");
        let Some(cached) = Cached::new(&[
            (".rubocop.yml", &config),
            (place, loader),
            ("rubocop/cop/one.rb", "require_relative '../../cops/one'\n"),
            ("cops/one.rb", &cop("nil")),
            ("a.rb", "puts 1 # x\n"),
        ]) else {
            return;
        };
        cached.check("a.rb", 0);
        write(&cached.project.root.join("cops/one.rb"), &cop(fixes));
        cached.check("a.rb", 1);
    }
}

#[test]
fn an_edit_to_a_file_that_a_cop_reads_ends_the_cached_result() {
    for words in [
        "\"in #{File.read('words.txt')}\"",
        "[/[\"']/, File.read('words.txt')].last",
        "File.new('words.txt').read",
        "File.read(File.join(__dir__, 'words.txt'))",
        "JSON.load_file(File.join(__dir__, 'words.txt'))",
        "Dir.children(File.join(__dir__, 'words')).join",
        "<<~X\n  in #{File.read('words.txt')}\nX\n",
    ] {
        let cop = format!(
            "require 'json'\nmodule RuboCop\n  module Cop\n    module Layout\n      class Mine < Base\n        extend AutoCorrector\n        MSG = 'no'.freeze\n        WORDS = {words}\n        def on_new_investigation\n          comment = processed_source.comments.first\n          comment && WORDS.include?('on') && add_offense(comment) {{ |corrector| corrector.remove(comment) }}\n        end\n      end\n    end\n  end\nend\n"
        );
        let config = format!("require: ./lib/own.rb\n{QUIET}");
        let Some(cached) = Cached::new(&[
            (".rubocop.yml", &config),
            ("lib/own.rb", &cop),
            ("words.txt", "[\"off\"]"),
            ("lib/words.txt", "[\"off\"]"),
            ("lib/words/a.txt", ""),
            ("a.rb", "puts 1 # x\n"),
        ]) else {
            return;
        };
        cached.check("a.rb", 0);
        for (file, text) in [
            ("words.txt", "[\"on\"]"),
            ("lib/words.txt", "[\"on\"]"),
            ("lib/words/on.txt", ""),
        ] {
            write(&cached.project.root.join(file), text);
        }
        cached.check("a.rb", 1);
    }
}

#[test]
fn an_edit_to_a_config_that_an_option_names_ends_the_cached_result() {
    let config = |on: bool| format!("{QUIET}Layout/ExtraSpacing:\n  Enabled: {on}\n");
    for option in ["-Dc other.yml", "--conf other.yml"] {
        let (off, on) = (config(false), config(true));
        let Some(cached) = Cached::new(&[
            (".rubocop.yml", QUIET),
            (".rubocop", option),
            ("other.yml", &off),
            ("a.rb", "x  = 1\nputs x\n"),
        ]) else {
            return;
        };
        cached.check("a.rb", 0);
        write(&cached.project.root.join("other.yml"), &on);
        cached.check("a.rb", 1);
    }
}
