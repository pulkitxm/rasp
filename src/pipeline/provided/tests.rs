use super::{Setup, commands_in, is_around_a_word, programs_named_in, stem};

fn setup(name: &str, text: &str) -> Setup {
    Setup {
        texts: vec![(name.to_owned(), text.to_owned())],
        ..Setup::default()
    }
}

#[test]
fn the_program_that_a_command_starts_is_known() {
    for (run, wanted) in [
        ("teapot --brew", vec!["teapot"]),
        ("A=1 sudo -n teapot brew", vec!["teapot"]),
        ("timeout 60 sh -c \"teapot brew\"", vec!["teapot"]),
        (
            "command -v kettle && teapot | tee log",
            vec!["kettle", "teapot", "tee"],
        ),
        ("if kettle; then teapot; fi", vec!["fi", "kettle", "teapot"]),
        ("echo $(teapot a)", vec!["echo", "teapot"]),
        ("npm run ci", vec!["npm"]),
        ("npx playwright test", vec!["npx"]),
        ("uv run teapot a", vec!["teapot"]),
        ("cargo nextest run", vec!["cargo", "cargo-nextest"]),
        ("teapot.exe brew", vec!["teapot.exe"]),
        ("./teapot brew", vec![]),
    ] {
        let found: Vec<String> = commands_in(run).into_iter().collect();
        assert_eq!(found, wanted, "{run}");
    }
}

#[test]
fn a_setup_task_names_a_program_as_a_whole_word_outside_of_comments() {
    let names = |text: &str, name: &str| setup("install.sh", text).names(name);
    assert!(names("cp a \"$BIN/teapot\"", "teapot"));
    assert!(names("curl -o teapot.exe https://example.com", "teapot"));
    assert!(names("curl -o teapot https://example.com", "teapot.exe"));
    assert!(names("curl -o C:\\tea\\teapot.cmd", "teapot.exe"));
    assert!(!names("cp a teapots", "teapot"));
    assert!(!names("cp a big-teapot", "teapot"));
    assert!(!names("# brings no teapot", "teapot"));
}

#[test]
fn the_forms_of_a_name_on_windows_are_one_program() {
    for name in [
        "ffmpeg.exe",
        "ffmpeg.EXE",
        "ffmpeg.cmd",
        "ffmpeg.bat",
        "ffmpeg.ps1",
    ] {
        assert_eq!(stem(name), "ffmpeg");
    }
    for name in ["ffmpeg", "python3.12", "a.b"] {
        assert_eq!(stem(name), name);
    }
    for line in [
        "winget install ffmpeg",
        "Copy-Item C:\\shelf\\ffmpeg.exe C:\\bin\\",
        "copy shelf\\ffmpeg.cmd bin",
    ] {
        for file in ["install.ps1", "install.cmd"] {
            let found = programs_named_in(file, line);
            assert!(found.contains("ffmpeg"), "{file}: {line}");
        }
    }
}

#[test]
fn a_list_of_programs_names_them_and_a_browser_of_a_package_is_none() {
    let found = |name: &str, text: &str| -> Vec<&str> {
        programs_named_in(name, text).into_iter().collect()
    };
    assert_eq!(found("Brewfile", "brew \"ffmpeg\"\n"), ["ffmpeg"]);
    assert_eq!(found("mise.toml", "[tools]\nffmpeg = \"7\"\n"), ["ffmpeg"]);
    assert_eq!(found("apt.txt", "ffmpeg\njq\n"), ["ffmpeg", "jq"]);
    let text = "npx playwright install chromium\n";
    assert_eq!(found("", text), ["npx"]);
    let text = "npx playwright install\napt-get install -y chromium\n";
    assert_eq!(found("", text), ["chromium", "npx"]);
}

#[test]
fn a_word_ends_where_a_shell_ends_it() {
    let words = |text: &str| -> Vec<String> {
        text.split(is_around_a_word)
            .filter(|word| !word.is_empty())
            .map(str::to_owned)
            .collect()
    };
    assert_eq!(words("sh \"$DIR/a.sh\";b"), ["sh", "DIR/a.sh", "b"]);
}
