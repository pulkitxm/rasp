use std::fmt::Write as _;
use std::io::Write as _;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

const UGLY: &str = "x  =  1\nputs  x\n";
const NEAT: &str = "x = 1\nputs x\n";
const PLAIN: &str = "AllCops:\n  NewCops: disable\n";
const ALLOW: &str = "[ruby]\nallow_unfollowed_settings = true\n";

struct Project {
    _dir: tempfile::TempDir,
    root: PathBuf,
    path: std::ffi::OsString,
}

impl Project {
    fn new(files: &[(&str, &str)]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap().join("a project");
        std::fs::create_dir_all(root.join(".git")).unwrap();
        let project = Self {
            _dir: dir,
            root,
            path: std::ffi::OsString::new(),
        };
        for (rel, text) in files {
            project.write(rel, text);
        }
        project
    }

    fn write(&self, rel: &str, text: &str) {
        let path = self.root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn read(&self, rel: &str) -> String {
        std::fs::read_to_string(self.root.join(rel)).unwrap()
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
        _ = command
            .args(args)
            .current_dir(&self.root)
            .env("PATH", &self.path)
            .env("HOME", &self.root)
            .env("RASP_NO_CACHE", "1")
            .env("NO_COLOR", "1")
            .env_remove("GEM_HOME")
            .env_remove("GEM_PATH")
            .env_remove("BUNDLE_GEMFILE")
            .env_remove("RASP_RUBOCOP")
            .env_remove("GITHUB_ACTIONS");
        command
    }

    fn rasp(&self, args: &[&str]) -> Output {
        self.command(args).output().unwrap()
    }
}

fn shown(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn rules(output: &Output) -> Vec<(String, u64)> {
    let value: serde_json::Value = serde_json::from_slice(&output.stdout)
        .unwrap_or_else(|error| panic!("{error}: {}", shown(output)));
    value["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|found| {
            (
                found["rule"].as_str().unwrap().to_owned(),
                found["line"].as_u64().unwrap(),
            )
        })
        .collect()
}

const JSON: [&str; 4] = ["lint", "--output-format", "json", "."];

fn count(output: &Output, rule: &str) -> usize {
    rules(output)
        .iter()
        .filter(|(found, _)| found == rule)
        .count()
}

#[track_caller]
fn assert_fixed(source: &str, expected: &str) {
    let project = Project::new(&[(".rubocop.yml", PLAIN), ("a.rb", source)]);
    let output = project.rasp(&["lint", "--fix", "."]);
    assert_eq!(project.read("a.rb"), expected, "{}", shown(&output));
    let output = project.rasp(&["lint", "--fix", "."]);
    assert_eq!(project.read("a.rb"), expected, "{}", shown(&output));
}

#[test]
fn assertions_and_operators_keep_their_operands() {
    let source = "# frozen_string_literal: true

describe 'x' do
  it 'adds' do
    result = 1 + 1
    result.should == 2
    result.should_not == nil
    result.should != nil
    expect(result).to be == nil
    insist { result } == 'two'
    result.should === 2
  end
end
";
    assert_fixed(source, source);
    let project = Project::new(&[(".rubocop.yml", PLAIN), ("a.rb", source)]);
    let output = project.rasp(&JSON);
    assert_eq!(count(&output, "rubocop/Lint/Void"), 4, "{}", shown(&output));
    assert_eq!(count(&output, "rubocop/Style/NilComparison"), 2);
}

#[test]
fn an_escaped_interpolation_in_a_regexp_stays_escaped() {
    assert_fixed(
        "# frozen_string_literal: true\n\nputs(/[^#\\{b}]/, /\\A[#\\{]/, /a\\'b/)\n",
        "# frozen_string_literal: true\n\nputs(/[^#\\{b}]/, /\\A[#\\{]/, /a'b/)\n",
    );
}

#[test]
fn code_next_to_an_access_modifier_stays() {
    assert_fixed(
        "class A; private; X = 1; end\n",
        "class A\n  private\n\n  X = 1\nend\n",
    );
}

#[test]
fn local_variables_of_a_settings_file_stay() {
    let source = "# frozen_string_literal: true

http_path = '/'
css_dir = 'public/stylesheets'
output_style = :compressed
";
    assert_fixed(source, source);
}

#[test]
fn values_and_places_stay_as_written() {
    let source = "# frozen_string_literal: true

eval('raise', nil, 'template.erb', 40)
list = 1, *[2, 3]
text = '%s %s' % %w[a b]
(first, _), last = [1, 2], 3
puts list, text, first, last
";
    assert_fixed(
        source,
        &source.replace("(first, _), last", "(first,), last"),
    );
}

#[test]
fn a_literal_in_a_string_prints_the_same() {
    let source = "# frozen_string_literal: true

puts \"a #{[__FILE__, __LINE__]}\", \"b #{[1, 'x']}\"
puts <<~OUT
  one #{[12, <<~IN]}
    two
  IN
OUT
";
    assert_fixed(source, source);
}

#[test]
fn a_heredoc_keeps_the_text_that_ruby_reads() {
    let cases = [
        (
            "def m\n    p  <<B\n      B\nB\nend\nm\n",
            "def m\n  p <<B\n      B\nB\nend\nm\n",
        ),
        ("p  <<~B\n    \n  \nB\n", "p <<~B\n    \n  \nB\n"),
        (
            "p  <<~SQL\n  \n    in\n\ta\nSQL\n",
            "p <<~SQL\n  \n    in\n\ta\nSQL\n",
        ),
        (
            "p  <<SQL\n  in #{<<~B} t\n  q\n \t  \na\n    B\nSQL\n",
            "p <<SQL\n  in #{<<~B} t\n  q\n \t  \na\n  B\nSQL\n",
        ),
        ("p  <<-' B'\n B\n", "p <<-' B'\n B\n"),
        (
            "p  <<~'A'\n    \n  x\n      y\nA\n",
            "p <<~'A'\n    \n  x\n      y\nA\n",
        ),
        ("p  <<-B\n\\  b\n x\nB\n", "p <<~B\n  \\  b\n   x\nB\n"),
        ("p  <<~A\n    a \\\n  b\nA\n", "p <<~A\n    a \\\n  b\nA\n"),
        ("p  <<~A\n    a\n      b\nA\n", "p <<~A\n  a\n    b\nA\n"),
        ("p  <<~A\n    \\\n\\t c\nA\n", "p <<~A\n    \\\n\\t c\nA\n"),
        (
            "p  <<~A\n      a\n    \n    b\nA\n",
            "p <<~A\n    a\n  \n  b\nA\n",
        ),
    ];
    for version in ["2.7", "3.3"] {
        let config = format!("AllCops:\n  NewCops: enable\n  TargetRubyVersion: {version}\n");
        for args in [&["fmt", "."][..], &["lint", "--fix", "."]] {
            let project = Project::new(&[(".rubocop.yml", &config)]);
            let head = "# frozen_string_literal: true\n\n";
            for (index, (source, _)) in cases.iter().enumerate() {
                project.write(&format!("a{index}.rb"), &format!("{head}{source}"));
            }
            let output = project.rasp(args);
            for (index, (source, expected)) in cases.iter().enumerate() {
                assert_eq!(
                    project.read(&format!("a{index}.rb")),
                    format!("{head}{expected}"),
                    "{version} {args:?} {source}{}",
                    shown(&output)
                );
            }
        }
    }
}

#[test]
fn corrections_that_break_the_syntax_are_left_out_alone() {
    let project = Project::new(&[
        (
            ".rubocop.yml",
            "AllCops:\n  DisabledByDefault: true\n  TargetRubyVersion: 2.0\nStyle/BlockDelimiters:\n  Enabled: true\nStyle/StringLiterals:\n  Enabled: true\n",
        ),
        ("a.rb", "f [a.b({}) { |x|\n  g x\n}]\nputs \"a\"\n"),
    ]);
    let output = project.rasp(&["lint", "--fix", "."]);
    assert_eq!(
        project.read("a.rb"),
        "f [a.b({}) { |x|\n  g x\n}]\nputs 'a'\n",
        "{}",
        shown(&output)
    );
}

#[test]
fn literals_keep_their_text() {
    let kept = "usage = \"a  \n  b\"\npattern = /a \nb/x\nquoted = 'a\t\n#{b}'\nmixed = <<~TEXT\n\tone\n        two\nTEXT\nputs usage, pattern, quoted, mixed\n";
    let tabs = "text = <<~TEXT\n\tone\n\ttwo\nTEXT\nputs text  \n";
    for args in [["fmt", "."].as_slice(), &["lint", "--fix", "."]] {
        let project = Project::new(&[
            (
                ".rubocop.yml",
                "Style:\n  Enabled: false\nLint:\n  Enabled: false\n",
            ),
            ("lib/kept.rb", kept),
            ("lib/tabs.rb", tabs),
            ("lib/code.rb", "puts \"a  #{[1,  \n             2]}\"\n"),
        ]);
        let output = project.rasp(args);
        assert_eq!(project.read("lib/kept.rb"), kept, "{}", shown(&output));
        assert_eq!(
            project.read("lib/tabs.rb"),
            "text = <<~TEXT\n  one\n  two\nTEXT\nputs text\n",
            "{args:?}"
        );
        assert_eq!(
            project.read("lib/code.rb"),
            "puts \"a  #{[1,\n            2]}\"\n",
            "{args:?}"
        );
    }
}

#[test]
fn files_that_the_configuration_leaves_out_stay_as_written() {
    for args in [["fmt", "."].as_slice(), &["lint", "--fix", "."]] {
        let project = Project::new(&[
            (
                ".rubocop.yml",
                "AllCops:\n  Exclude:\n    - db/schema.rb\n    - gen/**/*\n",
            ),
            ("db/schema.rb", UGLY),
            ("gen/deep/a.rb", UGLY),
            ("lib/a.rb", UGLY),
            (
                "other/.rubocop.yml",
                "AllCops:\n  Include:\n    - \"**/*.rake\"\n",
            ),
            ("other/a.rb", UGLY),
            ("other/a.rake", UGLY),
        ]);
        let output = project.rasp(args);
        for rel in ["lib/a.rb", "other/a.rake"] {
            assert!(
                project.read(rel).ends_with(NEAT),
                "{rel} {args:?} {}",
                shown(&output)
            );
        }
        for rel in ["db/schema.rb", "gen/deep/a.rb"] {
            assert_eq!(project.read(rel), UGLY, "{rel} {args:?}");
        }
        let is_alone = args == ["fmt", "."];
        assert_eq!(project.read("other/a.rb") == UGLY, is_alone, "{args:?}");
    }
}

#[test]
fn an_exclude_of_a_shared_config_counts_from_the_folder_of_the_project() {
    let config = "inherit_from: config/shared.yml\n";
    let shared = "AllCops:\n  NewCops: disable\n  SuggestExtensions: false\n  Exclude:\n    - db/*schema.rb\n";
    let files = [
        (".rubocop.yml", config),
        ("Gemfile", ""),
        ("config/shared.yml", shared),
        ("db/schema.rb", UGLY),
        ("lib/a.rb", UGLY),
        ("lib/.rubocop.yml", "inherit_from: ../.rubocop.yml\n"),
        ("api/.rubocop.yml", config),
        ("api/Gemfile", ""),
        ("api/config/shared.yml", shared),
        ("api/db/schema.rb", UGLY),
        ("api/lib/a.rb", UGLY),
        ("services/x/.rubocop.yml", config),
        ("services/x/config/shared.yml", shared),
        ("services/x/db/schema.rb", UGLY),
    ];
    for args in [["fmt", "."].as_slice(), &["lint", "--fix", "."]] {
        let project = Project::new(&files);
        let output = shown(&project.rasp(args));
        for rel in ["db/schema.rb", "api/db/schema.rb"] {
            assert_eq!(project.read(rel), UGLY, "{args:?} {rel} {output}");
        }
        for rel in ["lib/a.rb", "api/lib/a.rb"] {
            assert!(project.read(rel).ends_with(NEAT), "{args:?} {rel} {output}");
        }
        let left_out = project.read("services/x/db/schema.rb") == UGLY;
        assert_eq!(left_out, args == ["fmt", "."], "{args:?} {output}");
    }
    let project = Project::new(&files);
    let found = shown(&project.rasp(&["lint", "."]));
    assert!(found.contains("services/x/db/schema.rb"), "{found}");
    assert!(found.contains("api/lib/a.rb"), "{found}");
    assert!(!found.contains("api/db/schema.rb"), "{found}");
}

#[test]
fn folders_that_are_excluded_by_default_are_formatted() {
    let names = [
        "a.rb",
        "lib/tmp/y.rb",
        "lib/y.rb",
        "tmp/deep/x.rb",
        "tmp/x.rb",
    ];
    let project = Project::new(&names.map(|name| (name, UGLY)));
    let output = project.rasp(&["fmt"]);
    for name in names {
        assert_eq!(project.read(name), NEAT, "{name} {}", shown(&output));
    }
}

#[test]
fn every_name_rubocop_reads_is_formatted_and_linted() {
    let names = [
        "Dangerfile",
        "Guardfile",
        "Podfile",
        "Vagrantfile",
        "app/views/show.json.jbuilder",
        "demo.podspec",
        "fastlane/Fastfile",
        "lib/tasks/a.thor",
    ];
    let others = ["demo.spec", "db.schema", "lib/l10n/app_en.arb"];
    let files: Vec<_> = names
        .iter()
        .chain(&others)
        .map(|name| (*name, UGLY))
        .collect();
    let project = Project::new(&files);
    let output = project.rasp(&JSON);
    let found = count(&output, "rubocop/Layout/ExtraSpacing");
    assert_eq!(found, 3 * names.len(), "{}", shown(&output));
    drop(project.rasp(&["fmt", "."]));
    for name in names {
        assert_eq!(project.read(name), NEAT, "{name}");
    }
    for name in others {
        assert_eq!(project.read(name), UGLY, "{name}");
    }
}

#[test]
fn each_gem_of_a_repository_keeps_its_own_ruby_version() {
    let gemspec = |ruby: &str| {
        format!("Gem::Specification.new do |s|\n  s.required_ruby_version = '>= {ruby}'\nend\n")
    };
    let project = Project::new(&[
        ("gems/a/a.gemspec", &gemspec("2.7")),
        ("gems/a/lib/a.rb", UGLY),
        ("gems/b/b.gemspec", &gemspec("3.2")),
        ("gems/b/lib/b.rb", "def area(w, h)  =  { w:, h: }\n"),
    ]);
    let output = project.rasp(&["fmt"]);
    assert_eq!(project.read("gems/a/lib/a.rb"), NEAT, "{}", shown(&output));
    assert_eq!(
        project.read("gems/b/lib/b.rb"),
        "def area(w, h) = { w:, h: }\n"
    );
}

#[test]
fn a_config_that_rubocop_refuses_is_reported_once_with_exit_code_2() {
    for (config, reason) in [
        ("AllCops: [", "expected node"),
        (
            "Style/TrailingComma:\n  Enabled: false\n",
            "has been removed",
        ),
        ("inherit_from: nowhere.yml\n", "nowhere.yml"),
        (
            "Style/StringLiterals:\n  EnforcedStyle: triple\n",
            "invalid EnforcedStyle 'triple'",
        ),
        (
            "Lint/DoesNotExist:\n  Enabled: true\n",
            "unrecognized cop or department Lint/DoesNotExist",
        ),
    ] {
        let project = Project::new(&[(".rubocop.yml", config), ("a.rb", UGLY), ("b.rb", UGLY)]);
        for args in [
            ["fmt", "."].as_slice(),
            &["fmt", "--check", "."],
            &["lint", "."],
            &["lint", "a.rb"],
            &["lint", "--fix", "."],
        ] {
            let output = project.rasp(args);
            let text = shown(&output);
            assert_eq!(output.status.code(), Some(2), "{args:?} {text}");
            assert!(text.contains(reason), "{args:?} {text}");
            if args.contains(&"lint") {
                assert_eq!(text.matches(reason).count(), 1, "{args:?} {text}");
            }
            assert_eq!(project.read("a.rb"), UGLY, "{args:?}");
        }
    }
}

#[test]
fn an_old_setting_is_reported_with_the_file_that_holds_it() {
    let project = Project::new(&[
        (".rubocop.yml", "inherit_from: old.yml\n"),
        (
            "old.yml",
            "Lint/EndAlignment:\n  Enabled: false\nMetrics/LineLength:\n  Max: 90\n",
        ),
        ("a.rb", UGLY),
    ]);
    let told = "The `Lint/EndAlignment` cop has been moved to `Layout/EndAlignment`. (obsolete configuration found in old.yml, please update it)";
    for args in [["lint", "."], ["fmt", "."]] {
        let output = project.rasp(&args);
        assert_eq!(output.status.code(), Some(2), "{}", shown(&output));
        assert!(shown(&output).contains(told), "{}", shown(&output));
    }
}

#[test]
fn a_refused_nested_config_stops_only_its_own_files() {
    let project = Project::new(&[
        ("Gemfile", ""),
        (".rubocop.yml", PLAIN),
        ("a/.rubocop.yml", "Style/TrailingComma:\n  Enabled: false\n"),
        ("a/f.rb", UGLY),
        ("f.rb", UGLY),
    ]);
    let output = project.rasp(&["lint", "--output-format", "concise", "."]);
    let text = shown(&output);
    assert_eq!(output.status.code(), Some(2), "{text}");
    assert!(text.contains("f.rb:1:"), "{text}");
    let output = project.rasp(&["fmt", "."]);
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(project.read("a/f.rb"), UGLY);
    assert_eq!(project.read("f.rb"), NEAT);
}

#[test]
fn what_needs_ruby_is_named_once_and_the_rest_is_checked() {
    for (config, named) in [
        (
            "AllCops:\n  Exclude: <%= `git ls-files -o`.split %>\n",
            "git ls-files -o",
        ),
        (
            "inherit_from: https://example.com/style.yml\n",
            "https://example.com/style.yml",
        ),
        ("require: ./cops.rb\n", "./cops.rb"),
        ("plugins: rubocop-unknown\n", "rubocop-unknown"),
        (
            "Layout/LineLength:\n  AllowedPatterns: ['\\X{500}(']\n",
            "Layout/LineLength",
        ),
    ] {
        let project = Project::new(&[
            (".rubocop.yml", config),
            ("cops.rb", "puts 'Loading'\n"),
            ("a.rb", UGLY),
            ("b.rb", UGLY),
        ]);
        let output = project.rasp(&JSON);
        let text = shown(&output);
        assert_eq!(count(&output, "rubocop/Layout/ExtraSpacing"), 6, "{text}");
        let errors = String::from_utf8_lossy(&output.stderr).into_owned();
        assert_eq!(errors.matches(named).count(), 1, "{errors}");
        for args in [
            &["lint", "."][..],
            &["lint", "a.rb"],
            &["lint", "--fix", "."],
            &["fmt", "--check", "."],
            &["fmt", "."],
        ] {
            let output = project.rasp(args);
            let text = shown(&output);
            assert_eq!(output.status.code(), Some(2), "{args:?} {text}");
            assert_eq!(text.matches(named).count(), 1, "{args:?} {text}");
            assert!(text.contains(".rubocop.yml"), "{args:?} {text}");
            assert_eq!(project.read("a.rb"), UGLY, "{args:?}");
            assert_eq!(project.read("b.rb"), UGLY, "{args:?}");
        }

        project.write("rasp.toml", ALLOW);
        let output = project.rasp(&["fmt", "."]);
        assert!(output.status.success(), "{}", shown(&output));
        assert_eq!(
            shown(&output).matches(named).count(),
            1,
            "{}",
            shown(&output)
        );
        assert_eq!(project.read("a.rb"), NEAT);
        assert_eq!(project.read("b.rb"), NEAT);
        let output = project.rasp(&["lint", "."]);
        assert!(output.status.success(), "{}", shown(&output));
    }
}

#[test]
fn harmless_erb_is_followed_without_a_message() {
    let project = Project::new(&[
        (
            ".rubocop.yml",
            "Layout/ExtraSpacing:\n  Enabled: <%= false %>\n<% if RUBY_VERSION >= '2.0' && File.exist?('a.rb') %>\nLayout/SpaceAroundOperators:\n  Enabled: false\n<% end %>\n",
        ),
        ("a.rb", UGLY),
    ]);
    let output = project.rasp(&["fmt", "."]);
    assert_eq!(project.read("a.rb"), UGLY, "{}", shown(&output));
    assert!(!shown(&output).contains("RuboCop"), "{}", shown(&output));
}

#[test]
fn settings_that_have_no_effect_are_named() {
    let project = Project::new(&[
        (
            ".rubocop.yml",
            "Style/StringLiterals:\n  EnforcedStyling: double_quotes\n",
        ),
        ("a.rb", NEAT),
    ]);
    let output = project.rasp(&["lint", "."]);
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(
        errors.contains("Style/StringLiterals does not support EnforcedStyling parameter"),
        "{errors}"
    );
}

#[test]
fn a_locked_version_that_is_not_used_is_named() {
    let project = Project::new(&[
        (".rubocop.yml", PLAIN),
        (
            "Gemfile.lock",
            "GEM\n  remote: https://rubygems.org/\n  specs:\n    rubocop (1.50.0)\n",
        ),
        ("a.rb", UGLY),
        ("lib/b.rb", UGLY),
    ]);
    for args in [&["lint", "."][..], &["fmt", "--check", "."], &["fmt", "."]] {
        let output = project.rasp(args);
        let text = shown(&output);
        assert_eq!(output.status.code(), Some(2), "{args:?} {text}");
        assert_eq!(text.matches("locked RuboCop 1.50.0").count(), 1, "{text}");
        assert!(text.contains("1.93.0"), "{text}");
        assert_eq!(project.read("a.rb"), UGLY);
    }
    project.write("rasp.toml", ALLOW);
    let output = project.rasp(&["fmt", "."]);
    assert!(output.status.success(), "{}", shown(&output));
    assert!(shown(&output).contains("locked RuboCop 1.50.0"));
    assert_eq!(project.read("a.rb"), NEAT);
}

#[test]
fn the_cops_of_rubocop_performance_are_built_in() {
    let project = Project::new(&[
        (
            ".rubocop.yml",
            "plugins:\n  - rubocop-performance\nLayout/EndOfLine:\n  EnforcedStyle: lf\n",
        ),
        (
            "a.rb",
            "# frozen_string_literal: true\n\nputs [2, 1].reverse.each { |a| puts a }\n[1, 2].select(&:odd?).first\n[1].sort { |a, b| b <=> a } # rubocop:disable Performance/SortReverse\n",
        ),
    ]);
    let output = project.rasp(&JSON);
    let errors = String::from_utf8_lossy(&output.stderr).into_owned();
    assert!(!errors.contains("left out"), "{errors}");
    assert_eq!(count(&output, "rubocop/Performance/Detect"), 1);
    assert_eq!(count(&output, "rubocop/Performance/SortReverse"), 0);
    assert_eq!(
        count(&output, "rubocop/Lint/RedundantCopDisableDirective"),
        0
    );
}

#[test]
fn the_department_of_a_plugin_that_is_not_installed_is_no_cop_without_a_department() {
    let source = "# rubocop:disable Rails\nputs 1\n# rubocop:enable Rails\nputs 2 # rubocop:disable LineLength\n";
    let project = Project::new(&[
        (".rubocop.yml", "plugins: [rubocop-rails]\n"),
        ("a.rb", source),
    ]);
    let output = project.rasp(&JSON);
    let text = shown(&output);
    assert_eq!(output.status.code(), Some(2), "{text}");
    assert_eq!(
        count(&output, "rubocop/Migration/DepartmentName"),
        1,
        "{text}"
    );
}

#[test]
fn the_rails_preset_works_without_an_installed_gem() {
    let project = Project::new(&[
        (
            ".rubocop.yml",
            "inherit_gem: { rubocop-rails-omakase: rubocop.yml }\n",
        ),
        ("a.rb", "x = [1,2]\nputs 'a', x\n"),
        ("app/a.rb", "x = [1,2]\nputs 'a', x\n"),
    ]);
    let output = project.rasp(&["fmt", "."]);
    assert!(output.status.success(), "{}", shown(&output));
    assert!(!shown(&output).contains("left out"), "{}", shown(&output));
    assert_eq!(project.read("app/a.rb"), "x = [ 1, 2 ]\nputs 'a', x\n");
    let output = project.rasp(&["lint", "--fix", "."]);
    assert!(output.status.success(), "{}", shown(&output));
    assert_eq!(project.read("a.rb"), "x = [ 1, 2 ]\nputs 'a', x\n");
    assert_eq!(project.read("app/a.rb"), "x = [ 1, 2 ]\nputs \"a\", x\n");
}

#[test]
fn plugins_change_the_settings_of_the_built_in_cops() {
    let signature = "# typed: true\n# frozen_string_literal: true\n\n#: (String) -> void\ndef foo(name)\n  puts name\nend\n";
    let mut lets = String::new();
    for at in 0..30 {
        writeln!(lets, "  let(:a{at}) {{ {at} }}").unwrap();
    }
    let header = "# typed: false\n# frozen_string_literal: true\n";
    let spec = format!("{header}\nRSpec.describe Foo do\n{lets}end\n");
    let project = Project::new(&[
        (
            ".rubocop.yml",
            "plugins:\n  - rubocop-sorbet\n  - rubocop-rspec\nRSpec:\n  Enabled: false\nLayout/EndOfLine:\n  EnforcedStyle: lf\n",
        ),
        ("a.rb", signature),
        ("spec/foo_spec.rb", &spec),
    ]);
    let output = project.rasp(&JSON);
    assert_eq!(rules(&output), [], "{}", shown(&output));
    drop(project.rasp(&["fmt", "."]));
    assert_eq!(project.read("a.rb"), signature);
}

#[test]
fn a_range_that_ends_at_a_line_start_ends_in_column_1() {
    let project = Project::new(&[("a.rb", "x = 1\n\n\n\nputs x\n")]);
    let output = project.rasp(&JSON);
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    for found in value["diagnostics"].as_array().unwrap() {
        assert!(found["end_column"].as_u64().unwrap() >= 1, "{found}");
    }
}

#[test]
fn templates_fail_and_newer_ruby_is_left_alone() {
    let template = "class <%= name %>\n  x  =  1\nend\n";
    let newer = "def area(w, h)  =  { w:, h: }\n";
    let project = Project::new(&[
        (".rubocop.yml", "AllCops:\n  TargetRubyVersion: 2.7\n"),
        ("lib/templates/model.rb", template),
        ("lib/newer.rb", newer),
        ("lib/broken.rb", "def {{{\n"),
    ]);
    for args in [
        &["fmt", "lib/templates", "lib/newer.rb"][..],
        &["fmt", "--check", "lib/templates", "lib/newer.rb"],
    ] {
        let output = project.rasp(args);
        let text = shown(&output);
        assert_eq!(output.status.code(), Some(2), "{text}");
        assert!(text.contains("lib/templates/model.rb"), "{text}");
        assert!(text.contains("is a template"), "{text}");
        assert!(
            text.contains("lib/newer.rb is written for Ruby 3.1"),
            "{text}"
        );
    }
    let alone = project.rasp(&["fmt", "--check", "lib/newer.rb"]);
    assert_eq!(alone.status.code(), Some(2), "{}", shown(&alone));
    let written = project.rasp(&["fmt", "lib/newer.rb"]);
    assert_eq!(written.status.code(), Some(0), "{}", shown(&written));
    let strict = project.rasp(&["fmt", "--check", "--strict", "lib/newer.rb"]);
    assert_eq!(strict.status.code(), Some(2), "{}", shown(&strict));
    assert_eq!(project.read("lib/templates/model.rb"), template);
    assert_eq!(project.read("lib/newer.rb"), newer);
    assert_eq!(project.rasp(&["fmt", "."]).status.code(), Some(2));
}

#[test]
fn check_names_an_unreadable_file_only_when_the_config_covers_it() {
    let project = Project::new(&[
        (".rubocop.yml", "AllCops:\n  Exclude:\n    - old/**/*\n"),
        ("old/.keep", ""),
        ("lib/.keep", ""),
        ("bin/.keep", ""),
    ]);
    let named = ["lib/a.rb", "bin/task"];
    for name in ["old/a.rb", "old/task"].iter().chain(&named) {
        std::fs::write(
            project.root.join(name),
            b"#!/usr/bin/env ruby\nx = '\xe9'\n",
        )
        .unwrap();
    }
    let output = project.rasp(&["fmt", "--check", "."]);
    let text = shown(&output);
    assert_eq!(output.status.code(), Some(2), "{text}");
    for name in named {
        assert!(
            text.contains(&format!("{name} could not be read as UTF-8 text")),
            "{text}"
        );
    }
    assert!(!text.contains("old/"), "{text}");
}

#[test]
fn unusual_bytes_give_the_same_text_as_rubocop() {
    let project = Project::new(&[
        (".rubocop.yml", "Layout/EndOfLine:\n  Enabled: false\n"),
        ("neat.rb", "x = 1\r\nputs x\r\n"),
        ("crlf.rb", "x  =  1\r\nputs  x\r\n"),
        ("bom.rb", "\u{feff}x  =  '\u{e9}\u{1f600}'\nputs  x"),
        ("empty.rb", ""),
    ]);
    let output = project.rasp(&["fmt", "."]);
    assert_eq!(
        project.read("crlf.rb"),
        "x = 1\nputs x\n",
        "{}",
        shown(&output)
    );
    assert_eq!(
        project.read("bom.rb"),
        "\u{feff}x = '\u{e9}\u{1f600}'\nputs x\n"
    );
    assert_eq!(project.read("empty.rb"), "");
    assert_eq!(project.read("neat.rb"), "x = 1\r\nputs x\r\n");
    let output = project.rasp(&["fmt", "--check", "."]);
    assert!(output.status.success(), "{}", shown(&output));
}

#[cfg(unix)]
const FAKE: &str = "#!/bin/sh\ncase \"$*\" in\n*--version*) echo 1.50.0 ;;\n*)\n\techo \"$@\" >>\"$HOME/calls\"\n\techo 'cannot load such file -- rubocop-unknown' >&2\n\texit 2\n\t;;\nesac\n";

#[cfg(unix)]
fn with_fake_rubocop(files: &[(&str, &str)]) -> Project {
    use std::os::unix::fs::PermissionsExt as _;
    let mut project = Project::new(files);
    project.write("bin/rubocop", FAKE);
    let bin = project.root.join("bin");
    let mode = std::fs::Permissions::from_mode(0o755);
    std::fs::set_permissions(bin.join("rubocop"), mode).unwrap();
    project.path =
        std::env::join_paths([bin, PathBuf::from("/bin"), PathBuf::from("/usr/bin")]).unwrap();
    project
}

#[cfg(unix)]
#[test]
fn an_installed_rubocop_runs_only_for_what_the_built_in_cops_cannot_do() {
    let project = with_fake_rubocop(&[(".rubocop.yml", PLAIN), ("a.rb", UGLY)]);
    drop(project.rasp(&["lint", "."]));
    drop(project.rasp(&["fmt", "."]));
    assert!(!project.root.join("calls").exists());
    assert_eq!(project.read("a.rb"), NEAT);

    for files in [
        [
            (".rubocop.yml", "plugins: rubocop-unknown\n"),
            ("a.rb", UGLY),
            ("Gemfile", ""),
        ],
        [
            (".rubocop.yml", PLAIN),
            ("a.rb", UGLY),
            ("Gemfile.lock", "GEM\n  specs:\n    rubocop (1.50.0)\n"),
        ],
    ] {
        let project = with_fake_rubocop(&files);
        let output = project.rasp(&JSON);
        let errors = String::from_utf8_lossy(&output.stderr).into_owned();
        assert!(project.root.join("calls").exists(), "{errors}");
        assert_eq!(output.status.code(), Some(2), "{errors}");
        assert_eq!(count(&output, "rubocop/Layout/ExtraSpacing"), 3, "{errors}");
        assert!(errors.contains("could not run"), "{errors}");
        assert!(errors.contains("cannot load such file"), "{errors}");
        let output = project.rasp(&["fmt", "."]);
        assert_eq!(output.status.code(), Some(2), "{}", shown(&output));
        assert_eq!(project.read("a.rb"), UGLY);
    }
}

#[cfg(unix)]
#[test]
fn a_file_that_neither_side_can_check_is_named() {
    let project = with_fake_rubocop(&[
        ("a/.rubocop.yml", "plugins: rubocop-unknown\n"),
        ("a/a.rb", UGLY),
        ("b/.rubocop.yml", "Metrics/LineLength:\n  Max: 90\n"),
        ("b/b.rb", UGLY),
        ("Gemfile", ""),
    ]);
    let output = project.rasp(&JSON);
    let errors = String::from_utf8_lossy(&output.stderr).into_owned();
    assert_eq!(output.status.code(), Some(2), "{errors}");
    assert_eq!(count(&output, "rubocop/Layout/ExtraSpacing"), 3, "{errors}");
    assert!(errors.contains("Layout/LineLength"), "{errors}");

    let output = project.rasp(&["lint", "--fix-only", "."]);
    assert_eq!(output.status.code(), Some(2), "{}", shown(&output));
    assert_eq!(project.read("b/b.rb"), UGLY);
}

#[test]
fn a_missing_gem_leaves_its_files_alone_and_fails() {
    let project = Project::new(&[
        ("a/.rubocop.yml", "inherit_gem:\n  our-style: rubocop.yml\n"),
        ("a/a.rb", UGLY),
        ("a/c.rb", UGLY),
        ("b/.rubocop.yml", PLAIN),
        ("b/b.rb", NEAT),
    ]);
    for args in [
        &["lint", "."][..],
        &["lint", "a/a.rb"],
        &["lint", "--fix", "."],
        &["fmt", "--check", "."],
        &["fmt", "."],
    ] {
        let output = project.rasp(args);
        let text = shown(&output);
        assert_eq!(output.status.code(), Some(2), "{args:?} {text}");
        assert_eq!(
            text.matches("Unable to find gem our-style").count(),
            1,
            "{args:?} {text}"
        );
        assert!(text.contains("a/.rubocop.yml"), "{args:?} {text}");
        assert_eq!(project.read("a/a.rb"), UGLY);
    }

    let output = project.rasp(&JSON);
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["filesChecked"], 3, "{report}");

