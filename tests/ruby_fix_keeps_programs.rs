use std::path::PathBuf;
use std::process::Command;

fn rubocop() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("RASP_PARITY_RUBOCOP") {
        return Some(PathBuf::from(path));
    }
    assert!(
        std::env::var_os("CI").is_none(),
        "RASP_PARITY_RUBOCOP must point at the official rubocop in CI"
    );
    None
}

fn fixed(source: &str, new_cops: &str) -> Option<String> {
    let rubocop = rubocop()?;
    let dir = tempfile::tempdir().unwrap();
    let write = |name: &str, text: &str| std::fs::write(dir.path().join(name), text).unwrap();
    write("a.rb", source);
    write(
        ".rubocop.yml",
        &format!(
            "require: ./cops.rb\nAllCops:\n  NewCops: {new_cops}\nStyle/EmptyHeredoc:\n  AutoCorrect: always\n"
        ),
    );
    write(
        "cops.rb",
        "module Example
  class Broken < RuboCop::Cop::Base
    extend RuboCop::Cop::AutoCorrector

    def on_send(node)
      return unless node.method?(:old)

      add_offense(node, message: 'Write new.') { |corrector| corrector.replace(node, 'new(') }
    end
  end
end
",
    );
    drop(
        Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["lint", "--fix", "a.rb"])
            .current_dir(dir.path())
            .env("RASP_RUBOCOP", rubocop)
            .env("RASP_NO_CACHE", "1")
            .env_remove("GITHUB_ACTIONS")
            .output()
            .unwrap(),
    );
    Some(std::fs::read_to_string(dir.path().join("a.rb")).unwrap())
}

fn assert_fixed(source: &str, expected: &str) {
    if let Some(fixed) = fixed(source, "disable") {
        assert_eq!(fixed, expected);
    }
}

#[test]
fn an_escaped_interpolation_in_a_regexp_stays_escaped() {
    assert_fixed(
        "# frozen_string_literal: true\n\nputs(/[^#\\{b}]/, /\\A[#\\{]/, /a\\'b/)\n",
        "# frozen_string_literal: true\n\nputs(/[^#\\{b}]/, /\\A[#\\{]/, /a'b/)\n",
    );
}

#[test]
fn a_fix_that_breaks_the_syntax_is_left_out() {
    assert_fixed(
        "# frozen_string_literal: true\n\nputs \"a\"\nold 1\n",
        "# frozen_string_literal: true\n\nputs 'a'\nold 1\n",
    );
}

#[test]
fn a_fix_that_breaks_the_syntax_is_left_out_with_windows_line_ends() {
    let source = "# frozen_string_literal: true\r\n\r\nputs \"a\"\r\nold 1\r\n";
    if let Some(fixed) = fixed(source, "disable") {
        assert_eq!(
            fixed.replace("\r\n", "\n"),
            "# frozen_string_literal: true\n\nputs 'a'\nold 1\n"
        );
    }
}

#[test]
fn a_fix_keeps_the_text_of_a_heredoc() {
    let head = "# frozen_string_literal: true\n\n";
    let kept = format!("{head}text = <<~TEXT\n  a\n\t\n  b\nTEXT\nputs text\n");
    assert_fixed(&kept, &kept);
    assert_fixed(
        &format!("{head}text = <<~TEXT\n  a\n \t \t\n  b\nTEXT\nputs text\n"),
        &format!("{head}text = <<~TEXT\n  a\n \t#{{' \t'}}\n  b\nTEXT\nputs text\n"),
    );
    assert_fixed(
        &format!("{head}text = <<TEXT\n  TEXT\nx  = 5;  y\nTEXT\nputs  text\n"),
        &format!("{head}text = <<TEXT\n  TEXT\nx  = 5;  y\nTEXT\nputs text\n"),
    );
}

