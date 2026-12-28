#![cfg(feature = "js")]

use std::path::Path;
use std::process::Command;

const PAGES: [(&str, &str); 7] = [
    (
        "svelte",
        "<script>\n  let a = \"日本\"\n</script>\n\n{#if a}<p>é {a}</p>{/if}\n<style>\n  p{color:red}\n</style>",
    ),
    (
        "vue",
        "<template><p :a=\"b\">é 日本</p></template>\n<script>\nlet a = \"ü\"\n</script>",
    ),
    ("astro", "---\nlet a = \"日本\"\n---\n<p>é {a}</p>"),
    ("html", "<p>é   <b>日本</b></p>\n<pre>\n a\n  b</pre>"),
    ("css", "a{b:\"é 日本\";c:d}\n/* ü */"),
    ("scss", "$a:\"é\";a{b:$a;// ü\n&:hover{c:d}}"),
    ("less", "@a:\"é\";a{b:@a;// ü\n&:hover{c:d}}"),
];

fn run(folder: &Path) {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "."])
        .env("NO_COLOR", "1")
        .current_dir(folder)
        .output()
        .unwrap_or_else(|error| panic!("{error}"));
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn line_ends_a_byte_order_mark_and_the_last_line_break_do_not_change_the_layout() {
    let project = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let folder = project.path().join("a folder/with spaces");
    std::fs::create_dir_all(&folder).unwrap_or_else(|error| panic!("{error}"));
    for (kind, page) in PAGES {
        for (name, text) in [
            ("plain", format!("{page}\n")),
            ("no last line break", page.to_owned()),
            ("windows", format!("{page}\n").replace('\n', "\r\n")),
            ("mark", format!("\u{feff}{page}\n")),
            ("empty", String::new()),
        ] {
            std::fs::write(folder.join(format!("{name}.{kind}")), text)
                .unwrap_or_else(|error| panic!("{error}"));
        }
    }
    let read = |name: &str, kind: &str| {
        std::fs::read_to_string(folder.join(format!("{name}.{kind}")))
            .unwrap_or_else(|error| panic!("{error}"))
    };
    for _ in 0..2 {
        run(project.path());
        for (kind, page) in PAGES {
            let plain = read("plain", kind);
            assert_ne!(plain, format!("{page}\n"));
            for name in ["no last line break", "windows", "mark"] {
                let text = read(name, kind).replace("\r\n", "\n");
                assert_eq!(text.trim_start_matches('\u{feff}'), plain, "{name}.{kind}");
            }
            assert_eq!(read("empty", kind), "", "{kind}");
        }
    }
}

#[cfg(unix)]
#[test]
fn a_page_behind_a_link_stays_a_link() {
    let project = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let page = project.path().join("page.svelte");
    let link = project.path().join("link.svelte");
    std::fs::write(&page, "<p   class='a'>b</p>\n").unwrap_or_else(|error| panic!("{error}"));
    std::os::unix::fs::symlink("page.svelte", &link).unwrap_or_else(|error| panic!("{error}"));
    run(project.path());
    assert!(link.is_symlink());
    assert_eq!(
        std::fs::read_to_string(&page).unwrap_or_else(|error| panic!("{error}")),
        "<p class=\"a\">b</p>\n"
    );
}