    project.write("rasp.toml", ALLOW);
    let output = project.rasp(&["lint", "."]);
    let text = shown(&output);
    assert!(output.status.success(), "{text}");
    assert!(text.contains("left alone"), "{text}");
    let output = project.rasp(&JSON);
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["filesChecked"], 3, "{report}");
    assert_eq!(report["skipped"][0]["path"], "a/a.rb", "{report}");
    let strict = project.rasp(&["lint", "--strict", "."]);
    assert_eq!(strict.status.code(), Some(2), "{}", shown(&strict));
    let output = project.rasp(&["fmt", "."]);
    let text = shown(&output);
    assert!(output.status.success(), "{text}");
    assert!(text.contains("warning: a/.rubocop.yml: "), "{text}");
    assert_eq!(project.read("a/a.rb"), UGLY);
}

#[cfg(unix)]
const EMPTY_REPORT: &str = "#!/bin/sh
case \"$*\" in
*--version*) echo 1.93.0; exit ;;
esac
for arg; do
  case \"$arg\" in
  --out=*) echo '{\"files\":[],\"summary\":{\"offense_count\":0,\"target_file_count\":2,\"inspected_file_count\":0}}' > \"${arg#--out=}\" ;;
  esac
done
echo 'Error: The `Style/TrailingComma` cop has been removed.' >&2
exit 2
";