fn is_version_1_90() -> bool {
    rubocop().is_some_and(|rubocop| {
        let output = Command::new(rubocop).arg("--version").output().unwrap();
        String::from_utf8_lossy(&output.stdout).starts_with("1.90.")
    })
}

#[test]
fn a_new_cop_keeps_the_text_of_a_heredoc() {
    let nested = if is_version_1_90() {
        "<<~A\n    in #{<<~'N'}\n  N \n    N\n    b\nA\n"
    } else {
        ""
    };
    let head = "# frozen_string_literal: true\n\n";
    for (before, after) in [
        ("<<\" A\"\ntext\n A\n", ""),
        ("<<\" A\"\n A\n", ""),
        ("<<~A\n  in #{<<'N'}\nN \nN\n  b\nA\n", nested),
        ("<<\"A\"\ntext\nA\n", "<<~A\n  text\nA\n"),
        ("<<~A\nA\n", "''\n"),
    ] {
        let after = if after.is_empty() { before } else { after };
        if let Some(fixed) = fixed(&format!("{head}text = {before}puts text\n"), "enable") {
            assert_eq!(fixed, format!("{head}text = {after}puts text\n"));
        }
    }
}

#[test]
fn a_fix_keeps_the_escaped_indentation_of_a_heredoc() {
    let Some(rubocop) = rubocop() else {
        return;
    };
    let source = "# frozen_string_literal: true\n\nputs <<~TEXT\n  \\  x\n  \\  x\nTEXT\nputs <<~TEXT\n  a \\\n    b\n\\  c\nTEXT\n";
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join(".rubocop.yml"),
        "AllCops:\n  NewCops: enable\n",
    )
    .unwrap();
    std::fs::write(dir.path().join("a.rb"), source).unwrap();
    drop(
        Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["lint", "--fix", "a.rb"])
            .current_dir(dir.path())
            .env("RASP_RUBOCOP", rubocop)
            .env("RASP_NO_CACHE", "1")
            .output()
            .unwrap(),
    );
    assert_eq!(
        std::fs::read_to_string(dir.path().join("a.rb")).unwrap(),
        source
    );
}

