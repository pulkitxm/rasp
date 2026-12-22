#![cfg(feature = "js")]

use std::path::Path;
use std::process::Command;

const PAGE: &str = "<p>Total:<span class=\"price price--large price--discount\" data-currency=\"EUR\">{price}</span>.</p>\n";
const HTML: &str = "<p>
  Total:<span class=\"price price--large price--discount\" data-currency=\"EUR\">{
    price
  }</span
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

fn write(root: &Path, name: &str, text: &str) {
    let path = root.join(name);
    std::fs::create_dir_all(path.parent().unwrap_or(root))
        .unwrap_or_else(|error| panic!("{error}"));
    std::fs::write(path, text).unwrap_or_else(|error| panic!("{error}"));
}

fn formatted(files: &[(&str, &str)]) -> String {
    let project = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let page = "site/src/pages/my page.astro";
    write(project.path(), page, PAGE);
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
fn the_astro_version_of_the_project_decides_which_white_space_counts() {
    let manifest =
        |range: &str| format!("{{ \"devDependencies\": {{ \"astro\": \"{range}\" }} }}\n");
    for (range, expected) in [
        ("^4.16.0", HTML),
        ("6.1.0", HTML),
        ("^5.0.0 || ^6.0.0 || ^7.0.0", HTML),
        ("^7.5.3", JSX),
        ("latest", JSX),
    ] {
        assert_eq!(
            formatted(&[("package.json", &manifest(range))]),
            expected,
            "{range}"
        );
    }
    assert_eq!(formatted(&[]), JSX);
    assert_eq!(
        formatted(&[
            ("package.json", &manifest("^5.0.0")),
            ("site/package.json", &manifest("^7.0.0")),
        ]),
        JSX,
        "the nearest project"
    );
}

#[test]
fn compress_html_of_the_astro_config_comes_first() {
    let old = (
        "package.json",
        "{ \"dependencies\": { \"astro\": \"^5.0.0\" } }\n",
    );
    let new = (
        "package.json",
        "{ \"dependencies\": { \"astro\": \"^7.0.0\" } }\n",
    );
    let config = |value: &str| format!("export default {{\n  compressHTML: {value},\n}};\n");
    assert_eq!(
        formatted(&[new, ("site/astro.config.mjs", &config("true"))]),
        HTML
    );
    assert_eq!(
        formatted(&[new, ("site/astro.config.ts", &config("false"))]),
        HTML
    );
    assert_eq!(
        formatted(&[old, ("site/astro.config.mjs", &config("'jsx'"))]),
        JSX
    );
    assert_eq!(
        formatted(&[old, ("site/astro.config.mjs", "export default {};\n")]),
        HTML
    );
}

#[test]
fn the_option_of_the_formatter_comes_before_the_project() {
    let old = (
        "package.json",
        "{ \"dependencies\": { \"astro\": \"^5.0.0\" } }\n",
    );
    let new = (
        "package.json",
        "{ \"dependencies\": { \"astro\": \"^7.0.0\" } }\n",
    );
    assert_eq!(
        formatted(&[old, ("rasp.toml", "[fmt]\nastro_compress_html = \"jsx\"\n")]),
        JSX
    );
    assert_eq!(
        formatted(&[old, (".prettierrc", "{ \"astroCompressHTML\": \"jsx\" }\n")]),
        JSX
    );
    assert_eq!(
        formatted(&[new, (".prettierrc", "{ \"astroCompressHTML\": true }\n")]),
        HTML
    );
    assert_eq!(
        formatted(&[new, (".prettierrc", "{ \"astroCompressHTML\": false }\n")]),
        HTML
    );
}
