use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

const BROKEN: &str = "def é\n  1 +\nend end\n";
const NEW: &str = "def f(x) = {x:}\n";
const ENDLESS: &str = "def f(x)  =  { x: }\r\nputs  'é'";
const QUIET: &str =
    "AllCops:\n  NewCops: disable\n  SuggestExtensions: false\n  TargetRubyVersion: 2.7\n";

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

struct Project {
    rubocop: PathBuf,
    dir: tempfile::TempDir,
}

impl Project {
    fn new(files: &[(&str, &str)]) -> Option<Self> {
        let rubocop = official()?;
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".git")).unwrap();
        for (rel, text) in files {
            let path = dir.path().join(rel);
            if let Some(folder) = path.parent() {
                std::fs::create_dir_all(folder).unwrap();
            }
            std::fs::write(path, text).unwrap();
        }
        Some(Self { rubocop, dir })
    }

    fn fmt(&self, args: &[&str]) -> Output {
        self.rasp(&[&["fmt"], args].concat())
    }

    fn rasp(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(args)
            .current_dir(self.dir.path())
            .env("RASP_RUNNING", "a task\n")
            .env("RASP_RUBOCOP", &self.rubocop)
            .env("NO_COLOR", "1")
            .env_remove("GITHUB_ACTIONS")
            .stdin(Stdio::null())
            .output()
            .unwrap()
    }

    fn read(&self, rel: &str) -> String {
        std::fs::read_to_string(self.dir.path().join(rel)).unwrap()
    }
}

fn told(output: &Output) -> String {
    [&output.stdout, &output.stderr]
        .map(|bytes| String::from_utf8_lossy(bytes))
        .concat()
}

#[test]
fn a_ruby_file_that_does_not_parse_is_never_called_formatted() {
    let windows = BROKEN.replace('\n', "\r\n");
    let marked = format!("\u{feff}{}", BROKEN.trim_end());
    let files = [
        (".rubocop.yml", QUIET),
        ("a/broken.rb", BROKEN),
        ("a/my file.rb", &*windows),
        ("a/marked.rb", &*marked),
        ("a/new.rb", NEW),
        ("a/ugly.rb", "x  =  1\n"),
        ("a/empty.rb", ""),
        (
            "b/.rubocop.yml",
            &*format!("{QUIET}  Exclude: [\"*.rb\"]\n"),
        ),
        ("b/excluded.rb", BROKEN),
    ];
    let Some(project) = Project::new(&files) else {
        return;
    };
    for args in [&["--check", "."][..], &["."], &["--check", "."]] {
        let output = project.fmt(args);
        let told = told(&output);
        assert_eq!(output.status.code(), Some(2), "{told}");
        let unread = "rubocop cannot parse it: 3:1: unexpected token kEND";
        for (name, why) in [
            ("broken.rb", unread),
            ("my file.rb", unread),
            ("marked.rb", unread),
            ("new.rb", "is written for Ruby 3.1"),
        ] {
            let line = told.lines().find(|line| line.contains(name));
            assert!(
                line.is_some_and(|line| line.contains(why)),
                "{name}: {told}"
            );
        }
        assert!(told.contains("3 files could not be formatted"), "{told}");
        assert!(!told.contains("excluded.rb"), "{told}");
    }
    assert_eq!(project.read("a/ugly.rb"), "x = 1\n");
    for (rel, text) in files.iter().filter(|(rel, _)| *rel != "a/ugly.rb") {
        assert_eq!(project.read(rel), *text, "{rel}");
    }
}

#[test]
fn a_block_local_variable_never_becomes_a_parameter() {
    let text = "[1].each {|;x| p x }\ng = proc {| ;q| q }\n->(;x){ x = 3 }.call\n[1].each {|a;x| p a, x }\n[1].each do |a;\n  x|\n  p x\nend\n[1].each do\n  |a; y|\n  p y\nend\n[1].each do |;\n  z|\n  p z\nend\n\n\n\nput( __LINE__ )\n";
    let Some(project) = Project::new(&[(".rubocop.yml", QUIET), ("a.rb", text)]) else {
        return;
    };
    for _ in 0..2 {
        let output = project.fmt(&["."]);
        assert_eq!(output.status.code(), Some(0), "{}", told(&output));
        let printed = project.read("a.rb");
        assert_eq!(printed.matches(';').count(), 7, "{printed}");
        assert!(printed.contains("put(__LINE__)\n"), "{printed}");
        assert!(printed.contains("{ |a; x| p a, x }"), "{printed}");
    }
}