#[test]
fn code_in_a_heredoc_is_still_fixed() {
    assert_fixed(
        "# frozen_string_literal: true\n\nputs <<~TEXT\n  a #{\"b\" + 1.to_s}\nTEXT\n",
        "# frozen_string_literal: true\n\nputs <<~TEXT\n  a #{'b' + 1.to_s}\nTEXT\n",
    );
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
fn a_heredoc_with_an_escaped_tab_is_not_moved_to_where_ruby_removes_it() {
    let source =
        "# frozen_string_literal: true\n\nx = [1,\n     <<~T,\n b\n  \n\\ty\nT\n     3]\nputs x\n";
    if let Some(fixed) = fixed(source, "disable") {
        assert!(fixed.contains(" b\n  \n\\ty\n"), "{fixed:?}");
    }
}

#[test]
fn a_heredoc_that_starts_with_a_continued_line_is_not_moved() {
    let source =
        "# frozen_string_literal: true\n\nif ARGV.empty?\n p(<<~T)\n\\\n   a\n  y\n T\nend\n";
    if let Some(fixed) = fixed(source, "enable\n  TargetRubyVersion: 3.3") {
        assert!(fixed.contains("\n  p(<<~T)\n\\\n   a\n  y\n"), "{fixed:?}");
    }
}

#[test]
fn a_call_after_a_top_level_return_stays() {
    assert_fixed(
        "# frozen_string_literal: true\n\nreturn abort('no input') if ARGV.empty?\n\nreturn 1 if ARGV.one?\n",
        "# frozen_string_literal: true\n\nreturn abort('no input') if ARGV.empty?\n\nreturn if ARGV.one?\n",
    );
}

#[test]
fn the_line_ends_after_the_end_mark_stay() {
    let source = "# frozen_string_literal: true\r\n\r\nputs( DATA.read )\r\n__END__\r\nfoo  \r\n";
    if let Some(fixed) = fixed(source, "disable") {
        assert!(fixed.contains("puts(DATA.read)"), "{fixed:?}");
        assert!(fixed.ends_with("foo  \r\n"), "{fixed:?}");
    }
}

#[cfg(unix)]
#[test]
fn a_running_rubocop_server_keeps_working() {
    let Some(rubocop) = rubocop() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let caches = tempfile::tempdir().unwrap();
    let write = |name: &str, text: &str| std::fs::write(dir.path().join(name), text).unwrap();
    let read = |name: &str| std::fs::read_to_string(dir.path().join(name)).unwrap();
    let run = |program: &std::path::Path, args: &[&str]| {
        let mut command = Command::new(program);
        _ = command.args(args).current_dir(dir.path());
        _ = command.env("RUBOCOP_CACHE_ROOT", caches.path());
        _ = command.env("RASP_RUBOCOP", &rubocop);
        _ = command.env("RASP_NO_CACHE", "1");
        _ = command.env_remove("GITHUB_ACTIONS");
        command
            .stderr(std::process::Stdio::null())
            .output()
            .unwrap()
    };
    let source = "# frozen_string_literal: true\n\nputs \"a\"\n";
    let wanted = "# frozen_string_literal: true\n\nputs 'a'\n";
    write(".rubocop.yml", "AllCops:\n  NewCops: disable\n");
    write("Gemfile", "");
    write("a.rb", source);
    write("b.rb", source);
    drop(run(&rubocop, &["--start-server"]));
    let status = || String::from_utf8(run(&rubocop, &["--server-status"]).stdout).unwrap();
    let running = status();
    assert!(running.contains("is running"), "{running}");
    write(".rubocop", "--server\n");
    drop(run(
        env!("CARGO_BIN_EXE_rasp").as_ref(),
        &["lint", "--fix", "a.rb"],
    ));
    std::fs::remove_file(dir.path().join(".rubocop")).unwrap();
    let after = status();
    drop(run(&rubocop, &["--autocorrect", "b.rb"]));
    drop(run(&rubocop, &["--stop-server"]));
    assert_eq!(after, running);
    assert_eq!(read("a.rb"), wanted);
    assert_eq!(read("b.rb"), wanted);
}

#[cfg(unix)]
#[test]
fn a_file_is_fixed_whatever_its_name_and_not_when_its_encoding_would_change() {
    let Some(rubocop) = rubocop() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let source = b"# frozen_string_literal: true\n\nputs \"a\"\n";
    let wanted = b"# frozen_string_literal: true\n\nputs 'a'\n";
    let latin =
        b"# encoding: iso-8859-1\n# frozen_string_literal: true\n\nputs \"\xe9\".bytesize, \"a\"\n";
    let names = ["-dash.rb", "[g]lob*.rb", "a b.rb"];
    std::fs::write(
        dir.path().join(".rubocop.yml"),
        "AllCops:\n  NewCops: disable\n",
    )
    .unwrap();
    std::fs::write(dir.path().join("latin.rb"), latin).unwrap();
    for name in names {
        std::fs::write(dir.path().join(name), source).unwrap();
    }
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--fix", "."])
        .current_dir(dir.path())
        .env("RASP_RUBOCOP", rubocop)
        .env("RASP_NO_CACHE", "1")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(
        said.contains("latin.rb was not fixed, because it is written in iso-8859-1"),
        "{said}"
    );
    assert_eq!(std::fs::read(dir.path().join("latin.rb")).unwrap(), latin);
    for name in names {
        assert_eq!(
            std::fs::read(dir.path().join(name)).unwrap(),
            wanted,
            "{name}"
        );
    }
}

#[test]
fn a_file_in_another_encoding_is_not_formatted() {
    let Some(rubocop) = rubocop() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let source = "# encoding: iso-8859-1\n\nputs   \"\u{e9}\".bytesize\n";
    let path = dir.path().join("a.rb");
    std::fs::write(&path, source).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", ".", "--strict"])
        .current_dir(dir.path())
        .env("RASP_RUBOCOP", rubocop)
        .env("RASP_NO_CACHE", "1")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(
        said.contains("a.rb names another encoding than UTF-8"),
        "{said}"
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), source);
}

