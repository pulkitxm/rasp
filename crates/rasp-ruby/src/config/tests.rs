use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::fnmatch::fnmatch;
use super::*;

struct Project {
    root: PathBuf,
    environment: Environment,
    options: Options,
}

impl Project {
    fn new(name: &str, files: &[(&str, &str)]) -> Self {
        let root = std::env::temp_dir().join(format!("rasp-ruby-{}-{name}", std::process::id()));
        _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let root = root.canonicalize().unwrap();
        let project = Self {
            root,
            environment: Environment::default(),
            options: Options::default(),
        };
        project.write("app/Gemfile", "");
        for (path, text) in files {
            project.write(path, text);
        }
        project
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn path(&self, path: &str) -> String {
        slashes(&self.root.join(path))
    }

    fn set(mut self, name: &str, value: &str) -> Self {
        self.environment
            .vars
            .insert(name.to_owned(), value.to_owned());
        self
    }

    fn store(&self) -> ConfigStore {
        ConfigStore::new(
            &self.root.join("app"),
            self.options.clone(),
            self.environment.clone(),
        )
    }

    fn load(&self) -> Result<Arc<Config>, ConfigError> {
        self.store().for_pwd()
    }

    fn config(&self) -> Arc<Config> {
        self.load().unwrap()
    }

    fn files(&self, arguments: &[&str]) -> Vec<String> {
        let arguments: Vec<PathBuf> = arguments.iter().map(PathBuf::from).collect();
        let root = format!("{}/", self.path("app"));
        let files = self.store().target_files(&arguments).unwrap();
        files
            .iter()
            .map(|file| slashes(file).trim_start_matches(&root).to_owned())
            .collect()
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        _ = fs::remove_dir_all(&self.root);
    }
}

fn single(name: &str, text: &str) -> Project {
    Project::new(name, &[("app/.rubocop.yml", text)])
}

fn yaml(text: &str) -> Value {
    yaml::parse(text).unwrap().value
}

fn list(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| (*item).to_owned()).collect()
}

#[test]
fn yaml_scalars_resolve_like_psych() {
    let float = Value::Float;
    let text = |text: &str| Value::Str(text.to_owned());
    let symbol = |name: &str| Value::Sym(name.to_owned());
    for (source, expected) in [
        ("yes", Value::Bool(true)),
        ("Off", Value::Bool(false)),
        ("y", text("y")),
        ("~", Value::Nil),
        ("", Value::Nil),
        ("'yes'", text("yes")),
        ("2.7", float(2.7)),
        ("3", Value::Int(3)),
        ("3.4.1", text("3.4.1")),
        ("1_000", Value::Int(1000)),
        ("1,000", Value::Int(1000)),
        ("017", Value::Int(15)),
        ("0x1f", Value::Int(31)),
        ("0b101", Value::Int(5)),
        ("0o17", text("0o17")),
        ("1.5e+3", float(1500.0)),
        ("1e3", text("1e3")),
        ("-.inf", float(f64::NEG_INFINITY)),
        ("12:30", Value::Int(43200 + 1800)),
        (":foo", symbol("foo")),
        (":\"a b\"", symbol("a b")),
        ("!ruby/symbol foo", symbol("foo")),
        ("!!str 12", text("12")),
        ("!!float 3", float(3.0)),
    ] {
        assert_eq!(
            yaml(&format!("- {source}\n")),
            Value::Array(vec![expected]),
            "{source}"
        );
    }
}

#[test]
fn yaml_rejects_what_the_safe_loader_rejects() {
    for source in [
        "2020-01-01",
        "2020-01-01 10:00:00",
        "!ruby/object:Object {}",
        "[",
        "*missing",
    ] {
        let result = yaml::parse(&format!("- {source}\n"));
        assert!(matches!(result, Err(ConfigError::Syntax(_))), "{source}");
    }
}

#[test]
fn yaml_anchors_merge_keys_and_duplicates() {
    let document = yaml::parse(
        "a: &a {x: 1, y: 2}\nb: {<<: *a, y: 3}\nc: *a\nc: 4\nd: !ruby/regexp /a\\/b/i\n",
    )
    .unwrap();
    let value = &document.value;
    assert_eq!(*value.get("b").unwrap(), yaml("{x: 1, y: 3}"));
    assert_eq!(*value.get("c").unwrap(), Value::Int(4));
    assert_eq!(value.get("d").unwrap().to_string(), r"(?i-mx:a\/b)");
    let duplicate = &document.duplicates[0];
    assert_eq!(
        (duplicate.key.as_str(), duplicate.first, duplicate.second),
        ("c", 3, 4)
    );
}

#[test]
fn yaml_accepts_the_layouts_libyaml_accepts() {
    let expected = yaml("a: [1, 2]\nb: {c: d}\n");
    assert_eq!(yaml("a: [\n1,\n2\n]\nb: {\nc: d\n}\n"), expected);
    assert_eq!(yaml("a: |\n  x\n  y"), yaml("a: \"x\\ny\"\n"));
    assert_eq!(yaml("\u{feff}a: 1"), yaml("a: 1\n"));
    assert_eq!(yaml("# nothing\n"), Value::Nil);
}

