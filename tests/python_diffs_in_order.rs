use std::path::Path;
use std::process::Command;

const FILES: usize = 700;

fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    for file in 0..FILES {
        let text = match file {
            17 => "def broken(:\n".to_owned(),
            18 => "x=1\r\ny = 'é'\r\n".to_owned(),
            19 => "\u{feff}x=1".to_owned(),
            _ => format!("import os\nx{file}=[ {file} ]\ny = {file}\n"),
        };
        std::fs::write(dir.path().join(name(file)), text).unwrap();
    }
    dir
}

fn name(file: usize) -> String {
    format!("f{file:04}.py")
}

fn rasp(root: &Path, threads: &str, args: &[&str]) -> (Option<i32>, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(root)
        .env("NO_COLOR", "1")
        .env("RASP_NO_CACHE", "1")
        .env("RAYON_NUM_THREADS", threads)
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    let lines = stdout.lines().filter(|line| !line.starts_with("Scanned "));
    (output.status.code(), lines.collect::<Vec<_>>().join("\n"))
}

#[test]
fn every_diff_is_printed_once_and_in_order_on_any_number_of_threads() {
    let dir = project();
    for (args, expected, count, mark) in [
        (&["fmt", "--check"][..], 2, FILES, "--> "),
        (&["fmt", "--diff"][..], 2, FILES - 1, "--- "),
        (
            &["lint", "--output-format", "full"][..],
            1,
            FILES - 2,
            "--> ",
        ),
    ] {
        let (code, one) = rasp(dir.path(), "1", args);
        let (_, many) = rasp(dir.path(), "7", args);
        assert_eq!(code, Some(expected), "{args:?}");
        assert!(one == many, "{args:?}");
        let named = |text: &str| -> Vec<String> {
            let files = text.lines().filter_map(|line| line.split_once(mark));
            files
                .map(|(_, rest)| rest.split(['.', '\t']).next().unwrap().to_owned())
                .collect()
        };
        let mut files = named(&many);
        assert!(files.is_sorted(), "{args:?}: {files:?}");
        files.dedup();
        assert_eq!(files.len(), count, "{args:?}");
    }
}