#[cfg(unix)]
#[test]
fn a_rubocop_that_writes_a_file_itself_is_reported() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let fake = dir.path().join("rubocop");
    std::fs::write(
        &fake,
        "#!/bin/sh\nfor a in \"$@\"; do\n  case $a in\n    --out=*) printf '{\"files\":[]}' > \"${a#--out=}\" ;;\n    a.rb|*/a.rb) printf 'changed\\n' > \"$a\" ;;\n  esac\ndone\nexit 0\n",
    )
    .unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let project = dir.path().join("project");
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(project.join("a.rb"), "puts 'a'\n").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--fix", "a.rb"])
        .current_dir(&project)
        .env("RASP_RUBOCOP", &fake)
        .env("RASP_NO_CACHE", "1")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "{stderr}");
    assert!(stderr.contains("RuboCop wrote a.rb itself"), "{stderr}");
}

#[test]
fn a_generated_file_fails_only_for_a_correction_that_rubocop_would_make() {
    let Some(rubocop) = rubocop() else { return };
    let frozen = "Style/FrozenStringLiteralComment";
    let safe = format!("{frozen}:\n  SafeAutoCorrect: true\n");
    let unsafe_spaces = "Layout/ExtraSpacing:\n  SafeAutoCorrect: false\n";
    for (code, config, cop, is_refused) in [
        ("x = 1\nputs x\n", "", frozen, false),
        ("x = 1\nputs x\n", safe.as_str(), frozen, true),
        ("x  = 1\nputs x\n", "", "Layout/ExtraSpacing", true),
        (
            "x  = 1\nputs x\n",
            unsafe_spaces,
            "Layout/ExtraSpacing",
            false,
        ),
        ("puts '%s' % [1]\n", "", "Style/FormatString", false),
    ] {
        for is_generated in [true, false] {
            let header = if is_generated {
                "# This file was generated by gen.py. Do not edit.\n"
            } else {
                "# A file.\n"
            };
            let dir = tempfile::tempdir().unwrap();
            let source = format!("{header}{code}");
            std::fs::create_dir_all(dir.path().join(".git")).unwrap();
            std::fs::write(dir.path().join("a.rb"), &source).unwrap();
            std::fs::write(dir.path().join(".rubocop.yml"), config).unwrap();
            let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
                .args(["lint", "--fix", "a.rb"])
                .current_dir(dir.path())
                .env("RASP_RUBOCOP", &rubocop)
                .env("RASP_NO_CACHE", "1")
                .env_remove("GITHUB_ACTIONS")
                .output()
                .unwrap();
            let shown = String::from_utf8_lossy(&output.stdout);
            let left = std::fs::read_to_string(dir.path().join("a.rb")).unwrap();
            if is_generated {
                assert_eq!(left, source);
                assert!(shown.contains(cop), "{cop}: {shown}");
                assert_eq!(output.status.code(), Some(i32::from(is_refused)), "{shown}");
                let notes = shown.matches("(not fixed: a generated file)").count();
                assert_eq!(notes, usize::from(is_refused), "{cop}: {shown}");
            } else {
                assert_eq!(left != source, is_refused, "{cop}: {left}");
            }
        }
    }
}