const TEXTS: &str = "def f(a)
      x = 1   \n      b = /a
      b/
      c = :\"q
      r\"
      d = `echo 'a
      b'`
      e = %w[
        a\\ \n        b
      ]
      f = /(?#n)a [(?#)[:alpha:]
      b]\\[ # [see
      c/x
      h = /a [\\w\\s] [\\]] # [see (?# or
      c/x
      g = <<-T
          a
        \n          #{a}  \n          b\\  \n      T
      # note \\  \n      [1].each do |i; j| p i, j
        j = i
      end
      [x, b, c, d, e, f, g, h]
end
";

const LAID_OUT: &str = "def f(a)
  x = 1
  b = /a
      b/
  c = :\"q
      r\"
  d = `echo 'a
      b'`
  e = %w[
    a\\ \n    b
  ]
  f = /(?#n)a [(?#)[:alpha:]
      b]\\[ # [see
      c/x
  h = /a [\\w\\s] [\\]] # [see (?# or
  c/x
  g = <<-T
          a
        \n          #{a}#{'  '}
          b\\  \n  T
  # note \\
  [1].each do |i; j|
    p i, j
    j = i
  end
  [x, b, c, d, e, f, g, h]
end
";

#[test]
fn layout_around_literals_is_fixed_and_their_text_is_kept() {
    let Some(project) = Project::new(&[(".rubocop.yml", QUIET), ("a.rb", TEXTS)]) else {
        return;
    };
    for _ in 0..2 {
        let output = project.fmt(&["."]);
        assert_eq!(output.status.code(), Some(0), "{}", told(&output));
        assert_eq!(project.read("a.rb"), LAID_OUT);
    }
}

#[test]
fn a_class_after_a_control_character_keeps_its_text() {
    let kept = [
        r"\cc[", r"\cC[", r"\cM-[", r"\C-c[", r"\C-C-[", r"\M-c[", r"\c\M-c[", r"\c\\[", "[]#]",
        "[^]#]",
    ];
    let moved = [r"\c[", r"\C-[", r"[\cc]", r"[\c]]", r"\\c"];
    let text = |inner: &str| {
        let regexps = kept.iter().map(|start| (start, "            a]"));
        let free = moved.iter().map(|start| (start, inner));
        let lines = regexps.chain(free);
        let lines = lines.map(|(start, rest)| format!("  x = /b{start}\n{rest}/nx\n"));
        lines.collect::<Vec<_>>().concat()
    };
    let before = format!(
        "def f\n{}end\n",
        text("            a").replace("  x =", "        x =")
    );
    let Some(project) = Project::new(&[(".rubocop.yml", QUIET), ("a.rb", &before)]) else {
        return;
    };
    for _ in 0..2 {
        let output = project.fmt(&["."]);
        assert_eq!(output.status.code(), Some(0), "{}", told(&output));
        assert_eq!(
            project.read("a.rb"),
            format!("def f\n{}end\n", text("      a"))
        );
    }
}

