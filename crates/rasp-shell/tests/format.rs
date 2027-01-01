#![expect(
    clippy::disallowed_methods,
    reason = "it starts one program after another"
)]
#![expect(clippy::unwrap_used, reason = "tests stop at the first failure")]

use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Stdio};

use rasp_shell::{Formatter, Lang, Options};

const OFFICIAL: &str = include_str!("cases/official.txt");
const OURS: &str = include_str!("cases/ours.txt");

struct Case {
    name: &'static str,
    flags: &'static str,
    input: &'static str,
    output: &'static str,
}

fn cases(text: &'static str) -> Vec<Case> {
    text.split("=== ")
        .skip(1)
        .map(|case| {
            let (head, body) = case.split_once('\n').unwrap();
            let (name, flags) = head.split_once('|').unwrap();
            let (input, output) = body.split_once("---\n").unwrap();
            Case {
                name,
                flags,
                input,
                output,
            }
        })
        .collect()
}

fn options(flags: &str) -> Options {
    let mut options = Options::default();
    let mut flags = flags.split_whitespace();
    while let Some(flag) = flags.next() {
        match flag {
            "-i" => options.style.indent = flags.next().unwrap().parse().unwrap(),
            "-bn" => options.style.binary_next_line = true,
            "-ci" => options.style.case_indent = true,
            "-sr" => options.style.space_redirects = true,
            "-kp" => options.style.keep_padding = true,
            "-fn" => options.style.func_next_line = true,
            "-bl" => options.style.block_next_line = true,
            "-s" => options.simplify = true,
            "-mn" => {
                options.simplify = true;
                options.style.minify = true;
            }
            _ => options.lang = Lang::from_name(flag.strip_prefix("-ln=").unwrap()),
        }
    }
    options
}

fn format(name: &str, text: &str, options: Options) -> Result<String, String> {
    Formatter::default()
        .format(Path::new(name), text, Some(&options))
        .map_err(|refusal| refusal.to_string())
}

#[test]
fn formats_every_case_and_keeps_its_own_output() {
    for case in cases(OFFICIAL).iter().chain(&cases(OURS)) {
        let options = options(case.flags);
        let output = format("case.sh", case.input, options).expect(case.name);
        assert_eq!(output, case.output, "{}", case.name);
        assert_eq!(
            format("case.sh", &output, options).as_ref(),
            Ok(&output),
            "a second run changed {}",
            case.name
        );
    }
}

#[test]
fn matches_the_official_binary_except_where_it_changes_the_code() {
    let Some(shfmt) = std::env::var_os("RASP_PARITY_SHFMT") else {
        return;
    };
    let official = |case: &Case| {
        let mut child = Command::new(&shfmt)
            .args(case.flags.split_whitespace())
            .arg("--filename=case.sh")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(case.input.as_bytes())
            .unwrap();
        String::from_utf8(child.wait_with_output().unwrap().stdout).unwrap()
    };
    for case in &cases(OFFICIAL) {
        assert_eq!(official(case), case.output, "{}", case.name);
    }
    for case in &cases(OURS) {
        assert_ne!(official(case), case.output, "{}", case.name);
    }
}

#[test]
fn handles_empty_text_missing_final_newlines_and_carriage_returns() {
    let plain = Options::default();
    assert_eq!(format("a.sh", "", plain).as_deref(), Ok("\n"));
    assert_eq!(format("a.sh", "a; b", plain).as_deref(), Ok("a\nb\n"));
    assert_eq!(
        format("a.sh", "a\r\nif b; then\r\nc\r\nfi\r\n", plain).as_deref(),
        Ok("a\nif b; then\n\tc\nfi\n")
    );
}