#[cfg(unix)]
#[test]
fn a_generated_file_is_put_back_when_rubocop_writes_it_itself() {
    use std::os::unix::fs::PermissionsExt as _;

    let dir = tempfile::tempdir().unwrap();
    let fake = dir.path().join("rubocop");
    let found = |corrected: bool| {
        format!(
            r#"{{"files":[{{"path":"a.rb","offenses":[{{"severity":"convention","message":"Old.","cop_name":"Style/A","corrected":{corrected},"correctable":true,"location":{{"start_line":2,"start_column":1,"last_line":2,"last_column":1}}}}]}}]}}"#
        )
    };
    let script = format!(
        "#!/bin/sh\nfix=\nfor a in \"$@\"; do\n  case $a in\n    --autocorrect) fix=1 ;;\n    --out=*) out=${{a#--out=}} ;;\n    a.rb|*/a.rb) test -z \"$fix\" || printf 'changed\\n' > \"$a\" ;;\n  esac\ndone\nif test -n \"$fix\"; then echo '{}' > \"$out\"; else echo '{}' > \"$out\"; fi\nexit 1\n",
        found(true),
        found(false)
    );
    std::fs::write(&fake, script).unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let project = dir.path().join("project");
    std::fs::create_dir_all(project.join(".git")).unwrap();
    let source = "# This file was generated by gen.py. Do not edit.\nputs 'a'\n";
    std::fs::write(project.join("a.rb"), source).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--fix", "a.rb"])
        .current_dir(&project)
        .env("RASP_RUBOCOP", &fake)
        .env("RASP_NO_CACHE", "1")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    let shown = String::from_utf8_lossy(&output.stdout);
    assert_eq!(output.status.code(), Some(1), "{shown}");
    assert!(
        shown.contains("Old. (not fixed: a generated file)"),
        "{shown}"
    );
    let left = std::fs::read_to_string(project.join("a.rb")).unwrap();
    assert_eq!(left, source);
}

#[test]
fn a_file_that_rubocop_did_not_reach_is_not_shown_as_clean() {
    let Some(rubocop) = rubocop() else { return };
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    std::fs::create_dir_all(dir.path().join("sub")).unwrap();
    std::fs::write(dir.path().join("sub/.rubocop.yml"), "Style/X: [\n").unwrap();
    std::fs::write(dir.path().join("sub/a.rb"), "x  = 1\nputs x\n").unwrap();
    std::fs::write(dir.path().join("a.rb"), "x  = 1\nputs x\n").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint"])
        .current_dir(dir.path())
        .env("RASP_RUBOCOP", &rubocop)
        .env("RASP_NO_CACHE", "1")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    let shown = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(output.status.code(), Some(2), "{shown}");
    assert!(shown.contains("Unnecessary spacing detected"), "{shown}");
    assert!(shown.contains("rubocop could not lint"), "{shown}");
    assert!(shown.contains("sub/.rubocop.yml"), "{shown}");
}

#[test]
fn a_project_with_a_broken_config_does_not_hide_the_findings_of_another() {
    let Some(rubocop) = rubocop() else { return };
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    for (name, config) in [
        ("one", "Style/X: [\n"),
        ("two", "Style:\n  Enabled: true\n"),
    ] {
        let project = dir.path().join(name);
        std::fs::create_dir_all(&project).unwrap();
        std::fs::write(project.join("Gemfile"), "").unwrap();
        std::fs::write(project.join(".rubocop.yml"), config).unwrap();
        std::fs::write(project.join("a.rb"), "x  = 1\nputs x\n").unwrap();
    }
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("lint")
        .current_dir(dir.path())
        .env("RASP_RUBOCOP", &rubocop)
        .env("RASP_NO_CACHE", "1")
        .env_remove("BUNDLE_GEMFILE")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    let shown = String::from_utf8_lossy(&output.stdout) + String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(2), "{shown}");
    assert!(shown.contains("Unnecessary spacing detected"), "{shown}");
    assert!(shown.contains("rubocop could not lint"), "{shown}");
    assert!(shown.contains("one/.rubocop.yml"), "{shown}");
}