#[cfg(unix)]
#[test]
fn an_installed_rubocop_that_stops_early_hides_nothing() {
    let refused = "Style/TrailingComma:\n  Enabled: false\n";
    let nested = with_fake_rubocop(&[
        (".rubocop.yml", PLAIN),
        ("a.rb", UGLY),
        ("bad/.rubocop.yml", refused),
        ("bad/b.rb", UGLY),
        ("odd/.rubocop.yml", "plugins: rubocop-unknown\n"),
        ("odd/c.rb", UGLY),
        ("Gemfile", ""),
    ]);
    nested.write("bin/rubocop", EMPTY_REPORT);
    let output = nested.rasp(&JSON);
    let errors = String::from_utf8_lossy(&output.stderr).into_owned();
    assert_eq!(output.status.code(), Some(2), "{errors}");
    assert!(
        errors.contains("bad/.rubocop.yml: The `Style/TrailingComma` cop has been removed"),
        "{errors}"
    );
    assert_eq!(count(&output, "rubocop/Layout/ExtraSpacing"), 6, "{errors}");
    assert_eq!(nested.rasp(&["lint", "bad"]).status.code(), Some(2));

    let output = nested.rasp(&["lint", "--fix", "."]);
    assert_eq!(output.status.code(), Some(2), "{}", shown(&output));
    assert!(nested.read("a.rb").contains("x = 1"));
    assert_eq!(nested.read("odd/c.rb"), UGLY);
    assert_eq!(nested.read("bad/b.rb"), UGLY);
}