#[test]
fn keeps_a_carriage_return_that_a_script_sends() {
    let lost =
        "holds a carriage return in a string or here-document, which formatting would remove";
    for text in [
        "nc  host 80 <<EOF\nGET / HTTP/1.0\r\n\r\nEOF\n",
        "nc  host 80 <<-'EOF'\n\tGET / HTTP/1.0\r\n\tEOF\n",
        "cat  <<EOF\nEOF\r\nEOF\n",
        "cat  <<EOF\na\r\n",
        "echo  \"GET / HTTP/1.0\r\n$host\r\n\"\n",
        "x='\r\n'\n",
        "x=$(echo  $'a\r\n')\n",
        "x=${y:-\"a\r\n\"}\n",
    ] {
        let text = format!("#!/bin/bash\n{text}");
        let refused = format("a.sh", &text, Options::default());
        assert_eq!(refused.unwrap_err(), lost, "{text:?}");
    }
    for (text, formatted) in [
        ("a  b\r\nc\n", "a b\nc\n"),
        ("a\n# x\r\nb  \"c\"\n", "a\n# x\nb \"c\"\n"),
        ("a  \"b\r\nc\"\r\n", "a \"b\nc\"\n"),
        ("a\n\"b\rc\"  d\n", "a\n\"b\rc\" d\n"),
    ] {
        let output = format("a.sh", text, Options::default());
        assert_eq!(output.as_deref(), Ok(formatted), "{text:?}");
    }
}

#[test]
fn reports_the_position_and_dialect_of_a_syntax_error() {
    let error = format("a.sh", "a\nif b; then\n", Options::default()).unwrap_err();
    assert_eq!(error, "2:7: `then` must be followed by a statement list");
}

#[test]
fn survives_deep_nesting() {
    let depth = 2_000;
    let text = format!("{}a{}\n", "$(".repeat(depth), ")".repeat(depth));
    let output = format("a.sh", &text, Options::default()).unwrap();
    assert_eq!(output, text);
    let depth = 100_000;
    for (open, close) in [
        ("$(", ")"),
        ("( ", ")"),
        ("{ ", ";}"),
        ("${a:-", "}"),
        ("\"$(", ")\""),
    ] {
        let text = format!("{}a{}\n", open.repeat(depth), close.repeat(depth));
        let error = format("a.sh", &text, Options::default()).unwrap_err();
        assert!(error.contains("nesting is deeper than"), "{open} {error}");
    }
}

#[test]
fn leaves_a_script_whose_own_lines_it_reads() {
    let same = "reads its own lines, which formatting would change";
    for text in [
        "sed -n '/^MARK/,$p' \"$0\"\nexit 0\nMARK some   text\n",
        "a  b\nexec tail -n +3 $0\nmenu   entry\n",
        "x=1;y=2\ntail -n +3 \"$0\" | tar x\nexit\n",
        "a; b\nsed -n '3,4p' \"$0\"\n# help\n# text\n",
        "a; b\n# help\nme=$(readlink -f \"$0\")\nhead -n 2 \"$me\"\n",
        "if a; then\n# help\nb\nfi\ngrep '^#' < \"${BASH_SOURCE[0]}\"\n",
        "one () {\n  b\n}\nsed -n 's/^\\(.*\\) () {/\\1/p' \"$0\"\n",
        "a  b\ndd if=x bs=1 skip=9 <\"$0\"\n",
        "a  b\ntail -c 9 \"$0\"\n",
        "unzip  -p \"$0\"\nexit\ndata   here\n",
        "extract  \"$0\"\nexit\ndata   here\n",
    ] {
        let refused = format("a.sh", text, Options::default());
        assert_eq!(refused.unwrap_err(), same, "{text}");
    }
}