const READ_BY_RUBY: [(&str, &str, &str); 30] = [
    (
        "plain/joined.rb",
        "p(<<-T 'x')\n#{0 + 1} b\nc\n  T\n",
        "p(<<-T 'x')\n#{0 + 1} b\nc\nT\n",
    ),
    (
        "plain/joined_spaces.rb",
        "p(<<~T 'x')\n  #{[].first} \nT\n",
        "",
    ),
    ("plain/escaped_blank.rb", "p(<<~T)\n    \n  \\s \nT\n", ""),
    (
        "plain/indented_end.rb",
        "p <<A\n  A\nx  = 5\nA\n   p  1\n",
        "p <<A\n  A\nx  = 5\nA\np 1\n",
    ),
    (
        "plain/indented_raw_end.rb",
        "p  <<'A', <<\"B\"\n\tA\nx  = 5\nA\n B\ny  = 5\nB\n",
        "p <<'A', <<\"B\"\n\tA\nx  = 5\nA\n B\ny  = 5\nB\n",
    ),
    (
        "plain/end_with_spaces.rb",
        "p <<' A'\n A\np  1\n",
        "p <<' A'\n A\np 1\n",
    ),
    (
        "plain/tabs.rb",
        "def m\n  p <<~A\n\t x\n\t\ty\n  A\nend\n",
        "",
    ),
    (
        "plain/raw_tabs.rb",
        "def m\n  p <<~'A'\n\t x\n\t\ty\n  A\nend\n",
        "",
    ),
    (
        "plain/nested_end.rb",
        "def m\n  puts <<~A\n      a\n      #{<<B}\nB\n  A\nend\n",
        "",
    ),
    (
        "plain/nested_text.rb",
        "def m\n  puts <<-A\n    q\n    #{<<B}\nx\nB\n  A\nend\n",
        "",
    ),
    (
        "plain/nested_left.rb",
        "def m\n  puts <<~A\n    #{<<~B}\n  x\n    B\n \ta\n  A\nend\n",
        "",
    ),
    (
        "plain/nested.rb",
        "def m\n  puts <<~A\n      a\n      #{<<~B}\n        b\n      B\n  A\nend\n",
        "def m\n  puts <<~A\n    a\n    #{<<~B}\n      b\n    B\n  A\nend\n",
    ),
    (
        "plain/end_as_text.rb",
        "puts   1, <<-A\n__END__\nA\n     puts    2\n",
        "puts 1, <<~A\n  __END__\nA\nputs 2\n",
    ),
    (
        "plain/deeper.rb",
        "p <<~A\n      a\n    \n    b\nA\n",
        "p <<~A\n    a\n  \n  b\nA\n",
    ),
    ("plain/least.rb", "p <<~A\n  a\n \nc\nA\n", ""),
    ("plain/blank.rb", "p <<~A\n  \nA\n", ""),
    ("plain/escaped.rb", "p <<~A\n    \n    \\ b\nA\n", ""),
    (
        "plain/continued.rb",
        "p <<~A\n      a \\\n        b\nA\n",
        "",
    ),
    (
        "plain/tab.rb",
        "p <<~A\n  a\n\t\nA\n\np <<~A\na\n\nc\nA\n",
        "p <<~A\n  a\n\t\nA\n\np <<~A\n  a\n\n  c\nA\n",
    ),
    (
        "plain/clean.rb",
        "p <<~A\n  a\n  \n  b\nA\n",
        "p <<~A\n  a\n\n  b\nA\n",
    ),
    (
        "lenient/a.rb",
        "p <<~A\n  a\n\nc\nA\n",
        "p <<~A\n    a\n\n  c\nA\n",
    ),
    (
        "rails/a.rb",
        "p <<-`A`.squish\n    echo 'a\n    b'\nA\n",
        "",
    ),
    (
        "plain/encoding.rb",
        "\n\n# encoding: binary\np 'é'.length\n",
        "\n\n# encoding: binary\n\np 'é'.length\n",
    ),
    (
        "plain/comment.rb",
        "#\n\n# encoding: binary\np 'é'.length\n",
        "\n# encoding: binary\n\np 'é'.length\n",
    ),
    (
        "plain/data.rb",
        "p  DATA.read\n__END__\na\r\nb\r\n",
        "p DATA.read\n__END__\na\r\nb\r\n",
    ),
    (
        "plain/data_crlf.rb",
        "p DATA.read\r\n   p 1\r\n__END__\r\n  a   \r\n\tb\r\n",
        "p DATA.read\np 1\n__END__\r\n  a   \r\n\tb\r\n",
    ),
    (
        "plain/data_cr.rb",
        "def a\n  x  = 1\n    y=2\n  [x,y]\nend\n__END__\none\r\r\ntwo\r\nthree\nfour",
        "def a\n  x = 1\n  y = 2\n  [x, y]\nend\n__END__\none\r\r\ntwo\r\nthree\nfour",
    ),
    (
        "plain/data_after_comment.rb",
        "p DATA.read\r\n   p 1\r\n=begin\r\nx\r\n=end\r\n__END__\r\na  \r\n",
        "p DATA.read\np 1\n=begin\nx\n=end\n__END__\r\na  \r\n",
    ),
    (
        "plain/option.rb",
        "p(1,\n      /#{'(?-x)'}a\n      b/x)\n",
        "p(1,\n  /#{'(?-x)'}a\n      b/x)\n",
    ),
    (
        "plain/class.rb",
        "p(1,\n      /#{'['}a\n      ]/x)\n",
        "p(1,\n  /#{'['}a\n      ]/x)\n",
    ),
];