#[cfg(unix)]
const STOPS_ON_THE_HUGE_FILE: &str = "#!/bin/sh
case \"$*\" in
*--version*) echo 1.93.0; exit ;;
*huge.rb*) echo 'too much' >&2; exit 2 ;;
esac
for arg; do
  case \"$arg\" in
  --out=*) echo '{\"files\":[{\"path\":\"a.rb\",\"offenses\":[]},{\"path\":\"b.rb\",\"offenses\":[]}],\"summary\":{\"offense_count\":0,\"target_file_count\":2,\"inspected_file_count\":2}}' > \"${arg#--out=}\" ;;
  esac
done
";

#[cfg(unix)]
#[test]
fn a_huge_ruby_file_does_not_end_the_run_of_the_others() {
    let huge = "x = 1\n".repeat(200_000);
    let project = with_fake_rubocop(&[
        (".rubocop.yml", "plugins: rubocop-unknown\n"),
        ("a.rb", NEAT),
        ("b.rb", NEAT),
        ("huge.rb", &huge),
        ("Gemfile", ""),
    ]);
    project.write("bin/rubocop", STOPS_ON_THE_HUGE_FILE);
    let output = project.rasp(&JSON);
    let errors = String::from_utf8_lossy(&output.stderr).into_owned();
    assert_eq!(output.status.code(), Some(2), "{errors}");
    assert!(errors.contains("too much; 1 file not checked"), "{errors}");
    assert!(errors.contains("huge.rb"), "{errors}");
}