#[test]
fn formats_a_script_that_reads_lines_that_stay_the_same() {
    for (text, formatted) in [
        (
            "# help\nusage() {\n  grep '^#' \"$0\"\n}\n",
            "# help\nusage() {\n\tgrep '^#' \"$0\"\n}\n",
        ),
        (
            "# help\n# more\nsed -n '1,2p'  \"$0\"\nb;c\n",
            "# help\n# more\nsed -n '1,2p' \"$0\"\nb\nc\n",
        ),
        (
            "tail  -n +3 $0\nexit\ndata\n",
            "tail -n +3 $0\nexit\ndata\n",
        ),
        (
            "a;b\nn=$(awk '/^DATA/ {print NR + 1}' \"$0\")\ntail -n \"+$n\" \"$0\"\nexit 0\nDATA\nx y\n",
            "a\nb\nn=$(awk '/^DATA/ {print NR + 1}' \"$0\")\ntail -n \"+$n\" \"$0\"\nexit 0\nDATA\nx y\n",
        ),
        ("cd  \"$(dirname \"$0\")\"\n", "cd \"$(dirname \"$0\")\"\n"),
        (
            "exit 0\ncd  \"$(dirname \"$0\")\"\nb;c\n",
            "exit 0\ncd \"$(dirname \"$0\")\"\nb\nc\n",
        ),
        (
            "me=\"$0\"\n[ -h \"$me\" ] && ls  \"$me\"\nexec a \"$@\"\nb;c\n",
            "me=\"$0\"\n[ -h \"$me\" ] && ls \"$me\"\nexec a \"$@\"\nb\nc\n",
        ),
        (
            "ps | grep  -v \"^$0\"\nexit\nb;c\n",
            "ps | grep -v \"^$0\"\nexit\nb\nc\n",
        ),
        ("echo   \"usage: $0 -n 3\"\n", "echo \"usage: $0 -n 3\"\n"),
    ] {
        assert_eq!(
            format("a.sh", text, Options::default()).as_deref(),
            Ok(formatted)
        );
    }
}

#[test]
fn detects_the_dialect_from_the_name_and_the_first_line() {
    for (name, text, lang) in [
        ("a.sh", "", "bash"),
        ("a.bash", "", "bash"),
        ("a.mksh", "", "mksh"),
        ("a.bats", "", "bats"),
        ("a.zsh", "", "zsh"),
        ("a.sh", "#!/usr/bin/env bash\n", "bash"),
        ("a.sh", "#!/bin/zsh\n", "zsh"),
        ("a.sh", "#!/bin/sh\n", "posix"),
        ("a", "#!/bin/mksh\n", "mksh"),
    ] {
        assert_eq!(Lang::detect(Path::new(name), text).name(), lang, "{name}");
    }
}

#[test]
fn reads_editorconfig_files_up_to_the_root() {
    let dir = tempfile::tempdir().unwrap();
    let inner = dir.path().join("inner");
    std::fs::create_dir_all(inner.join("off")).unwrap();
    let write = |path: &str, text: &str| std::fs::write(dir.path().join(path), text).unwrap();
    write(
        ".editorconfig",
        "root = true\n[*.sh]\nindent_style = space\nindent_size = 4\n[off/**]\nindent_size = 8\n",
    );
    write(
        "inner/.editorconfig",
        "[{a,b}.sh]\nindent_size = 2\nswitch_case_indent = true\nspace_redirects = true\n[off/**]\nignore = true\n",
    );
    let formatter = Formatter::default();
    let text = "if a; then\nb >c\nfi\n";
    let run = |path: &str, text: &str| formatter.format(&dir.path().join(path), text, None);
    assert_eq!(
        run("x.sh", text).as_deref(),
        Ok("if a; then\n    b >c\nfi\n")
    );
    assert_eq!(
        run("inner/a.sh", text).as_deref(),
        Ok("if a; then\n  b > c\nfi\n")
    );
    assert_eq!(
        run("inner/c.sh", text).as_deref(),
        Ok("if a; then\n    b >c\nfi\n")
    );
}

#[cfg(unix)]
#[test]
fn an_editorconfig_that_never_ends_is_not_read() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join(".editorconfig");
    let script = dir.path().join("a.sh");
    let run = || {
        let (sender, receiver) = std::sync::mpsc::channel();
        let script = script.clone();
        drop(std::thread::spawn(move || {
            sender.send(Formatter::default().format(&script, "a  b\n", None))
        }));
        receiver
            .recv_timeout(std::time::Duration::from_secs(20))
            .unwrap()
    };
    let made = Command::new("mkfifo").arg(&config).status().unwrap();
    assert!(made.success(), "no pipe was made");
    let reason = format!("{}: it is not a regular file", config.display());
    assert_eq!(run(), Err(rasp_shell::Refusal::Settings(reason)));
    std::fs::remove_file(&config).unwrap();
    std::os::unix::fs::symlink("/dev/null", &config).unwrap();
    assert_eq!(run().as_deref(), Ok("a b\n"));
}

