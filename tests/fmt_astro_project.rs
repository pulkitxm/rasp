#![cfg(feature = "js")]

use std::path::Path;
use std::process::Command;

const PAGE: &str = "<p>Total:<span class=\"price price--large price--discount\" data-currency=\"EUR\">{price}</span>.</p>\n";

const HTML: &str = "<p>
  Total:<span class=\"price price--large price--discount\" data-currency=\"EUR\"
    >{price}</span
  >.
</p>
";

const JSX: &str = "<p>
  Total:
  <span class=\"price price--large price--discount\" data-currency=\"EUR\">
    {price}
  </span>
  .
</p>
";

const OLD: (&str, &str) = (
    "package.json",
    "{ \"dependencies\": { \"astro\": \"^5.0.0\" } }\n",
);

const NEW: (&str, &str) = (
    "package.json",
    "{ \"dependencies\": { \"astro\": \"^7.0.0\" } }\n",
);

fn write(root: &Path, name: &str, text: &str) {
    let path = root.join(name);
    std::fs::create_dir_all(path.parent().unwrap_or(root))
        .unwrap_or_else(|error| panic!("{error}"));
    std::fs::write(path, text).unwrap_or_else(|error| panic!("{error}"));
}

fn formatted(files: &[(&str, &str)]) -> String {
    formatted_page(PAGE, files)
}

fn formatted_page(source: &str, files: &[(&str, &str)]) -> String {
    let project = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let page = "site/src/pages/my page.astro";
    write(project.path(), page, source);
    for (name, text) in files {
        write(project.path(), name, text);
    }
    let run = || {
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["fmt", page])
            .env("NO_COLOR", "1")
            .current_dir(project.path())
            .output()
            .unwrap_or_else(|error| panic!("{error}"));
        assert!(output.status.success(), "{files:?}");
        assert_eq!(String::from_utf8_lossy(&output.stderr), "", "{files:?}");
        std::fs::read_to_string(project.path().join(page)).unwrap_or_else(|error| panic!("{error}"))
    };
    let first = run();
    assert_eq!(run(), first, "second run");
    first
}

#[test]
fn compress_html_of_the_astro_config_comes_first() {
    let config = |value: &str| format!("export default {{\n  compressHTML: {value},\n}};\n");
    assert_eq!(
        formatted(&[NEW, ("site/astro.config.mjs", &config("true"))]),
        HTML
    );
    assert_eq!(
        formatted(&[NEW, ("site/astro.config.ts", &config("false"))]),
        HTML
    );
    assert_eq!(
        formatted(&[OLD, ("site/astro.config.mjs", &config("'jsx'"))]),
        JSX
    );
    assert_eq!(
        formatted(&[OLD, ("site/astro.config.mjs", "export default {};\n")]),
        HTML
    );
}

#[test]
fn the_option_of_the_formatter_comes_before_the_project() {
    assert_eq!(
        formatted(&[OLD, ("rasp.toml", "[fmt]\nastro_compress_html = \"jsx\"\n")]),
        JSX
    );
    assert_eq!(
        formatted(&[OLD, (".prettierrc", "{ \"astroCompressHTML\": \"jsx\" }\n")]),
        JSX
    );
    assert_eq!(
        formatted(&[NEW, (".prettierrc", "{ \"astroCompressHTML\": true }\n")]),
        HTML
    );
    assert_eq!(
        formatted(&[NEW, (".prettierrc", "{ \"astroCompressHTML\": false }\n")]),
        HTML
    );
}

#[test]
fn a_workspace_catalog_gives_the_astro_version() {
    let files = [
        (
            "pnpm-workspace.yaml",
            "packages:\n  - site\ncatalog:\n  astro: ^5.0.0\n",
        ),
        (
            "site/package.json",
            "{ \"dependencies\": { \"astro\": \"catalog:\" } }\n",
        ),
        (
            "other/package.json",
            "{ \"dependencies\": { \"astro\": \"^7.0.0\" } }\n",
        ),
    ];
    let page = "<p>{a && (<b>1</b> <i>2</i>)}</p>\n";
    let project = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    for (path, text) in files {
        write(project.path(), path, text);
    }
    write(project.path(), "site/a.astro", page);
    write(project.path(), "other/a.astro", page);
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("fmt")
        .current_dir(project.path())
        .output()
        .unwrap_or_else(|error| panic!("{error}"));
    assert!(output.status.success());
    let read = |path: &str| {
        std::fs::read_to_string(project.path().join(path)).unwrap_or_else(|error| panic!("{error}"))
    };
    assert_ne!(read("site/a.astro"), read("other/a.astro"));
    assert!(read("site/a.astro").contains("(<b>1</b> <i>2</i>)"));
}

#[test]
fn a_named_catalog_gives_its_own_version() {
    let site = |range: &str| format!("{{ \"dependencies\": {{ \"astro\": \"{range}\" }} }}\n");
    let workspace = "packages: [site]\ncatalog:\n  astro: ^5.0.0\ncatalogs:\n  new:\n    astro: ^7.0.0\n  old:\n    astro: ^6.0.0\n";
    for (range, expected) in [
        ("catalog:", HTML),
        ("catalog:new", JSX),
        ("catalog:old", HTML),
        ("catalog:other", JSX),
    ] {
        assert_eq!(
            formatted(&[
                ("site/package.json", &site(range)),
                ("pnpm-workspace.yaml", workspace),
            ]),
            expected,
            "{range}"
        );
    }
    assert_eq!(
        formatted(&[("site/package.json", &site("latest")), OLD]),
        JSX
    );
}

#[test]
fn a_catalog_beside_a_pnpm_workspace_without_one_is_found() {
    assert_eq!(
        formatted(&[
            (
                "site/package.json",
                "{ \"dependencies\": { \"astro\": \"catalog:\" } }\n",
            ),
            (
                "package.json",
                "\u{feff}{ \"catalog\": { \"astro\": \"^5.0.0\" } }\n",
            ),
            ("pnpm-workspace.yaml", "packages: [site]\n"),
        ]),
        HTML
    );
}

#[test]
fn deep_fragments_and_long_words_take_no_time() {
    let deep = format!("{}y{}\n", "{a && <>x ".repeat(60), "</>}".repeat(60));
    let wide = format!("<>{}</>\n", "\"\"".repeat(60_000));
    for page in [deep, wide] {
        let started = std::time::Instant::now();
        assert!(formatted_page(&page, &[OLD]).len() * 2 >= page.len());
        assert!(started.elapsed().as_secs() < 30);
    }
}