fn is_version_1_90() -> bool {
    official().is_some_and(|rubocop| {
        let output = Command::new(rubocop).arg("--version").output().unwrap();
        String::from_utf8_lossy(&output.stdout).starts_with("1.90.")
    })
}

#[test]
fn layout_never_changes_what_a_ruby_program_reads() {
    let is_older = is_version_1_90();
    let lenient = format!("{QUIET}Layout/TrailingWhitespace:\n  AllowInHeredoc: true\n");
    let rails = format!("{QUIET}  ActiveSupportExtensionsEnabled: true\n");
    let mut files = vec![
        ("plain/.rubocop.yml", QUIET),
        ("lenient/.rubocop.yml", &lenient),
        ("rails/.rubocop.yml", &rails),
    ];
    files.extend(READ_BY_RUBY.map(|(path, before, _)| (path, before)));
    let Some(project) = Project::new(&files) else {
        return;
    };
    for _ in 0..2 {
        let output = project.fmt(&["."]);
        assert_eq!(output.status.code(), Some(0), "{}", told(&output));
        for (path, before, after) in READ_BY_RUBY {
            let wanted = if after.is_empty() { before } else { after };
            let wanted = if is_older && path == "plain/nested_text.rb" {
                wanted.replace("<<B", "<<~B")
            } else {
                wanted.to_owned()
            };
            assert_eq!(project.read(path), wanted, "{path}");
        }
    }
}

#[test]
fn text_that_squish_folds_is_laid_out() {
    let config = format!("{QUIET}  ActiveSupportExtensionsEnabled: true\n");
    let text = "q = <<-SQL.squish\n    SELECT  *\n      FROM #{a}\nSQL\nputs  q\n";
    let Some(project) = Project::new(&[(".rubocop.yml", &config), ("a.rb", text)]) else {
        return;
    };
    let output = project.fmt(&["."]);
    assert_eq!(output.status.code(), Some(0), "{}", told(&output));
    assert_eq!(
        project.read("a.rb"),
        "q = <<~SQL.squish\n  SELECT  *\n    FROM #{a}\nSQL\nputs q\n"
    );
}

#[test]
fn a_single_ruby_file_that_does_not_parse_fails() {
    let Some(project) = Project::new(&[(".rubocop.yml", QUIET), ("a.rb", BROKEN)]) else {
        return;
    };
    let output = project.fmt(&["--check", "a.rb"]);
    assert_eq!(output.status.code(), Some(2), "{}", told(&output));
    assert!(told(&output).contains("a.rb"), "{}", told(&output));
}

#[test]
fn text_from_standard_input_that_does_not_parse_fails() {
    let Some(project) = Project::new(&[(".rubocop.yml", QUIET), ("a.rb", BROKEN)]) else {
        return;
    };
    let input = std::fs::File::open(project.dir.path().join("a.rb")).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "--stdin-filename", "a.rb"])
        .current_dir(project.dir.path())
        .env("RASP_RUNNING", "a task\n")
        .env("RASP_RUBOCOP", &project.rubocop)
        .env("NO_COLOR", "1")
        .stdin(input)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2), "{}", told(&output));
    assert!(
        told(&output).contains("rubocop cannot parse it: 3:1: "),
        "{}",
        told(&output)
    );
}

#[test]
fn new_syntax_is_read_when_no_file_names_the_ruby_version() {
    let broken = format!("def f(x) = {{x:}}\n\n{BROKEN}");
    let assumed = QUIET.replace("  TargetRubyVersion: 2.7\n", "");
    let files = [
        (".rubocop.yml", &*assumed),
        ("endless.rb", ENDLESS),
        ("it.rb", "p([1].map { it  +  1 })\n"),
        ("match.rb", "def g(n) = n\nz=>   [c]\n"),
        ("old.rb", "x  =  1\n"),
        ("broken.rb", &*broken),
    ];
    let Some(project) = Project::new(&files) else {
        return;
    };
    for _ in 0..2 {
        let output = project.fmt(&["."]);
        let line = told(&output);
        let line = line
            .lines()
            .find(|line| line.contains("broken.rb"))
            .unwrap();
        assert!(
            line.contains("5:1: ") && !line.contains("Ruby 2.7"),
            "{line}"
        );
        assert!(
            told(&output).contains("1 file could not be formatted"),
            "{}",
            told(&output)
        );
        assert_eq!(project.read("endless.rb"), "def f(x) = { x: }\nputs 'é'\n");
        assert_eq!(project.read("it.rb"), "p([1].map { it + 1 })\n");
        assert_eq!(project.read("match.rb"), "def g(n) = n\nz => [c]\n");
        assert_eq!(project.read("old.rb"), "x = 1\n");
        assert_eq!(project.read("broken.rb"), broken);
    }
    let checked = project.fmt(&["--check", "endless.rb", "it.rb", "match.rb", "old.rb"]);
    assert_eq!(checked.status.code(), Some(0), "{}", told(&checked));
}