#[test]
fn refuses_options_that_exclude_each_other() {
    let error = format("a.sh", "a\n", options("-fn -bl")).unwrap_err();
    assert!(error.contains("at the same time"), "{error}");
}

#[test]
fn a_script_is_read_as_the_shell_that_it_names_when_the_usual_one_refuses_it() {
    let ksh = "x=${ a  b; }\n";
    let neat = "x=${ a b;}\n";
    for (path, first) in [
        ("a.ksh", ""),
        ("a.ksh", "#!/bin/ksh93\n"),
        ("a.sh", "#!/bin/ksh\n"),
        ("a.sh", "#!/usr/bin/env -S ksh -e\n"),
        (
            "a.sh",
            "#!/bin/sh\n\n# Reads.\n# shellcheck disable=SC2034 shell=ksh\n",
        ),
        ("a.bash", "# shellcheck shell=ksh\n"),
    ] {
        let output = Formatter::default().format(
            Path::new(path),
            &format!("{first}{ksh}"),
            Some(&Options::default()),
        );
        assert_eq!(output, Ok(format!("{first}{neat}")), "{path} {first}");
    }
    let run = |path: &str, text: &str| {
        let options = Options::default();
        Formatter::default().format(Path::new(path), text, Some(&options))
    };
    assert_eq!(
        run("a.sh", "#!/bin/sh\n# shellcheck shell=bash\na=( 1  2 )\n").unwrap(),
        "#!/bin/sh\n# shellcheck shell=bash\na=(1 2)\n"
    );
    for (path, text) in [
        (
            "a.sh",
            format!("#!/bin/sh\na\n# shellcheck shell=ksh\n{ksh}"),
        ),
        ("a.ksh", format!("#!/bin/sh\n{ksh}")),
        ("a.sh", "#!/bin/sh\na=(1  2)\n".to_owned()),
    ] {
        let error = run(path, &text).unwrap_err().to_string();
        assert!(error.contains("via -ln=auto"), "{text} {error}");
    }
    let asked = Options {
        lang: Some(Lang::Posix),
        ..Options::default()
    };
    let refused = Formatter::default().format(Path::new("a.ksh"), ksh, Some(&asked));
    assert!(refused.is_err(), "{refused:?}");
}

#[test]
fn a_parameter_behind_a_line_break_keeps_the_text_that_follows() {
    for (text, kept) in [
        ("echo \"$\\\n1t\"\n", "$1t"),
        ("echo $\\\n1t\n", "$1t"),
        ("echo \"$\\\n12 b\"\n", "$12 b"),
        ("echo $\\\n\\\n@x\n", "$@x"),
        ("echo $\\\nHOME\n", "$HOME"),
    ] {
        let output = format("a.sh", text, Options::default()).unwrap();
        assert!(output.replace("\\\n", "").contains(kept), "{text}{output}");
        assert_eq!(format("a.sh", &output, Options::default()).unwrap(), output);
    }
}

#[test]
fn an_end_mark_behind_a_continued_line_is_refused() {
    for text in [
        "cat <<E\na\n\\\nE\necho b\n",
        "cat <<E\n\\\nE\necho b\n",
        "cat <<E\na\n\\\n\\\nE\necho b\n",
        "cat <<-E\n\ta\n\t\\\n\tE\necho b\n",
        "cat <<END\na\nE\\\nND\necho b\n",
        "cat << -E\na\n\\\n-E\necho b\n",
    ] {
        let error = format("a.sh", text, Options::default()).unwrap_err();
        assert!(error.contains("the end mark"), "{text}{error}");
    }
    for text in [
        "cat <<'E'\na\n\\\nE\necho b\n",
        "cat <<E\na\\\nE\nE\necho b\n",
        "cat <<E\na\nb\n",
        "cat <<E\na\n\tE\nb\n",
    ] {
        assert!(format("a.sh", text, Options::default()).is_ok(), "{text}");
    }
}