#[test]
fn erb_that_needs_ruby_is_named_and_the_rest_is_followed() {
    let text = "AllCops:\n  Exclude: <%= Dir['*'] %>\nLayout/LineLength:\n  Max: <%= 90 + 0 %>\n  Enabled: <%= RUBY_VERSION >= '1.9' %>\nStyle/For:\n  Enabled: false\n";
    let config = single(
        "erb",
        &text.replace("<%= 90 + 0 %>", "<%= 'xx'.nil? ? 1 : 90 %>"),
    )
    .config();
    assert_eq!(config.for_cop("Layout/LineLength").int("Max"), Some(90));
    assert_eq!(config.status("Style/For"), Enabled::False);
    assert_eq!(
        config.unsupported(),
        [Unsupported::Erb {
            file: ".rubocop.yml".to_owned(),
            code: "Dir['*']".to_owned()
        }]
    );
}

#[test]
fn a_remote_file_that_is_not_cached_is_named_and_the_rest_is_followed() {
    let text = "inherit_from: https://example.com/a.yml\nStyle/For:\n  Enabled: false\n";
    let config = single("remote", text).config();
    assert_eq!(config.status("Style/For"), Enabled::False);
    let uri = "https://example.com/a.yml".to_owned();
    assert_eq!(config.unsupported(), [Unsupported::Remote(uri)]);
}

#[test]
fn cops_that_a_file_left_out_may_bring_are_no_error() {
    let text = "Rails/Output:\n  Enabled: false\n";
    assert!(single("extracted", text).load().is_err());
    let text = format!("inherit_from: https://example.com/a.yml\n{text}");
    single("maybe", &text).config();
}

#[test]
fn messages_show_what_the_configuration_asks_for() {
    let annotated = |text: &str, cop: &str| {
        let mut message = "M.".to_owned();
        single("annotate", text)
            .config()
            .annotate(cop, &mut message);
        message
    };
    let guide = "AllCops:\n  DisplayStyleGuide: true\n";
    assert_eq!(annotated("", "Style/For"), "M.");
    assert_eq!(
        annotated(guide, "Style/For"),
        "M. (https://rubystyle.guide#no-for-loops)"
    );
    assert_eq!(annotated(guide, "Lint/Debugger"), "M.");
    let own = "  ExtraDetails: true\n  StyleGuideBaseURL: https://a.example/b/c\n\
        Style/For:\n  StyleGuide: d#e\n  Details: Why.\n  References: [f, g]\n";
    assert_eq!(
        annotated(&format!("{guide}{own}"), "Style/For"),
        "M. Why. (https://a.example/b/d#e, f, g)"
    );
}

#[test]
fn a_plugin_changes_the_settings_of_other_cops() {
    let sorbet = single("sorbet", "plugins:\n  - rubocop-sorbet\n").config();
    for cop in ["Layout/LeadingCommentSpace", "Lint/SelfAssignment"] {
        assert_eq!(
            sorbet.for_cop(cop).bool("AllowRBSInlineAnnotation"),
            Some(true),
            "{cop}"
        );
    }
    let rspec = single("rspec", "plugins:\n  - rubocop-rspec\n").config();
    let checked = |path: &str| rspec.cop_relevant_file("Metrics/BlockLength", Path::new(path));
    assert!(!checked("spec/a_spec.rb"));
    assert!(!checked("lib/a_spec.rb"));
    assert!(!checked("demo.gemspec"));
    assert!(checked("lib/a.rb"));
}

#[test]
fn a_pattern_that_cannot_be_read_is_named() {
    let config = single(
        "pattern",
        "Layout/LineLength:\n  AllowedPatterns: ['(', 'a']\n",
    )
    .config();
    assert_eq!(
        config.unsupported(),
        [Unsupported::Pattern {
            cop: "Layout/LineLength".to_owned(),
            pattern: "(".to_owned()
        }]
    );
}

#[test]
fn fnmatch_follows_ruby() {
    for (pattern, path, plain, dotted) in [
        ("**/*.rb", "a.rb", true, true),
        ("**/*.rb", "a/b/c.rb", true, true),
        ("**/*.rb", ".a/b.rb", false, true),
        ("**/*.rb", ".b.rb", false, true),
        ("*.rb", "a/b.rb", false, false),
        ("a/**/b.rb", "a/b.rb", true, true),
        ("a/**", "a/b", true, true),
        ("a/**", "a/b/c", false, false),
        ("a**/b", "a/x/b", false, false),
        ("{a,b/{c,d}}.rb", "b/d.rb", true, true),
        ("[!a]x", "bx", true, true),
        ("[^a-c]x", "bx", false, false),
        ("a?c", "a/c", false, false),
        ("a?c", "a\u{e9}c", true, true),
        (r"\*.rb", "*.rb", true, true),
        ("A.rb", "a.rb", false, false),
    ] {
        let found = (fnmatch(pattern, path, false), fnmatch(pattern, path, true));
        assert_eq!(found, (plain, dotted), "{pattern} {path}");
    }
}

#[test]
fn defaults_apply_without_a_configuration() {
    let project = Project::new("defaults", &[]);
    let config = project.config();
    assert_eq!(config.for_cop("Layout/LineLength").int("Max"), Some(120));
    assert_eq!(config.target_ruby_version(), 27);
    assert!(config.status("Lint/Syntax").is_true());
    assert_eq!(config.status("Style/Send"), Enabled::False);
    assert!(!config.active_support_extensions_enabled());
    assert_eq!(config.string_literals_frozen_by_default(), None);
    assert!(config.gem_versions_in_target().is_none());
}

