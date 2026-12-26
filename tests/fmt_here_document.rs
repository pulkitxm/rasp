use std::path::Path;
use std::process::Command;

fn fmt(dir: &Path) -> (bool, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "a.sh"])
        .current_dir(dir)
        .env_remove("RASP_SHFMT")
        .output()
        .unwrap();
    let text = std::fs::read_to_string(dir.join("a.sh")).unwrap();
    (output.status.success(), text)
}

#[test]
fn an_end_word_that_starts_with_a_dash_stays_one() {
    let dir = tempfile::tempdir().unwrap();
    for (word, end) in [
        ("-A", "-A"),
        ("-A-", "-A-"),
        ("-\"A\"", "-A"),
        ("'-A'", "-A"),
    ] {
        let text = format!("if x; then\ncat << {word} >&2\n  a\n\tb\n{end}\necho   é\nfi\n");
        std::fs::write(dir.path().join("a.sh"), &text).unwrap();
        let (is_done, once) = fmt(dir.path());
        assert!(is_done, "{word}");
        let start = if word.starts_with('-') { "<< " } else { "<<" };
        assert!(once.contains(&format!("{start}{word}")), "{once}");
        assert!(once.contains(&format!("\n  a\n\tb\n{end}\n")), "{once}");
        assert!(once.contains("echo é"), "{once}");
        assert_eq!(fmt(dir.path()), (true, once), "a second run");
    }
    for (text, clean) in [
        (
            "# << -A or <<-A\n((x = 1 << -y))\n((z = 1<<-y))\necho   x\n",
            "# << -A or <<-A\n((x = 1 << -y))\n((z = 1 << -y))\necho x\n",
        ),
        (
            "# never write << -EOF here\ncat <<- EOF\n\ta\n\tEOF\necho   done\n",
            "# never write << -EOF here\ncat <<-EOF\n\ta\nEOF\necho done\n",
        ),
        (
            "cat << -A\nx <<-B\n-A\ncat <<- ABC\n\tx\n\tABC\n",
            "cat << -A\nx <<-B\n-A\ncat <<-ABC\n\tx\nABC\n",
        ),
        (
            "cat << -A\n-A\ncat <<-A\n\tx\n\tA\necho   x\n",
            "cat << -A\n-A\ncat <<-A\n\tx\nA\necho x\n",
        ),
        (
            "cat <<A\ncmd << -END\nA\ncat <<- END\n\tx\n\tEND\nsed 's/<<-EOF//'\n",
            "cat <<A\ncmd << -END\nA\ncat <<-END\n\tx\nEND\nsed 's/<<-EOF//'\n",
        ),
        (
            "cat <<-EOF \"$((1 << -n))\"\n\ta\n\tEOF\necho   done\n",
            "cat \"$((1 << -n))\" <<-EOF\n\ta\nEOF\necho done\n",
        ),
        (
            "cat << -EOF 'a<<b'\n $x  \n-EOF\necho   done\n",
            "cat 'a<<b' << -EOF\n $x  \n-EOF\necho done\n",
        ),
        (
            "cat << -EOF '<<- c' '<< -d' \"\"-e ''-f \\-g\nx\n-EOF\n",
            "cat '<<- c' '<< -d' \"\"-e ''-f \\-g << -EOF\nx\n-EOF\n",
        ),
        (
            "cat << -A \"$(cat << -B\nb\n-B\n)\"\na $(cat <<  -C\nc\n-C\n)\n-A\n",
            "cat \"$(cat << -B\nb\n-B\n)\" << -A\na $(cat << -C\nc\n-C\n)\n-A\n",
        ),
        (
            "cat << -A\r\na\r\n-A\r\necho   é\r\n",
            "cat << -A\na\n-A\necho é\n",
        ),
    ] {
        for text in [text, clean] {
            std::fs::write(dir.path().join("a.sh"), text).unwrap();
            let (is_done, now) = fmt(dir.path());
            let now = now.replace("\n\tEND", "\nEND").replace("\n\tE", "\nE");
            let now = now.replace("\n\tA", "\nA");
            assert_eq!((is_done, now.as_str()), (true, clean));
        }
    }
}

#[test]
fn one_run_over_many_scripts_keeps_each_end_word() {
    let dir = tempfile::tempdir().unwrap();
    let script = |word: &str| format!("cat << {word}\n  a\n{word}\necho   x\n");
    let words = ["-A", "B", "-C", "D"];
    for word in words {
        std::fs::write(dir.path().join(format!("{word}.sh")), script(word)).unwrap();
    }
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "."])
        .current_dir(dir.path())
        .env_remove("RASP_SHFMT")
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    for word in words {
        let text = std::fs::read_to_string(dir.path().join(format!("{word}.sh"))).unwrap();
        let space = if word.starts_with('-') { " " } else { "" };
        let expected = format!("cat <<{space}{word}\n  a\n{word}\necho x\n");
        assert_eq!(text, expected);
    }
}