#[cfg(unix)]
#[test]
fn a_result_of_the_built_in_cops_is_not_kept_for_an_installed_rubocop() {
    let project = with_fake_rubocop(&[
        (".rubocop.yml", "plugins: rubocop-unknown\n"),
        ("a.rb", NEAT),
        ("Gemfile", ""),
    ]);
    let run = || {
        project
            .command(&["fmt", "--check", "."])
            .env_remove("RASP_NO_CACHE")
            .env("RASP_CACHE_DIR", project.root.join("cache"))
            .output()
            .unwrap()
    };
    for _ in 0..2 {
        assert!(shown(&run()).contains("could not run"));
    }

    let strict = "Layout/ExtraSpacing:\n  Enabled: <%= ENV['STRICT'] == '1' %>\n";
    let project = with_fake_rubocop(&[
        (".rubocop.yml", strict),
        ("a.rb", "x  = 1\nputs x\n"),
        ("odd/.rubocop.yml", "plugins: rubocop-unknown\n"),
        ("odd/a.rb", NEAT),
        ("Gemfile", ""),
        ("rasp.toml", ALLOW),
    ]);
    for (value, code) in [("0", 0), ("1", 1)] {
        let output = project
            .command(&["fmt", "--check", "."])
            .env_remove("RASP_NO_CACHE")
            .env("RASP_CACHE_DIR", project.root.join("cache"))
            .env("STRICT", value)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(code), "{}", shown(&output));
    }
}