#[test]
fn inherit_mode_merges_at_every_level() {
    let base = "Style/For:\n  Exclude: [a.rb]\nStyle/Not:\n  Exclude: [a.rb]\nMetrics/BlockLength:\n  AllowedMethods: [one]\n";
    let own = "inherit_from: base.yml\ninherit_mode:\n  merge: [Exclude]\nStyle/For:\n  Exclude: [b.rb]\nStyle/Not:\n  Exclude: [b.rb]\n  inherit_mode:\n    override: [Exclude]\nMetrics/BlockLength:\n  AllowedMethods: [two]\n  inherit_mode:\n    merge: [AllowedMethods]\n";
    let project = Project::new(
        "inherit-mode",
        &[("app/base.yml", base), ("app/.rubocop.yml", own)],
    );
    let config = project.config();
    let exclude = |cop: &str| config.for_cop(cop).strings("Exclude");
    let (a, b) = (project.path("app/a.rb"), project.path("app/b.rb"));
    assert_eq!(exclude("Style/For"), [a, b.clone()]);
    assert_eq!(exclude("Style/Not"), [b]);
    let methods = config
        .for_cop("Metrics/BlockLength")
        .strings("AllowedMethods");
    assert_eq!(methods, ["refine", "one", "two"]);
}

#[test]
fn hashes_merge_and_nil_unsets_a_default() {
    let project = single(
        "hashes",
        "Style/CollectionMethods:\n  PreferredMethods:\n    collect: ~\n    inject: fold\n",
    );
    let config = project.config();
    let methods = &config
        .for_cop("Style/CollectionMethods")
        .map("PreferredMethods")
        .unwrap();
    assert_eq!(methods.get("collect"), None);
    assert_eq!(methods["inject"].as_str(), Some("fold"));
    assert_eq!(methods["detect"].as_str(), Some("find"));
}

#[test]
fn departments_disable_and_exclude() {
    let project = single(
        "departments",
        "Style:\n  Enabled: false\n  Exclude: [lib/*]\nStyle/For:\n  Enabled: true\n  Exclude: [bin/*]\n",
    );
    let config = project.config();
    assert!(config.status("Style/For").is_true());
    assert_eq!(config.status("Style/Not"), Enabled::False);
    let relevant =
        |path: &str| config.cop_relevant_file("Style/For", Path::new(&project.path(path)));
    assert!(relevant("app/a.rb"));
    assert!(!relevant("app/bin/a.rb"));
    assert!(!relevant("app/lib/a.rb"));
}

#[test]
fn a_relative_path_is_excluded_like_an_absolute_one() {
    let project = single("relative", "Style/For:\n  Exclude: [bin/a.rb]\n");
    let config = project.config();
    let relevant = |path: &str| config.cop_relevant_file("Style/For", Path::new(path));
    assert!(!relevant(&project.path("app/bin/a.rb")));
    assert!(!relevant("bin/a.rb"));
    assert!(relevant("lib/a.rb"));
}

#[test]
fn a_child_overrides_a_department_its_parent_disabled() {
    let project = Project::new(
        "override",
        &[
            ("app/base.yml", "Style:\n  Enabled: false\n"),
            (
                "app/.rubocop.yml",
                "inherit_from: base.yml\nStyle/For:\n  Enabled: true\nStyle/Not:\n  Severity: warning\n",
            ),
        ],
    );
    let config = project.config();
    assert!(config.status("Style/For").is_true());
    assert_eq!(config.status("Style/Not"), Enabled::False);
}

#[test]
fn new_and_default_switches() {
    let pending = "Style/ComparableClamp";
    let state = |name: &str, text: &str, cop: &str| single(name, text).config().status(cop);
    assert_eq!(state("new-1", "", pending), Enabled::Pending);
    assert_eq!(
        state("new-2", "AllCops: {NewCops: enable}", pending),
        Enabled::True
    );
    assert_eq!(
        state("new-3", "AllCops: {NewCops: disable}", pending),
        Enabled::False
    );
    let disabled = "AllCops: {DisabledByDefault: true}\nStyle/Not: {Severity: warning}\n";
    assert_eq!(state("new-4", disabled, "Style/Not"), Enabled::True);
    assert_eq!(state("new-5", disabled, "Style/For"), Enabled::False);
    let enabled = "AllCops: {EnabledByDefault: true}\n";
    assert_eq!(state("new-6", enabled, "Style/Send"), Enabled::True);
}

#[test]
fn a_cop_without_default_settings_can_be_configured() {
    let cop = "Sorbet/ValidGemVersionAnnotations";
    let settings = format!("{cop}: {{Enabled: false}}\n");
    let with_plugin = format!("plugins: rubocop-sorbet\n{settings}");
    let config = single("no-defaults-1", &with_plugin).config();
    assert_eq!(
        config.for_badge(cop).get("Enabled"),
        Some(&Value::Bool(false))
    );
    assert!(single("no-defaults-2", &settings).load().is_err());
}

#[test]
fn unknown_cops_fail_unless_a_plugin_may_define_them() {
    let project = single("unknown-1", "Style/Alais:\n  Enabled: true\n");
    let error = project.load().unwrap_err();
    assert!(
        error.message().contains("Did you mean `Style/Alias`?"),
        "{error}"
    );
    let project = single(
        "unknown-2",
        "plugins: rubocop-rails\nrequire: ./lib/cop.rb\nRails/Foo:\n  Enabled: true\n",
    );
    let expected = [
        Unsupported::Plugin("rubocop-rails".to_owned()),
        Unsupported::RequiredFile("./lib/cop.rb".to_owned()),
        Unsupported::Cop("Rails/Foo".to_owned()),
    ];
    assert_eq!(project.config().unsupported(), expected);
}