#[test]
fn a_layout_cop_that_crashes_is_named_and_its_file_is_never_called_formatted() {
    let config = format!("require: ./cops/mine.rb\n{QUIET}");
    let cop = "module RuboCop\n  module Cop\n    module Layout\n      class Mine < Base\n        def on_def(_)\n          raise 'no'\n        end\n      end\n    end\n  end\nend\n";
    let text = "def a\n1\nend\n";
    let files = [
        (".rubocop.yml", &*config),
        ("cops/mine.rb", cop),
        ("a b/bad.rb", text),
        ("a b/good.rb", "x  =  1\n"),
        ("a b/broken.rb", BROKEN),
    ];
    let Some(project) = Project::new(&files) else {
        return;
    };
    for args in [
        &["--check", "."][..],
        &["."],
        &["."],
        &["a b/bad.rb"],
        &["--check", "a b/bad.rb"],
    ] {
        let output = project.fmt(args);
        let told = told(&output);
        assert_eq!(output.status.code(), Some(2), "{args:?}: {told}");
        let line = told.lines().find(|line| line.contains("bad.rb"));
        assert!(
            line.is_some_and(|line| line.contains("RuboCop itself failed in Layout/Mine")),
            "{args:?}: {told}"
        );
        let broken = told.lines().find(|line| line.contains("broken.rb"));
        assert!(
            broken.is_none_or(|line| line.contains("cannot parse it")),
            "{told}"
        );
    }
    assert_eq!(project.read("a b/bad.rb"), text);
    assert_eq!(project.read("a b/good.rb"), "x = 1\n");
}

#[test]
fn a_space_after_the_end_mark_does_not_turn_code_into_data() {
    let text = "# frozen_string_literal: true\n\nputs 1\n__END__ \nputs 2\n";
    let Some(project) = Project::new(&[(".rubocop.yml", QUIET), ("a.rb", text)]) else {
        return;
    };
    for args in [&["lint", "--fix", "."][..], &["fmt", "."]] {
        let output = project.rasp(args);
        assert_eq!(project.read("a.rb"), text, "{args:?}: {}", told(&output));
    }
}

#[cfg(unix)]
#[test]
fn a_name_that_reads_like_a_pattern_is_formatted() {
    let names = [
        "back\\s*.rb",
        "one[1]*.rb",
        "{a,b}*.rb",
        "o*.rb",
        "d[1]*/x.rb",
        "{z}*/x.rb",
    ];
    let mut files = vec![(".rubocop.yml", QUIET), ("one.rb", "x = 1\n")];
    files.extend(names.map(|name| (name, "x  =  1\n")));
    let Some(project) = Project::new(&files) else {
        return;
    };
    let output = project.fmt(&["--check", "."]);
    assert_eq!(output.status.code(), Some(1), "{}", told(&output));
    let output = project.fmt(&["."]);
    assert_eq!(output.status.code(), Some(0), "{}", told(&output));
    for name in names {
        assert_eq!(project.read(name), "x = 1\n", "{name}");
    }
}

#[test]
fn cops_that_undo_each_other_are_named_and_the_file_is_left_alone() {
    let text = "class A\n\n  private\n\nend\n";
    for quiet in ["", "AllCops:\n  NewCops: disable\n"] {
        let config = format!(
            "{quiet}Layout/EmptyLinesAroundAccessModifier:\n  EnforcedStyle: only_before\nLayout/EmptyLinesAroundClassBody:\n  EnforcedStyle: empty_lines\n"
        );
        let Some(project) = Project::new(&[(".rubocop.yml", &config), ("a.rb", text)]) else {
            return;
        };
        let output = project.fmt(&["."]);
        let told = told(&output);
        assert_eq!(output.status.code(), Some(2), "{told}");
        let line = told.lines().find(|line| line.contains("a.rb"));
        assert!(
            line.is_some_and(
                |line| line.contains("never finishes correcting it, because of Layout/EmptyLines")
            ),
            "{told}"
        );
        assert_eq!(project.read("a.rb"), text);
    }
}