#[test]
fn a_plugin_in_one_folder_changes_no_other_folder() {
    let project = Project::new(&[(".rubocop.yml", PLAIN)]);
    let body = "describe('a') do\n".to_owned() + &"  it('b')\n".repeat(30) + "end\n";
    for at in 0..20 {
        let config = if at == 7 {
            "plugins: rubocop-rspec\n"
        } else {
            PLAIN
        };
        project.write(&format!("d{at}/.rubocop.yml"), config);
        project.write(&format!("d{at}/spec/a_spec.rb"), &body);
    }
    for _ in 0..5 {
        let output = project.rasp(&JSON);
        assert_eq!(count(&output, "rubocop/Metrics/BlockLength"), 19);
    }
}

#[cfg(unix)]
#[test]
fn a_chosen_rubocop_is_always_used() {
    let project = with_fake_rubocop(&[(".rubocop.yml", PLAIN), ("a.rb", UGLY)]);
    let output = project
        .command(&["lint", "."])
        .env("RASP_RUBOCOP", project.root.join("bin/rubocop"))
        .output()
        .unwrap();
    assert!(project.root.join("calls").exists(), "{}", shown(&output));
}

#[cfg(unix)]
#[test]
fn a_read_only_file_and_a_link_are_handled_like_any_other() {
    use std::os::unix::fs::PermissionsExt as _;
    let project = Project::new(&[(".rubocop.yml", PLAIN), ("real/a.rb", UGLY)]);
    std::os::unix::fs::symlink("real/a.rb", project.root.join("link.rb")).unwrap();
    let mode = std::fs::Permissions::from_mode(0o444);
    std::fs::set_permissions(project.root.join("real/a.rb"), mode).unwrap();
    let output = project.rasp(&JSON);
    assert!(
        count(&output, "rubocop/Layout/ExtraSpacing") >= 3,
        "{}",
        shown(&output)
    );
    drop(project.rasp(&["fmt", "."]));
    assert!(project.root.join("link.rb").is_symlink());
}

#[test]
fn the_root_config_decides_which_files_are_left_out() {
    let project = Project::new(&[
        (".rubocop.yml", "AllCops:\n  Exclude:\n    - gen/**/*\n"),
        ("gen/.rubocop.yml", "Metrics:\n  Enabled: false\n"),
        ("gen/a.rb", UGLY),
        ("sub/.rubocop.yml", "AllCops:\n  Exclude: [bad.rb]\n"),
        ("sub/bad.rb", "def f(\n"),
    ]);
    let output = project.rasp(&["lint", "--fix", "."]);
    let shown = shown(&output);
    assert_eq!(project.read("gen/a.rb"), UGLY, "{shown}");
    assert!(shown.contains("sub/bad.rb"), "{shown}");
    assert_eq!(output.status.code(), Some(1), "{shown}");
}

#[test]
fn the_paths_of_a_cop_count_from_the_folder_of_a_project_below() {
    let naming = "Naming/AccessorMethodName";
    let source = "def get_a\n  1\nend\n";
    let config = format!(
        "{PLAIN}  DisabledByDefault: true\n{naming}:\n  Exclude:\n    - lib/left_out.rb\nStyle/IfUnlessModifier:\n  Include:\n    - lib/only.rb\n"
    );
    let long = "if a\n  b\nend\n";
    let project = Project::new(&[
        (".rubocop.yml", PLAIN),
        ("part/.rubocop.yml", &config),
        ("part/Gemfile", "source 'https://rubygems.org'\n"),
        ("part/lib/left_out.rb", source),
        ("part/lib/checked.rb", source),
        ("part/lib/only.rb", long),
        ("part/lib/other.rb", long),
    ]);
    for folder in ["", "part", "part/lib"] {
        let mut command = project.command(&JSON);
        let output = command.current_dir(project.root.join(folder));
        let output = output.output().unwrap();
        let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        let found = value["diagnostics"].as_array().unwrap().iter();
        let found = found.map(|found| {
            let part = |name: &str| found[name].as_str().unwrap().to_owned();
            (part("path"), part("rule"))
        });
        let mut found: Vec<_> = found.collect();
        found.sort();
        let expected = [
            ("part/lib/checked.rb", "rubocop/Naming/AccessorMethodName"),
            ("part/lib/only.rb", "rubocop/Style/IfUnlessModifier"),
        ];
        assert_eq!(
            found,
            expected.map(|(path, rule)| (path.to_owned(), rule.to_owned())),
            "{folder} {}",
            shown(&output)
        );
    }
    drop(project.rasp(&["lint", "--fix", "."]));
    assert_eq!(project.read("part/lib/only.rb"), "b if a\n");
    assert_eq!(project.read("part/lib/other.rb"), long);
}

#[test]
fn a_list_of_names_that_is_written_as_one_text_allows_each_name_in_it() {
    let config = format!(
        "{PLAIN}  DisabledByDefault: true\nNaming/MethodParameterName:\n  AllowedNames: e, ip\n"
    );
    let project = Project::new(&[
        (".rubocop.yml", &config),
        ("a.rb", "def a(e, ip, xy)\n  e || ip || xy\nend\n"),
    ]);
    let output = project.rasp(&JSON);
    let rule = "rubocop/Naming/MethodParameterName";
    assert_eq!(count(&output, rule), 1, "{}", shown(&output));
}

#[cfg(unix)]
#[test]
fn a_script_that_cannot_be_executed_is_reported_in_every_folder() {
    let rule = "rubocop/Lint/ScriptPermission";
    let project = Project::new(&[
        (".rubocop.yml", PLAIN),
        ("tools/run.rb", "#!/usr/bin/env ruby\nputs 1\n"),
    ]);
    for folder in ["", "tools"] {
        let mut command = project.command(&JSON);
        let output = command.current_dir(project.root.join(folder));
        assert_eq!(count(&output.output().unwrap(), rule), 1, "{folder}");
    }
}