#[test]
fn rails_changes_core_defaults() {
    let config = single("rails", "plugins: rubocop-rails\n").config();
    assert!(config.active_support_extensions_enabled());
    assert!(config.all_cops().contains_key("TargetRailsVersion"));
}

#[test]
fn obsolete_settings_fail() {
    for (name, text, message) in [
        (
            "obsolete-1",
            "Style/MethodMissing:\n  Enabled: true\n",
            "has been split into",
        ),
        (
            "obsolete-2",
            "Rails/Date:\n  Enabled: true\n",
            "extracted to the `rubocop-rails` gem",
        ),
        (
            "obsolete-3",
            "AllCops:\n  TargetRubyVersion: 1.9\n",
            "unsupported Ruby version 1.9",
        ),
    ] {
        let error = single(name, text).load().unwrap_err();
        assert!(error.message().contains(message), "{error}");
    }
}

#[test]
fn inheritance_reads_globs_and_gems() {
    let project = Project::new(
        "gems",
        &[
            ("app/parts/a.yml", "Style/For: {Enabled: false}\n"),
            ("app/parts/b.yml", "Style/Not: {Enabled: false}\n"),
            (
                "app/.rubocop.yml",
                "inherit_from: parts/*.yml\ninherit_gem: {styles: conf/x.yml}\n",
            ),
            (
                "home/gems/styles-1.2.0/conf/x.yml",
                "Layout/LineLength: {Max: 99}\n",
            ),
            ("home/specifications/styles-1.2.0.gemspec", ""),
        ],
    );
    let home = project.path("home");
    let config = project.set("GEM_HOME", &home).config();
    assert_eq!(config.status("Style/For"), Enabled::False);
    assert_eq!(config.status("Style/Not"), Enabled::False);
    assert_eq!(config.for_cop("Layout/LineLength").int("Max"), Some(99));
}

fn left_out(config: &Config) -> Vec<Unsupported> {
    let items = config.unsupported().iter();
    items
        .filter(|item| !matches!(item, Unsupported::Cop(_)))
        .cloned()
        .collect()
}

const OMAKASE: &str = "inherit_gem: {rubocop-rails-omakase: rubocop.yml}\n";

#[test]
fn the_rails_preset_needs_no_installed_gem() {
    let config = format!("{OMAKASE}Style/For: {{Enabled: true}}\n");
    let project = Project::new("omakase", &[("app/.rubocop.yml", &config)]);
    let home = project.path("home");
    let config = project.set("GEM_HOME", &home).config();
    assert_eq!(config.status("Style/For"), Enabled::True);
    assert_eq!(config.status("Layout/SpaceInsideParens"), Enabled::True);
    assert_eq!(config.status("Layout/LineLength"), Enabled::False);
    assert_eq!(config.status("Performance/Detect"), Enabled::False);
    assert_eq!(
        config.for_cop("Style/StringLiterals").str("EnforcedStyle"),
        Some("double_quotes")
    );
    assert_eq!(left_out(&config), []);
}

#[test]
fn the_shopify_preset_needs_no_installed_gem_and_brings_its_cops() {
    let config = "inherit_gem: {rubocop-shopify: rubocop.yml}\n";
    let project = Project::new("shopify", &[("app/.rubocop.yml", config)]);
    let home = project.path("home");
    let config = project.set("GEM_HOME", &home).config();
    assert_eq!(config.status("Lint/NoReturnInMemoization"), Enabled::True);
    assert_eq!(config.status("Style/ProcCaseWhen"), Enabled::True);
    assert_eq!(config.status("Style/TimeNow"), Enabled::False);
    assert_eq!(config.status("Lint/MissingSuper"), Enabled::False);
    assert_eq!(left_out(&config), []);
}

#[test]
fn an_installed_preset_comes_first_and_another_locked_version_is_named() {
    let lockfile = "GEM\n  specs:\n    rubocop-rails-omakase (1.0.0)\n";
    let locked = [
        ("app/.rubocop.yml", OMAKASE),
        ("app/Gemfile", ""),
        ("app/Gemfile.lock", lockfile),
    ];
    let project = Project::new("omakase-locked", &locked);
    let home = project.path("home");
    assert_eq!(
        left_out(&project.set("GEM_HOME", &home).config()),
        [Unsupported::GemVersion {
            gem: "rubocop-rails-omakase".to_owned(),
            wanted: "1.0.0".to_owned(),
            used: "1.1.0",
        }]
    );
    let project = Project::new("omakase-installed", &locked);
    let gem = "home/gems/rubocop-rails-omakase-1.0.0/rubocop.yml";
    project.write(gem, "Style/For: {Enabled: false}\n");
    project.write(
        "home/specifications/rubocop-rails-omakase-1.0.0.gemspec",
        "",
    );
    let home = project.path("home");
    let config = project.set("GEM_HOME", &home).config();
    assert_eq!(config.status("Style/For"), Enabled::False);
    assert_eq!(left_out(&config), []);
}

#[test]
fn another_locked_version_of_a_built_in_plugin_is_named() {
    for (at, version) in ["1.27.0", "1.20.1"].into_iter().enumerate() {
        let lockfile = format!("GEM\n  specs:\n    rubocop-performance ({version})\n");
        let files = [
            ("app/.rubocop.yml", "plugins: rubocop-performance\n"),
            ("app/Gemfile.lock", &lockfile),
        ];
        let found = left_out(&Project::new(&format!("locked-{at}"), &files).config());
        assert_eq!(found.len(), at, "{found:?}");
    }
}