#[cfg(unix)]
#[test]
fn a_rubocop_that_fails_after_the_last_file_is_reported() {
    use std::os::unix::fs::PermissionsExt as _;

    let dir = tempfile::tempdir().unwrap();
    let fake = dir.path().join("rubocop");
    std::fs::write(
        &fake,
        "#!/bin/sh\nfor a in \"$@\"; do\n  case $a in\n    --out=*) printf '{\"files\":[{\"path\":\"a.rb\",\"offenses\":[]}]}' > \"${a#--out=}\" ;;\n  esac\ndone\necho 'it broke' >&2\nexit 2\n",
    )
    .unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let project = dir.path().join("project");
    std::fs::create_dir_all(project.join(".git")).unwrap();
    std::fs::write(project.join("a.rb"), "puts 'a'\n").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("lint")
        .current_dir(&project)
        .env("RASP_RUBOCOP", &fake)
        .env("RASP_NO_CACHE", "1")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    let shown = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(2), "{shown}");
    assert!(shown.contains("it broke"), "{shown}");
}

#[test]
fn a_generated_file_fails_only_for_a_correction_that_the_built_in_cops_would_make() {
    for (code, status) in [("x = 1\nputs x\n", 0), ("x  = 1\nputs x\n", 1)] {
        let dir = tempfile::tempdir().unwrap();
        let source = format!("# This file was generated by gen.py. Do not edit.\n{code}");
        std::fs::create_dir_all(dir.path().join(".git")).unwrap();
        std::fs::write(dir.path().join("a.rb"), &source).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["lint", "--fix", "a.rb"])
            .current_dir(dir.path())
            .env_remove("RASP_RUBOCOP")
            .env("RASP_NO_CACHE", "1")
            .env_remove("GITHUB_ACTIONS")
            .output()
            .unwrap();
        let shown = String::from_utf8_lossy(&output.stdout);
        assert_eq!(output.status.code(), Some(status), "{shown}");
        assert!(shown.contains("frozen string literal"), "{shown}");
        let is_named = shown.contains("(not fixed: a generated file)");
        assert_eq!(is_named, status == 1, "{shown}");
        let left = std::fs::read_to_string(dir.path().join("a.rb")).unwrap();
        assert_eq!(left, source);
    }
}

#[test]
fn a_comment_between_do_and_the_parameters_stays() {
    let source = "# frozen_string_literal: true\n\n[1].each do | # first\n  number|\n  puts number\nend\n[1].each do |\n  number|\n  puts number\nend\n";
    if let Some(fixed) = fixed(source, "disable") {
        assert!(fixed.contains("# first\n"), "{fixed}");
        assert!(fixed.contains("[1].each do |number|\n"), "{fixed}");
    }
}

#[cfg(unix)]
#[test]
fn asking_rubocop_about_a_generated_file_keeps_an_edit_and_the_mode() {
    use std::os::unix::fs::PermissionsExt as _;

    let Some(rubocop) = rubocop() else { return };
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    let slow = "File.write('a.rb', \"#{File.read('a.rb')}puts :my_edit\\n\") if ARGV.include?('--autocorrect')\n";
    std::fs::write(dir.path().join("slow.rb"), slow).unwrap();
    std::fs::write(dir.path().join(".rubocop.yml"), "require: ./slow.rb\n").unwrap();
    let source =
        "#!/usr/bin/env ruby\n# This file was generated by gen.py. Do not edit.\nputs \"a\"\n";
    let path = dir.path().join("a.rb");
    std::fs::write(&path, source).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--fix", "a.rb"])
        .current_dir(dir.path())
        .env("RASP_RUBOCOP", &rubocop)
        .env("RASP_NO_CACHE", "1")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    let shown = String::from_utf8_lossy(&output.stdout);
    assert_eq!(output.status.code(), Some(1), "{shown}");
    assert!(shown.contains("Lint/ScriptPermission"), "{shown}");
    let left = std::fs::read_to_string(&path).unwrap();
    assert_eq!(left, format!("{source}puts :my_edit\n"));
    let mode = std::fs::metadata(&path).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o644);
}