#[test]
fn only_the_cops_of_the_style_guide_run_when_the_config_asks_for_them() {
    let project = Project::new(&[
        (".rubocop.yml", "AllCops:\n  StyleGuideCopsOnly: true\n"),
        ("a.rb", "x  = \"a\"\nputs x\n"),
    ]);
    let output = project.rasp(&JSON);
    assert_eq!(count(&output, "rubocop/Style/StringLiterals"), 1);
    assert_eq!(count(&output, "rubocop/Layout/ExtraSpacing"), 0);
    assert_eq!(
        count(&output, "rubocop/Style/FrozenStringLiteralComment"),
        0
    );
}

#[test]
fn a_fix_keeps_what_the_program_does() {
    let kept = [
        "return exit(3) if ENV['X'].nil?",
        "return abort('missing X')",
        "puts Hash.new.size",
        "puts Hash.new.to_a, 1",
        "p ' a  b'.split(/\\ /)",
        "p(/[&\\&]/, /[a-z&\\&]/, /[z\\&&]/, /a{1\\,2}/)",
        "p(/(a)\\1[1]/, /a{[1]}/, /\\x4[1]/)",
        "p gets == 'a' || gets == 'b'",
        "p gets.chomp == 'a' || gets.chomp == 'b'",
        "p $stdin.gets&.chomp == 'a' || $stdin.gets&.chomp == 'b'",
    ];
    for line in kept {
        let source = format!("# frozen_string_literal: true\n\n{line}\n");
        let project = Project::new(&[
            (".rubocop.yml", "AllCops:\n  NewCops: enable\n"),
            ("a.rb", &source),
        ]);
        let output = project.rasp(&["lint", "--fix", "a.rb"]);
        assert_eq!(project.read("a.rb"), source, "{}", shown(&output));
    }
    let guard = "# frozen_string_literal: true\n\ndef f(cache)\n  if value = cache[:a]\n    return value\n  else\n    puts 'miss'\n  end\n  puts 'end'\nend\n";
    let project = Project::new(&[(".rubocop.yml", PLAIN), ("a.rb", guard)]);
    drop(project.rasp(&["lint", "--fix", "a.rb"]));
    assert!(!project.read("a.rb").contains("return value if"));
}

#[test]
fn fmt_keeps_the_encoding_the_data_and_the_only_comment() {
    let encoded = "\n# encoding: iso-8859-1\nputs 'é'.length\n";
    let escaped = "\n# encoding: iso-8859-1\nputs \"\\xC3\\xA9\".length\n";
    let comment = "x = 1\r\n=begin\r\n__END__\r\n=end\r\ny  =  2\r\n";
    let heredoc = "puts <<A,  DATA.read\r\n__END__\r\nA\r\n__END__\r\nzz\r\n";
    let project = Project::new(&[
        (".rubocop.yml", PLAIN),
        ("encoded.rb", encoded),
        ("escaped.rb", escaped),
        ("commented.rb", comment),
        ("heredoc.rb", heredoc),
        ("data.rb", "x  = 1\r\n__END__\r\n  a  \r\n\r\n"),
        ("comment.rb", "#\n"),
    ]);
    drop(project.rasp(&["fmt", "."]));
    assert_eq!(project.read("encoded.rb"), encoded);
    assert_eq!(project.read("escaped.rb"), escaped);
    assert!(project.read("commented.rb").contains("y = 2"));
    let read = project.read("heredoc.rb");
    assert!(read.ends_with("A\n__END__\nzz\r\n"), "{read:?}");
    let data = project.read("data.rb");
    assert!(data.starts_with("x = 1"), "{data:?}");
    assert!(data.ends_with("  a  \r\n\r\n"), "{data:?}");
    assert_eq!(project.read("comment.rb"), "#\n");
    let later = "x  = 1\n__END__\n  a  \r\n";
    project.write("later.rb", later);
    drop(project.rasp(&["fmt", "."]));
    assert_eq!(project.read("later.rb"), later.replace("x  =", "x ="));
    let again = project.rasp(&["fmt", "--check", "data.rb", "comment.rb"]);
    assert_eq!(again.status.code(), Some(0), "{}", shown(&again));
}

#[cfg(unix)]
#[test]
fn text_that_is_not_the_program_is_not_taken_from_an_installed_rubocop() {
    let project = with_fake_rubocop(&[
        (".rubocop.yml", "plugins: rubocop-unknown\n"),
        ("a.rb", UGLY),
        ("Gemfile", ""),
    ]);
    project.write("bin/rubocop", "#!/bin/sh\necho garbage\n");
    let output = project.rasp(&["fmt", "."]);
    assert_eq!(output.status.code(), Some(2), "{}", shown(&output));
    assert_eq!(project.read("a.rb"), UGLY);
    project.write("rasp.toml", ALLOW);
    let output = project.rasp(&["fmt", "."]);
    assert!(project.read("a.rb").contains("x = 1"), "{}", shown(&output));
    assert!(!project.read("a.rb").contains("garbage"));
}

#[test]
fn a_pattern_that_takes_too_long_is_named() {
    let project = Project::new(&[
        (
            ".rubocop.yml",
            "Layout/LineLength:\n  AllowedPatterns:\n    - '(?=a)(a|aa|b(?!c))+\\1$'\n",
        ),
        ("a.rb", &format!("# {}!\n", "a".repeat(200))),
    ]);
    let output = project.rasp(&["lint", "."]);
    assert!(
        shown(&output).contains("took too long"),
        "{}",
        shown(&output)
    );
}

#[test]
fn an_end_mark_inside_a_string_is_not_the_end() {
    let source = "# frozen_string_literal: true\r\n\r\ndef f\r\n  begin\r\n    x = \"a\r\n__END__\r\nb\"\r\n    puts x\r\n  end\r\nend\r\n";
    let project = Project::new(&[
        (
            ".rubocop.yml",
            "AllCops:\n  NewCops: enable\nLayout/EndOfLine:\n  Enabled: false\n",
        ),
        ("a.rb", source),
    ]);
    let output = project.rasp(&["lint", "--fix", "."]);
    let fixed = project.read("a.rb").replace("\r\n", "\n");
    assert!(!fixed.contains("begin"), "{}", shown(&output));
    assert_eq!(fixed.matches("end\n").count(), 1, "{fixed}");
    assert_ne!(output.status.code(), Some(2), "{}", shown(&output));
}

#[test]
fn a_fix_does_not_activate_an_encoding_comment() {
    let source =
        "# rubocop:disable Metrics/MethodLength\n# encoding: iso-8859-1\nputs 'é'.length\n";
    let project = Project::new(&[(".rubocop.yml", PLAIN), ("a.rb", source)]);
    let output = project.rasp(&["lint", "--fix", "."]);
    assert_eq!(project.read("a.rb"), source, "{}", shown(&output));
}

#[test]
fn standard_is_followed_without_a_rubocop_configuration() {
    let source = "def f(a)\n  a.each do |x| x end\n  puts 'a' # standard:disable Style/StringLiterals\n  puts 'b'\nend\n";
    let project = Project::new(&[
        (".standard.yml", "ruby_version: 3.3\nignore:\n  - old.rb\n"),
        ("a.rb", source),
        ("old.rb", source),
        (
            "Gemfile.lock",
            "GEM\n  specs:\n    rubocop (1.91.0)\n    standard (1.57.0)\n",
        ),
    ]);
    let output = project.rasp(&["lint", "."]);
    let text = shown(&output);
    assert!(text.contains("Standard/BlockSingleLineBraces"), "{text}");
    assert_eq!(
        text.matches("rubocop/Style/StringLiterals").count(),
        1,
        "{text}"
    );
    assert!(!text.contains("old.rb"), "{text}");
    assert!(!text.contains("locked to"), "{text}");
    drop(project.rasp(&["lint", "--fix", "."]));
    let fixed = source
        .replace("do |x| x end", "{ |x| x }")
        .replace("'b'", "\"b\"");
    assert_eq!(project.read("a.rb"), fixed);
    assert_eq!(project.read("old.rb"), source);
}