#[test]
fn a_plugin_without_enabled_cops_is_no_gap() {
    let rails = "plugins: rubocop-rails\n";
    let gap = [Unsupported::Plugin("rubocop-rails".to_owned())];
    for (at, (rest, expected)) in [
        ("", &gap[..]),
        ("Rails: {Enabled: false}\n", &[]),
        ("AllCops: {DisabledByDefault: true}\n", &[]),
        (
            "Rails: {Enabled: false}\nRails/Output: {Enabled: true}\n",
            &gap,
        ),
        (
            "AllCops: {DisabledByDefault: true}\nRails: {Enabled: true}\n",
            &gap,
        ),
        (
            "AllCops: {DisabledByDefault: true}\nRails/Output: {Severity: error}\n",
            &gap,
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let project = single(&format!("switched-off-{at}"), &format!("{rails}{rest}"));
        assert_eq!(left_out(&project.config()), expected, "{rest}");
    }
}

#[test]
fn missing_sources_are_errors() {
    let gem = single("missing-1", "inherit_gem: {rasp-no-such-gem: a.yml}\n");
    assert!(matches!(gem.load(), Err(ConfigError::MissingGem(_))));
    let file = single("missing-2", "inherit_from: nowhere.yml\n");
    assert!(matches!(file.load(), Err(ConfigError::NotFound(_))));
    let circle = single("missing-4", "inherit_from: .rubocop.yml\n");
    assert!(matches!(circle.load(), Err(ConfigError::Invalid(_))));
}

#[test]
fn configuration_is_found_in_the_usual_places() {
    let limit = |project: &Project| project.config().for_cop("Layout/LineLength").int("Max");
    let project = Project::new(
        "places",
        &[(
            "home/.config/rubocop/config.yml",
            "Layout/LineLength: {Max: 1}\n",
        )],
    );
    let home = project.path("home");
    let project = project.set("HOME", &home);
    assert_eq!(limit(&project), Some(1));
    project.write("xdg/rubocop/config.yml", "Layout/LineLength: {Max: 2}\n");
    let xdg = project.path("xdg");
    let project = project.set("XDG_CONFIG_HOME", &xdg);
    assert_eq!(limit(&project), Some(2));
    project.write("home/.rubocop.yml", "Layout/LineLength: {Max: 3}\n");
    assert_eq!(limit(&project), Some(3));
    project.write(
        "app/.config/rubocop/config.yml",
        "Layout/LineLength: {Max: 4}\n",
    );
    assert_eq!(limit(&project), Some(4));
    project.write("app/.rubocop.yml", "Layout/LineLength: {Max: 5}\n");
    assert_eq!(limit(&project), Some(5));
}

#[test]
fn nested_configurations_keep_the_parent_excludes() {
    let project = Project::new(
        "nested",
        &[
            (
                "app/.rubocop.yml",
                "AllCops: {Exclude: [sub/x.rb]}\nLayout/LineLength: {Max: 80}\n",
            ),
            ("app/sub/.rubocop.yml", "AllCops: {Exclude: [y.rb]}\n"),
            ("app/sub/x.rb", ""),
            ("app/sub/y.rb", ""),
            ("app/sub/z.rb", ""),
        ],
    );
    let file = PathBuf::from(project.path("app/sub/x.rb"));
    let config = project.store().for_file(&file).unwrap();
    assert!(config.file_excluded(&file));
    assert_eq!(config.for_cop("Layout/LineLength").int("Max"), Some(120));
    assert_eq!(project.files(&[]), ["Gemfile", "sub/y.rb", "sub/z.rb"]);
}

#[test]
fn regular_expressions_exclude_paths() {
    let project = single(
        "regexp",
        "AllCops:\n  Exclude:\n    - !ruby/regexp /vendor\\/(?!mine)/\n",
    );
    let config = project.config();
    assert!(config.file_excluded(Path::new("/x/vendor/other/a.rb")));
    assert!(!config.file_excluded(Path::new("/x/vendor/mine/a.rb")));
    let project = single(
        "regexp-2",
        "AllCops:\n  Exclude:\n    - !ruby/regexp /a(/\n",
    );
    assert!(matches!(project.load(), Err(ConfigError::Unsupported(_))));
}

#[test]
fn target_ruby_comes_from_the_first_source() {
    let project = Project::new(
        "ruby",
        &[("app/Gemfile.lock", "RUBY VERSION\n   ruby 3.0.2p107\n")],
    );
    let version = || project.config().target_ruby_version();
    assert_eq!(version(), 30);
    project.write("app/.tool-versions", "nodejs 1\nruby 3.1.4\n");
    assert_eq!(version(), 31);
    project.write("app/.ruby-version", "ruby-3.2.1\n");
    assert_eq!(version(), 32);
    project.write(
        "app/a.gemspec",
        "Gem::Specification.new do |s|\n  s.required_ruby_version = ['>= 3.3', '< 4']\nend\n",
    );
    assert_eq!(version(), 33);
    project.write("app/.rubocop.yml", "AllCops: {TargetRubyVersion: 4.0}\n");
    assert_eq!(version(), 40);
}

#[test]
fn target_files_follow_include_exclude_and_shebangs() {
    let mut project = Project::new(
        "targets",
        &[
            ("app/.rubocop.yml", "AllCops: {Exclude: [skip/**/*]}\n"),
            ("app/a.rb", ""),
            ("app/Rakefile", ""),
            ("app/notes.txt", ""),
            ("app/bin/tool", "#!/usr/bin/env ruby\n"),
            ("app/bin/shell", "#!/bin/sh\n"),
            ("app/skip/b.rb", ""),
            ("app/.hidden/c.rb", ""),
            ("app/.d.rb", ""),
        ],
    );
    let names = |mut files: Vec<String>| {
        files.sort();
        files
    };
    assert_eq!(
        names(project.files(&[])),
        list(&["Gemfile", "Rakefile", "a.rb", "bin/tool"])
    );
    assert_eq!(
        project.files(&["skip/b.rb", "notes.txt"]),
        ["skip/b.rb", "notes.txt"]
    );
    project.options.force_exclusion = true;
    assert_eq!(project.files(&["skip/b.rb", "a.rb", "notes.txt"]), ["a.rb"]);
}

#[test]
fn the_lockfile_lists_versions_and_local_gems() {
    let lock = "PATH\n  remote: .\n  specs:\n    demo (0.1.0)\n\nGEM\n  remote: https://rubygems.org/\n  specs:\n    rake (13.0.6)\n";
    let project = Project::new(
        "lock",
        &[("app/.rubocop.yml", ""), ("app/Gemfile.lock", lock)],
    );
    let config = project.config();
    assert_eq!(
        config.gem_versions_in_target().unwrap()["rake"]
            .version
            .as_str(),
        "13.0.6"
    );
    assert_eq!(config.path_sourced_gems_in_target().unwrap(), ["demo"]);
}

#[test]
fn versions_compare_like_rubygems() {
    let version = |text: &str| GemVersion::parse(text).unwrap();
    assert!(version("1.0.0.rc1") < version("1.0"));
    assert_eq!(version("1.0"), version("1"));
    assert!(version("1.10") > version("1.9.9"));
    assert!(GemVersion::parse("a..b").is_none());
}

#[test]
fn remote_cache_names_use_md5() {
    assert_eq!(remote::md5(b"abc"), "900150983cd24fb0d6963f7d28e17f72");
}

#[test]
fn standard_is_followed_without_the_gem() {
    let own = "ruby_version: 3.1.4\nignore:\n  - 'lib/**/*'\n  - 'a.rb':\n    - Style/For\n";
    let project = Project::new(
        "standard",
        &[
            ("app/.standard.yml", own),
            ("app/.standard_todo.yml", "ignore:\n  - old.rb\n"),
        ],
    );
    let config = project.config();
    assert!(config.is_standard());
    assert_eq!(config.target_ruby_version(), 31);
    assert_eq!(config.status("Style/StringLiterals"), Enabled::True);
    assert_eq!(config.status("Style/Documentation"), Enabled::False);
    assert_eq!(config.status("Performance/Detect"), Enabled::True);
    assert_eq!(
        config.status("Standard/BlockSingleLineBraces"),
        Enabled::True
    );
    assert_eq!(
        config.for_cop("Style/StringLiterals").str("EnforcedStyle"),
        Some("double_quotes")
    );
    for (file, is_excluded) in [
        ("a.rb", false),
        ("old.rb", true),
        ("lib/b.rb", true),
        ("vendor/c.rb", true),
        ("bin/d", true),
        ("bin/e/f", false),
    ] {
        let path = project.path(&format!("app/{file}"));
        assert_eq!(
            config.file_excluded(Path::new(&path)),
            is_excluded,
            "{file}"
        );
    }
    let path = project.path("app/a.rb");
    assert!(!config.cop_relevant_file("Style/For", Path::new(&path)));
    assert!(config.cop_relevant_file("Style/Semicolon", Path::new(&path)));
    assert_eq!(left_out(&config), []);
}

#[test]
fn the_rules_of_standard_depend_on_the_ruby_version() {
    for (version, target, hash_except) in
        [("1.8", 20, false), ("2.7", 27, false), ("3.4", 34, true)]
    {
        let own = format!("ruby_version: {version}\n");
        let project = Project::new("standard-ruby", &[("app/.standard.yml", &own)]);
        let config = project.config();
        assert_eq!(config.target_ruby_version(), target);
        let status = config.status("Style/HashExcept");
        assert_eq!(status.is_true(), hash_except, "{version}");
    }
    let files = [("app/.standard.yml", ""), ("app/.ruby-version", "3.2.1\n")];
    let config = Project::new("standard-ruby-file", &files).config();
    assert_eq!(config.target_ruby_version(), 32);
}

#[test]
fn a_rubocop_configuration_comes_before_standard() {
    let files = [
        ("app/.standard.yml", ""),
        (
            "app/.rubocop.yml",
            "require: standard\ninherit_gem: {standard: config/ruby-3.1.yml}\n",
        ),
    ];
    let project = Project::new("standard-gem", &files);
    let home = project.path("home");
    let config = project.set("GEM_HOME", &home).config();
    assert!(!config.is_standard());
    assert_eq!(config.target_ruby_version(), 31);
    assert_eq!(config.status("Style/Documentation"), Enabled::False);
    assert_eq!(left_out(&config), []);
}

#[test]
fn what_standard_loads_beyond_its_own_gems_is_named() {
    let own = "plugins:\n  - standard-rails\n  - rubocop-rails\n  - rubocop-rspec: {enabled: false}\nextend_config:\n  - more.yml\n";
    let files = [
        ("app/.standard.yml", own),
        (
            "app/more.yml",
            "AllCops: {TargetRubyVersion: 2.0, NewCops: enable}\nStyle/For: {Enabled: false}\nrequire: ./cop.rb\n",
        ),
        ("app/Gemfile", ""),
        (
            "app/Gemfile.lock",
            "GEM\n  specs:\n    rubocop (1.80.0)\n    standard (1.50.0)\n",
        ),
    ];
    let config = Project::new("standard-plugins", &files).config();
    assert_eq!(config.status("Style/For"), Enabled::True);
    assert_eq!(config.target_ruby_version(), 34);
    assert_eq!(
        left_out(&config),
        [
            Unsupported::Plugin("standard-rails".to_owned()),
            Unsupported::Plugin("rubocop-rails".to_owned()),
            Unsupported::RequiredFile("./cop.rb".to_owned()),
            Unsupported::GemVersion {
                gem: "standard".to_owned(),
                wanted: "1.50.0".to_owned(),
                used: "1.57.0",
            },
        ]
    );
}

#[test]
fn the_settings_of_standard_are_read_as_the_gem_reads_them() {
    for (own, target) in [
        ("ruby_version: ''\n", 20),
        ("ruby_version: ' 3.2 '\n", 32),
        ("ignore:\n  a.rb:\n    - Style/For\n", 34),
    ] {
        let config = Project::new("standard-values", &[("app/.standard.yml", own)]).config();
        assert_eq!(config.target_ruby_version(), target, "{own}");
    }
    let own = "ignore:\n  a.rb:\n    - Style/For\n";
    let project = Project::new("standard-mapping", &[("app/.standard.yml", own)]);
    let path = project.path("app/a.rb");
    let config = project.config();
    assert!(!config.cop_relevant_file("Style/For", Path::new(&path)));
    for own in [
        "ignore: true\n",
        "ignore: [5]\n",
        "ignore: [{}]\n",
        "ignore: [{a.rb: Style/For}]\n",
        "plugins: {standard-performance: {enabled: false}}\n",
        "ruby_version: new\n",
    ] {
        let project = Project::new("standard-invalid", &[("app/.standard.yml", own)]);
        let error = project.store().for_dir(Path::new(&project.path("app")));
        assert!(matches!(error, Err(ConfigError::Invalid(_))), "{own}");
    }
}

#[test]
fn the_files_that_standard_extends_are_found_next_to_it() {
    let files = [
        ("app/.standard.yml", ""),
        (
            "app/more.yml",
            "AllCops: {ActiveSupportExtensionsEnabled: false}\n",
        ),
        ("app/api/.standard.yml", "extend_config: more.yml\n"),
        (
            "app/api/more.yml",
            "AllCops: {ActiveSupportExtensionsEnabled: true}\n",
        ),
    ];
    let project = Project::new("standard-nested", &files);
    let store = project.store();
    let config = store.for_dir(Path::new(&project.path("app/api"))).unwrap();
    let setting = config.all_cops().get("ActiveSupportExtensionsEnabled");
    assert_eq!(setting, Some(&Value::Bool(true)));
}

#[test]
fn settings_that_standard_fixes_are_not_extended() {
    let files = [
        (
            "app/.standard.yml",
            "extend_config: more.yml\nplugins:\n  - standard-custom: {enabled: false}\n",
        ),
        ("app/more.yml", "AllCops: {EnabledByDefault: true}\n"),
    ];
    let config = Project::new("standard-fixed", &files).config();
    let setting = config.all_cops().get("EnabledByDefault");
    assert!(!setting.is_some_and(Value::truthy));
    assert_eq!(
        config.status("Standard/BlockSingleLineBraces"),
        Enabled::False
    );
    assert_eq!(config.status("Performance/Detect"), Enabled::True);
}

#[test]
fn a_standard_configuration_stays_in_its_folder() {
    let files = [
        ("app/.standard.yml", "plugins:\n  - standard-rails\n"),
        (
            "app/engine/.rubocop.yml",
            "AllCops: {SuggestExtensions: false}\n",
        ),
        ("app/engine/gem/.standard.yml", ""),
    ];
    let project = Project::new("standard-mixed", &files);
    let store = project.store();
    let config = |dir: &str| store.for_dir(Path::new(&project.path(dir))).unwrap();
    assert!(config("app").is_standard());
    assert!(!config("app/engine").is_standard());
    assert!(!config("app/engine").has_extension("rubocop-performance"));
    assert!(config("app/engine/gem").is_standard());
    assert!(!config("app/engine/gem").has_extension("standard-rails"));
}

#[test]
fn the_configuration_of_the_project_folder_counts_from_there() {
    let files = [
        ("app/Gemfile", ""),
        ("app/.config/.rubocop.yml", ""),
        ("app/engine/.standard.yml", ""),
    ];
    let project = Project::new("standard-config-folder", &files);
    let store = project.store();
    let config = |dir: &str| store.for_dir(Path::new(&project.path(dir))).unwrap();
    assert!(!config("app").is_standard());
    assert!(config("app/engine").is_standard());
}

#[test]
fn a_plugin_that_is_switched_off_is_not_loaded() {
    for plugins in [
        "[{rubocop-performance: {enabled: false}}]",
        "{rubocop-performance: {enabled: false}}",
    ] {
        let own = format!("plugins: {plugins}\n");
        let config = Project::new("plugin-off", &[("app/.rubocop.yml", &own)]).config();
        assert!(!config.has_extension("rubocop-performance"), "{plugins}");
    }
}

#[test]
fn a_wrong_department_of_a_plugin_cop_is_a_warning() {
    let own = "plugins: rubocop-performance\nPeformance/Detect: {Enabled: false}\n";
    let config = Project::new("plugin-department", &[("app/.rubocop.yml", own)]).config();
    assert_eq!(config.status("Performance/Detect"), Enabled::False);
    assert!(config.warnings()[0].contains("replace it with Performance/Detect"));
}

#[test]
fn the_folders_above_a_path_end_at_its_root() {
    for (path, folders) in [
        ("C:/work/app", &["C:/work/app", "C:/work", "C:/"][..]),
        ("C:/", &["C:/"]),
        ("/work/app", &["/work/app", "/work", "/"]),
        ("/work:/C:", &["/work:/C:", "/work:", "/"]),
        (
            "//server/share/app",
            &["//server/share/app", "//server/share", "//server", "/"],
        ),
    ] {
        let found: Vec<&str> = super::path::parents(path).collect();
        assert_eq!(found, folders, "{path}");
    }
}

#[test]
fn aliases_that_grow_without_end_are_an_error() {
    let mut text = String::from("a0: &a0 [x, x, x, x, x, x, x, x, x, x]\n");
    for level in 1..12 {
        let aliases = vec![format!("*a{}", level - 1); 10].join(", ");
        text.push_str(&format!("a{level}: &a{level} [{aliases}]\n"));
    }
    let error = yaml::parse(&text).err().unwrap().to_string();
    assert!(error.contains("repeats too much text"), "{error}");
}

#[test]
fn the_language_of_rspec_is_merged_with_the_own_words() {
    let project = Project::new(
        "rspec-language",
        &[
            (
                "app/.rubocop.yml",
                "plugins: rubocop-rspec
inherit_from: base.yml
RSpec:
  Language:
    inherit_mode: {override: [Subjects]}
    Helpers: [given]
    ErrorMatchers: [raise_it]
    Subjects: [thing]
    ExampleGroups:
      inherit_mode: {override: [Regular]}
      Regular: [suite]
      Focused: [fsuite]
",
            ),
            (
                "app/base.yml",
                "RSpec:
  Language:
    Helpers: [base_let]
    Hooks: [base_before]
    ExampleGroups:
      Skipped: [xbase]
",
            ),
        ],
    );
    let config = project.config();
    let language = config.get("RSpec").unwrap().get("Language").unwrap();
    let words = |key: &str| language.get(key).map(Value::strings).unwrap_or_default();
    assert_eq!(words("Helpers"), ["let", "let!", "given"]);
    assert_eq!(words("Hooks").last().unwrap(), "base_before");
    assert_eq!(words("ErrorMatchers"), ["raise_it"]);
    assert_eq!(words("Subjects"), ["thing"]);
    let groups = language.get("ExampleGroups").unwrap();
    assert_eq!(groups.get("Regular").unwrap().strings(), ["suite"]);
    let focused = groups.get("Focused").unwrap().strings();
    assert_eq!(focused, ["fdescribe", "fcontext", "ffeature", "fsuite"]);
    assert_eq!(groups.get("Skipped").unwrap().strings()[3], "xbase");
}

#[test]
fn names_of_cops_are_looked_up_among_the_loaded_plugins() {
    let rspec = |index: usize, text: &str| {
        let text = format!("plugins: rubocop-rspec\n{text}\n");
        single(&format!("rspec-name-{index}"), &text).load()
    };
    for (index, (text, message)) in [
        (
            "RSpec/FilePath: {Enabled: false}",
            "has been split into `RSpec/SpecFilePathFormat` and `RSpec/SpecFilePathSuffix`.",
        ),
        (
            "RSpec/VerifiedDoubleReference: {EnforcedStyle: string}",
            "String references are not verifying unless the class is loaded.",
        ),
        (
            "RSpec/Rails/HttpStatus: {Enabled: true}",
            "`RSpec/Rails/*` has been extracted to the `rubocop-rspec_rails` gem.",
        ),
        (
            "RSpec/Focuss: {Enabled: true}",
            "Did you mean `RSpec/Focus`?",
        ),
        (
            "ClassCheck: {EnforcedStyle: be_a}",
            "Did you mean Style/ClassCheck or RSpec/ClassCheck?",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let error = rspec(index, text).unwrap_err();
        assert!(error.message().contains(message), "{error}");
    }
    for (index, (text, warning)) in [
        (
            "Dialect: {PreferredMethods: {a: b}}",
            "no department given for Dialect.",
        ),
        (
            "Style/Dialect: {PreferredMethods: {a: b}}",
            "Style/Dialect has the wrong namespace - replace it with RSpec/Dialect",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let config = rspec(10 + index, text).unwrap();
        assert!(config.warnings()[0].contains(warning));
        let methods = config.for_cop("RSpec/Dialect").map("PreferredMethods");
        assert_eq!(methods.unwrap().len(), 1);
    }
    let patterns = rspec(20, "RSpec/VariableName: {IgnoredPatterns: [a]}").unwrap();
    let renamed = "`IgnoredPatterns` has been renamed to `AllowedPatterns`.";
    assert!(patterns.warnings()[0].contains(renamed));
}