#[test]
fn a_heredoc_that_rubocop_ends_too_early_is_named_and_left_alone() {
    let sources = [
        "puts <<SQL\nselect #{<<SQL} from t\n  a,\n  b\nSQL\n  where x\nSQL\n",
        "p <<A\n#{<<A}\n  A\nA\n  A\nA\n   p  1\n",
        "puts(<<A )\nin #{<<A} after\n  A\nx y z)\nA\n  b\nA\n",
        "puts <<-A\n  in #{<<' A'}\n x\n A\n  b\n   A\n   p  1\n",
        "p <<A\n#{<<B}\nA\nB\n   x\nA\n   p  1\n",
        "p <<~A\n\tin #{<<~'B'  }\n \t#{1+1} q\nB\n    a\nA\n",
    ];
    for source in sources {
        let config =
            "AllCops:\n  NewCops: enable\n  SuggestExtensions: false\n  TargetRubyVersion: 2.7\n";
        let Some(project) = Project::new(&[(".rubocop.yml", config), ("a.rb", source)]) else {
            return;
        };
        let output = project.fmt(&["."]);
        let shown = told(&output);
        assert!(
            shown.contains(
                "a.rb holds text that RuboCop cannot read (a heredoc inside another one)"
            ),
            "{shown}"
        );
        assert_eq!(project.read("a.rb"), source);
        drop(project.rasp(&["lint", "--fix", "."]));
        assert_eq!(project.read("a.rb"), source);
    }
}

#[test]
fn a_ruby_file_that_parses_or_is_left_out_does_not_fail_the_check() {
    let config = "AllCops:\n  TargetRubyVersion: 3.4\n  NewCops: disable\n  Exclude:\n    - 'broken/**/*'\nMetrics/MethodLength:\n  Max: 1\n";
    let new = "Point = Data.define(:x, :y)\n\ndef add(x, y) = Point.new(x:, y:)\n\ndef long\n  a = 1\n  b = 2\n  [a, b].map { it + 1 }\nend\n";
    let Some(project) = Project::new(&[
        (".rubocop.yml", config),
        ("broken/a.rb", "class A\n"),
        ("empty.rb", ""),
        ("words.rb", "# é\nputs('é')"),
        ("new.rb", new),
        ("data.rb", "puts DATA.read\n__END__\nclass A\n"),
    ]) else {
        return;
    };
    for args in [&[][..], &["--check"]] {
        let output = project.fmt(args);
        assert_eq!(output.status.code(), Some(0), "{args:?} {}", told(&output));
    }
}

#[test]
fn only_a_comment_that_ruby_reads_names_the_encoding_of_piped_text() {
    let config = "AllCops:\n  Exclude:\n    - left_out.rb\n";
    let Some(project) = Project::new(&[(".rubocop.yml", config)]) else {
        return;
    };
    let pipe = |name: &str, text: &str| {
        let input = project.dir.path().join(".git/input");
        std::fs::write(&input, text).unwrap();
        Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["fmt", "--check", "--stdin-filepath", name])
            .current_dir(project.dir.path())
            .env("RASP_RUBOCOP", &project.rubocop)
            .env_remove("GITHUB_ACTIONS")
            .stdin(std::fs::File::open(input).unwrap())
            .output()
            .unwrap()
    };
    for (comment, is_other) in [
        ("# encoding: iso-8859-1", true),
        ("# vim: set fileencoding=latin1 :", true),
        ("# a\n# coding: sjis", true),
        ("a = 1\n# decoding: words", true),
        ("# coding: utf-8", false),
        ("# Encoding: UTF8-MAC", false),
        ("# a\n# b\n# coding: sjis", false),
    ] {
        let text = format!("{comment}\nputs  'é'\n");
        let output = pipe("a.rb", &text);
        let code = if is_other { 2 } else { 1 };
        let said = told(&output);
        assert_eq!(output.status.code(), Some(code), "{comment}: {said}");
        let names = said.contains("names another encoding than UTF-8");
        assert_eq!(names, is_other, "{comment}: {said}");
        let output = pipe("left_out.rb", &text);
        assert_eq!(
            output.status.code(),
            Some(0),
            "{comment}: {}",
            told(&output)
        );
    }
}