#[test]
fn a_nested_standard_configuration_ignores_its_files() {
    let text = "puts 'a'\n";
    let project = Project::new(&[
        ("api/.standard.yml", "ignore:\n  - old/**/*\n"),
        ("api/a.rb", text),
        ("api/old/a.rb", text),
        ("api/db/schema.rb", text),
        ("api/bin/a.rb", text),
    ]);
    let output = project.rasp(&["lint", "--fix", "."]);
    assert!(output.status.success(), "{}", shown(&output));
    assert_eq!(project.read("api/a.rb"), "puts \"a\"\n");
    for ignored in ["api/old/a.rb", "api/db/schema.rb", "api/bin/a.rb"] {
        assert_eq!(project.read(ignored), text, "{ignored}");
    }
}

fn assert_only_checked(config: &str, files: &[(&str, bool)]) {
    let text = "x = [1,2]\nputs x\n";
    let mut all = vec![(".rubocop.yml", config)];
    all.extend(files.iter().map(|(file, _)| (*file, text)));
    let project = Project::new(&all);
    let whole = shown(&project.rasp(&["lint", "."]));
    for (file, is_checked) in files {
        let named = shown(&project.rasp(&["lint", file]));
        for output in [&whole, &named] {
            let is_reported = output.lines().any(|line| line == *file);
            assert_eq!(is_reported, *is_checked, "{file}: {output}");
        }
    }
    drop(project.rasp(&["fmt", "."]));
    for (file, is_checked) in files {
        let is_formatted = project.read(file) == "x = [1, 2]\nputs x\n";
        assert_eq!(is_formatted, *is_checked, "{file}");
    }
}

#[test]
fn ruby_files_in_hidden_folders_are_checked_and_formatted() {
    assert_only_checked(
        "AllCops:\n  Exclude:\n    - lib/.old/**/*\n",
        &[
            ("test/.excludes/a.rb", true),
            (".ci/Rakefile", true),
            (".ci/.irbrc", true),
            ("lib/.old/a.rb", false),
        ],
    );
}

#[test]
fn an_include_also_covers_hidden_names() {
    assert_only_checked(
        "AllCops:\n  Include:\n    - lib/**/*.rb\n    - .toys/**/*.rb\n",
        &[
            ("lib/.kept/a.rb", true),
            (".toys/.lib/a.rb", true),
            (".toys/.preload.rb", true),
            (".other/a.rb", false),
            (".lib/a.rb", false),
        ],
    );
}

#[test]
fn scripts_without_an_extension_are_checked_and_formatted() {
    let script = "#!/usr/bin/env ruby\nx = [1,2]\nputs x\n";
    let formatted = "#!/usr/bin/env ruby\nx = [1, 2]\nputs x\n";
    let python = "#!/opt/ruby/bin/python3\nprint(\"tea\")\n";
    let project = Project::new(&[
        (
            ".rubocop.yml",
            "AllCops:\n  Exclude:\n    - bin/vendored\nLayout/EndOfLine:\n  EnforcedStyle: lf\n",
        ),
        ("bin/run", script),
        ("bin/crlf", "#!/usr/bin/jruby -w\r\nx = [1,2]\r\nputs x\r\n"),
        ("bin/broken", "#!/usr/bin/env ruby\ndef a(\n"),
        ("bin/vendored", script),
        ("bin/.hidden", script),
        (".ci/run", script),
        ("bin/python", python),
        ("bin/empty", ""),
        ("NOTES", "x = [1,2]\nruby\n"),
        ("my docs/task", "#!/usr/bin/env -S rake -f\nx = [1,2]\n"),
    ]);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = std::fs::Permissions::from_mode(0o755);
        std::fs::set_permissions(project.root.join("bin/python"), mode).unwrap();
    }
    let output = project.rasp(&["lint", "bin/run"]);
    assert!(
        shown(&output).contains("Layout/SpaceAfterComma"),
        "{}",
        shown(&output)
    );
    let output = project.rasp(&["lint", "."]);
    for name in ["bin/broken\n", "bin/crlf\n", "bin/run\n", "my docs/task\n"] {
        assert!(shown(&output).contains(name), "{}", shown(&output));
    }
    for name in [
        "vendored",
        "hidden",
        ".ci",
        "bin/python",
        "NOTES",
        "bin/empty",
    ] {
        assert!(!shown(&output).contains(name), "{}", shown(&output));
    }
    let output = project.rasp(&["fmt", "."]);
    assert!(shown(&output).contains("bin/broken"), "{}", shown(&output));
    assert_eq!(project.read("bin/run"), formatted);
    assert_eq!(
        project.read("bin/crlf"),
        "#!/usr/bin/jruby -w\nx = [1, 2]\nputs x\n"
    );
    assert_eq!(project.read("bin/vendored"), script);
    assert_eq!(project.read("bin/.hidden"), script);
    assert_eq!(project.read(".ci/run"), script);
    assert_eq!(project.read("bin/python"), python);
    assert_eq!(project.read("bin/empty"), "");
    assert_eq!(project.read("NOTES"), "x = [1,2]\nruby\n");
    assert_eq!(
        project.read("my docs/task"),
        "#!/usr/bin/env -S rake -f\nx = [1, 2]\n"
    );
    let output = project.rasp(&["fmt", "--check", "bin/run", "my docs/task"]);
    assert!(output.status.success(), "{}", shown(&output));
}

#[test]
fn a_script_that_is_not_saved_yet_is_formatted() {
    let project = Project::new(&[(".rubocop.yml", PLAIN), ("bin/new", "")]);
    for name in ["bin/new", "bin/other"] {
        let mut command = project.command(&["fmt", "--stdin-filepath", name]);
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut stdin = child.stdin.take().unwrap();
        write!(stdin, "#!/usr/bin/env ruby\nx = [1,2]\n").unwrap();
        drop(stdin);
        let output = child.wait_with_output().unwrap();
        let text = String::from_utf8(output.stdout).unwrap();
        assert_eq!(text, "#!/usr/bin/env ruby\nx = [1, 2]\n", "{name}");
    }
}

#[test]
fn the_nearest_ruby_configuration_applies() {
    let text = "x = 'a'\nputs x\n";
    let project = Project::new(&[
        (".standard.yml", ""),
        ("a.rb", text),
        ("engine/.rubocop.yml", PLAIN),
        ("engine/a.rb", text),
        ("engine/gem/.standard.yml", ""),
        ("engine/gem/a.rb", text),
    ]);
    let output = project.rasp(&["lint", "--fix", "."]);
    assert!(output.status.success(), "{}", shown(&output));
    assert_eq!(project.read("a.rb"), "x = \"a\"\nputs x\n");
    assert_eq!(project.read("engine/a.rb"), text);
    assert_eq!(project.read("engine/gem/a.rb"), "x = \"a\"\nputs x\n");
}

const COMMENTS_BEFORE_A_BODY: &str = "# frozen_string_literal: true

[1].each do | # first
  number|
  puts number
end
[[1, 2]].each do |one, # second
                  two|
  puts one, two
end
";

#[test]
fn a_comment_between_do_and_the_parameters_stays() {
    for args in [&["fmt", "."][..], &["lint", "--fix", "."]] {
        let project = Project::new(&[
            (".rubocop.yml", PLAIN),
            ("a.rb", COMMENTS_BEFORE_A_BODY),
            ("b.rb", "[1].each do |\n  number|\n  puts number\nend\n"),
        ]);
        let output = project.rasp(args);
        let fixed = project.read("a.rb");
        for comment in ["# first", "# second"] {
            assert!(
                fixed.contains(comment),
                "{args:?} {fixed}{}",
                shown(&output)
            );
        }
        assert!(
            project.read("b.rb").contains("[1].each do |number|\n"),
            "{args:?} {}",
            shown(&output)
        );
    }
}
