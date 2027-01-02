use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::Value;

#[cfg(unix)]
#[path = "support/signals.rs"]
mod signals;

#[path = "support/work.rs"]
mod work;

fn command(dir: &Path, args: &[&str], env: &[(&str, &Path)]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
    _ = command
        .args(["audit", "web"])
        .args(args)
        .current_dir(dir)
        .env_remove("GITHUB_ACTIONS")
        .env_remove("GITHUB_STEP_SUMMARY")
        .env("NO_COLOR", "1");
    for (key, value) in env {
        _ = command.env(key, value);
    }
    command
}

fn rasp(dir: &Path, args: &[&str], env: &[(&str, &Path)]) -> Output {
    command(dir, args, env).output().unwrap()
}

fn write(root: &Path, path: &str, text: impl AsRef<[u8]>) {
    let full = root.join(path);
    std::fs::create_dir_all(full.parent().unwrap()).unwrap();
    std::fs::write(full, text).unwrap();
}

fn read(root: &Path, path: &str) -> String {
    std::fs::read_to_string(root.join(path)).unwrap()
}

fn said(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn git(root: &Path, args: &[&str]) {
    let output = Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args(args)
        .current_dir(root)
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", said(&output));
}

fn png(width: u32, height: u32) -> Vec<u8> {
    picture(
        width,
        height,
        |column, row| {
            if (column ^ row) & 8 == 0 { 0 } else { 255 }
        },
    )
}

fn picture(width: u32, height: u32, color: impl Fn(u32, u32) -> u8) -> Vec<u8> {
    packed((width, height), flate2::Compression::fast(), &[], color)
}

fn heavy(extra: &[(&[u8; 4], &[u8])]) -> Vec<u8> {
    packed(
        (640, 640),
        flate2::Compression::none(),
        extra,
        |column, row| u8::try_from((((column * row) >> 6) + row) % 256).unwrap(),
    )
}

fn packed(
    (width, height): (u32, u32),
    level: flate2::Compression,
    extra: &[(&[u8; 4], &[u8])],
    color: impl Fn(u32, u32) -> u8,
) -> Vec<u8> {
    let mut pixels = flate2::write::ZlibEncoder::new(Vec::new(), level);
    for row in 0..height {
        let mut line = vec![0];
        line.extend((0..width).map(|column| color(column, row)));
        pixels.write_all(&line).unwrap();
    }
    let mut header = width.to_be_bytes().to_vec();
    header.extend(height.to_be_bytes());
    let has_palette = extra.iter().any(|(kind, _)| *kind == b"PLTE");
    header.extend([8, if has_palette { 3 } else { 0 }, 0, 0, 0]);
    let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut chunks = vec![(b"IHDR", header)];
    chunks.extend(extra.iter().map(|(kind, data)| (*kind, data.to_vec())));
    chunks.push((b"IDAT", pixels.finish().unwrap()));
    chunks.push((b"IEND", Vec::new()));
    for (kind, data) in chunks {
        let mut check = flate2::Crc::new();
        check.update(kind);
        check.update(&data);
        bytes.extend(u32::try_from(data.len()).unwrap().to_be_bytes());
        bytes.extend(kind);
        bytes.extend(data);
        bytes.extend(check.sum().to_be_bytes());
    }
    bytes
}

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (path, text) in files {
        write(dir.path(), path, text);
    }
    git(dir.path(), &["init", "-q"]);
    dir
}

fn track(root: &Path) {
    git(root, &["add", "-A"]);
}

fn report(output: &Output) -> Value {
    serde_json::from_slice(&output.stdout)
        .unwrap_or_else(|error| panic!("{error}: {}", said(output)))
}

fn left(output: &Output, rule: &str) -> String {
    report(output)["fixes"]["left"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|left| left["rule"] == rule)
        .map(|left| left["reason"].as_str().unwrap().to_owned())
        .collect::<Vec<_>>()
        .join("; ")
}

fn count(output: &Output, state: &str) -> usize {
    report(output)["fixes"]["repairs"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|repair| repair["state"] == state)
        .count()
}

const BROKEN: &str = r#"<html>
<head>
  <title>Garden notes</title>
  <meta property="og:locale" content="en_US">
  <link rel="canonical" href="https://garden.example/">
</head>
<body>
  <nav role="navigation"><a href="http://garden.example/plants">Plants</a></nav>
  <p id="note">One</p>
  <p id="note">Two</p>
  <img src="rose.png" alt="A rose">
  <img src="line.png" role="presentation" width="4" height="4">
  <button>Water</button>
  <input aria-labeledby="x" title="q">
  <a href="https://other.example/" target="_blank" rel="nofollow">Other</a>
</body>
</html>
"#;

const REPAIRED: &str = r#"<html lang="en-US">
<head>
  <meta charset="utf-8">
  <title>Garden notes</title>
  <meta property="og:locale" content="en_US">
  <link rel="canonical" href="https://garden.example/">
</head>
<body>
  <nav role="navigation"><a href="http://garden.example/plants">Plants</a></nav>
  <p id="note">One</p>
  <p id="note">Two</p>
  <img src="rose.png" alt="A rose" width="320" height="240">
  <img src="line.png" role="presentation" width="4" height="4">
  <button>Water</button>
  <input aria-labelledby="x" title="q">
  <a href="https://other.example/" target="_blank" rel="nofollow noopener">Other</a>
</body>
</html>
"#;

fn garden() -> tempfile::TempDir {
    let dir = project(&[("site/index.html", BROKEN)]);
    write(dir.path(), "site/rose.png", png(320, 240));
    write(dir.path(), "site/line.png", png(4, 4));
    dir
}

#[test]
fn a_plain_folder_is_fixed_in_place_and_only_once() {
    let dir = garden();
    track(dir.path());
    let first = rasp(dir.path(), &["site", "--static-only", "--fix"], &[]);
    assert_eq!(
        read(dir.path(), "site/index.html"),
        REPAIRED,
        "{}",
        said(&first)
    );
    assert!(
        said(&first).contains("5 fixes made and checked"),
        "{}",
        said(&first)
    );
    let second = rasp(dir.path(), &["site", "--static-only", "--fix"], &[]);
    assert_eq!(read(dir.path(), "site/index.html"), REPAIRED, "again");
    assert!(
        said(&second).contains("0 fixes made and checked"),
        "{}",
        said(&second)
    );
}

#[test]
fn windows_line_ends_stay() {
    let dir = project(&[]);
    write(
        dir.path(),
        "site/index.html",
        "<!doctype html>\r\n<html lang=\"en\">\r\n<head>\r\n  <title>x</title>\r\n</head>\r\n<body></body>\r\n</html>\r\n",
    );
    track(dir.path());
    drop(rasp(
        dir.path(),
        &["site", "--static-only", "--fix", "--unsafe"],
        &[],
    ));
    assert_eq!(
        read(dir.path(), "site/index.html"),
        "<!doctype html>\r\n<html lang=\"en\">\r\n<head>\r\n  <meta charset=\"utf-8\">\r\n  <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\r\n  <title>x</title>\r\n</head>\r\n<body></body>\r\n</html>\r\n"
    );
}

#[test]
fn a_diff_writes_nothing() {
    let dir = garden();
    track(dir.path());
    let output = rasp(
        dir.path(),
        &["site", "--static-only", "--fix", "--dry-run"],
        &[],
    );
    assert_eq!(read(dir.path(), "site/index.html"), BROKEN, "untouched");
    let text = said(&output);
    assert!(text.contains("+  <meta charset=\"utf-8\">"), "{text}");
    assert!(text.contains("+<html lang=\"en-US\">"), "{text}");
    assert!(text.contains("5 fixes to make"), "{text}");
}

#[test]
fn a_folder_that_git_does_not_track_is_left_alone() {
    let dir = garden();
    let output = rasp(
        dir.path(),
        &["site", "--static-only", "--fix", "--output-format", "json"],
        &[],
    );
    assert_eq!(read(dir.path(), "site/index.html"), BROKEN, "untouched");
    let reason = left(&output, "image-dimensions");
    assert!(reason.contains("not in git"), "{reason}");
}

#[test]
fn an_ignored_folder_is_left_alone() {
    let dir = garden();
    write(dir.path(), ".gitignore", "site/\n");
    track(dir.path());
    drop(rasp(dir.path(), &["site", "--static-only", "--fix"], &[]));
    assert_eq!(read(dir.path(), "site/index.html"), BROKEN, "untouched");
}

#[test]
fn css_that_sizes_an_image_is_respected() {
    let page = |style: &str, image: &str| {
        format!(
            "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width\">\n<title>x</title>\n<style>{style}</style>\n</head>\n<body>{image}</body>\n</html>\n"
        )
    };
    let plain = "<img src=\"a.png\" alt=\"\">";
    let both = "<img src=\"a.png\" alt=\"\" width=\"300\" height=\"200\">";
    for (style, before, after) in [
        ("img{max-width:100%;height:auto}", plain, both),
        ("img{max-width:100%}", plain, plain),
        ("img{height:40px}", plain, plain),
        ("img{width:50%;height:auto}", plain, both),
        ("img[width]{border:1px solid}", plain, plain),
        ("p{color:red}", plain, both),
        (
            "",
            "<img src=\"a.png\" alt=\"\" width=\"150\">",
            "<img src=\"a.png\" alt=\"\" width=\"150\" height=\"100\">",
        ),
        (
            "",
            "<img src=\"a.png\" alt=\"\" data-src=\"b.png\">",
            "<img src=\"a.png\" alt=\"\" data-src=\"b.png\">",
        ),
    ] {
        let dir = project(&[("site/index.html", &page(style, before))]);
        write(dir.path(), "site/a.png", png(300, 200));
        track(dir.path());
        let output = rasp(dir.path(), &["site", "--static-only", "--fix"], &[]);
        assert_eq!(
            read(dir.path(), "site/index.html"),
            page(style, after),
            "{style}: {}",
            said(&output)
        );
    }
}

#[test]
fn unsafe_fixes_wait_for_unsafe() {
    let page = "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, user-scalable=no\">\n<title>x</title>\n<link rel=\"stylesheet\" href=\"a.css\">\n<script src=\"a.js\"></script>\n</head>\n<body><p>x</p></body>\n</html>\n";
    let css = "@font-face {\n  font-family: Text;\n  src: url(text.woff2);\n}\n";
    let dir = project(&[
        ("site/index.html", page),
        ("site/a.css", css),
        ("site/a.js", "window.ready = 1;"),
    ]);
    track(dir.path());
    let safe = rasp(dir.path(), &["site", "--static-only", "--fix"], &[]);
    assert_eq!(read(dir.path(), "site/index.html"), page, "{}", said(&safe));
    assert_eq!(
        read(dir.path(), "site/a.css"),
        css.replace("{\n", "{\n  font-display: swap;\n"),
        "a font is safe"
    );
    let more = rasp(
        dir.path(),
        &["site", "--static-only", "--fix", "--unsafe"],
        &[],
    );
    assert_eq!(
        read(dir.path(), "site/index.html"),
        page.replace(", user-scalable=no", "")
            .replace("src=\"a.js\"", "src=\"a.js\" defer"),
        "{}",
        said(&more)
    );
    let alone = rasp(dir.path(), &["site", "--static-only", "--unsafe"], &[]);
    assert_eq!(alone.status.code(), Some(2), "{}", said(&alone));
}

fn whole(head: &str, body: &str) -> String {
    format!(
        "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width\">\n<title>x</title>\n{head}</head>\n<body>\n{body}\n</body>\n</html>\n"
    )
}

#[test]
fn what_the_page_depends_on_stays() {
    let image = "<img id=\"big\" src=\"a.png\" alt=\"x\">";
    for (head, body) in [
        ("", "<p><a id=\"intro\">Intro\n<p>First\n<p>Second</a>"),
        (
            "",
            "<table><form action=\"/go\"><tr><td><button>Go</button></td></tr></form></table>",
        ),
        ("", "<div role=\"tabs\">x</div><div role=\"slide\">x</div>"),
        ("", "<nav role=\"navigation\" role=\"banner\">x</nav>"),
        (
            "<style>@media (max-width:300px){img{width:100%}}</style>\n",
            image,
        ),
        ("<style>img{max-inline-size:100%}</style>\n", image),
        ("<style>img{aspect-ratio:1}</style>\n", image),
        (
            "<style>*{box-sizing:border-box}img{padding:4px}</style>\n",
            image,
        ),
        ("<style>body{display:var(--d)}</style>\n", image),
        ("<style>img{image-orientation:none}</style>\n", image),
        (
            "<link rel=\"stylesheet\" href=\"wide.css\" media=\"print\" onload=\"this.media='all'\">\n",
            image,
        ),
        (
            "<link rel=\"preload\" as=\"style\" href=\"wide.css\" onload=\"this.rel='stylesheet'\">\n",
            image,
        ),
        (
            "<link rel=\"stylesheet\" href=\"wide.css\" media=\"(max-width:900px)\">\n",
            image,
        ),
        ("<script>big.src = next()</script>\n", image),
        (
            "",
            "<img src=\"a.png\" alt=\"x\" onclick=\"this.closest('img').src='b.png'\">",
        ),
        (
            "<script>const s = document.createElement('style'); s.textContent = css</script>\n",
            image,
        ),
        (
            "<script>document.styleSheets[0].insertRule(rule)</script>\n",
            image,
        ),
        ("<script>big.style.width = '50%'</script>\n", image),
        ("<script>big.width = innerWidth / 2</script>\n", image),
        ("<script>$('#big').css('height', 40)</script>\n", image),
        ("", "<img src=\"styled.svg\" alt=\"x\">"),
        (
            "<meta http-equiv=\"Content-Security-Policy\" content=\"style-src 'sha256-x'\">\n<style>@font-face{font-family:A;src:url(a.woff2)}</style>\n",
            "x",
        ),
        (
            "<link rel=\"stylesheet\" href=\"font.css\" integrity=\"sha384-x\">\n",
            "x",
        ),
        (
            "<meta name=\"generator\" content=\"Hugo 0.120.4\">\n",
            "<a href=\"https://x.example/\" target=\"_blank\">x</a>",
        ),
        (
            "",
            "<a href=\"https://x.example/\" target=\"_blank\">x</a><footer><p>Generated using TypeDoc</p></footer>",
        ),
    ] {
        let page = whole(head, body);
        let drawing = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"6\" height=\"4\"><style>svg{}</style></svg>",
            "{width:10px}"
        );
        let dir = project(&[
            ("site/index.html", &page),
            ("site/wide.css", "img{max-width:100%}"),
            ("site/font.css", FACE),
            ("site/styled.svg", &drawing),
        ]);
        write(dir.path(), "site/a.png", png(300, 200));
        track(dir.path());
        let output = rasp(dir.path(), &["site", "--static-only", "--fix"], &[]);
        assert_eq!(
            read(dir.path(), "site/index.html"),
            page,
            "{}",
            said(&output)
        );
        assert_eq!(read(dir.path(), "site/font.css"), FACE, "a pinned file");
    }
}

const FACE: &str = "@font-face{font-family:A;src:url(a.woff2)}\n";

#[test]
fn words_stay_apart_and_hidden_ones_stay_out() {
    let page = whole(
        "",
        "<h1><a href=\"#x\">#</a><svg><title>Logo</title></svg>Fresh <b>br</b>ead<br>every day<span hidden>!</span></h1>\n<figure><img src=\"a.png\" width=\"3\" height=\"2\"><figcaption><p>One fox.</p><p>In snow.</p></figcaption></figure>",
    )
    .replace("<title>x</title>\n", "");
    let dir = project(&[("site/index.html", &page)]);
    write(dir.path(), "site/a.png", png(300, 200));
    track(dir.path());
    drop(rasp(dir.path(), &["site", "--static-only", "--fix"], &[]));
    let fixed = read(dir.path(), "site/index.html");
    for wanted in [
        "<title>Fresh bread every day</title>",
        "alt=\"One fox. In snow.\"",
    ] {
        assert!(fixed.contains(wanted), "{wanted}: {fixed}");
    }
}

#[test]
fn a_viewport_gets_its_width_and_its_zoom_in_one_run() {
    for mark in ['"', '\''] {
        let page = whole("", "x").replace(
            "\"width=device-width\"",
            &format!("{mark}initial-scale=1, maximum-scale=1{mark}"),
        );
        let dir = project(&[("site/index.html", &page)]);
        track(dir.path());
        let args = ["site", "--static-only", "--fix", "--unsafe"];
        drop(rasp(dir.path(), &args, &[]));
        let fixed = read(dir.path(), "site/index.html");
        let wanted = format!("content={mark}width=device-width, initial-scale=1{mark}");
        assert!(fixed.contains(&wanted), "{fixed}");
        drop(rasp(dir.path(), &args, &[]));
        assert_eq!(read(dir.path(), "site/index.html"), fixed, "a second run");
    }
}

#[test]
fn a_viewport_that_is_divided_by_spaces_loses_only_what_blocks_the_zoom() {
    let page = whole("", "x").replace(
        "width=device-width",
        "width=device-width, user-scalable=no initial-scale=1 shrink-to-fit=no",
    );
    let dir = project(&[("site/index.html", &page)]);
    track(dir.path());
    let args = ["site", "--static-only", "--fix", "--unsafe"];
    drop(rasp(dir.path(), &args, &[]));
    let fixed = read(dir.path(), "site/index.html");
    let wanted = "content=\"width=device-width, initial-scale=1, shrink-to-fit=no\"";
    assert!(fixed.contains(wanted), "{fixed}");
}

const GARDEN_LAYOUT: &str = "---\nconst x = 1;\n---\n<html class=\"garden\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width\">\n<title>x</title>\n<meta property=\"og:locale\" content=\"en\">\n</head>\n<body><slot /></body>\n</html>\n";

#[test]
fn a_layout_of_more_than_one_language_gets_none() {
    let page = GARDEN_LAYOUT
        .replace("---\nconst x = 1;\n---\n", "<!doctype html>\n")
        .replace("<slot />", "x");
    let config = |locales: &str| {
        format!("export default {{ i18n: {{ defaultLocale: 'en', locales: [{locales}] }} }}")
    };
    for (locales, site, fixes) in [
        ("'en'", "dist", 1),
        ("'en', 'de'", "dist", 0),
        (
            "{ path: 'e', codes: ['en', 'en-GB'] }, { path: 'd', codes: ['de'] }",
            "dist",
            0,
        ),
        ("'en'", "dist/en", 0),
    ] {
        let config = config(locales);
        let dir = built(
            &[
                ("src/L.astro", GARDEN_LAYOUT),
                ("astro.config.mjs", &config),
            ],
            &page,
        );
        write(dir.path(), "dist/en/index.html", &page);
        let output = proposed(&dir, site);
        assert_eq!(count(&output, "planned"), fixes, "{locales} {site}");
        assert_eq!(
            left(&output, "html-lang").contains("more than one language"),
            fixes == 0,
            "{locales} {site}"
        );
    }
}

#[test]
fn a_language_that_the_page_itself_disputes_is_not_set() {
    let page = whole(
        "<meta property=\"og:locale\" content=\"en_US\">\n",
        "<p>Read me</p>",
    )
    .replace(" lang=\"en\"", "");
    let german = page.replace("<p>", "<div lang=\"de\">Lies mich bitte</div><p>");
    let dir = project(&[
        ("site/en/index.html", &page),
        ("site/de/index.html", &page),
        ("site/mixed.html", &german),
    ]);
    track(dir.path());
    drop(rasp(dir.path(), &["site", "--static-only", "--fix"], &[]));
    assert!(read(dir.path(), "site/en/index.html").contains("<html lang=\"en-US\">"));
    assert_eq!(read(dir.path(), "site/de/index.html"), page, "its folder");
    assert_eq!(read(dir.path(), "site/mixed.html"), german, "its text");
}

#[test]
fn a_file_that_other_packages_use_gets_no_value_of_one_site() {
    let page = GARDEN_LAYOUT
        .replace("---\nconst x = 1;\n---\n", "<!doctype html>\n")
        .replace("<slot />", "<img src=\"/a.png\" alt=\"x\">");
    let layout = GARDEN_LAYOUT.replace("<slot />", "<img src=\"/a.png\" alt=\"x\">");
    let needs = |name: &str| format!(r#"{{"name":"{name}","dependencies":{{"ui":"*"}}}}"#);
    for shared in [false, true] {
        let dir = project(&[
            ("package.json", r#"{"private":true}"#),
            (".gitignore", "dist/\n"),
            ("packages/ui/package.json", r#"{"name":"ui"}"#),
            ("packages/ui/L.astro", &layout),
            ("apps/a/package.json", &needs("a")),
            ("apps/a/astro.config.mjs", "export default {}"),
            ("apps/a/dist/index.html", &page),
        ]);
        write(dir.path(), "apps/a/dist/a.png", png(300, 200));
        if shared {
            write(dir.path(), "apps/b/package.json", needs("b"));
        }
        track(dir.path());
        let output = proposed(&dir, "apps/a/dist");
        assert_eq!(count(&output, "planned"), if shared { 0 } else { 2 });
        for rule in ["html-lang", "image-dimensions"] {
            assert_eq!(
                left(&output, rule).contains("other packages"),
                shared,
                "{rule}"
            );
        }
    }
}

#[cfg(feature = "js")]
#[test]
fn one_fix_that_would_not_read_back_leaves_the_others() {
    let layout = "export default function Layout({ children }) {\n  return (\n    <html lang=\"en\">\n      <head>\n        <meta property=\"og:title\" content=\"Fixed title\" />\n      </head>\n      <body>{children}</body>\n    </html>\n  );\n}\n";
    let page = "<!doctype html><html lang=\"en\"><head><meta property=\"og:title\" content=\"Fixed title\"></head><body>x</body></html>";
    let dir = built(&[("app/layout.jsx", layout)], page);
    let diff = said(&proposed(&dir, "dist"));
    for wanted in ["<title>Fixed title</title>", "charSet=", "viewport"] {
        assert!(diff.contains(wanted), "{wanted}: {diff}");
    }
    assert!(!diff.contains("</title />"), "{diff}");
}

#[test]
fn deep_and_long_scripts_do_not_stop_the_run() {
    let link = "<a href=\"https://x.example/\" target=\"_blank\">Read more</a>";
    let page = whole("", link);
    let nested = format!(
        "export const A = () => {}{link}{};\n",
        "<div>".repeat(3000),
        "</div>".repeat(3000)
    );
    let long = format!("export const b = \"</b>\"{};\n", " + \"x\"".repeat(20_000));
    let chain = format!(
        "let h = \"</b>\"; if (a) b(){};\n",
        "\nelse if (a) b()".repeat(1500)
    );
    let dir = built(
        &[
            ("src/a.jsx", &nested),
            ("src/b.js", &long),
            ("src/c.js", &chain),
            ("vite.config.js", &long),
        ],
        &page,
    );
    let output = proposed(&dir, "dist");
    assert!(output.status.code().is_some_and(|code| code < 2));
    assert!(left(&output, "noopener").contains("src/a.jsx"), "named");
}

#[test]
fn a_page_that_starts_with_something_else_gets_nothing_in_its_head() {
    let page = "<!DOCTYPE html>\n<html lang=\"en\">\n<head><title>x</title></head>\n<body></body>\n</html>\n";
    for start in ["---\nlayout: null\n---\n", "{% load static %}\n", "Hello\n"] {
        let page = format!("{start}{page}");
        let dir = project(&[("site/index.html", &page)]);
        track(dir.path());
        drop(rasp(dir.path(), &["site", "--static-only", "--fix"], &[]));
        assert_eq!(read(dir.path(), "site/index.html"), page, "{start}");
    }
}

#[test]
fn a_charset_is_not_added_when_a_script_has_another_one() {
    let page =
        whole("<script src=\"a.js\"></script>\n", "x").replace("<meta charset=\"utf-8\">\n", "");
    let dir = project(&[("site/index.html", &page)]);
    write(dir.path(), "site/a.js", b"document.title = 'x\xe9'");
    track(dir.path());
    drop(rasp(dir.path(), &["site", "--static-only", "--fix"], &[]));
    assert_eq!(read(dir.path(), "site/index.html"), page);
}

#[test]
fn the_language_of_one_page_is_not_the_language_of_another() {
    let bare = |head: &str, body: &str| whole(head, body).replace(" lang=\"en\"", "");
    let german = bare("", "<main lang=\"de\">Hallo</main>");
    let dir = project(&[
        ("site/index.html", &whole("", "Hello")),
        ("site/index.de.html", &bare("", "Hallo")),
        ("site/french.html", &bare("", "Bonjour")),
        ("site/main.html", &german),
        (
            "site/mixed.html",
            &bare(
                "<meta http-equiv=\"content-language\" content=\"en\">\n<meta property=\"og:locale\" content=\"nl_NL\">\n",
                "x",
            ),
        ),
    ]);
    track(dir.path());
    for _ in 0..2 {
        drop(rasp(dir.path(), &["site", "--static-only", "--fix"], &[]));
    }
    for name in ["index.de", "french", "mixed"] {
        let text = read(dir.path(), &format!("site/{name}.html"));
        assert!(text.contains("<html>"), "{name}: {text}");
    }
    assert_eq!(
        read(dir.path(), "site/main.html"),
        german.replace("<html>", "<html lang=\"de\">"),
        "it says so itself"
    );
}

const COPY: &str = "rm -rf dist && mkdir dist && cp -R public/. dist/ && sed 's|/src/style.css|/assets/index-BMhZpfSR.css|' index.html > dist/index.html";
const ASTRO: &str = "rm -rf dist && mkdir dist && cp -R public/. dist/ && sed '1,/^---$/d' src/pages/index.astro | sed '/Layout>/d;/<Layout/d' > dist/page.txt && sed '1,/^---$/d' src/layouts/Layout.astro | sed -e '/<slot/{' -e 'r dist/page.txt' -e 'd' -e '}' > dist/index.html && rm dist/page.txt";
const NEXT: &str = "rm -rf out && mkdir out && cp -R public/. out/ && sed -n '/<html/,/<\\/html>/p' app/layout.tsx | sed -e 's/className=/class=/g' -e 's/charSet=/charset=/g' -e 's/{children}/<p>Hi<\\/p>/' > out/index.html";

fn fix(dir: &tempfile::TempDir, site: &str, build: &str) -> Output {
    rasp(
        dir.path(),
        &[
            site,
            "--static-only",
            "--fix",
            "--build",
            build,
            "--output-format",
            "json",
        ],
        &[],
    )
}

fn untouched(dir: &tempfile::TempDir, site: &str) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut found = BTreeMap::new();
    let mut folders = vec![dir.path().to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.ends_with(".git") || path.ends_with(".rasp") || path == dir.path().join(site) {
                continue;
            }
            if path.is_dir() {
                folders.push(path);
            } else {
                drop(found.insert(path.clone(), std::fs::read(&path).unwrap()));
            }
        }
    }
    found
}

#[test]
fn a_vite_page_is_fixed_in_its_source_and_built_again() {
    let source = "<html>\n  <head>\n    <meta charset=\"utf-8\">\n    <meta name=\"viewport\" content=\"width=device-width\">\n    <meta property=\"og:title\" content=\"Shop\">\n    <meta property=\"og:locale\" content=\"nl_NL\">\n    <meta property=\"og:description\" content=\"Fresh &amp; local\">\n    <link rel=\"stylesheet\" href=\"/src/style.css\">\n  </head>\n  <body>\n    <img src=\"/a.png\" title=\"A rose\">\n    <figure><img src=\"/a.png\" width=\"3\" height=\"2\"><figcaption>Two roses</figcaption></figure>\n  </body>\n</html>\n";
    let dir = project(&[
        ("vite.config.js", "export default {}\n"),
        ("package.json", "{\"scripts\":{\"build\":\"vite build\"}}"),
        (".gitignore", "dist/\n"),
        ("index.html", source),
    ]);
    write(dir.path(), "public/a.png", png(300, 200));
    track(dir.path());
    let output = fix(&dir, "dist", COPY);
    let after = read(dir.path(), "index.html");
    for part in [
        "<html lang=\"nl-NL\">",
        "<title>Shop</title>",
        "<meta name=\"description\" content=\"Fresh &amp; local\">",
        "<img src=\"/a.png\" title=\"A rose\" alt=\"A rose\"",
        "<img src=\"/a.png\" width=\"3\" height=\"2\" alt=\"Two roses\">",
    ] {
        assert!(after.contains(part), "{part}: {after}\n{}", said(&output));
    }
    assert_eq!(
        read(dir.path(), "dist/index.html"),
        after.replace("/src/style.css", "/assets/index-BMhZpfSR.css"),
        "built again"
    );
    assert_eq!(count(&output, "undone"), 0, "{}", said(&output));
    let again = fix(&dir, "dist", COPY);
    assert_eq!(read(dir.path(), "index.html"), after, "{}", said(&again));
}

const LAYOUT: &str = "---\nconst wide = 1 < 2;\n---\n<html>\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width\">\n<meta property=\"og:locale\" content=\"de_DE\">\n<title>Laden</title>\n</head>\n<body>\n<slot />\n</body>\n</html>\n";
const INDEX: &str = "---\nimport Layout from \"../layouts/Layout.astro\";\n---\n<Layout>\n<a class=\"help\" href=\"https://help.example/\" target=\"_blank\">Hilfe</a>\n<img class=\"rose\" src=\"/a.png\" alt=\"Rose\">\n</Layout>\n";

fn astro() -> tempfile::TempDir {
    let dir = project(&[
        ("astro.config.mjs", "export default {};\n"),
        (".gitignore", "dist/\n"),
        ("src/layouts/Layout.astro", LAYOUT),
        ("src/pages/index.astro", INDEX),
    ]);
    write(dir.path(), "public/a.png", png(300, 200));
    track(dir.path());
    dir
}

#[test]
fn an_astro_site_is_fixed_in_its_layout_and_its_page() {
    let dir = astro();
    let output = fix(&dir, "dist", ASTRO);
    assert_eq!(
        read(dir.path(), "src/layouts/Layout.astro"),
        LAYOUT.replace("<html>", "<html lang=\"de-DE\">"),
        "{}",
        said(&output)
    );
    assert_eq!(
        read(dir.path(), "src/pages/index.astro"),
        INDEX
            .replace("\"_blank\"", "\"_blank\" rel=\"noopener\"")
            .replace("alt=\"Rose\"", "alt=\"Rose\" width=\"300\" height=\"200\""),
        "{}",
        said(&output)
    );
    assert_eq!(count(&output, "fixed"), 3, "{}", said(&output));
}

#[test]
fn a_built_site_without_a_build_command_is_left_alone() {
    let dir = astro();
    drop(fix(&dir, "dist", ASTRO));
    write(dir.path(), "src/pages/index.astro", INDEX);
    write(
        dir.path(),
        "dist/index.html",
        read(dir.path(), "dist/index.html").replace(" rel=\"noopener\"", ""),
    );
    let output = rasp(dir.path(), &["dist", "--static-only", "--fix"], &[]);
    assert_eq!(output.status.code(), Some(2), "{}", said(&output));
    assert!(
        said(&output).contains("pass --build \"npx astro build\"")
            || said(&output).contains("pass --build \"astro build\""),
        "{}",
        said(&output)
    );
    assert_eq!(
        read(dir.path(), "src/pages/index.astro"),
        INDEX,
        "untouched"
    );
    let dry = rasp(
        dir.path(),
        &["dist", "--static-only", "--fix", "--dry-run"],
        &[],
    );
    assert!(
        said(&dry).contains("+<a class=\"help\" href=\"https://help.example/\" target=\"_blank\" rel=\"noopener\">Hilfe</a>"),
        "{}",
        said(&dry)
    );
    assert_eq!(
        read(dir.path(), "src/pages/index.astro"),
        INDEX,
        "untouched"
    );
}

#[test]
fn a_next_layout_gets_jsx_names() {
    let source = "export default function Layout({ children }) {\n  return (\n    <html>\n      <head>\n        <title>Shop</title>\n        <meta property=\"og:locale\" content=\"nl\" />\n      </head>\n      <body>\n        <img className=\"photo\" src=\"/a.png\" alt=\"Shop\" />\n        {children}\n      </body>\n    </html>\n  );\n}\n";
    let dir = project(&[
        (
            "next.config.mjs",
            "export default { output: \"export\" };\n",
        ),
        ("package.json", "{\"dependencies\":{\"next\":\"*\"}}"),
        (".gitignore", "out/\n"),
        ("app/layout.tsx", source),
    ]);
    write(dir.path(), "public/a.png", png(120, 80));
    track(dir.path());
    let output = fix(&dir, "out", NEXT);
    let after = read(dir.path(), "app/layout.tsx");
    for part in [
        "<html lang=\"nl\">",
        "<meta charSet=\"utf-8\" />",
        "alt=\"Shop\" width=\"120\" height=\"80\" />",
    ] {
        assert!(after.contains(part), "{part}: {after}\n{}", said(&output));
    }
    assert!(!after.contains("doctype"), "{after}");
}

#[test]
fn a_build_that_fails_or_breaks_a_page_undoes_only_its_fix() {
    for (guard, rule) in [
        (
            "! grep -q 'rel=\"noopener\"' src/pages/index.astro",
            "noopener",
        ),
        (
            "! grep -q 'lang=\"de-DE\"' src/layouts/Layout.astro",
            "html-lang",
        ),
    ] {
        let dir = astro();
        let output = fix(&dir, "dist", &format!("{guard} && {ASTRO}"));
        let undone: Vec<Value> = report(&output)["fixes"]["repairs"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|repair| repair["state"] == "undone")
            .cloned()
            .collect();
        assert_eq!(undone.len(), 1, "{undone:?}");
        assert_eq!(undone[0]["rule"], rule, "{undone:?}");
        assert!(
            undone[0]["reason"].as_str().unwrap().contains("failed"),
            "{undone:?}"
        );
        assert_eq!(count(&output, "fixed"), 2, "{}", said(&output));
        let page = read(dir.path(), "src/pages/index.astro");
        assert!(page.contains("width=\"300\""), "{page}");
        assert_eq!(page.contains("noopener"), rule != "noopener", "{page}");
        assert!(
            read(dir.path(), "dist/index.html").contains("width=\"300\""),
            "the last build has the fixes that stay"
        );
    }
}

#[test]
fn a_fix_that_the_build_drops_is_undone() {
    let dir = astro();
    let output = fix(
        &dir,
        "dist",
        &format!(
            "{ASTRO} && sed 's/ rel=\"noopener\"//' dist/index.html > dist/x && mv dist/x dist/index.html"
        ),
    );
    assert!(
        !read(dir.path(), "src/pages/index.astro").contains("noopener"),
        "{}",
        said(&output)
    );
    assert_eq!(count(&output, "undone"), 1, "{}", said(&output));
    assert_eq!(count(&output, "fixed"), 2, "{}", said(&output));
    assert!(
        said(&output).contains("the finding is still there"),
        "{}",
        said(&output)
    );
}

#[test]
fn a_build_that_never_worked_changes_nothing() {
    let dir = astro();
    write(dir.path(), "dist/index.html", BUILT);
    let output = fix(&dir, "dist", "echo no such theme >&2; exit 3");
    assert_eq!(output.status.code(), Some(2), "{}", said(&output));
    assert!(said(&output).contains("no such theme"), "{}", said(&output));
    assert_eq!(read(dir.path(), "src/pages/index.astro"), INDEX, "page");
    assert_eq!(
        read(dir.path(), "src/layouts/Layout.astro"),
        LAYOUT,
        "layout"
    );
}

fn states(output: &Output) -> BTreeMap<String, String> {
    report(output)["fixes"]["repairs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|repair| {
            let text = |key: &str| repair[key].as_str().unwrap().to_owned();
            (format!("{} {}", text("rule"), text("file")), text("state"))
        })
        .collect()
}

#[test]
fn what_the_report_says_is_what_the_files_hold() {
    let dir = astro();
    let face = "@font-face{font-family:Pen;src:url(pen.woff2)}";
    write(dir.path(), "public/f.css", face);
    write(
        dir.path(),
        "src/layouts/Layout.astro",
        LAYOUT.replace(
            "</head>",
            "<link rel=\"stylesheet\" href=\"/f.css\">\n</head>",
        ),
    );
    track(dir.path());
    let output = fix(
        &dir,
        "dist",
        &format!(
            "! grep -q 'lang=\"de-DE\"' src/layouts/Layout.astro && {ASTRO} && if grep -q swap public/f.css; then sed 's/ rel=\"noopener\"//' dist/index.html > dist/x && mv dist/x dist/index.html; fi"
        ),
    );
    let states = states(&output);
    let fixed = |key: &str| states.get(key).map(String::as_str) == Some("fixed");
    let page = read(dir.path(), "src/pages/index.astro");
    assert_eq!(
        fixed("noopener src/pages/index.astro"),
        page.contains("noopener"),
        "{states:?}\n{page}"
    );
    assert_eq!(
        fixed("font-display public/f.css"),
        read(dir.path(), "public/f.css").contains("swap"),
        "{states:?}"
    );
    assert!(!fixed("html-lang src/layouts/Layout.astro"), "{states:?}");
    assert!(
        fixed("image-dimensions src/pages/index.astro"),
        "{states:?}"
    );
    assert_eq!(count(&output, "undone"), 2, "{states:?}");
}

#[test]
fn one_fix_that_does_not_help_leaves_the_others_of_its_rule() {
    let dir = astro();
    write(
        dir.path(),
        "src/pages/index.astro",
        INDEX.replace(
            "</Layout>",
            "<a class=\"shop\" href=\"https://shop.example/\" target=\"_blank\">Laden</a>\n</Layout>",
        ),
    );
    track(dir.path());
    let output = fix(
        &dir,
        "dist",
        &format!(
            "{ASTRO} && sed '/shop/s/ rel=\"noopener\"//' dist/index.html > dist/x && mv dist/x dist/index.html"
        ),
    );
    let page = read(dir.path(), "src/pages/index.astro");
    assert_eq!(page.matches("noopener").count(), 1, "{}", said(&output));
    assert!(
        page.lines()
            .any(|line| line.contains("help") && line.contains("noopener")),
        "{page}"
    );
    assert_eq!(count(&output, "undone"), 1, "{}", said(&output));
    assert_eq!(count(&output, "fixed"), 3, "{}", said(&output));
}

#[test]
fn a_config_for_another_folder_does_not_make_a_folder_built() {
    let page = whole("", LINK);
    for (config, text) in [
        ("vite.config.js", "export default {}"),
        (
            "webpack.config.js",
            "module.exports = { output: { path: __dirname + '/dist' } }",
        ),
    ] {
        let dir = project(&[(config, text), ("docs/index.html", &page)]);
        track(dir.path());
        let output = rasp(dir.path(), &["docs", "--static-only", "--fix"], &[]);
        assert!(
            read(dir.path(), "docs/index.html").contains("noopener"),
            "{}",
            said(&output)
        );
    }
}

#[test]
fn a_build_folder_with_another_name_is_not_edited() {
    let page = whole("", "<a href=\"https://x.example/\" target=\"_blank\">x</a>");
    for config in ["astro.config.mjs", "hugo.toml", "eleventy.config.js"] {
        let dir = project(&[(config, ""), ("docs/index.html", &page)]);
        track(dir.path());
        let args = ["docs", "--static-only", "--fix", "--output-format", "json"];
        let output = rasp(dir.path(), &args, &[]);
        assert_eq!(output.status.code(), Some(2), "{config}: {}", said(&output));
        assert!(said(&output).contains("--build"), "{}", said(&output));
        assert_eq!(read(dir.path(), "docs/index.html"), page, "{config}");
        let kept = page.replace('\'', "'\\''");
        let output = fix(
            &dir,
            "docs",
            &format!("mkdir -p docs && printf '%s' '{kept}' > docs/index.html"),
        );
        assert_eq!(count(&output, "fixed"), 0, "{}", said(&output));
        assert!(!left(&output, "noopener").is_empty(), "{}", said(&output));
        assert_eq!(read(dir.path(), "docs/index.html"), page, "{config}");
    }
}

#[test]
fn a_page_that_the_build_writes_again_is_reported_and_the_source_is_fixed() {
    let dir = astro();
    write(
        dir.path(),
        "hand/index.html",
        whole("", "<a href=\"https://x.example/\" target=\"_blank\">x</a>"),
    );
    std::fs::remove_file(dir.path().join("astro.config.mjs")).unwrap();
    write(
        dir.path(),
        "package.json",
        r#"{"scripts":{"build":"make-site"}}"#,
    );
    write(dir.path(), "hand/keep", read(dir.path(), "hand/index.html"));
    track(dir.path());
    let output = rasp(
        dir.path(),
        &[
            "dist",
            "hand",
            "--static-only",
            "--fix",
            "--build",
            &format!("{ASTRO} && cp hand/keep hand/index.html"),
            "--output-format",
            "json",
        ],
        &[],
    );
    let states = states(&output);
    assert_eq!(states["noopener hand/index.html"], "undone", "{states:?}");
    assert_eq!(count(&output, "fixed"), 3, "{}", said(&output));
    assert!(
        said(&output).contains("the build writes this file"),
        "{}",
        said(&output)
    );
}

#[test]
fn a_stylesheet_that_cannot_be_written_is_named() {
    let dir = project(&[
        (
            "site/index.html",
            &whole("<link rel=\"stylesheet\" href=\"a.css\">", "x"),
        ),
        (
            "site/a.css",
            "@font-face{font-family:Pen;src:url(pen.woff2)}",
        ),
    ]);
    track(dir.path());
    let path = dir.path().join("site/a.css");
    let access = std::fs::metadata(&path).unwrap().permissions();
    let mut closed = access.clone();
    closed.set_readonly(true);
    std::fs::set_permissions(&path, closed).unwrap();
    let args = ["site", "--static-only", "--fix", "--output-format", "json"];
    let output = rasp(dir.path(), &args, &[]);
    std::fs::set_permissions(&path, access).unwrap();
    assert!(
        left(&output, "font-display").contains("read-only"),
        "{}",
        said(&output)
    );
}

#[test]
fn every_image_without_a_size_is_counted() {
    let dir = project(&[(
        "site/index.html",
        &whole(
            "",
            "<img src=\"gone.png\" alt=\"\"><img srcset=\"a.png 1x\" alt=\"\">",
        ),
    )]);
    track(dir.path());
    let args = ["site", "--static-only", "--fix", "--output-format", "json"];
    let output = rasp(dir.path(), &args, &[]);
    let found: u64 = report(&output)["fixes"]["left"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|left| left["rule"] == "image-dimensions")
        .map(|left| left["findings"].as_u64().unwrap())
        .sum();
    assert_eq!(found, 2, "{}", said(&output));
}

#[test]
fn chosen_pages_limit_the_stylesheets_too() {
    let link = "<a href=\"https://x.example/\" target=\"_blank\">x</a>";
    let face = "@font-face{font-family:Pen;src:url(pen.woff2)}";
    let page = |sheet: &str| {
        whole(
            &format!("<link rel=\"stylesheet\" href=\"/{sheet}\">"),
            link,
        )
    };
    for (config, more) in [
        ("[audit.web]\n", &["--page", "/"][..]),
        ("[audit.web]\nexclude = [\"/old/**\"]\n", &[][..]),
    ] {
        let dir = project(&[
            ("rasp.toml", config),
            ("site/index.html", &page("a.css")),
            ("site/old/index.html", &page("old/b.css")),
            ("site/a.css", face),
            ("site/old/b.css", face),
        ]);
        track(dir.path());
        let mut args = vec!["site", "--static-only", "--fix", "--output-format", "json"];
        args.extend(more);
        let output = rasp(dir.path(), &args, &[]);
        assert!(read(dir.path(), "site/index.html").contains("noopener"));
        assert!(
            read(dir.path(), "site/a.css").contains("swap"),
            "{}",
            said(&output)
        );
        assert_eq!(read(dir.path(), "site/old/b.css"), face, "{config}");
        assert_eq!(
            read(dir.path(), "site/old/index.html"),
            page("old/b.css"),
            "{config}"
        );
    }
}

#[test]
fn a_run_that_was_stopped_is_put_back_by_the_next_one() {
    let dir = astro();
    let build = format!(
        "if grep -q noopener src/pages/index.astro; then touch waiting; until test -e again; do sleep 0.1; done; fi; {ASTRO}"
    );
    let args = [
        "dist",
        "--static-only",
        "--fix",
        "--build",
        &build,
        "--output-format",
        "json",
    ];
    let mut first = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["audit", "web"])
        .args(args)
        .current_dir(dir.path())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let start = std::time::Instant::now();
    while !dir.path().join("waiting").exists() {
        assert!(start.elapsed().as_secs() < 60, "the build never started");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let second = rasp(dir.path(), &args, &[]);
    assert!(
        said(&second).contains("another rasp audit web --fix is running"),
        "{}",
        said(&second)
    );
    first.kill().unwrap();
    _ = first.wait().unwrap();
    assert!(read(dir.path(), "src/pages/index.astro").contains("noopener"));
    write(dir.path(), "again", "");
    let output = rasp(dir.path(), &args, &[]);
    let notes = report(&output)["notes"].to_string();
    assert!(notes.contains("was stopped"), "{notes}");
    assert_eq!(count(&output, "fixed"), 3, "{}", said(&output));
}

#[test]
fn a_dry_run_does_not_save_a_baseline_and_a_url_is_refused_before_the_build() {
    let dir = astro();
    for flags in [
        &["dist", "--fix", "--dry-run", "--update-baseline"][..],
        &["dist", "--fix", "--no-static"],
        &[
            "https://x.example/",
            "--fix",
            "--static-only",
            "--build",
            "touch built",
        ],
    ] {
        let output = rasp(dir.path(), flags, &[]);
        assert_eq!(output.status.code(), Some(2), "{}", said(&output));
    }
    assert!(!dir.path().join("built").exists(), "no build");
}

#[test]
fn a_file_that_the_build_deletes_comes_back() {
    let dir = astro();
    let page = "src/pages/index.astro";
    let output = fix(
        &dir,
        "dist",
        &format!("{ASTRO} && if grep -q noopener {page}; then rm {page}; exit 1; fi"),
    );
    assert_eq!(output.status.code(), Some(2), "{}", said(&output));
    assert_eq!(read(dir.path(), page), INDEX, "{}", said(&output));
}

#[test]
fn a_site_outside_the_project_is_not_edited() {
    let dir = project(&[
        ("own/rasp.toml", ""),
        (
            "other/index.html",
            &whole("", "<a href=\"https://x.example/\" target=\"_blank\">x</a>"),
        ),
    ]);
    track(dir.path());
    let before = read(dir.path(), "other/index.html");
    let args = [
        "../other",
        "--static-only",
        "--fix",
        "--build",
        "touch built",
    ];
    let output = rasp(&dir.path().join("own"), &args, &[]);
    assert_eq!(output.status.code(), Some(2), "{}", said(&output));
    assert_eq!(read(dir.path(), "other/index.html"), before);
    assert!(!dir.path().join("own/built").exists(), "no build");
}

#[test]
fn a_source_that_rasp_cannot_read_is_named_and_no_other_file_is_edited() {
    let link = "<a href=\"https://x.example/\" target=\"_blank\">Garten</a>";
    let page = whole("", link);
    let dir = project(&[
        ("package.json", r#"{"scripts":{"build":"make-site"}}"#),
        ("src/unused.njk", &page),
        ("dist/index.html", &page),
        (".gitignore", "dist"),
    ]);
    let mut source = page.replace("Garten", "Garten ").into_bytes();
    source.extend(b"<!-- gr\xfcn -->");
    write(dir.path(), "src/index.njk", source);
    track(dir.path());
    let output = rasp(
        dir.path(),
        &[
            "dist",
            "--static-only",
            "--fix",
            "--dry-run",
            "--output-format",
            "json",
        ],
        &[],
    );
    assert_eq!(count(&output, "planned"), 0, "{}", said(&output));
    let why = left(&output, "noopener");
    assert!(why.contains("src/index.njk, and it is not UTF-8"), "{why}");
}

#[test]
fn a_page_in_another_encoding_says_so() {
    let dir = project(&[]);
    let mut page = whole("", "<img src=\"a.png\" alt=\"x\">").into_bytes();
    page.extend(b"<p>gr\xfcn</p>");
    write(dir.path(), "site/index.html", &page);
    write(dir.path(), "site/a.png", png(3, 2));
    track(dir.path());
    let args = ["site", "--static-only", "--fix", "--output-format", "json"];
    let output = rasp(dir.path(), &args, &[]);
    let why = left(&output, "image-dimensions");
    assert!(why.contains("the page is not UTF-8"), "{}", said(&output));
    assert_eq!(
        std::fs::read(dir.path().join("site/index.html")).unwrap(),
        page
    );
}

#[test]
fn a_build_that_changes_a_page_in_place_is_named() {
    let dir = astro();
    write(
        dir.path(),
        "hand/index.html",
        whole("", "<a href=\"https://x.example/\" target=\"_blank\">x</a>"),
    );
    std::fs::remove_file(dir.path().join("astro.config.mjs")).unwrap();
    write(
        dir.path(),
        "package.json",
        r#"{"scripts":{"build":"make-site"}}"#,
    );
    track(dir.path());
    let output = rasp(
        dir.path(),
        &[
            "dist",
            "hand",
            "--static-only",
            "--fix",
            "--build",
            &format!("{ASTRO} && echo '<!-- stamp -->' >> hand/index.html"),
        ],
        &[],
    );
    assert_eq!(output.status.code(), Some(2), "{}", said(&output));
    let named = Path::new("hand").join("index.html").display().to_string();
    assert!(
        said(&output).contains("could not put back") && said(&output).contains(&named),
        "{}",
        said(&output)
    );
    assert_eq!(read(dir.path(), "src/pages/index.astro"), INDEX);
    let said = said(&output);
    let (_, place) = said
        .split_once("the text from before the fixes is in ")
        .unwrap();
    let place = place.split([',', ':', '\n']).next().unwrap().trim();
    let kept = read(dir.path(), place);
    assert!(
        kept.ends_with("</html>\n<!-- stamp -->\n") && !kept.contains("noopener"),
        "{kept}"
    );
}

#[test]
fn a_build_that_changes_a_source_is_named_before_the_second_audit() {
    let dir = astro();
    let output = fix(
        &dir,
        "dist",
        &format!("{ASTRO} && echo '<!-- stamp -->' >> src/layouts/Layout.astro"),
    );
    assert_eq!(output.status.code(), Some(2), "{}", said(&output));
    assert!(
        said(&output).contains("the build changes sources itself"),
        "{}",
        said(&output)
    );
}

#[test]
fn a_repository_inside_the_project_is_left_alone_and_costs_no_other_fix() {
    let rule = "@font-face{font-family:Pen;src:url(pen.woff2)}";
    for is_registered in [false, true] {
        let link = "<link rel=\"stylesheet\" href=\"/pen.css\"></head>";
        let page = BUILT.replace("</head>", link);
        let source =
            "<a class=\"help\" href=\"https://help.example/\" target=\"_blank\">Get help</a>\n";
        let dir = built(&[("src/Help.astro", source), ("dist/pen.css", rule)], &page);
        let theme = dir.path().join("themes/t");
        write(&theme, "pen.css", rule);
        git(&theme, &["init", "-q"]);
        track(&theme);
        git(
            &theme,
            &["-c", "commit.gpgsign=false", "commit", "-qm", "x"],
        );
        if is_registered {
            git(dir.path(), &["add", "themes/t"]);
        }
        let output = proposed(&dir, "dist");
        let changed = files(&output);
        assert!(!changed.is_empty(), "{}", said(&output));
        assert!(
            changed.iter().all(|path| !path.starts_with("themes")),
            "{changed:?}"
        );
        assert_ne!(left(&output, "font-display"), "", "{}", said(&output));
    }
}

#[test]
fn an_edit_of_a_stopped_run_is_named_even_when_the_build_fails() {
    let dir = astro();
    let page = "src/pages/index.astro";
    let build = format!("if grep -q noopener {page}; then touch waiting; sleep 3; fi; {ASTRO}");
    let mut first = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["audit", "web", "dist", "--static-only", "--fix", "--build"])
        .arg(&build)
        .current_dir(dir.path())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let start = std::time::Instant::now();
    while !dir.path().join("waiting").exists() {
        assert!(start.elapsed().as_secs() < 60, "the build never started");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    first.kill().unwrap();
    _ = first.wait().unwrap();
    let mine = format!("{}<!-- mine -->\n", read(dir.path(), page));
    write(dir.path(), page, &mine);
    let output = fix(&dir, "dist", "exit 1");
    assert_eq!(output.status.code(), Some(2), "{}", said(&output));
    assert!(
        said(&output).contains(&format!(
            "{page} may hold a fix that an earlier run did not check"
        )),
        "{}",
        said(&output)
    );
    assert_eq!(read(dir.path(), page), mine);
}

#[test]
fn a_minified_build_is_never_edited_and_nothing_else_changes() {
    let dir = astro();
    write(dir.path(), "src/unrelated.astro", "<p>x</p>");
    write(dir.path(), "notes ü.md", "# Notes\n");
    track(dir.path());
    let before = untouched(&dir, "dist");
    drop(fix(&dir, "dist", ASTRO));
    let after = untouched(&dir, "dist");
    let changed: Vec<&PathBuf> = before
        .iter()
        .filter(|(path, bytes)| after.get(*path) != Some(*bytes))
        .map(|(path, _)| path)
        .collect();
    assert_eq!(
        changed,
        [
            &dir.path().join("src/layouts/Layout.astro"),
            &dir.path().join("src/pages/index.astro")
        ]
    );
    assert_eq!(before.len(), after.len(), "no file came or went");
}

#[test]
fn a_rule_that_is_off_is_not_fixed() {
    let dir = garden();
    write(
        dir.path(),
        "rasp.toml",
        "[audit.web.static.rules]\nhtml-lang = \"off\"\nimage-dimensions = \"off\"\n",
    );
    track(dir.path());
    let output = rasp(dir.path(), &["site", "--static-only", "--fix"], &[]);
    let page = read(dir.path(), "site/index.html");
    assert!(page.starts_with("<html>"), "{page}\n{}", said(&output));
    assert!(page.contains("alt=\"A rose\">"), "{page}");
    assert!(page.contains("nofollow noopener"), "{page}");
}

#[test]
fn only_the_named_page_is_fixed() {
    let page = whole("", "<a href=\"https://o.example/\" target=\"_blank\">x</a>");
    let dir = project(&[("site/index.html", &page), ("site/b/index.html", &page)]);
    track(dir.path());
    let output = rasp(
        dir.path(),
        &["site", "--static-only", "--fix", "--page", "/b/"],
        &[],
    );
    assert_eq!(read(dir.path(), "site/index.html"), page, "not named");
    assert!(
        read(dir.path(), "site/b/index.html").contains("noopener"),
        "{}",
        said(&output)
    );
}

#[test]
fn google_fonts_get_swap_and_an_early_connection() {
    let link =
        "<link rel=\"stylesheet\" href=\"https://fonts.googleapis.com/css2?family=Inter\">\n";
    let page = whole(link, "x");
    let dir = project(&[("site/index.html", &page)]);
    track(dir.path());
    let output = rasp(dir.path(), &["site", "--static-only", "--fix"], &[]);
    assert_eq!(
        read(dir.path(), "site/index.html"),
        page.replace(
            link,
            "<link rel=\"preconnect\" href=\"https://fonts.gstatic.com\" crossorigin>\n<link rel=\"stylesheet\" href=\"https://fonts.googleapis.com/css2?family=Inter&display=swap\">\n"
        ),
        "{}",
        said(&output)
    );
}

#[test]
fn every_way_to_load_a_google_font_gets_swap() {
    for address in [
        "//fonts.googleapis.com/css?family=Lobster|Open+Sans:400,700",
        "//fonts.googleapis.com/css2?family=Inter:ital,wght@0,400;1,700&family=Roboto:wght@400;700",
    ] {
        gets_swap(address);
    }
}

fn gets_swap(address: &str) {
    let kept = [
        "https://fonts.googleapis.com/css2?family=Lato:wght@400;700",
        "&display=swap",
    ];
    for (line, sheet) in [
        (
            format!("<link rel=\"stylesheet\" href=\"{address}\">"),
            String::new(),
        ),
        (
            format!("<link rel='stylesheet' href='http:{address}'>"),
            String::new(),
        ),
        (
            format!(
                "<style>.a{{background:url(data:image/png;base64,iV//8A)}}@import url(HTTPS:{address});</style>"
            ),
            String::new(),
        ),
        (
            format!("<style>\n  @IMPORT \"{address}\" screen;\n</style>"),
            String::new(),
        ),
        (
            "<link rel=\"stylesheet\" href=\"s.css\">".to_owned(),
            format!("/* ü */\r\n@import url( '{address}' );\r\nb{{color:red}}"),
        ),
        (
            "<link rel=\"stylesheet\" href=\"s.css\">".to_owned(),
            format!("@import url(\"{address}\");@import url({});", kept.concat()),
        ),
    ] {
        let dir = project(&[
            ("site/index.html", &whole(&line, "x")),
            ("site/s.css", &sheet),
        ]);
        track(dir.path());
        let args = ["site", "--static-only", "--fix"];
        let output = rasp(dir.path(), &args, &[]);
        let swapped = |text: &str| text.replace(address, &format!("{address}&display=swap"));
        let page = read(dir.path(), "site/index.html");
        assert!(
            page.contains(&swapped(&line)),
            "{line}: {page}\n{}",
            said(&output)
        );
        assert_eq!(read(dir.path(), "site/s.css"), swapped(&sheet), "{line}");
        drop(rasp(dir.path(), &args, &[]));
        assert_eq!(read(dir.path(), "site/index.html"), page, "a second run");
        assert_eq!(read(dir.path(), "site/s.css"), swapped(&sheet), "{line}");
    }
}

#[test]
fn an_imported_google_font_with_icons_or_a_choice_stays() {
    for (more, reason) in [
        ("css?family=Material+Icons", "icon font"),
        (
            "css2?family=Inter:wght@400;700&family=Material+Icons",
            "icon font",
        ),
        ("css2?family=Inter&display=block", ""),
        ("css2?family=Inter:ital,wght@0,400;1,700&display=block", ""),
        ("css2?family=Inter:wght@400;700&display=swap", ""),
    ] {
        let line = format!("<style>@import url(https://fonts.googleapis.com/{more});</style>");
        let page = whole(&line, "x");
        let dir = project(&[("site/index.html", &page)]);
        track(dir.path());
        let output = proposed(&dir, "site");
        assert!(files(&output).is_empty(), "{}", said(&output));
        let left = left(&output, "font-display");
        assert!(left.contains(reason) && left.is_empty() == reason.is_empty());
    }
}

#[test]
fn a_font_that_leaves_its_display_to_the_browser_gets_swap() {
    let google = "https://fonts.googleapis.com/css2?family=Inter:wght@400;700&display=auto";
    let icons = "https://fonts.googleapis.com/css?family=Material+Icons&display=auto";
    let head = format!(
        "<link rel=\"stylesheet\" href=\"{google}\">\n<link rel=\"stylesheet\" href=\"{icons}\">\n<style>@font-face{{font-family:Pen;font-display:auto;src:url(pen.woff2)}}</style>\n<link rel=\"stylesheet\" href=\"a.css\">\n"
    );
    let sheet = format!(
        "@import \"{google}\";\n@font-face {{\n  font-family: Ink;\n  src: url(ink.woff2);\n  font-display : AUTO ;\n}}\n@font-face {{\n  font-family: Old;\n  src: url(old.woff2);\n  font-display: optional;\n}}\n"
    );
    let dir = project(&[
        ("site/index.html", &whole(&head, "x")),
        ("site/a.css", &sheet),
    ]);
    track(dir.path());
    let args = ["site", "--static-only", "--fix"];
    for _ in 0..2 {
        let output = rasp(dir.path(), &args, &[]);
        assert_eq!(
            read(dir.path(), "site/a.css"),
            sheet.replace("=auto", "=swap").replace("AUTO", "swap"),
            "{}",
            said(&output)
        );
        let page = read(dir.path(), "site/index.html");
        for wanted in [
            "Inter:wght@400;700&amp;display=swap\"",
            "font-family:Pen;font-display:swap;src",
            icons,
        ] {
            assert!(page.contains(wanted), "{wanted}: {page}");
        }
    }
}

#[test]
fn a_link_that_holds_only_an_icon_gets_the_name_that_is_certain() {
    let svg = "<svg viewBox=\"0 0 8 8\"><path d=\"M0 0h8v8H0z\"/></svg>";
    for (before, after) in [
        (
            format!("<a href=\"https://github.com/rust-lang\">{svg}</a>"),
            "aria-label=\"GitHub\"",
        ),
        (
            "<a href=\"https://www.linkedin.com/in/x\" aria-label=\"\"><i class=\"fab fa-linkedin-in\"></i></a>"
                .to_owned(),
            "aria-label=\"LinkedIn\"",
        ),
        (
            "<a class=\"icon-gitlab\" href=\"https://gitlab.com/x/y\"></a>".to_owned(),
            "aria-label=\"GitLab\"",
        ),
        (
            "<a href=\"/cart\"><svg aria-hidden=\"true\"><title>Shopping cart</title><path/></svg></a>"
                .to_owned(),
            "aria-label=\"Shopping cart\"",
        ),
        (
            "<button><svg><use href=\"#menu\"/></svg></button><svg hidden><symbol id=\"menu\"><title>Open the menu</title></symbol></svg>"
                .to_owned(),
            "aria-label=\"Open the menu\"",
        ),
    ] {
        let dir = project(&[("site/index.html", &whole("", &before))]);
        track(dir.path());
        let args = ["site", "--static-only", "--fix"];
        let output = rasp(dir.path(), &args, &[]);
        let page = read(dir.path(), "site/index.html");
        assert_eq!(page.matches(after).count(), 1, "{page}{}", said(&output));
        drop(rasp(dir.path(), &args, &[]));
        assert_eq!(read(dir.path(), "site/index.html"), page, "a second run");
    }
}

#[test]
fn an_icon_whose_name_is_not_certain_is_named_in_the_report() {
    let svg = "<svg><path/></svg>";
    for (body, rule, reason) in [
        (
            format!("<a href=\"/a\">{svg}</a>"),
            "link-name",
            "nothing certain says where it leads",
        ),
        (
            format!("<button>{svg}</button>"),
            "button-name",
            "nothing says what it does",
        ),
        (
            format!("<a href=\"https://github.com/sponsors/x\">{svg}</a>"),
            "link-name",
            "nothing certain",
        ),
        (
            "<a href=\"https://github.com/x/y\"><i class=\"bi bi-star\"></i></a>".to_owned(),
            "link-name",
            "stands for something else",
        ),
        (
            "<a href=\"https://github.com/x/y\"><img src=\"npm.svg\" alt=\"\" width=\"8\" height=\"8\"></a>"
                .to_owned(),
            "link-name",
            "stands for something else",
        ),
        (
            format!(
                "<a href=\"https://github.com/x\">{svg}</a><a href=\"https://github.com/y\">{svg}</a>"
            ),
            "link-name",
            "another link",
        ),
        (
            "<a href=\"/a\"><svg aria-hidden=\"true\"><title>icon-24</title></svg></a>".to_owned(),
            "link-name",
            "nothing certain",
        ),
        (
            format!(
                "<a class=\"who\" href=\"https://github.com/x\">{svg}</a><script>document.querySelector('.who').innerHTML += name</script>"
            ),
            "link-name",
            "a script may write",
        ),
    ] {
        let page = whole("", &body);
        let dir = project(&[("site/index.html", &page)]);
        track(dir.path());
        let output = proposed(&dir, "site");
        assert!(files(&output).is_empty(), "{body}: {}", said(&output));
        let left = left(&output, rule);
        assert!(left.contains(reason), "{body}: {left}");
        let place = report(&output)["fixes"]["left"]
            .as_array()
            .unwrap()
            .iter()
            .find(|left| left["rule"] == rule)
            .map(|left| left["places"][0].clone());
        let wanted = serde_json::json!({"file": "site/index.html", "line": 9});
        assert_eq!(place, Some(wanted), "{body}");
    }
}

#[test]
fn a_link_that_has_a_name_or_that_nobody_meets_stays() {
    for body in [
        "<a href=\"https://github.com/x\"><svg><title>Code</title></svg></a>",
        "<a href=\"https://github.com/x\"><img src=\"a.svg\" alt=\"Code\" width=\"8\" height=\"8\"></a>",
        "<a href=\"https://github.com/x\" title=\"Code\"><svg></svg></a>",
        "<a href=\"https://github.com/x\" aria-labelledby=\"t\"><svg></svg></a><p id=\"t\">Code</p>",
        "<a href=\"https://github.com/x\"><i class=\"fa\"></i><span class=\"sr-only\">Code</span></a>",
        "<div aria-hidden=\"true\"><a href=\"https://github.com/x\" tabindex=\"-1\"><svg></svg></a></div>",
        "<a id=\"top\"><svg></svg></a>",
        "<a href=\"#top\"></a>",
    ] {
        let dir = project(&[("site/index.html", &whole("", body))]);
        track(dir.path());
        let output = proposed(&dir, "site");
        assert!(files(&output).is_empty(), "{body}: {}", said(&output));
        assert_eq!(left(&output, "link-name"), "", "{body}");
    }
}

#[test]
fn a_style_that_prints_the_name_needs_a_yes() {
    let page = whole(
        "<style>[aria-label]::after{content:attr(aria-label)}</style>\n",
        "<a href=\"https://github.com/x\"><svg></svg></a>",
    );
    let dir = project(&[("site/index.html", &page)]);
    track(dir.path());
    let args = ["site", "--static-only", "--fix", "--output-format", "json"];
    let output = rasp(dir.path(), &args, &[]);
    assert_eq!(read(dir.path(), "site/index.html"), page);
    assert!(left(&output, "link-name").contains("--unsafe"));
}

#[cfg(feature = "js")]
#[test]
fn an_icon_link_of_a_component_is_named_where_its_address_is_written() {
    let icon = "<svg><path></path></svg>";
    let link = format!("<a class=\"gh\" href=\"https://github.com/x\">{icon}</a>");
    let page = whole("", &link);
    for (address, fixed) in [("\"https://github.com/x\"", true), ("{site.code}", false)] {
        let source =
            format!("export const Foot = () => <a className=\"gh\" href={address}>{icon}</a>;\n");
        let dir = built(&[("src/Foot.jsx", &source)], &page);
        let output = proposed(&dir, "dist");
        assert_eq!(
            files(&output).len(),
            usize::from(fixed),
            "{}",
            said(&output)
        );
        assert_eq!(
            left(&output, "link-name").contains("the source computes"),
            !fixed,
            "{}",
            said(&output)
        );
    }
}

fn commit(root: &Path) {
    track(root);
    git(root, &["commit", "-qm", "a"]);
}

fn has_webp(root: &Path, path: &str, before: &[u8]) -> bool {
    std::fs::read(root.join(path)).is_ok_and(|now| {
        now.get(8..16) == Some(b"WEBPVP8L".as_slice()) && now.len() * 2 < before.len()
    })
}

#[test]
fn a_heavy_png_becomes_a_webp_wherever_it_is_shown() {
    let size = "width=\"640\" height=\"640\"";
    let page = whole(
        "<link rel=\"stylesheet\" href=\"css/a.css\">\n<link rel=\"preload\" as=\"image\" href=\"img/a%20b.png\">\n<style>.hero{background:url('img/a b.png?v=1')}</style>\n",
        &format!(
            "<picture><source srcset=\"img/a%20b.png 1x, img/small.png 2x\"><img src=\"img/a b.png\" alt=\"x\" {size}></picture><p style=\"background:url(img/a%20b.png)\">y</p>"
        ),
    );
    let sheet = "body { background: #fff url(\"../img/a b.png\") no-repeat }\n";
    let picture = heavy(&[]);
    let dir = project(&[("site/index.html", &page), ("site/css/a.css", sheet)]);
    write(dir.path(), "site/img/a b.png", &picture);
    write(dir.path(), "site/img/small.png", png(8, 8));
    commit(dir.path());
    let args = ["site", "--static-only", "--fix", "--output-format", "json"];
    let output = rasp(dir.path(), &args, &[]);
    let now = read(dir.path(), "site/index.html");
    assert!(!now.contains("b.png"), "{now}{}", said(&output));
    assert_eq!(now.matches("b.webp").count(), 5, "{now}");
    assert!(now.contains("img/small.png 2x"), "{now}");
    let sheet = sheet.replace("png", "webp");
    assert_eq!(read(dir.path(), "site/css/a.css"), sheet);
    assert!(has_webp(dir.path(), "site/img/a b.webp", &picture));
    assert!(!dir.path().join("site/img/a b.png").exists());
    assert_eq!(report(&output)["static"].as_array().unwrap().len(), 0);
    assert_eq!(count(&output, "fixed"), 1, "{}", said(&output));
    let before = untouched(&dir, "none");
    let again = rasp(dir.path(), &args, &[]);
    assert!(before == untouched(&dir, "none"), "{}", said(&again));
}

#[test]
fn a_dry_run_makes_no_picture() {
    let page = whole(
        "",
        "<img src=\"a.png\" alt=\"x\" width=\"640\" height=\"640\">",
    );
    let dir = project(&[("site/index.html", &page)]);
    write(dir.path(), "site/a.png", heavy(&[]));
    commit(dir.path());
    let output = proposed(&dir, "site");
    assert_eq!(files(&output), ["site/index.html"]);
    assert!(
        said(&output).contains("delete the PNG"),
        "{}",
        said(&output)
    );
}

#[test]
fn a_png_that_something_else_names_stays_beside_the_webp() {
    let image = "<img src=\"a.png\" alt=\"x\" width=\"640\" height=\"640\">";
    for (path, text, place) in [
        ("README.md", "See site/a.png for it.\n", "README.md:1"),
        ("site/b.js", "const at = 'a.png';\n", "site/b.js:1"),
        ("tools/c.py", "name + '.png'\n", "tools/c.py:1"),
        ("site/a.json", "\n{\"icon\":\"/a.png\"}", "site/a.json:2"),
    ] {
        let picture = heavy(&[]);
        let dir = project(&[("site/index.html", &whole("", image)), (path, text)]);
        write(dir.path(), "site/a.png", &picture);
        commit(dir.path());
        let args = ["site", "--static-only", "--fix", "--output-format", "json"];
        let output = rasp(dir.path(), &args, &[]);
        assert!(
            read(dir.path(), "site/index.html").contains("a.webp"),
            "{}",
            said(&output)
        );
        assert!(has_webp(dir.path(), "site/a.webp", &picture), "{path}");
        assert!(std::fs::read(dir.path().join("site/a.png")).unwrap() == picture);
        assert!(said(&output).contains(place), "{place}: {}", said(&output));
        assert_eq!(read(dir.path(), path), text);
    }
}

#[test]
fn a_png_that_a_page_outside_git_still_shows_stays_for_it() {
    let page = whole(
        "",
        "<img src=\"a.png\" alt=\"x\" width=\"640\" height=\"640\">",
    );
    let dir = project(&[("site/index.html", &page)]);
    let picture = heavy(&[]);
    write(dir.path(), "site/a.png", &picture);
    commit(dir.path());
    write(dir.path(), "site/b.html", &page);
    let output = rasp(dir.path(), &["site", "--static-only", "--fix"], &[]);
    let now = read(dir.path(), "site/index.html");
    assert_eq!(now, page.replace("png", "webp"), "{}", said(&output));
    assert!(has_webp(dir.path(), "site/a.webp", &picture));
    assert_eq!(read(dir.path(), "site/b.html"), page);
    assert!(dir.path().join("site/a.png").exists());
    assert!(
        said(&output).contains("site/b.html:9 names it"),
        "{}",
        said(&output)
    );
}

#[test]
fn a_png_that_git_cannot_bring_back_stays() {
    let page = whole(
        "",
        "<img src=\"a.png\" alt=\"x\" width=\"640\" height=\"640\">",
    );
    let dir = project(&[("site/index.html", &page)]);
    write(dir.path(), "site/a.png", heavy(&[]));
    track(dir.path());
    let output = rasp(dir.path(), &["site", "--static-only", "--fix"], &[]);
    assert!(read(dir.path(), "site/index.html").contains("a.webp"));
    assert!(dir.path().join("site/a.png").exists(), "{}", said(&output));
    assert!(
        said(&output).contains("git has no copy"),
        "{}",
        said(&output)
    );
}

#[test]
fn a_picture_that_would_lose_something_or_is_not_certain_stays() {
    let image = "<img src=\"a.png\" alt=\"x\" width=\"640\" height=\"640\">";
    let plain = || heavy(&[]);
    let noise = || {
        let mut state = 1_u32;
        let noise: Vec<u8> = (0..600 * 600)
            .map(|_| {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                state.to_be_bytes()[0]
            })
            .collect();
        picture(600, 600, |column, row| {
            noise[usize::try_from(row * 600 + column).unwrap()]
        })
    };
    for (bytes, body, more, reason) in [
        (
            heavy(&[(b"iCCP", b"x\0\0x")]),
            image,
            None,
            "a colour profile",
        ),
        (
            heavy(&[(b"acTL", &[0, 0, 0, 1, 0, 0, 0, 0])]),
            image,
            None,
            "animated",
        ),
        (noise(), image, None, "not smaller"),
        (vec![0; 400_000], image, None, "cannot read every part"),
        (plain(), image, Some("site/a.webp"), "already there"),
        (plain(), "<a href=\"a.png\">a</a>", None, "no image tag"),
        (
            plain(),
            "<img data-src=\"a.png\" alt=\"x\">",
            None,
            "no image tag",
        ),
    ] {
        let dir = project(&[("site/index.html", &whole("", body))]);
        write(dir.path(), "site/a.png", bytes);
        if let Some(path) = more {
            write(dir.path(), path, "x");
        }
        commit(dir.path());
        let output = proposed(&dir, "site");
        assert!(files(&output).is_empty(), "{reason}: {}", said(&output));
        let left = left(&output, "large-asset");
        assert!(left.contains(reason), "{reason}: {left}");
        assert!(!left.contains("no fix for it"), "{left}");
    }
    let dir = project(&[("site/index.html", &whole("", &image.replace("png", "jpg")))]);
    write(dir.path(), "site/a.jpg", vec![0; 300_000]);
    commit(dir.path());
    let left = left(&proposed(&dir, "site"), "large-asset");
    assert!(left.contains("losing detail"), "{left}");
}

#[test]
fn a_half_transparent_picture_that_a_browser_may_draw_otherwise_needs_a_yes() {
    let image = "<img src=\"a.png\" alt=\"x\" width=\"640\" height=\"640\">";
    for (color, alpha, is_safe) in [(0, 128, true), (1, 128, false), (1, 255, true)] {
        let dir = project(&[("site/index.html", &whole("", image))]);
        let (palette, clear) = (vec![color; 768], vec![alpha; 256]);
        let picture = heavy(&[(b"PLTE", &palette), (b"tRNS", &clear)]);
        write(dir.path(), "site/a.png", &picture);
        commit(dir.path());
        let args = ["site", "--static-only", "--fix", "--output-format", "json"];
        let output = rasp(dir.path(), &args, &[]);
        let page = read(dir.path(), "site/index.html");
        assert_eq!(page.contains("a.webp"), is_safe, "{}", said(&output));
        let left = left(&output, "large-asset");
        assert_eq!(left.contains("one step of 255"), !is_safe, "{left}");
        drop(rasp(dir.path(), &[&args[..], &["--unsafe"]].concat(), &[]));
        assert!(has_webp(dir.path(), "site/a.webp", &picture));
    }
}

#[test]
fn a_style_or_a_script_that_reads_the_address_needs_a_yes() {
    let image = "<img id=\"big\" src=\"a.png\" alt=\"x\" width=\"640\" height=\"640\">";
    for (head, tail) in [
        ("<style>img[src$=\".png\"]{ border: 0 }</style>\n", ""),
        ("", "<script>big.src = big.src.replace('a', 'b')</script>"),
        ("", "<script src=\"https://cdn.example/a.js\"></script>"),
    ] {
        let page = whole(head, &format!("{image}{tail}"));
        let dir = project(&[("site/index.html", &page)]);
        write(dir.path(), "site/a.png", heavy(&[]));
        commit(dir.path());
        let args = ["site", "--static-only", "--fix", "--output-format", "json"];
        let output = rasp(dir.path(), &args, &[]);
        assert!(!read(dir.path(), "site/index.html").contains("webp"));
        assert!(
            left(&output, "large-asset").contains("--unsafe"),
            "{}",
            said(&output)
        );
    }
}

#[test]
fn a_built_site_gets_the_webp_in_its_source() {
    let image = "<img src=\"/a.png\" alt=\"x\" width=\"640\" height=\"640\">";
    let page = whole("", image);
    let dir = project(&[
        ("package.json", r#"{"scripts":{"build":"make-site"}}"#),
        (".gitignore", "dist/\n"),
        ("src/index.html", &page),
        ("dist/index.html", &page),
    ]);
    let picture = heavy(&[]);
    write(dir.path(), "public/a.png", &picture);
    write(dir.path(), "dist/a.png", &picture);
    commit(dir.path());
    let build = "rm -rf dist; mkdir dist; cp src/index.html public/* dist/";
    let output = fix(&dir, "dist", build);
    assert_eq!(count(&output, "fixed"), 1, "{}", said(&output));
    assert_eq!(
        read(dir.path(), "src/index.html"),
        page.replace("png", "webp")
    );
    assert!(has_webp(dir.path(), "public/a.webp", &picture));
    assert!(!dir.path().join("public/a.png").exists());
    assert_eq!(report(&output)["static"].as_array().unwrap().len(), 0);
}

#[test]
fn a_build_that_needs_the_png_brings_everything_back() {
    let page = whole(
        "",
        "<img src=\"/a.png\" alt=\"x\" width=\"640\" height=\"640\">",
    );
    let dir = project(&[
        ("package.json", r#"{"scripts":{"build":"make-site"}}"#),
        (".gitignore", "dist/\n"),
        ("src/index.html", &page),
        ("dist/index.html", &page),
    ]);
    let picture = heavy(&[]);
    write(dir.path(), "public/a.png", &picture);
    write(dir.path(), "dist/a.png", &picture);
    commit(dir.path());
    let before = untouched(&dir, "dist");
    let build =
        "test -e public/a.p* && rm -rf dist && mkdir dist && cp src/index.html public/* dist/";
    let output = fix(&dir, "dist", build);
    assert_eq!(count(&output, "undone"), 1, "{}", said(&output));
    assert!(before == untouched(&dir, "dist"), "{}", said(&output));
}

#[cfg(unix)]
#[test]
fn a_stopped_run_brings_the_pictures_back() {
    for signal in ["TERM", "KILL"] {
        let page = whole(
            "",
            "<img src=\"/a.png\" alt=\"x\" width=\"640\" height=\"640\">",
        );
        let dir = project(&[
            ("package.json", r#"{"scripts":{"build":"make-site"}}"#),
            (".gitignore", "dist/\n"),
            ("src/index.html", &page),
            ("dist/index.html", &page),
        ]);
        let picture = heavy(&[]);
        write(dir.path(), "public/a.png", &picture);
        write(dir.path(), "dist/a.png", &picture);
        commit(dir.path());
        let before = untouched(&dir, "dist");
        let good = "rm -rf dist; mkdir dist; cp src/index.html public/* dist/";
        let build = format!(
            "{good}; if test ! -e public/a.png; then test -e public/a.webp && touch dist/seen; kill -{signal} $PPID; sleep 1; fi"
        );
        let output = fix(&dir, "dist", &build);
        assert!(!output.status.success(), "{}", said(&output));
        assert!(dir.path().join("dist/seen").exists(), "{}", said(&output));
        if signal == "KILL" {
            assert!(!dir.path().join("public/a.png").exists(), "still away");
            let output = rasp(
                dir.path(),
                &["dist", "--static-only", "--fix", "--build", "false"],
                &[],
            );
            assert!(
                said(&output).contains("1 picture back"),
                "{}",
                said(&output)
            );
        }
        assert!(
            before == untouched(&dir, "dist"),
            "{signal}: {}",
            said(&output)
        );
    }
}

#[test]
fn a_fix_without_a_finding_of_its_own_can_be_turned_off() {
    let link = "<a href=\"https://github.com/x\"><svg></svg></a>";
    let dir = project(&[("site/index.html", &whole("", link))]);
    let rules = |text: &str| {
        let text = format!("[audit.web.static.rules]\nlink-name = \"{text}\"\n");
        write(dir.path(), "rasp.toml", text);
    };
    rules("off");
    track(dir.path());
    let output = proposed(&dir, "site");
    assert!(files(&output).is_empty(), "{}", said(&output));
    assert_eq!(left(&output, "link-name"), "");
    rules("warn");
    let output = rasp(dir.path(), &["site", "--static-only"], &[]);
    assert!(
        said(&output).contains("can only be \"off\""),
        "{}",
        said(&output)
    );
}

#[test]
fn a_quote_in_a_line_comment_does_not_hide_the_source() {
    let face = "@font-face{font-family:Pen;src:url(pen.woff2)}";
    let source = format!("// Don't move\r\n{face}\r\n$x: 1; // was {face}\r\n");
    let dir = built(
        &[("src/a.scss", &source), ("dist/a.css", face)],
        &whole("<link rel=\"stylesheet\" href=\"a.css\">", "x"),
    );
    let output = proposed(&dir, "dist");
    assert_eq!(files(&output), ["src/a.scss"], "{}", said(&output));
    let diff = report(&output)["fixes"]["diff"].to_string();
    assert!(diff.contains("+@font-face"), "{diff}");
}

#[test]
fn two_slashes_in_an_address_do_not_hide_what_follows() {
    for address in [
        "data:font/woff2;base64,d09//8A",
        "https://cdn.example/x//y.png",
    ] {
        let sheet = format!(
            ".a{{background:url({address})}}@font-face{{font-family:Pen;src:url(a.woff2)}}"
        );
        let page = whole("<link rel=\"stylesheet\" href=\"a.css\">", "x");
        let dir = project(&[("site/index.html", &page), ("site/a.css", &sheet)]);
        track(dir.path());
        let output = proposed(&dir, "site");
        assert_eq!(files(&output), ["site/a.css"], "{}", said(&output));
    }
}

#[test]
fn an_imported_icon_font_does_not_vouch_for_another_one() {
    let icons =
        "@import url(https://fonts.googleapis.com/css?family=Material+Icons&display=block);";
    let sheet = format!(
        "{icons}@font-face{{font-family:Zed;src:url(zed.woff2)}}.social{{font-family:Zed}}.tw:before{{content:\"\\e600\"}}"
    );
    let page = whole("<link rel=\"stylesheet\" href=\"a.css\">", "x");
    let dir = project(&[("site/index.html", &page), ("site/a.css", &sheet)]);
    track(dir.path());
    let output = proposed(&dir, "site");
    assert!(files(&output).is_empty(), "{}", said(&output));
    assert!(left(&output, "font-display").contains("icon font"));
}

#[test]
fn a_print_style_that_sizes_the_image_needs_a_yes() {
    let sheet = "img{max-width:100%}";
    for (head, safe) in [
        (
            "<link rel=\"stylesheet\" href=\"p.css\" media=\"print\">",
            false,
        ),
        ("<style media=\"print\">img{width:200px;}</style>", false),
        ("<style media=\"print\">@import \"p.css\";</style>", false),
        (
            "<link rel=\"stylesheet\" href=\"q.css\" media=\"print\">",
            false,
        ),
        (
            "<link rel=\"stylesheet\" href=\"https://cdn.example/p.css\" media=\"print\">",
            false,
        ),
        ("<style media=\"print\">nav{display:none;}</style>", true),
        (
            "<link rel=\"stylesheet\" href=\"gone.css\" media=\"print\">",
            false,
        ),
        (
            "<link rel=\"stylesheet\" href=\"bom.css\" media=\"print\">",
            false,
        ),
        (
            "<style media=\"screen\">img{max-width:100%;height:auto}</style><style media=\"print\">img{max-width:100%}</style>",
            false,
        ),
        (
            "<link rel=\"stylesheet\" href=\"p.css\"><link rel=\"stylesheet\" href=\"auto.css\" media=\"screen\">",
            false,
        ),
        (
            "<style>img{max-width:100%}@media screen{img{height:auto}}</style>",
            false,
        ),
        (
            "<style media=\"screen\">img{max-width:100%;height:auto}</style><style media=\"print\">nav{display:none}</style>",
            true,
        ),
        (
            "<link rel=\"stylesheet\" href=\"both.css\" media=\"screen\"><link rel=\"stylesheet\" href=\"both.css\" media=\"print\">",
            true,
        ),
        (
            "<style>@media screen{img{max-width:100%;height:auto}}@media only screen and (max-width:600px){img{width:100%}}</style>",
            true,
        ),
        (
            "<style media=\"screen\">img{max-width:100%;height:auto}body{display:flex;align-items:center}</style><style media=\"print\">nav{display:none}</style>",
            true,
        ),
        (
            "<style media=\"screen\">img{max-width:100%;height:auto}body{display:flex;align-items:center}</style><style media=\"print\">body{display:flex;}</style>",
            false,
        ),
        (
            "<style>p{color:red;}@media screen{img{max-width:100%;height:auto}}</style>",
            true,
        ),
    ] {
        let page = whole(head, "<img src=\"a.png\" alt=\"x\">");
        let dir = project(&[
            ("site/index.html", &page),
            ("site/p.css", sheet),
            ("site/q.css", "@import 'p.css';"),
            ("site/bom.css", "\u{feff}img{max-width:80px}"),
            ("site/auto.css", "img{height:auto}"),
            ("site/both.css", "img{max-width:100%;height:auto}"),
        ]);
        write(dir.path(), "site/a.png", png(300, 200));
        track(dir.path());
        drop(rasp(dir.path(), &["site", "--static-only", "--fix"], &[]));
        let fixed = read(dir.path(), "site/index.html").contains("width=\"300\"");
        assert_eq!(fixed, safe, "{head}");
    }
}

#[test]
fn a_page_in_another_encoding_names_its_fonts() {
    let style = "<style>/* \u{fc} */@font-face{font-family:Pen;src:url(pen.woff2)}</style>";
    let page: Vec<u8> = whole(style, "x").chars().map(|c| c as u8).collect();
    let dir = project(&[]);
    write(dir.path(), "site/index.html", &page);
    track(dir.path());
    let left = left(&proposed(&dir, "site"), "font-display");
    assert_eq!(left, "Pen: its file is not valid UTF-8");
}

#[test]
fn a_stylesheet_in_another_encoding_is_named() {
    let face = "/* \u{fc} */@font-face{font-family:Pen;src:url(pen.woff2)}";
    let latin: Vec<u8> = face.chars().map(|c| c as u8).collect();
    let wide: Vec<u8> = std::iter::once(0xfeff)
        .chain(face.encode_utf16())
        .flat_map(u16::to_le_bytes)
        .collect();
    for sheet in [latin, wide] {
        let page = whole("<link rel=\"stylesheet\" href=\"a.css\">", "x");
        let dir = project(&[("site/index.html", &page)]);
        write(dir.path(), "site/a.css", &sheet);
        track(dir.path());
        let output = proposed(&dir, "site");
        assert!(files(&output).is_empty(), "{}", said(&output));
        let left = left(&output, "font-display");
        assert_eq!(left, "Pen: its file is not valid UTF-8");
    }
}

#[test]
fn a_style_in_a_line_comment_is_not_the_source() {
    let address = "https://fonts.googleapis.com/css2?family=Lora";
    let face = "@font-face{font-family:Pen;src:url(pen.woff2)}";
    let dir = built(
        &[(
            "src/a.scss",
            &format!(
                "// @import url({address});\n// {face}\n@import url({address}&display=swap);\n"
            ),
        )],
        &whole("<link rel=\"stylesheet\" href=\"a.css\">", "x"),
    );
    write(
        dir.path(),
        "dist/a.css",
        format!("@import url({address});{face}"),
    );
    let output = proposed(&dir, "dist");
    assert!(files(&output).is_empty(), "{}", said(&output));
    assert!(
        !left(&output, "font-display").is_empty(),
        "{}",
        said(&output)
    );
}

#[test]
fn a_stylesheet_above_the_page_is_fixed_once() {
    let page = whole("<link rel=\"stylesheet\" href=\"../css/./a.css\">", "x");
    let dir = project(&[
        ("site/one/index.html", &page),
        ("site/two/index.html", &page),
        (
            "site/css/a.css",
            "@font-face{font-family:Pen;src:url(pen.woff2)}",
        ),
    ]);
    track(dir.path());
    let output = proposed(&dir, "site");
    assert_eq!(files(&output), ["site/css/a.css"], "{}", said(&output));
    assert_eq!(count(&output, "planned"), 1, "{}", said(&output));
    assert_eq!(left(&output, "font-display"), "", "{}", said(&output));
}

#[test]
fn copies_of_the_code_of_others_stay() {
    let link = "<a href=\"https://x.example/\" target=\"_blank\">More</a>";
    let page = whole("<link rel=\"stylesheet\" href=\"a.css\">", link);
    let face = "@font-face{font-family:Pen;src:url(pen.woff2)}";
    for folder in [
        "bower_components/lib",
        "node_modules/lib",
        "assets/vendor/lib",
    ] {
        let dir = project(&[("site/index.html", &whole("", link))]);
        write(dir.path(), &format!("site/{folder}/demo.html"), &page);
        write(dir.path(), &format!("site/{folder}/a.css"), face);
        git(dir.path(), &["add", "-Af"]);
        let output = proposed(&dir, "site");
        assert_eq!(files(&output), ["site/index.html"], "{}", said(&output));
        for rule in ["noopener", "font-display"] {
            let reason = left(&output, rule);
            assert!(reason.contains("someone else's code"), "{rule}: {reason}");
        }
    }
}

#[test]
fn a_folder_with_the_name_of_vendored_code_is_fixed_when_the_config_says_so() {
    let page = whole(
        "",
        "<a href=\"https://x.example/\" target=\"_blank\">More</a>",
    );
    let dir = project(&[("site/external/index.html", &page)]);
    track(dir.path());
    let output = proposed(&dir, "site");
    assert!(files(&output).is_empty(), "{}", said(&output));
    let reason = left(&output, "noopener");
    assert!(reason.contains("set vendored = true"), "{reason}");
    write(dir.path(), "rasp.toml", "[files]\nvendored = true\n");
    let output = proposed(&dir, "site");
    assert_eq!(
        files(&output),
        ["site/external/index.html"],
        "{}",
        said(&output)
    );
}

#[test]
fn links_that_a_script_finds_by_place_need_a_yes() {
    let link = "<link rel=\"stylesheet\" href=\"https://fonts.googleapis.com/css2?family=Inter\">";
    for (script, held) in [
        (
            "document.getElementsByTagName('link')[1].href = 'dark.css'",
            true,
        ),
        (
            "const all = document.querySelectorAll('head > link'); all[1].remove()",
            true,
        ),
        ("document.querySelector(\"link\").remove()", true),
        (
            "const [font, theme] = document.querySelectorAll('link'); theme.href = 'dark.css'",
            true,
        ),
        (
            "document.querySelector('link[href*=\"fonts\"]').media = 'all'",
            true,
        ),
        (
            "document.querySelector('link[rel=\"stylesheet\"]').media = 'all'",
            false,
        ),
        ("$('head link:first').remove()", true),
        (
            "document.getElementsByTagName('head')[0].children[4].remove()",
            true,
        ),
        (
            "document.querySelectorAll('link').forEach((l, i) => { if (i === 1) l.remove() })",
            true,
        ),
        (
            "const [first] = Array.from(document.querySelectorAll('link')); first.remove()",
            true,
        ),
        (
            "for (const l of document.getElementsByTagName('link')) log(l.href); x.slice(1)",
            false,
        ),
        (
            "const n = 1; document.getElementsByTagName('link')[n].href = 'dark.css'",
            true,
        ),
        (
            "l = document.createElement('link'); s = document.getElementsByTagName('script')[0]; s.before(l)",
            false,
        ),
        ("document.querySelector('.nav-link').click()", false),
    ] {
        needs_a_yes("preconnect", &whole(link, "x"), script, held);
    }
}

#[test]
fn a_font_link_that_a_script_finds_by_its_address_needs_a_yes() {
    let address = "//fonts.googleapis.com/css?family=Pen:400";
    let page = whole(
        &format!("<link rel=\"stylesheet\" href=\"{address}\">"),
        "x",
    );
    for (script, held) in [
        (
            format!("document.querySelector('link[href=\"{address}\"]').title = 'x'"),
            true,
        ),
        (
            "document.querySelector('[href$=\"family=Pen:400\"]').title = 'x'".to_owned(),
            true,
        ),
        ("load('https://fonts.googleapis.com/css')".to_owned(), false),
        (
            format!(
                "const url = '{address}'; document.querySelector(`link[href=\"${{url}}\"]`).title = 'x'"
            ),
            true,
        ),
        (
            format!(
                "for (const l of links) if (l.getAttribute('href') === '{address}') l.title = 'x'"
            ),
            true,
        ),
        (
            format!("jsx(\"link\", {{rel: \"stylesheet\", href: \"{address}\"}})"),
            false,
        ),
        (
            format!("l = document.createElement('link'); l.href = '{address}'"),
            false,
        ),
    ] {
        let reason = without_a_yes("font-display", &page, &script);
        assert_eq!(!reason.is_empty(), held, "{script}: {reason}");
    }
}

#[test]
fn a_font_is_found_past_a_nameless_package_and_in_capitals() {
    let rule = "@FONT-FACE{font-family:Pen;src:url(pen.woff2)}";
    let link = "<link rel=\"stylesheet\" href=\"/pen.css\"></head>";
    let page = BUILT.replace("</head>", link);
    let dir = built(
        &[
            (
                "package.json",
                r#"{"name":"x","scripts":{"build":"make-site"}}"#,
            ),
            ("src/package.json", r#"{"type":"module"}"#),
            ("src/pen.css", rule),
            ("dist/pen.css", rule),
        ],
        &page,
    );
    let output = proposed(&dir, "dist");
    assert!(
        files(&output).contains(&"src/pen.css".to_owned()),
        "{}",
        said(&output)
    );
}

#[test]
fn a_width_that_only_screens_get_does_not_settle_the_print() {
    let page = whole(
        "<style>img{height:auto;}</style><style media=\"screen\">.logo{width:120px;}</style>",
        "<img class=\"logo\" src=\"a.png\" alt=\"x\" height=\"40\">",
    );
    let dir = project(&[("site/index.html", &page)]);
    write(dir.path(), "site/a.png", png(900, 600));
    track(dir.path());
    drop(rasp(dir.path(), &["site", "--static-only", "--fix"], &[]));
    assert_eq!(read(dir.path(), "site/index.html"), page);
}

#[test]
fn a_component_called_title_hides_no_style() {
    let rule = "@font-face{font-family:Pen;src:url(pen.woff2)}";
    let link = "<link rel=\"stylesheet\" href=\"/pen.css\"></head>";
    let source = format!("<Title />\n<style is:global>{rule}</style>\n");
    let dir = built(
        &[("src/pages/index.astro", &source), ("dist/pen.css", rule)],
        &BUILT.replace("</head>", link),
    );
    let output = proposed(&dir, "dist");
    assert!(
        files(&output).contains(&"src/pages/index.astro".to_owned()),
        "{}",
        said(&output)
    );
}

#[test]
fn meta_tags_that_a_script_finds_by_place_need_a_yes() {
    let page = whole("", "x").replace("<meta charset=\"utf-8\">", "");
    for (script, held) in [
        (
            "document.getElementsByTagName('meta')[0].content = 'width=320'",
            true,
        ),
        (
            "document.head.firstElementChild.content = 'width=320'",
            true,
        ),
        (
            "head.firstElementChild.focus(); document.head.insertBefore(x, document.head.firstElementChild)",
            false,
        ),
        (
            "for (const meta of document.getElementsByTagName('meta')) log(meta.name)",
            false,
        ),
    ] {
        needs_a_yes("charset", &page, script, held);
    }
}

fn without_a_yes(rule: &str, page: &str, script: &str) -> String {
    let page = page.replace("</body>", &format!("<script>{script}</script></body>"));
    let dir = project(&[("site/index.html", &page)]);
    track(dir.path());
    let arguments = [
        "site",
        "--static-only",
        "--fix",
        "--dry-run",
        "--output-format",
        "json",
    ];
    let output = rasp(dir.path(), &arguments, &[]);
    left(&output, rule)
}

fn needs_a_yes(rule: &str, page: &str, script: &str, held: bool) {
    let reason = without_a_yes(rule, page, script);
    assert_eq!(reason.contains("by its place"), held, "{script}: {reason}");
}

#[test]
fn an_image_on_another_server_says_so() {
    let page = whole("", "<img src=\"https://cdn.example/x.png\" alt=\"x\">");
    let dir = project(&[("site/index.html", &page)]);
    track(dir.path());
    let reason = left(&proposed(&dir, "site"), "image-dimensions");
    assert!(reason.contains("on another server"), "{reason}");
}

#[test]
fn odd_files_are_kept_byte_for_byte_outside_the_fix() {
    let link = "<a href=\"https://o.example/\" target=\"_blank\">für 你好 👩‍👩‍👧</a>";
    let fixed = link.replace("\"_blank\"", "\"_blank\" rel=\"noopener\"");
    let page = whole("", link);
    let filler = "<p>filler text</p>\n".repeat(60_000);
    for (name, before) in [
        ("windows line ends", page.replace('\n', "\r\n")),
        ("a byte order mark", format!("\u{feff}{page}")),
        ("no final newline", page.trim_end().to_owned()),
        ("mixed line ends", page.replacen('\n', "\r\n", 3)),
        (
            "large",
            page.replace("</body>", &format!("{filler}</body>")),
        ),
    ] {
        let dir = project(&[("my site/a b.html", &before)]);
        track(dir.path());
        let output = rasp(dir.path(), &["my site", "--static-only", "--fix"], &[]);
        assert_eq!(
            read(dir.path(), "my site/a b.html"),
            before.replace(link, &fixed),
            "{name}: {}",
            said(&output)
        );
    }
}

#[test]
fn empty_broken_and_binary_pages_stay() {
    let dir = project(&[
        ("site/index.html", &whole("", "x")),
        ("site/empty.html", ""),
        (
            "site/cut.html",
            "<html><head><title>x</title><body><a href=\"https://o.example/\" target=\"_bl",
        ),
        ("site/part.html", "<p>One <a href=\"/x\">two</a>\n"),
    ]);
    write(
        dir.path(),
        "site/latin.html",
        b"<html><head><title>\xe9</title></head><body></body></html>",
    );
    track(dir.path());
    let before = untouched(&dir, "none");
    let output = rasp(dir.path(), &["site", "--static-only", "--fix"], &[]);
    let after = untouched(&dir, "none");
    for name in ["index.html", "empty.html", "part.html", "latin.html"] {
        let path = dir.path().join("site").join(name);
        assert_eq!(before[&path], after[&path], "{name}: {}", said(&output));
    }
}

#[test]
fn every_finding_that_stays_has_a_reason() {
    let page = whole("", "<img src=\"a.gif\" width=\"3\" height=\"2\">")
        .replace("<title>x</title>", "<title></title>");
    let dir = project(&[("site/index.html", &page)]);
    write(dir.path(), "site/a.gif", vec![0; 400_000]);
    track(dir.path());
    let output = rasp(
        dir.path(),
        &["site", "--static-only", "--fix", "--output-format", "json"],
        &[],
    );
    let all = report(&output);
    for finding in all["static"].as_array().unwrap() {
        let rule = finding["rule"].as_str().unwrap();
        assert!(!left(&output, rule).is_empty(), "{rule}: {}", said(&output));
    }
    assert_eq!(left(&output, "large-asset"), "rasp has no fix for it");
    assert_eq!(output.status.code(), Some(1), "the audit still fails");
}

#[test]
fn a_read_only_file_is_named_and_left() {
    let dir = garden();
    track(dir.path());
    let path = dir.path().join("site/index.html");
    let mut rights = std::fs::metadata(&path).unwrap().permissions();
    rights.set_readonly(true);
    std::fs::set_permissions(&path, rights.clone()).unwrap();
    let output = rasp(
        dir.path(),
        &["site", "--static-only", "--fix", "--output-format", "json"],
        &[],
    );
    assert_eq!(read(dir.path(), "site/index.html"), BROKEN, "untouched");
    let reason = left(&output, "charset");
    assert!(reason.contains("read-only"), "{}", said(&output));
    #[expect(
        clippy::permissions_set_readonly_false,
        reason = "Windows cannot delete a read-only file of a temporary folder"
    )]
    rights.set_readonly(false);
    std::fs::set_permissions(&path, rights).unwrap();
}

#[test]
fn flags_that_only_make_sense_with_fix_need_it() {
    let dir = garden();
    for args in [
        &["site", "--static-only", "--dry-run"][..],
        &["site", "--static-only", "--build", "true"],
        &["site", "--fix", "--shard", "1/2"],
    ] {
        let output = rasp(dir.path(), args, &[]);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
    }
}

const BUILT: &str = "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width\"><title>Shop</title></head><body><a class=\"help astro-x1\" href=\"https://help.example/\" target=\"_blank\">Get help</a></body></html>";

fn built(files: &[(&str, &str)], page: &str) -> tempfile::TempDir {
    let dir = project(&[
        ("package.json", r#"{"scripts":{"build":"make-site"}}"#),
        (".gitignore", "dist/\n"),
        ("dist/index.html", page),
    ]);
    for (path, text) in files {
        write(dir.path(), path, text);
    }
    write(dir.path(), "dist/a.png", png(300, 200));
    track(dir.path());
    dir
}

fn proposed(dir: &tempfile::TempDir, site: &str) -> Output {
    let before = untouched(dir, "none");
    let output = rasp(
        dir.path(),
        &[
            site,
            "--static-only",
            "--fix",
            "--unsafe",
            "--dry-run",
            "--output-format",
            "json",
        ],
        &[],
    );
    assert!(before == untouched(dir, "none"), "a dry run writes nothing");
    output
}

fn files(output: &Output) -> Vec<String> {
    let mut files: Vec<String> = report(output)["fixes"]["repairs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|repair| repair["file"].as_str().unwrap().to_owned())
        .collect();
    files.dedup();
    files
}

#[test]
fn newer_edits_in_the_source_are_kept() {
    for (page, source) in [
        (
            "<a class=\"h\" href=\"https://o.example/\" target=\"_blank\">Get</a>",
            "<a class=\"h\" href=\"https://o.example/\" target=\"_blank\" rel=\"nofollow\">Get</a>",
        ),
        (
            "<img class=\"hero\" src=\"/a.png\" alt=\"x\">",
            "<img class=\"hero\" src=\"/a.png\" alt=\"x\" width=\"150\" height=\"100\">",
        ),
        (
            "<img class=\"hero\" src=\"/a.png\" title=\"x\" width=\"3\" height=\"2\">",
            "<img class=\"hero\" src=\"/a.png\" title=\"x\" width=\"3\" height=\"2\" alt=\"A rose\">",
        ),
    ] {
        let dir = built(&[("src/a.astro", source)], &whole("", page));
        let output = proposed(&dir, "dist");
        assert!(files(&output).is_empty(), "{}", said(&output));
    }
}

#[test]
fn a_look_alike_is_not_the_source() {
    let link = "<a class=\"h\" href=\"https://o.example/\" target=\"_blank\">Get</a>\n";
    let page = whole("", link);
    for (alike, text, real) in [
        (
            "README.md",
            link,
            (
                "src/B.astro",
                "<a class={c} href={h} target={t}><slot/></a>\n",
            ),
        ),
        (
            "old/index.html",
            link,
            (
                "src/index.pug",
                "a.h(href=\"https://o.example/\" target=\"_blank\") Get\n",
            ),
        ),
        (
            "old/index.html",
            link,
            (
                "src/index.php",
                "<a class=\"<?= $c ?>\" href=\"https://o.example/\" target=\"_blank\">Get</a>\n",
            ),
        ),
        (
            "old/index.html",
            link,
            (
                "src/a.js",
                "root.innerHTML = `<a class=\"h\" href=\"https://o.example/\" target=\"_blank\">Get</a>`;\n",
            ),
        ),
        (
            "docs/a.md",
            "~~~html\n<a class=\"h\" href=\"https://o.example/\" target=\"_blank\">Get</a>\n~~~\n",
            ("src/a.txt", ""),
        ),
        (
            "docs/a.md",
            "Text\n\n    <a class=\"h\" href=\"https://o.example/\" target=\"_blank\">Get</a>\n",
            ("src/a.txt", ""),
        ),
        (
            "v/a.liquid",
            "{% comment %}<a class=\"h\" href=\"https://o.example/\" target=\"_blank\">Get</a>{% endcomment %}\n",
            ("src/a.txt", ""),
        ),
        (
            "v/a.hbs",
            "{{!-- {{x}} <a class=\"h\" href=\"https://o.example/\" target=\"_blank\">Get</a> --}}\n",
            ("src/a.txt", ""),
        ),
        (
            "packages/b/a.html",
            link,
            ("packages/b/package.json", "{\"name\":\"b\"}"),
        ),
        (
            "themes/b/a.html",
            link,
            ("themes/b/.git", "gitdir: ../../modules/b\n"),
        ),
    ] {
        let dir = built(&[(alike, text)], &page);
        write(dir.path(), real.0, real.1);
        let output = proposed(&dir, "dist");
        assert!(
            files(&output).is_empty(),
            "{alike} {}: {}",
            real.0,
            said(&output)
        );
    }
    let used = built(
        &[
            (
                "package.json",
                r#"{"scripts":{"build":"make-site"},"dependencies":{"b":"*"}}"#,
            ),
            ("packages/b/package.json", r#"{"name":"b"}"#),
            ("packages/b/a.html", link),
        ],
        &page,
    );
    let output = proposed(&used, "dist");
    assert_eq!(
        files(&output),
        ["packages/b/a.html"],
        "a package of the site: {}",
        said(&output)
    );
}

#[test]
fn every_kind_of_source_is_found() {
    for (name, source) in [
        (
            "src/pages/index.astro",
            "---\nconst a = 1 < 2;\n---\n<a class=\"help\" href=\"https://help.example/\" target=\"_blank\">Get help</a>\n",
        ),
        (
            "src/App.vue",
            "<template>\n  <a class=\"help\" :href=\"url\" target=\"_blank\">Get help</a>\n</template>\n",
        ),
        (
            "src/App.svelte",
            "<script>\n  let url;\n</script>\n\n<a class=\"help\" href={url} target=\"_blank\">Get help</a>\n",
        ),
        (
            "views/page.njk",
            "{% block body %}\n<a class=\"help\" href=\"{{ url }}\" target=\"_blank\">Get help</a>\n{% endblock %}\n",
        ),
        (
            "content/page.md",
            "# Shop\n\n<a class=\"help\" href=\"https://help.example/\" target=\"_blank\">Get help</a>\n",
        ),
        (
            "public/index.html",
            "<a class=\"help\" href=\"https://help.example/\" target=\"_blank\">Get help</a>\n",
        ),
    ] {
        let dir = project(&[
            ("package.json", "{\"scripts\":{\"build\":\"make-site\"}}"),
            ("dist/index.html", BUILT),
            (name, source),
        ]);
        track(dir.path());
        let output = proposed(&dir, "dist");
        assert_eq!(files(&output), [name], "{}", said(&output));
        let diff = report(&output)["fixes"]["diff"]
            .as_str()
            .unwrap()
            .to_owned();
        assert!(
            diff.contains("target=\"_blank\" rel=\"noopener\">Get help</a>"),
            "{diff}"
        );
    }
}

#[test]
fn a_file_that_says_it_is_generated_is_left_alone() {
    let source = "<!-- Generated by make-site. DO NOT EDIT -->\n<a class=\"help\" href=\"https://help.example/\" target=\"_blank\">Get help</a>\n";
    let dir = project(&[
        ("package.json", "{\"scripts\":{\"build\":\"make-site\"}}"),
        ("dist/index.html", BUILT),
        ("src/a.astro", source),
    ]);
    track(dir.path());
    let output = proposed(&dir, "dist");
    assert!(files(&output).is_empty(), "{}", said(&output));
}

#[test]
fn a_build_that_git_tracks_is_known_by_the_text_of_its_source() {
    let dir = project(&[
        (
            "docs/index.html",
            "<!doctype html><html><head><title>x</title></head><body><p>The first long sentence of the page.</p><p>The second long sentence of the page.</p></body></html>",
        ),
        (
            "content/index.md",
            "The first long sentence of the page.\n\nThe second long sentence of the page.\n",
        ),
    ]);
    let built = read(dir.path(), "docs/index.html");
    track(dir.path());
    let output = rasp(dir.path(), &["docs", "--static-only", "--fix"], &[]);
    assert_eq!(
        read(dir.path(), "docs/index.html"),
        built,
        "{}",
        said(&output)
    );
}

#[cfg(unix)]
#[test]
fn links_are_not_followed_to_the_file_they_name() {
    let page = "<html><head><title>x</title></head><body></body></html>";
    let dir = project(&[("site/index.html", BUILT), ("elsewhere.html", page)]);
    let link = |target: &str, name: &str| {
        std::os::unix::fs::symlink(target, dir.path().join(name)).unwrap();
    };
    link("../elsewhere.html", "site/linked.html");
    link("nowhere.html", "site/broken.html");
    link("nowhere.png", "site/broken.png");
    track(dir.path());
    let output = rasp(dir.path(), &["site", "--static-only", "--fix"], &[]);
    let out = said(&output);
    assert!(!out.contains("No such file"), "{out}");
    assert_eq!(read(dir.path(), "elsewhere.html"), page, "{out}");
    assert!(dir.path().join("site/linked.html").is_symlink(), "link");
    assert_ne!(read(dir.path(), "site/index.html"), BUILT, "{out}");
}

#[test]
fn two_places_that_look_the_same_are_reported_and_not_edited() {
    let link = "<a class=\"help\" href=\"https://help.example/\" target=\"_blank\">Get help</a>\n";
    let dir = project(&[
        ("package.json", "{\"scripts\":{\"build\":\"make-site\"}}"),
        ("dist/index.html", BUILT),
        ("src/a.astro", link),
        ("src/b.astro", &format!("\n{link}")),
        ("ignored/c.astro", link),
        (".gitignore", "ignored/\n"),
    ]);
    track(dir.path());
    let output = proposed(&dir, "dist");
    assert!(files(&output).is_empty(), "{}", said(&output));
    let all = report(&output)["fixes"]["left"].clone();
    let places: Vec<String> = all
        .as_array()
        .unwrap()
        .iter()
        .find(|left| left["rule"] == "noopener")
        .unwrap()["places"]
        .as_array()
        .unwrap()
        .iter()
        .map(|place| format!("{}:{}", place["file"].as_str().unwrap(), place["line"]))
        .collect();
    assert_eq!(places, ["src/a.astro:1", "src/b.astro:2"], "{all}");
}

#[test]
fn a_source_tag_that_makes_different_elements_is_left_alone() {
    let source = "{items.map((item) => <img class=\"card\" src={item.src} alt=\"\" />)}\n";
    let dir = project(&[
        ("package.json", "{\"scripts\":{\"build\":\"make-site\"}}"),
        (
            "dist/index.html",
            &whole(
                "",
                "<img class=card src=/a.png alt=\"\"><img class=card src=/b.png alt=\"\">",
            ),
        ),
        ("src/a.astro", source),
    ]);
    write(dir.path(), "dist/a.png", png(10, 10));
    write(dir.path(), "dist/b.png", png(20, 10));
    track(dir.path());
    let output = proposed(&dir, "dist");
    assert!(files(&output).is_empty(), "{}", said(&output));
    let reason = left(&output, "image-dimensions");
    assert!(reason.contains("the source fills in the image"), "{reason}");
}

#[cfg(unix)]
mod lighthouse {
    use std::os::unix::fs::PermissionsExt as _;

    use super::{count, png, project, rasp, read, report, said, track, write};

    const FAKE: &str = r#"#!/bin/sh
here=$(dirname "$0")
while IFS= read -r line; do
url=$(printf '%s' "$line" | sed 's/.*"url":"\([^"]*\)".*/\1/')
page="$here/site/index.html"
echo x >> "$here/log"
speed=0.80
grep -q defer "$page" && speed=$(cat "$here/speed")
[ -f "$here/noise" ] && [ "$(wc -l < "$here/log")" -eq 3 ] && speed=0.50
access=0.90
grep -q 'aria-labelledby' "$page" && access=$(cat "$here/access")
large=
grep -qs 'minify: false' "$here/vite.config.js" && large='{"url":"'$url'a.js","wastedBytes":4000}'
tr -d '\n' <<JSON
{"report":{"lighthouseVersion":"13.9.0","requestedUrl":"$url","finalDisplayedUrl":"$url","runWarnings":[],
"categories":{"performance":{"score":$speed,"auditRefs":[]},"accessibility":{"score":$access,"auditRefs":[]},
"best-practices":{"score":1,"auditRefs":[]},"seo":{"score":1,"auditRefs":[]}},
"audits":{"largest-contentful-paint":{"numericValue":1000},
"network-requests":{"details":{"items":[{"url":"$url","statusCode":200,"resourceType":"Document","transferSize":2048},{"url":"https://cdn.example/a.woff2","statusCode":200,"resourceType":"Font","transferSize":10}]}},
"unminified-javascript":{"score":0.5,"details":{"items":[$large]}},
"network-dependency-tree-insight":{"score":0,"details":{"type":"list","items":[{"type":"list-section","value":{"type":"table","items":[{"origin":"https://cdn.example","wastedMs":300}]}}]}}}}}
JSON
echo
done
"#;

    const PAGE: &str = "<!doctype html>\n<html lang=\"en\">\n<head>\n  <meta charset=\"utf-8\">\n  <meta name=\"viewport\" content=\"width=device-width\">\n  <title>x</title>\n  <script src=\"a.js\"></script>\n</head>\n<body>\n<input aria-labeledby=\"p\">\n<p id=\"p\">Text</p>\n</body>\n</html>\n";

    fn setup(speed: &str, access: &str) -> tempfile::TempDir {
        let dir = project(&[
            ("site/index.html", PAGE),
            ("site/a.js", "window.a = 1;"),
            ("speed", speed),
            ("access", access),
            ("chrome", ""),
            (
                "rasp.toml",
                "[audit.web]\nform-factors = [\"mobile\"]\nruns = 1\n",
            ),
        ]);
        write(dir.path(), "site/a.png", png(300, 200));
        write(dir.path(), "fake", FAKE);
        std::fs::set_permissions(
            dir.path().join("fake"),
            std::fs::Permissions::from_mode(0o755),
        )
        .unwrap();
        track(dir.path());
        dir
    }

    fn run(dir: &tempfile::TempDir) -> std::process::Output {
        rasp(
            dir.path(),
            &[
                "site",
                "--chrome",
                "chrome",
                "--no-cache",
                "--fix",
                "--unsafe",
                "--output-format",
                "json",
            ],
            &[("RASP_LIGHTHOUSE", &dir.path().join("fake"))],
        )
    }

    #[test]
    fn scores_rise_and_the_origin_that_lighthouse_names_is_connected_early() {
        let dir = setup("0.95", "1");
        let output = run(&dir);
        let page = read(dir.path(), "site/index.html");
        for part in [
            "<link rel=\"preconnect\" href=\"https://cdn.example\" crossorigin>",
            "<script src=\"a.js\" defer>",
            "aria-labelledby",
        ] {
            assert!(page.contains(part), "{part}: {page}\n{}", said(&output));
        }
        let scores = report(&output)["fixes"]["scores"].clone();
        assert_eq!(scores.as_array().unwrap().len(), 2, "{scores}");
        drop(run(&dir));
        assert_eq!(read(dir.path(), "site/index.html"), page, "twice");
    }

    #[test]
    fn a_stop_puts_the_files_back_before_it_waits_for_chrome() {
        super::signals::are_heard();
        let dir = setup("0.95", "1");
        let slow = FAKE.replace(
            "echo x >>",
            "if grep -q defer \"$page\"; then trap '' TERM; kill -TERM $PPID; sleep 1; cp \"$page\" \"$here/seen\"; sleep 1; exit; fi\necho x >>",
        );
        write(dir.path(), "fake", slow);
        let output = run(&dir);
        assert_eq!(output.status.code(), None, "{}", said(&output));
        assert_eq!(read(dir.path(), "seen"), PAGE, "{}", said(&output));
        assert_eq!(read(dir.path(), "site/index.html"), PAGE);
    }

    #[test]
    fn a_fix_that_lowers_a_score_is_undone_and_the_others_stay() {
        for (speed, access, gone, kept, reason) in [
            (
                "0.95",
                "0.5",
                "aria-labelledby",
                "defer",
                "went from 90 to 50",
            ),
            ("0.6", "1", "defer", "aria-labelledby", "went from 80 to 60"),
        ] {
            let dir = setup(speed, access);
            let output = run(&dir);
            let page = read(dir.path(), "site/index.html");
            assert!(!page.contains(gone), "{gone}: {page}\n{}", said(&output));
            assert!(page.contains(kept), "{kept}: {page}\n{}", said(&output));
            assert_eq!(count(&output, "undone"), 1, "{}", said(&output));
            assert!(said(&output).contains(reason), "{}", said(&output));
        }
    }

    #[test]
    fn minifying_is_turned_on_when_lighthouse_finds_files_that_are_not_minified() {
        let config = "export default { build: { minify: false } };\n";
        let dir = setup("0.95", "1");
        write(dir.path(), "vite.config.js", config);
        write(dir.path(), ".gitignore", "dist/\n");
        write(dir.path(), "index.html", super::whole("", "x"));
        write(dir.path(), "public/a.js", "window.a = 1;");
        track(dir.path());
        let output = rasp(
            dir.path(),
            &[
                "dist",
                "--chrome",
                "chrome",
                "--no-cache",
                "--fix",
                "--unsafe",
                "--build",
                super::COPY,
                "--output-format",
                "json",
            ],
            &[("RASP_LIGHTHOUSE", &dir.path().join("fake"))],
        );
        assert_eq!(
            read(dir.path(), "vite.config.js"),
            config.replace("false", "true"),
            "{}",
            said(&output)
        );
        assert_eq!(count(&output, "fixed"), 2, "{}", said(&output));
    }

    #[test]
    fn one_slow_run_does_not_undo_a_fix() {
        let dir = setup("0.95", "1");
        write(dir.path(), "noise", "");
        let output = run(&dir);
        assert_eq!(count(&output, "undone"), 0, "{}", said(&output));
    }
}

#[test]
fn a_folder_built_from_files_that_rasp_cannot_read_is_not_edited() {
    let text = "Water the roses early in the morning, before the sun is high.";
    let page = whole(
        "",
        &format!("<p>{text}</p><a href=\"https://x.example/\" target=\"_blank\">More</a>"),
    );
    for (path, source) in [
        ("views/index.pug", format!("p {text}\n")),
        ("content/index.adoc", format!("= Roses\n\n{text}\n")),
        (
            "src/index.php",
            format!("<?php head(); ?>\n<p>{text}</p>\n"),
        ),
        ("content/index.md", format!("# Roses\n\n{text}\n")),
        (
            "content/roses.json",
            format!("{{ \"text\": \"{text}\" }}\n"),
        ),
        (
            "Makefile",
            "docs: src\n\tpandoc src/a.md -o docs/index.html\n\ttool src docs\n".to_owned(),
        ),
    ] {
        let dir = project(&[("docs/index.html", &page), (path, &source)]);
        track(dir.path());
        let output = rasp(dir.path(), &["docs", "--static-only", "--fix"], &[]);
        assert_eq!(output.status.code(), Some(2), "{path}: {}", said(&output));
        assert!(said(&output).contains("--build"), "{path}");
        assert_eq!(read(dir.path(), "docs/index.html"), page, "{path}");
    }
    let dir = project(&[
        ("docs/index.html", &page),
        (
            "package.json",
            r#"{"scripts":{"start":"http-server docs","build":"tsc"}}"#,
        ),
        ("README.md", text),
    ]);
    track(dir.path());
    drop(rasp(dir.path(), &["docs", "--static-only", "--fix"], &[]));
    assert!(
        read(dir.path(), "docs/index.html").contains("noopener"),
        "written by hand"
    );
}

#[test]
fn scripts_of_one_page_change_together_or_not_at_all() {
    let head = |scripts: &str| {
        format!(
            "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width\">\n<title>x</title>\n{scripts}</head>\n<body>x</body>\n</html>\n"
        )
    };
    let (one, two, three) = (
        "<script src=\"one.js\"></script>\n",
        "<script src=\"two.js\"></script>\n",
        "<script src=\"three.js\"></script>\n",
    );
    let dir = project(&[
        ("package.json", r#"{"scripts":{"build":"make-site"}}"#),
        (".gitignore", "dist/\n"),
        ("dist/a.html", &head(&format!("{one}{two}"))),
        ("dist/b.html", &head(&format!("{three}{one}"))),
        ("src/one.njk", one),
        ("src/two.njk", two),
        ("src/three.njk", three),
    ]);
    for name in ["one", "two", "three"] {
        write(dir.path(), &format!("dist/{name}.js"), "window.x = 1;");
    }
    track(dir.path());
    let output = proposed(&dir, "dist");
    assert_eq!(count(&output, "planned"), 3, "{}", said(&output));
    let locked = dir.path().join("src/two.njk");
    let mut rights = std::fs::metadata(&locked).unwrap().permissions();
    rights.set_readonly(true);
    std::fs::set_permissions(&locked, rights).unwrap();
    let output = proposed(&dir, "dist");
    assert_eq!(count(&output, "planned"), 0, "{}", said(&output));
    assert!(left(&output, "render-blocking-script").contains("change together"));
}

#[test]
fn a_source_that_cannot_be_parsed_is_named() {
    let page = whole("", "<img src=\"p.png\" alt=\"A plum\">");
    let image = "<b><img src=\"p.png\" alt=\"A plum\" /></b>";
    let large = format!("const a = {image};\n// {}\n", "x".repeat(1_100_000));
    for (source, reason) in [
        (format!("const a = {image};\nconst = 1;\n"), "cannot parse"),
        (large, "larger than 1 MB"),
    ] {
        let dir = built(&[("src/a.jsx", &source)], &page);
        write(dir.path(), "dist/p.png", png(30, 20));
        let output = proposed(&dir, "dist");
        let why = left(&output, "image-dimensions");
        assert!(why.contains("src/a.jsx"), "{why}");
        if cfg!(feature = "js") || reason.contains("larger") {
            assert!(why.contains(reason), "{why}");
        }
    }
}

#[test]
fn a_header_value_that_the_build_prints_is_hidden() {
    let page = whole(
        "",
        "<a href=\"https://x.example/\" target=\"_blank\">More</a>",
    );
    let dir = built(&[("src/index.html", &page)], &page);
    for build in [
        "grep -q noopener src/index.html && echo $TOKEN && exit 1; mkdir -p dist && cp src/index.html dist/",
        "echo $TOKEN; exit 1",
    ] {
        let secret = Path::new("supersecretvalue");
        let output = rasp(
            dir.path(),
            &[
                "dist",
                "--static-only",
                "--fix",
                "--header-env",
                "X-Token=TOKEN",
                "--build",
                build,
            ],
            &[("TOKEN", secret)],
        );
        let said = said(&output);
        assert!(
            said.contains(" failed in ") && said.contains(" (exit"),
            "{said}"
        );
        assert!(!said.contains("supersecretvalue"), "{said}");
    }
}

#[test]
fn an_audit_waits_for_the_fixes_of_another_call() {
    let page = whole(
        "",
        "<a href=\"https://x.example/\" target=\"_blank\">More</a>",
    );
    let dir = project(&[
        ("site/index.html", &page),
        (
            "rasp.toml",
            "[audit.web]\nbuilt = false\nbuild = \"touch started && sleep 2\"\n",
        ),
    ]);
    track(dir.path());
    let mut child = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("mcp")
        .current_dir(dir.path())
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let call = |id: u8, name: &str| {
        let arguments = serde_json::json!({ "target": "site", "static_only": true });
        serde_json::json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{"name":name,"arguments":arguments}})
    };
    for request in [
        serde_json::json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"t","version":"1"}}}),
        serde_json::json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        call(2, "audit_fix"),
    ] {
        writeln!(stdin, "{request}").unwrap();
    }
    let asked = std::time::Instant::now();
    while !dir.path().join("started").exists() {
        assert!(asked.elapsed().as_secs() < 60, "the build never started");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    writeln!(stdin, "{}", call(3, "audit")).unwrap();
    let lines = std::io::BufRead::lines(std::io::BufReader::new(child.stdout.take().unwrap()));
    let answers: Vec<Value> = lines
        .map(|line| serde_json::from_str::<Value>(&line.unwrap()).unwrap())
        .filter(|answer| answer["id"] == 2 || answer["id"] == 3)
        .take(2)
        .collect();
    drop(stdin);
    assert!(child.wait().unwrap().success(), "clean exit");
    assert_eq!(answers[0]["id"], 2, "{answers:?}");
    assert_eq!(answers[1]["id"], 3, "{answers:?}");
}

fn mcp(dir: &Path, arguments: &Value) -> Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("mcp")
        .current_dir(dir)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    for request in [
        serde_json::json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"t","version":"1"}}}),
        serde_json::json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        serde_json::json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"audit_fix","arguments":arguments}}),
    ] {
        writeln!(stdin, "{request}").unwrap();
    }
    let mut lines = std::io::BufRead::lines(std::io::BufReader::new(child.stdout.take().unwrap()));
    let answer = lines
        .find_map(|line| {
            let answer: Value = serde_json::from_str(&line.unwrap()).unwrap();
            (answer["id"] == 2).then_some(answer)
        })
        .unwrap();
    drop(stdin);
    assert!(child.wait().unwrap().success(), "clean exit");
    answer["result"]["structuredContent"].clone()
}

#[test]
fn the_tool_for_agents_shows_a_diff_first_and_fixes_when_told() {
    let page = whole(
        "",
        "<a href=\"https://x.example/\" target=\"_blank\">More</a>",
    );
    let dir = project(&[("site/index.html", &page)]);
    track(dir.path());
    let mut asked = serde_json::json!({ "target": "site", "static_only": true, "dry_run": true });
    let shown = mcp(dir.path(), &asked);
    assert!(
        shown["diff"].as_str().unwrap().contains("noopener"),
        "{shown}"
    );
    assert_eq!(shown["repairs"][0]["state"], "planned", "{shown}");
    assert_eq!(read(dir.path(), "site/index.html"), page, "a dry run");
    asked["dry_run"] = false.into();
    let done = mcp(dir.path(), &asked);
    assert_eq!(done["repairs"][0]["state"], "fixed", "{done}");
    assert!(read(dir.path(), "site/index.html").contains("rel=\"noopener\""));
}

fn kept(files: &[(&str, &str)], page: &str) -> Option<String> {
    let mut all = vec![("index.html", page)];
    all.extend(files);
    let dir = project(&all);
    write(dir.path(), "a.png", png(600, 400));
    write(dir.path(), "logo.png", png(400, 100));
    track(dir.path());
    let output = rasp(dir.path(), &[".", "--static-only", "--fix"], &[]);
    let after = read(dir.path(), "index.html");
    (after != page).then(|| format!("{after}\n{}", said(&output)))
}

#[test]
fn css_that_the_other_dimension_would_wake_up_is_seen() {
    let image = "<img class=\"i\" src=\"logo.png\" alt=\"x\">";
    for (css, body) in [
        (
            "img{max-width:100%;height:auto}",
            "<img src=\"logo.png\" alt=\"x\" height=\"40\">",
        ),
        (
            ".i{width:auto}",
            "<img class=\"i\" src=\"logo.png\" alt=\"x\" width=\"200\">",
        ),
        (
            ".i{color:red; @media (min-width:1px){max-width:50%}}",
            image,
        ),
        (
            "@layer u{.i{@media (width >= 48rem){ height:2.5rem }}}",
            image,
        ),
        ("img{&.round{border-radius:50%} max-width:50%;}", image),
        ("@MEDIA (min-width:1px){.i{max-width:50%}}", image),
        ("@scope (body){:scope img{max-width:50%}}", image),
        (
            "b{background:url(//x.example/*.png)}.i{max-width:50%}/* x */",
            image,
        ),
        ("b:after{content:\"/*\"}.i{max-width:50%}/* x */", image),
        ("img{width:50%;height:100}", image),
        ("img{width:50%;height:auto}.i{height:revert-layer}", image),
        (".i{content:url(a.png)}", image),
        ("@media print{img{max-width:100% !important}}", image),
    ] {
        let page = whole(&format!("<style>{css}</style>\n"), body);
        assert_eq!(kept(&[], &page), None, "{css}");
    }
    for css in [
        "img{width:50%;height:auto}",
        "b{&.x{ width:3px } color:red}",
        ".i{width:200px;height:50px;@media print{max-width:50%}}",
    ] {
        let page = whole(&format!("<style>{css}</style>\n"), image);
        assert!(kept(&[], &page).is_some(), "{css}");
    }
}

#[test]
fn sizes_that_a_script_brings_need_unsafe() {
    let image = "<div class=\"box\" id=\"b\"><img src=\"a.png\" alt=\"x\"></div>";
    for (head, script, file) in [
        (
            "",
            "<script src=\"https://cdn.tailwindcss.com\"></script>",
            "",
        ),
        (
            "",
            "<script src=\"m.js\"></script>",
            "document.head.insertAdjacentHTML('beforeend', '<style>img{max-width:100%}</style>')",
        ),
        (
            "",
            "<script src=\"m.js\"></script>",
            "t.innerHTML = `<slot></slot>`; s = '::slotted(img){max-width:50%}'",
        ),
        (
            "",
            "<x-card><template shadowrootmode=\"open\"><style>::slotted(img){max-width:50%}</style></template></x-card>",
            "",
        ),
        (
            "",
            "<script type=\"module\">import './m.js'</script>",
            "document.images[0].style.width = '50%'",
        ),
        (
            "<style>.box.open img{max-width:90%}</style>\n",
            "<script src=\"m.js\"></script>",
            "b.classList.add('open')",
        ),
        (
            "<style>.box[data-open=true] img{max-height:100px}</style>\n",
            "<script src=\"m.js\"></script>",
            "b.dataset.open = true",
        ),
        (
            "<style>.full{max-width:50%}</style>\n",
            "<script src=\"m.js\"></script>",
            "const k = 'full'; b.firstChild.classList.toggle(k)",
        ),
    ] {
        let page = whole(head, &format!("{image}\n{script}"));
        assert_eq!(kept(&[("m.js", file)], &page), None, "{head}{script}{file}");
    }
    for (head, script, file) in [
        (
            "<style>.menu.open{max-height:90%}</style>\n",
            "<script src=\"m.js\"></script>",
            "b.classList.add('open')",
        ),
        (
            "",
            "<script async src=\"https://www.googletagmanager.com/gtag/js?id=1\"></script>",
            "",
        ),
    ] {
        let page = whole(head, &format!("{image}\n{script}"));
        assert!(kept(&[("m.js", file)], &page).is_some(), "{head}{script}");
    }
}

#[test]
fn an_aria_name_that_a_script_writes_stays() {
    let page = whole(
        "",
        "<nav id=\"m\" aria-hiden=\"true\"><a href=\"/\">Home</a></nav><script src=\"m.js\"></script>",
    );
    for script in [
        "m.setAttribute('aria-hiden', 'false')",
        "m.removeAttribute(\"aria-hiden\")",
    ] {
        assert_eq!(kept(&[("m.js", script)], &page), None, "{script}");
    }
    assert!(kept(&[("m.js", "go()")], &page).is_some(), "not named");
}

#[test]
fn a_viewport_needs_a_yes() {
    let bare = "<meta name=\"viewport\" content=\"width=device-width\">\n";
    for (meta, wanted) in [
        (
            "",
            "<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">",
        ),
        (
            "<meta name=\"viewport\" content=\"user-scalable=yes\">\n",
            "content=\"width=device-width, initial-scale=1, user-scalable=yes\"",
        ),
    ] {
        let page = whole("", "<p>x</p>").replace(bare, meta);
        assert_eq!(kept(&[], &page), None, "{meta}");
        let dir = project(&[("site/index.html", &page)]);
        track(dir.path());
        let args = ["site", "--static-only", "--fix"];
        let asked = said(&rasp(dir.path(), &args, &[]));
        assert!(asked.contains("as wide as its screen"), "{asked}");
        assert_eq!(read(dir.path(), "site/index.html"), page, "{meta}");
        drop(rasp(
            dir.path(),
            &["site", "--static-only", "--fix", "--unsafe"],
            &[],
        ));
        let fixed = read(dir.path(), "site/index.html");
        assert!(fixed.contains(wanted), "{fixed}");
    }
}

#[test]
fn text_that_is_filled_in_later_is_not_copied() {
    let page = |body: &str| whole("", body).replace("<title>x</title>\n", "");
    for body in [
        "<h1>{{ heading }}</h1>",
        "<h1 x-text=\"name\">Loading</h1>",
        "<h1><span data-i18n=\"home\">Home</span></h1>",
        "<h1 style=\"display: none\">Hidden</h1>",
    ] {
        assert_eq!(kept(&[], &page(body)), None, "{body}");
    }
    for (body, title) in [
        (
            "<h1><ruby>漢字<rp>(</rp><rt>かんじ</rt><rp>)</rp></ruby>の本</h1>",
            "<title>漢字の本</title>",
        ),
        (
            "<h1>Not found<button>Close</button></h1>",
            "<title>Not found</title>",
        ),
    ] {
        let after = kept(&[], &page(body)).unwrap_or_default();
        assert!(after.contains(title), "{after}");
    }
    let figure = |caption: &str| {
        whole(
            "",
            &format!(
                "<figure><img src=\"a.png\" width=\"600\" height=\"400\"><figcaption>{caption}</figcaption></figure>"
            ),
        )
    };
    assert_eq!(kept(&[], &figure("{{ cap }}")), None, "a caption");
    let after = kept(
        &[],
        &figure("A fox <a href=\"#fn1\">[1]</a><button>Zoom</button>"),
    );
    assert!(after.is_some_and(|after| after.contains("alt=\"A fox\"")));
}

#[test]
fn a_hash_in_the_settings_of_the_server_pins_the_styles() {
    let page = whole(
        "<style>@font-face{font-family:Foo;src:url(f.woff2)}</style>\n",
        "x",
    );
    let policy = "Content-Security-Policy: style-src 'sha256-AbCd='";
    for file in ["_headers", "vercel.json", ".htaccess"] {
        assert_eq!(kept(&[(file, policy)], &page), None, "{file}");
    }
    assert!(kept(&[("_headers", "X-A: b")], &page).is_some(), "no hash");
    let icons = whole(
        "<style>@font-face{font-family:\"mysite\";src:url(f.woff2)}\n[class^=\"i-\"]:before{font-family:mysite}.i-home:before{content:\"\\68\"}</style>\n",
        "x",
    );
    assert_eq!(kept(&[], &icons), None, "an icon font");
}

#[test]
fn a_language_that_the_text_does_not_speak_is_not_set() {
    let german =
        "<p>Wir haben das Haus mit dem Garten nicht gefunden, und der Weg war sehr weit.</p>";
    let english = "<p>We have not found the house with the garden, and the way is far for you.</p>";
    let page = |head: &str, body: &str| whole(head, body).replace(" lang=\"en\"", "");
    let locale = "<meta property=\"og:locale\" content=\"en_US\">\n";
    assert_eq!(kept(&[], &page(locale, german)), None, "its own tag");
    assert!(kept(&[], &page(locale, english)).is_some(), "it agrees");
}

#[test]
fn folders_that_git_marks_as_generated_are_not_edited() {
    let page = whole(
        "",
        "<a href=\"https://x.example/\" target=\"_blank\">More</a>",
    );
    for (attributes, edited) in [
        ("docs/** linguist-generated\n", false),
        (
            "docs/** -linguist-generated\nother/** linguist-generated\n",
            true,
        ),
    ] {
        let dir = project(&[("docs/index.html", &page), (".gitattributes", attributes)]);
        track(dir.path());
        drop(rasp(dir.path(), &["docs", "--static-only", "--fix"], &[]));
        let after = read(dir.path(), "docs/index.html");
        assert_eq!(after != page, edited, "{attributes}");
    }
}

#[test]
fn blank_dimensions_count_as_missing_in_the_audit_and_in_the_fix() {
    let page = whole(
        "",
        "<img src=\"a.png\" width=\"\" height=\"\" alt=\"\"><img src=\"a.png\" width=\"50%\" alt=\"\">",
    );
    let after = kept(&[], &page).unwrap();
    assert!(after.contains("width=\"600\" height=\"400\""), "{after}");
}

#[test]
fn words_about_generating_do_not_make_a_page_generated() {
    let link = "<a href=\"https://x.example/\" target=\"_blank\">More</a>";
    for head in [
        "<meta name=\"description\" content=\"Power generated by wind\">\n",
        "<meta name=\"generator\" content=\"Hugo Boss CMS\">\n",
    ] {
        assert!(kept(&[], &whole(head, link)).is_some(), "{head}");
    }
    for head in [
        "<!-- generated by pages.py -->\n",
        "<meta name=\"generator\" content=\"Hugo 0.111\">\n",
        "<meta name=\"generator\" content=\"Hugo Blox Builder 5.9.6\">\n",
        "<meta name=\"generator\" content=\"mkdocs-1.5.3, mkdocs-material-9\">\n",
    ] {
        assert_eq!(kept(&[], &whole(head, link)), None, "{head}");
    }
}

#[cfg(unix)]
#[test]
fn a_build_that_cleans_ignored_files_and_two_built_folders_work() {
    let page = whole(
        "",
        "<a href=\"https://x.example/\" target=\"_blank\">More</a>",
    );
    let dir = project(&[
        (".gitignore", "one/\ntwo/\n.rasp/\n"),
        ("src/a.njk", &page),
        ("src/b.njk", &page.replace("More", "Less")),
        ("one/index.html", &page),
        ("two/index.html", &page.replace("More", "Less")),
    ]);
    track(dir.path());
    let build = "git clean -fdXq; mkdir -p one two; cp src/a.njk one/index.html; cp src/b.njk two/index.html";
    let output = rasp(
        dir.path(),
        &["one", "two", "--static-only", "--fix", "--build", build],
        &[],
    );
    for source in ["src/a.njk", "src/b.njk"] {
        assert!(
            read(dir.path(), source).contains("noopener"),
            "{}",
            said(&output)
        );
    }
}

#[test]
fn a_css_state_or_a_class_that_a_script_changes_never_hides_a_size() {
    let image = "<div class=\"box\" id=\"b\"><img src=\"a.png\" alt=\"x\"></div>";
    for (css, script) in [
        (".box{&.open img{max-width:50%}}", "b.classList.add('open')"),
        ("img:not(:hover){max-width:50%}", ""),
        (
            ".box:not(.open) img{max-width:50%}",
            "b.classList.toggle('open')",
        ),
        (
            "img{width:50%}.box img{ height:auto }",
            "b.classList.remove('box')",
        ),
        (
            ".box.open img{max-width:50%}",
            "jsx('div', { className: t ? 'box open' : 'box' })",
        ),
        (".box.open img{max-width:50%}", "toggle_class(b, 'open', e)"),
    ] {
        let page = whole(
            &format!("<style>{css}</style>\n"),
            &format!("{image}\n<script src=\"m.js\"></script>"),
        );
        assert_eq!(kept(&[("m.js", script)], &page), None, "{css} {script}");
    }
    for script in [
        "<script type=\"importmap\">{\"imports\":{\"tw\":\"https://cdn.example/tw.js\"}}</script><script type=\"module\">import 'tw'</script>",
        "<script>import('./m.js')</script>",
        "<script>j=d.createElement('script');j.src='https://www.googletagmanager.com/gtm.js?id='+i</script>",
    ] {
        let page = whole("", &format!("{image}\n{script}"));
        let module = [("m.js", "document.images[0].style.width = '50%'")];
        assert_eq!(kept(&module, &page), None, "{script}");
    }
}

#[test]
fn a_page_whose_head_is_not_written_gets_its_tags() {
    let page = "<!doctype html>\n<html lang=\"en\"><body><p>Hello</p></body></html>\n";
    let dir = project(&[("site/index.html", page)]);
    track(dir.path());
    drop(rasp(
        dir.path(),
        &["site", "--static-only", "--fix", "--unsafe"],
        &[],
    ));
    let after = read(dir.path(), "site/index.html");
    assert!(
        after.contains("<meta charset=\"utf-8\">") && after.contains("width=device-width"),
        "{after}"
    );
}

#[test]
fn a_manifest_that_describes_the_site_is_not_its_source() {
    let page = whole(
        "",
        "<p>Fast notes for busy people, today and tomorrow.</p><a href=\"https://x.example/\" target=\"_blank\">More</a>",
    );
    let about = "{\"description\":\"Fast notes for busy people, today and tomorrow.\"}";
    let dir = project(&[("web/index.html", &page), ("package.json", about)]);
    track(dir.path());
    drop(rasp(dir.path(), &["web", "--static-only", "--fix"], &[]));
    assert!(read(dir.path(), "web/index.html").contains("noopener"));
}

#[test]
fn a_font_that_stays_as_it_is_has_a_reason() {
    let page = whole("<link rel=\"stylesheet\" href=\"a.css\">\n", "x");
    let face = "@font-face{font-family:Acme;src:url(a.woff2)}";
    for (css, reason) in [
        (
            format!("{face} .a-x:before{{font-family:Acme;content:'x'}}"),
            "icon font",
        ),
        (format!("/* generated by a tool */ {face}"), "generated"),
    ] {
        let dir = project(&[("index.html", &page), ("a.css", &css)]);
        track(dir.path());
        let output = proposed(&dir, ".");
        assert!(left(&output, "font-display").contains(reason), "{css}");
    }
    let css = format!("{face} .icon-list li{{font-family:Acme}}");
    let dir = project(&[("index.html", &page), ("a.css", &css)]);
    track(dir.path());
    assert_eq!(count(&proposed(&dir, "."), "planned"), 1, "a text font");
}

#[test]
fn chosen_pages_keep_script_groups_whole_and_only_report_themselves() {
    let page = |scripts: &str| whole("", "x").replace("</head>", &format!("{scripts}</head>"));
    let shared = "<script src=\"one.js\"></script>\n";
    let more = "<script src=\"two.js\"></script>\n";
    let dir = project(&[
        ("package.json", r#"{"scripts":{"build":"make-site"}}"#),
        (".gitignore", "dist/\n"),
        ("dist/a.html", &page(shared)),
        ("dist/b.html", &page(&format!("{shared}{more}"))),
        ("dist/one.js", "x = 1"),
        ("dist/two.js", "y = 1"),
        ("src/one.njk", shared),
        ("src/two.njk", more),
    ]);
    track(dir.path());
    assert_eq!(count(&proposed(&dir, "dist"), "planned"), 2);
    let output = rasp(
        dir.path(),
        &[
            "dist",
            "--static-only",
            "--fix",
            "--unsafe",
            "--dry-run",
            "--page",
            "/a.html",
            "--output-format",
            "json",
        ],
        &[],
    );
    let text = left(&output, "render-blocking-script");
    if count(&output, "planned") == 0 {
        assert!(text.contains("did not choose"), "{text}");
    }
    let left = &report(&output)["fixes"]["left"];
    assert!(!left.to_string().contains("b.html"), "{left}");
}

#[test]
fn the_reason_for_no_language_says_that_the_text_is_in_another_one() {
    let german =
        "<p>Wir haben das Haus mit dem Garten nicht gefunden, und der Weg war sehr weit.</p>";
    let page = whole("<meta property=\"og:locale\" content=\"en_US\">\n", german)
        .replace(" lang=\"en\"", "");
    let dir = project(&[("index.html", &page)]);
    track(dir.path());
    assert!(left(&proposed(&dir, "."), "html-lang").contains("another one"));
}

#[cfg(unix)]
#[test]
fn a_run_that_is_killed_while_a_build_cleans_the_folder_is_put_back() {
    let page = whole(
        "",
        "<a href=\"https://x.example/\" target=\"_blank\">More</a>",
    );
    let dir = built(&[("src/index.html", &page)], &page);
    write(dir.path(), ".gitignore", "dist/\n.rasp/\n");
    let build = "git clean -fdXq; mkdir -p dist; cp src/index.html dist/; if grep -q noopener src/index.html; then kill -9 $PPID; sleep 1; fi";
    let args = ["dist", "--static-only", "--fix", "--build", build];
    let output = rasp(dir.path(), &args, &[]);
    assert_eq!(output.status.code(), None, "{}", said(&output));
    assert!(read(dir.path(), "src/index.html").contains("noopener"));
    let calm = "mkdir -p dist; cp src/index.html dist/";
    let args = [
        "dist",
        "--static-only",
        "--fix",
        "--page",
        "/none/",
        "--build",
        calm,
    ];
    let output = rasp(dir.path(), &args, &[]);
    assert!(
        said(&output).contains("put 1 file back"),
        "{}",
        said(&output)
    );
    assert_eq!(read(dir.path(), "src/index.html"), page);
}

#[test]
fn a_closed_pipe_with_a_header_stays_silent() {
    let page = whole("", "<img src=\"a.png\">".repeat(3000).as_str());
    let dir = project(&[("site/index.html", &page)]);
    let mut child = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["audit", "web", "site", "--static-only"])
        .args(["--output-format", "json", "--header-env", "X-Token=TOKEN"])
        .env("TOKEN", "supersecretvalue")
        .current_dir(dir.path())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    drop(child.stdout.take());
    let output = child.wait_with_output().unwrap();
    assert_eq!(String::from_utf8_lossy(&output.stderr), "");
}

#[test]
fn a_page_that_a_program_or_a_recipe_writes_is_a_built_page() {
    let page = whole(
        "",
        "<h1>Report</h1>\n<p>Fast notes for busy people, today and tomorrow.</p>\n<p>Nothing else is needed for a good day.</p>\n<a href=\"https://x.example/\" target=\"_blank\">More</a>",
    );
    let body = "<p>Fast notes for busy people, today and tomorrow.</p>\n<p>Nothing else is needed for a good day.</p>";
    let program = format!("PAGE = \"\"\"{body}\"\"\"\n");
    for (name, text) in [
        ("gen.py", program.as_str()),
        ("gen.rb", program.as_str()),
        ("src/main.rs", program.as_str()),
        ("notes.typ", program.as_str()),
        ("notes.xsl", body),
        ("guide.md", body),
        (
            "Makefile",
            "docs/index.html: page.in head.in\n\tcat head.in page.in > docs/index.html\n",
        ),
        ("Makefile", "all:\n\tpandoc guide.rst -o docs/index.html\n"),
        (
            "package.json",
            "{\"scripts\":{\"build\":\"node build.js > docs/index.html\"}}",
        ),
        (
            "build.js",
            "fs.writeFileSync('docs/index.html', render())\n",
        ),
        ("scripts/build.sh", "cat page.in > docs/index.html\n"),
        (
            ".github/workflows/p.yml",
            "jobs:\n  a:\n    steps:\n      - run: cat page.in > docs/index.html\n",
        ),
    ] {
        let dir = project(&[("docs/index.html", &page), (name, text)]);
        track(dir.path());
        let output = rasp(dir.path(), &["docs", "--static-only", "--fix"], &[]);
        assert_eq!(read(dir.path(), "docs/index.html"), page, "{name}");
        assert!(!output.status.success(), "{name}: {}", said(&output));
    }
}

#[test]
fn a_program_that_only_reads_or_checks_a_page_does_not_own_it() {
    let page = whole(
        "",
        "<p>Fast notes for busy people, today and tomorrow.</p>\n<a href=\"https://x.example/\" target=\"_blank\">More</a>",
    );
    for (name, text) in [
        ("serve.py", "print(open_page('docs/index.html'))\n"),
        ("scripts/check.sh", "grep -q title docs/index.html\n"),
        ("scripts/copy.sh", "cp docs/index.html /tmp/x.html\n"),
        ("Makefile", "serve:\n\tpython3 -m http.server -d docs\n"),
        (
            ".github/workflows/p.yml",
            "on:\n  push:\n    paths: [docs/index.html]\n",
        ),
    ] {
        let dir = project(&[("docs/index.html", &page), (name, text)]);
        track(dir.path());
        let output = rasp(dir.path(), &["docs", "--static-only", "--fix"], &[]);
        assert!(
            read(dir.path(), "docs/index.html").contains("noopener"),
            "{name}: {}",
            said(&output)
        );
    }
}

#[test]
fn the_journal_is_never_a_part_of_the_site() {
    let lines = "<p>lorem ipsum dolor sit amet</p>\n".repeat(20_000);
    let link = "<a href=\"https://x.example/\" target=\"_blank\">More</a>\n";
    let page = whole("", &format!("{link}{lines}"));
    let dir = project(&[("index.html", &page), ("log.html", &page)]);
    track(dir.path());
    let output = rasp(dir.path(), &[".", "--static-only", "--fix"], &[]);
    assert!(!said(&output).contains("journal"), "{}", said(&output));
    assert!(!said(&output).contains("undone"), "{}", said(&output));
    assert!(read(dir.path(), "index.html").contains("noopener"));
    assert!(read(dir.path(), "log.html").contains("noopener"));
}

#[cfg(unix)]
#[test]
fn cleaning_the_cache_keeps_the_way_back() {
    let page = whole(
        "",
        "<a href=\"https://x.example/\" target=\"_blank\">More</a>",
    );
    let dir = built(&[("src/index.html", &page)], &page);
    let build =
        "cp src/index.html dist/; if grep -q noopener src/index.html; then kill -9 $PPID; fi";
    let args = ["dist", "--static-only", "--fix", "--build", build];
    assert_eq!(rasp(dir.path(), &args, &[]).status.code(), None);
    let cleaned = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["cache", "clean"])
        .env("RASP_CACHE_DIR", dir.path().join("cache"))
        .env("HOME", dir.path())
        .env("XDG_CACHE_HOME", dir.path().join("cache"))
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert!(cleaned.status.success(), "{}", said(&cleaned));
    let args = [
        "dist",
        "--static-only",
        "--fix",
        "--build",
        "cp src/index.html dist/",
    ];
    let output = rasp(dir.path(), &args, &[]);
    assert!(
        said(&output).contains("put 1 file back"),
        "{}",
        said(&output)
    );
}

#[cfg(unix)]
#[test]
fn a_build_that_a_stopped_run_left_running_keeps_the_next_run_out() {
    let page = whole(
        "",
        "<a href=\"https://x.example/\" target=\"_blank\">More</a>",
    );
    let dir = built(&[("src/index.html", &page)], &page);
    let build = "cp src/index.html dist/; if grep -q noopener src/index.html; then kill -9 $PPID; until test -e go || test ! -e dist; do sleep 0.1; done; fi";
    let args = ["dist", "--static-only", "--fix", "--build", build];
    assert_eq!(rasp(dir.path(), &args, &[]).status.code(), None);
    let args = [
        "dist",
        "--static-only",
        "--fix",
        "--build",
        "cp src/index.html dist/",
    ];
    let output = rasp(dir.path(), &args, &[]);
    assert!(!output.status.success());
    assert!(
        said(&output).contains("something that a build started still runs"),
        "{}",
        said(&output)
    );
    write(dir.path(), "go", "");
    let output = rasp(dir.path(), &args, &[]);
    assert!(
        said(&output).contains("put 1 file back"),
        "{}",
        said(&output)
    );
    assert!(read(dir.path(), "src/index.html").contains("noopener"));
}

#[test]
fn tags_are_written_the_way_the_file_writes_them() {
    let closed = "<?xml version=\"1.0\"?>\n<html xmlns=\"http://www.w3.org/1999/xhtml\" lang=\"en\">\n<head>\n<title>A page</title>\n</head>\n<body>\n<p>One<br />two</p>\n</body>\n</html>\n";
    let after = kept(&[], closed).unwrap();
    assert!(after.contains("<meta charset=\"utf-8\" />"), "{after}");
    assert!(!after.contains("scale=1\">"), "{after}");
    let open = closed.replace("<br />", "<br>");
    let after = kept(&[], &open).unwrap();
    assert!(after.contains("<meta charset=\"utf-8\">"), "{after}");
}

#[test]
fn a_font_rule_inside_a_string_stays() {
    let page = whole("<link rel=\"stylesheet\" href=\"a.css\">\n", "x");
    let css = "a::after{content:\"@font-face{font-family:Q;src:url(q.woff2)}\"}\n@font-face {\n  /* k */\n  font-family: X;\n  src: url(x.woff2);\n}\n";
    let dir = project(&[("index.html", &page), ("a.css", css)]);
    track(dir.path());
    drop(rasp(dir.path(), &[".", "--static-only", "--fix"], &[]));
    assert_eq!(
        read(dir.path(), "a.css"),
        css.replace("  /* k */", "  font-display: swap;\n  /* k */")
    );
}

#[test]
fn a_font_that_draws_symbols_on_a_page_stays() {
    for (body, planned) in [
        ("<span class=\"mi\">home</span>", 0),
        ("<i class=\"mi\">&#xe001;</i>", 0),
        ("<span class=\"mi\">Our Home</span>", 1),
    ] {
        let page = whole("<link rel=\"stylesheet\" href=\"a.css\">\n", body);
        let css = "@font-face{font-family:Acme;src:url(a.woff2)} .mi{font-family:Acme}";
        let dir = project(&[("index.html", &page), ("a.css", css)]);
        track(dir.path());
        assert_eq!(count(&proposed(&dir, "."), "planned"), planned, "{body}");
    }
}

#[cfg(unix)]
#[test]
fn a_source_that_the_build_deletes_is_never_called_fixed() {
    let page = whole(
        "",
        "<a href=\"https://x.example/\" target=\"_blank\">More</a>",
    );
    let dir = built(&[("src/index.html", &page)], &page);
    let build =
        "cp src/index.html dist/; if grep -q noopener src/index.html; then rm src/index.html; fi";
    let output = rasp(
        dir.path(),
        &["dist", "--static-only", "--fix", "--build", build],
        &[],
    );
    assert!(!output.status.success(), "{}", said(&output));
    assert_eq!(read(dir.path(), "src/index.html"), page);
}

#[test]
fn a_page_that_does_not_exist_is_an_error_and_a_folder_counts_once() {
    let page = whole(
        "",
        "<a href=\"https://x.example/\" target=\"_blank\">More</a>",
    );
    let dir = project(&[("index.html", &page)]);
    track(dir.path());
    let output = rasp(
        dir.path(),
        &[".", "--static-only", "--fix", "--page", "/nope"],
        &[],
    );
    assert!(!output.status.success());
    assert!(said(&output).contains("--page"), "{}", said(&output));
    let output = rasp(dir.path(), &[".", ".", "--static-only", "--fix"], &[]);
    assert!(said(&output).contains("1 fix made"), "{}", said(&output));
}

const LINK: &str = "<a href=\"https://x.example/\" target=\"_blank\">More</a>";

#[test]
fn a_folder_that_is_only_read_or_copied_from_is_the_source() {
    let page = whole("", LINK);
    for script in [
        "aws s3 sync docs s3://b --delete",
        "pa11y-ci docs",
        "find docs -name *.html | xargs tidy -e",
        "vite docs",
        "esbuild src/app.ts --bundle --outdir=docs",
        "cp -r docs dist",
    ] {
        let package = serde_json::json!({ "scripts": { "check": script } }).to_string();
        let dir = project(&[("docs/index.html", &page), ("package.json", &package)]);
        track(dir.path());
        let output = rasp(dir.path(), &["docs", "--static-only", "--fix"], &[]);
        assert!(
            read(dir.path(), "docs/index.html").contains("noopener"),
            "{script}: {}",
            said(&output)
        );
    }
}

#[test]
fn a_task_in_a_toml_file_can_write_the_folder() {
    let page = whole("", LINK);
    for (file, text, built) in [
        (
            "pyproject.toml",
            "[tool.poe.tasks]\nsite = \"python gen.py docs\"\n",
            true,
        ),
        (
            "mise.toml",
            "[tasks.build]\nrun = [\"tool src -o docs\"]\n",
            true,
        ),
        (
            "mise.toml",
            "[tasks.up]\nrun = \"rsync -a docs/ host:/www\"\n",
            false,
        ),
        ("pyproject.toml", "[project]\nname = \"docs\"\n", false),
    ] {
        let dir = project(&[
            ("docs/index.html", &page),
            ("gen.py", "import sys\n"),
            (file, text),
        ]);
        track(dir.path());
        let output = rasp(dir.path(), &["docs", "--static-only", "--fix"], &[]);
        let edited = read(dir.path(), "docs/index.html") != page;
        assert_eq!(edited, !built, "{text}: {}", said(&output));
    }
}

#[test]
fn a_setting_says_whether_a_folder_is_built() {
    let page = whole("", LINK);
    let made = ("gen.py", "open('docs/index.html', 'w').write(page)\n");
    let dir = project(&[("docs/index.html", &page), made]);
    track(dir.path());
    let run = || rasp(dir.path(), &["docs", "--static-only", "--fix"], &[]);
    let output = run();
    assert_eq!(output.status.code(), Some(2), "{}", said(&output));
    let text = said(&output);
    assert!(
        text.contains("gen.py writes it") && text.contains("built = false"),
        "{text}"
    );
    write(dir.path(), "rasp.toml", "[audit.web]\nbuilt = false\n");
    let output = run();
    assert!(
        read(dir.path(), "docs/index.html").contains("noopener"),
        "{}",
        said(&output)
    );
    let dir = project(&[
        ("docs/index.html", &page),
        ("rasp.toml", "[audit.web]\nbuilt = true\n"),
    ]);
    track(dir.path());
    let output = rasp(dir.path(), &["docs", "--static-only", "--fix"], &[]);
    assert!(
        said(&output).contains("rasp.toml says so"),
        "{}",
        said(&output)
    );
    assert_eq!(read(dir.path(), "docs/index.html"), page);
}

#[test]
fn a_folder_that_git_ignores_needs_its_build() {
    let page = whole("", LINK);
    let dir = project(&[
        ("web/index.html", &page),
        (
            "page.jsx",
            "export const P = () => <a href=\"https://x.example/\" target=\"_blank\">More</a>;\n",
        ),
        (".gitignore", "web/\n"),
    ]);
    track(dir.path());
    let output = rasp(dir.path(), &["web", "--static-only", "--fix"], &[]);
    assert!(
        said(&output).contains("git ignores it"),
        "{}",
        said(&output)
    );
}

#[test]
fn text_that_does_not_name_the_page_or_the_picture_is_not_used() {
    let titled = |head: &str, body: &str| whole(head, body).replace("<title>x</title>\n", "");
    for (head, body) in [
        (
            "<style>.de{ display:none }</style>\n",
            "<h1><span class=\"en\">Welcome</span><span class=\"de\">Willkommen</span></h1>",
        ),
        (
            "",
            "<h1><span lang=\"en\">Welcome</span><span lang=\"de\">Willkommen</span></h1>",
        ),
        ("", "<div hidden><h1>Payment failed</h1></div>"),
        (
            "<style>.hide{ display:none }</style>\n",
            "<h1 class=\"hide\">Error</h1>",
        ),
        ("", "<dialog><h1>Subscribe</h1></dialog>"),
        (
            "",
            "<div class=\"cookie-banner\"><h1>We use cookies</h1></div>",
        ),
        ("", "<h1>Loading...</h1>"),
        (
            "",
            "<h1><img src=\"a.png\" alt=\"Bakery\" width=\"4\" height=\"3\"> Smith</h1>",
        ),
        (
            "",
            "<h1 id=\"t\">Hi</h1><script>document.getElementById('t').textContent = name</script>",
        ),
    ] {
        let dir = project(&[("index.html", &titled(head, body))]);
        track(dir.path());
        let output = proposed(&dir, ".");
        assert!(!left(&output, "document-title").is_empty(), "{body}");
    }
    for caption in [
        "Photo: Jane Doe / Unsplash",
        "\u{a9} 2024 Jane Doe",
        "Click to enlarge",
        "Fig. 1",
    ] {
        let body = format!(
            "<figure><img src=\"a.png\" width=\"4\" height=\"3\"><figcaption>{caption}</figcaption></figure>"
        );
        let dir = project(&[("index.html", &whole("", &body))]);
        track(dir.path());
        assert!(
            !left(&proposed(&dir, "."), "image-alt").is_empty(),
            "{caption}"
        );
    }
}

#[test]
fn more_ways_to_size_an_image_never_hide_from_the_fix() {
    let image = "<div class=\"box\"><img class=\"l\" src=\"a.png\" alt=\"x\"></div>";
    for (css, script) in [
        (
            "@keyframes p{0%{width:100px}50%{width:140px}} .l{animation:p 1s infinite}",
            "",
        ),
        ("", "img.style='width:200px'"),
        ("", "Object.assign(img.style,{maxWidth:'200px'})"),
        ("", "img.style['width']='200px'"),
        ("", "Object.assign(img,{src:'t.png'})"),
        ("", "const s = img.style; s['width'] = '200px'"),
        ("", "const { style } = img; style.display = 'x'"),
        ("img{object-view-box:inset(10%)}", ""),
        (
            ".t-dark img{ width:300px }",
            "document.body.className=`t-${t}`",
        ),
        (".is-open img{ width:300px }", "b.classList.add('is-'+s)"),
        ("\u{feff}img{ width:300px }", ""),
        (".l{contain:size}", ""),
    ] {
        let page = whole(
            "<link rel=\"stylesheet\" href=\"a.css\">\n",
            &format!("{image}\n<script src=\"m.js\"></script>"),
        );
        assert_eq!(
            kept(&[("m.js", script), ("a.css", css)], &page),
            None,
            "{css} {script}"
        );
    }
    let themes = "<link rel=\"stylesheet\" href=\"a.css\">\n<link rel=\"alternate stylesheet\" title=\"b\" href=\"b.css\">\n";
    let files = [
        ("a.css", "img{ width:300px }"),
        ("b.css", "img{height:auto}"),
    ];
    assert_eq!(kept(&files, &whole(themes, image)), None, "another theme");
    let zero = whole("", "<img src=\"a.png\" alt=\"x\" width=\"0\">");
    assert_eq!(kept(&[], &zero), None, "zero");
}

#[test]
fn an_icon_font_is_known_by_the_other_stylesheets() {
    let links =
        "<link rel=\"stylesheet\" href=\"fonts.css\">\n<link rel=\"stylesheet\" href=\"a.css\">\n";
    let face = "@font-face{font-family:Pics6;src:url(p.woff2)}";
    for (css, body, planned) in [
        (".pic::before{font-family:Pics6;content:'x'}", "", 0),
        (
            ":root{--ico:Pics6} .pic{font-family:var(--ico)}",
            "<i class=\"pic\">home</i>",
            0,
        ),
        ("body{font-family:Pics6,serif}", "Our home", 1),
    ] {
        let dir = project(&[
            ("index.html", &whole(links, body)),
            ("fonts.css", face),
            ("a.css", css),
        ]);
        track(dir.path());
        assert_eq!(count(&proposed(&dir, "."), "planned"), planned, "{css}");
    }
}

#[test]
fn a_copied_site_maps_every_page_to_its_own_file() {
    let page = |name: &str| {
        whole("", &format!("<h1>{name}</h1>\n{LINK}"))
            .replace("<title>x</title>", "<title>One</title>")
    };
    let (one, two) = (page("One"), page("Two"));
    let dir = project(&[
        ("public/index.html", &one),
        ("public/more/index.html", &two),
        ("web/index.html", &one),
        ("web/more/index.html", &two),
        (".gitignore", "web/\n"),
    ]);
    track(dir.path());
    let build = "rm -rf web; cp -r public web";
    let output = rasp(
        dir.path(),
        &["web", "--static-only", "--fix", "--build", build],
        &[],
    );
    assert!(said(&output).contains("2 fixes made"), "{}", said(&output));
    for file in ["public/index.html", "public/more/index.html"] {
        assert!(read(dir.path(), file).contains("noopener"), "{file}");
    }
}

#[test]
fn a_build_that_undoes_some_fixes_keeps_the_others() {
    let links: Vec<String> = (0..60)
        .map(|at| {
            let kind = if at % 4 == 0 { "good" } else { "bad" };
            format!("<a href=\"https://{kind}{at}.example/\" target=\"_blank\">{at}</a>")
        })
        .collect();
    let page = whole("", &links.join("\n"));
    let dir = built(&[("src/index.html", &page)], &page);
    let build = "sed '/bad/s/ rel=\"noopener\"//' src/index.html > dist/index.html";
    let output = rasp(
        dir.path(),
        &["dist", "--static-only", "--fix", "--build", build],
        &[],
    );
    assert_eq!(
        read(dir.path(), "src/index.html")
            .matches("noopener")
            .count(),
        15,
        "{}",
        said(&output)
    );
}

#[cfg(unix)]
#[test]
fn a_search_that_runs_out_of_tries_goes_on_in_the_next_run() {
    let page = |at: usize| {
        let kind = if at < 34 { "bad" } else { "good" };
        whole(
            "",
            &format!(
                "<h1>{at}</h1><a href=\"https://{kind}{at}.example/\" target=\"_blank\">x</a>"
            ),
        )
    };
    let pages: Vec<(String, String)> = (0..40)
        .map(|at| (format!("src/p{at}.html"), page(at)))
        .collect();
    let mut files: Vec<(&str, &str)> = pages
        .iter()
        .map(|(name, text)| (name.as_str(), text.as_str()))
        .collect();
    files.push((".gitignore", "web/\n"));
    files.push(("web/p0.html", &pages[0].1));
    let dir = project(&files);
    track(dir.path());
    let build = "if cat src/*.html | grep noopener | grep -q bad; then exit 1; fi; rm -rf web; cp -r src web";
    let mut fixed = Vec::new();
    for _ in 0..4 {
        drop(rasp(
            dir.path(),
            &["web", "--static-only", "--fix", "--build", build],
            &[],
        ));
        fixed.push(
            (0..40)
                .filter(|at| read(dir.path(), &format!("src/p{at}.html")).contains("noopener"))
                .count(),
        );
    }
    assert_eq!(fixed.last(), Some(&6), "{fixed:?}");
}

#[cfg(unix)]
#[test]
fn a_run_that_is_asked_to_stop_puts_the_files_back() {
    signals::are_heard();
    let page = whole("", LINK);
    let dir = built(&[("src/index.html", &page)], &page);
    for signal in ["INT", "TERM"] {
        let build = format!(
            "cp src/index.html dist/; if grep -q noopener src/index.html; then cp src/index.html late; kill -{signal} $PPID; n=0; while [ $n -lt 100 ]; do sleep 0.1; n=$((n+1)); done; fi"
        );
        let output = rasp(
            dir.path(),
            &["dist", "--static-only", "--fix", "--build", &build],
            &[],
        );
        assert_eq!(output.status.code(), None, "{}", said(&output));
        assert_eq!(read(dir.path(), "src/index.html"), page, "{signal}");
        assert!(
            said(&output).contains("so rasp put 1 file back: src/index.html"),
            "{}",
            said(&output)
        );
        let next = || {
            said(&rasp(
                dir.path(),
                &["dist", "--static-only", "--fix", "--build", "false"],
                &[],
            ))
        };
        let late = read(dir.path(), "late");
        assert!(late.contains("noopener"), "{late}");
        write(dir.path(), "src/index.html", &late);
        let text = next();
        assert!(!text.contains("so rasp put"), "{signal}: {text}");
        assert_eq!(read(dir.path(), "src/index.html"), late, "made by hand");
        write(dir.path(), "src/index.html", &page);
        std::fs::remove_file(dir.path().join("late")).unwrap();
    }
}

#[cfg(unix)]
#[test]
fn a_stop_ends_the_build_and_later_edits_are_no_trouble() {
    signals::are_heard();
    let page = whole("", LINK);
    let dir = built(&[("src/index.html", &page)], &page);
    let build = "cp src/index.html dist/; if grep -q noopener src/index.html; then cp src/index.html /dev/null; (sleep 1; cp dist/index.html src/index.html) & kill -TERM $PPID; sleep 20; fi";
    let run = |build: &str| {
        said(&rasp(
            dir.path(),
            &["dist", "--static-only", "--fix", "--build", build],
            &[],
        ))
    };
    drop(run(build));
    std::thread::sleep(std::time::Duration::from_millis(1500));
    assert_eq!(read(dir.path(), "src/index.html"), page, "the build ended");
    let mine = page.replace("More", "Much more");
    write(dir.path(), "src/index.html", &mine);
    let text = run("false");
    assert!(!text.contains("earlier"), "{text}");
    assert_eq!(read(dir.path(), "src/index.html"), mine);
}

#[cfg(unix)]
#[test]
fn a_killed_run_is_put_back_from_another_folder_and_never_over_a_commit() {
    let page = whole("", LINK);
    for committed in [false, true] {
        let dir = project(&[
            ("web/src/index.html", &page),
            ("web/dist/index.html", &page),
            (
                "web/rasp.toml",
                "[audit.web]\ndir = \"dist\"\nbuild = \"cp src/index.html dist/\"\n",
            ),
            ("rasp.toml", "root = true\n"),
            (".gitignore", "dist/\n"),
        ]);
        track(dir.path());
        std::fs::remove_file(dir.path().join("rasp.toml")).unwrap();
        let build = "cd web; cp src/index.html dist/; if grep -q noopener src/index.html; then kill -9 $PPID; fi";
        let output = rasp(
            dir.path(),
            &["web/dist", "--static-only", "--fix", "--build", build],
            &[],
        );
        assert_eq!(output.status.code(), None, "{}", said(&output));
        let edited = read(dir.path(), "web/src/index.html");
        assert!(edited.contains("noopener"));
        if committed {
            track(dir.path());
            git(
                dir.path(),
                &[
                    "-c",
                    "user.name=t",
                    "-c",
                    "user.email=t@example.com",
                    "commit",
                    "-qm",
                    "x",
                ],
            );
        }
        let output = rasp(
            &dir.path().join("web"),
            &["--static-only", "--fix", "--page", "/none/"],
            &[],
        );
        let now = read(dir.path(), "web/src/index.html");
        if committed {
            assert_eq!(now, edited, "{}", said(&output));
            assert!(
                said(&output).contains("committed since"),
                "{}",
                said(&output)
            );
        } else {
            assert_eq!(now, page, "{}", said(&output));
            assert!(
                said(&output).contains("put 1 file back"),
                "{}",
                said(&output)
            );
        }
    }
}

#[test]
fn a_folder_inside_another_one_is_fixed_once() {
    let page = whole("", LINK);
    let dir = project(&[("site/index.html", &page)]);
    track(dir.path());
    let output = rasp(dir.path(), &["site", ".", "--static-only", "--fix"], &[]);
    assert!(said(&output).contains("1 fix made"), "{}", said(&output));
}

#[test]
fn a_generated_folder_inside_a_written_one_is_left() {
    let page = whole("", LINK);
    let package = |script: &str| serde_json::json!({ "scripts": { "docs": script } }).to_string();
    let jsdoc = package("jsdoc src -d docs/api");
    let nyc = package("nyc report --reporter=html --report-dir docs/api");
    for (file, text) in [
        ("package.json", jsdoc.as_str()),
        ("package.json", nyc.as_str()),
        ("Makefile", "api:\n\tpdoc mylib -o docs/api\n"),
        (
            "tools/api.py",
            "OUT = 'docs/api'\nwith open(f'{OUT}/{c}.html','w') as f: f.write(x)\n",
        ),
    ] {
        let dir = project(&[
            ("docs/index.html", &page),
            ("docs/api/a.html", &page),
            (file, text),
        ]);
        track(dir.path());
        let output = rasp(dir.path(), &["docs", "--static-only", "--fix"], &[]);
        let text = said(&output);
        assert!(
            read(dir.path(), "docs/index.html").contains("noopener"),
            "{text}"
        );
        assert_eq!(read(dir.path(), "docs/api/a.html"), page, "{text}");
        assert!(
            text.contains(&format!(
                "{file} writes the file, so the fix belongs in its source"
            )),
            "{text}"
        );
    }
}

#[test]
fn programs_and_settings_that_write_the_folder_are_found() {
    let page = whole("", LINK);
    for files in [
        vec![(
            "build.sh",
            "OUT_DIR=\"docs\"\npython3 tools/render.py plants.csv \"$OUT_DIR\"\n",
        )],
        vec![(
            "build.py",
            "def save(path, text):\n    with open(path, 'w') as f:\n        f.write(text)\n\nsave('docs/index.html', page)\n",
        )],
        vec![
            ("tools/paths.mjs", "export const OUT = 'docs';\n"),
            (
                "tools/build.mjs",
                "import { OUT } from './paths.mjs';\nwriteFileSync(`${OUT}/index.html`, html);\n",
            ),
        ],
        vec![(
            "build.mjs",
            "execSync('pandoc in.md -o docs/index.html');\n",
        )],
        vec![(
            ".gitlab-ci.yml",
            "pages:\n  script:\n    - python3 gen.py --output docs\n",
        )],
        vec![(
            "site/.eleventy.js",
            "module.exports = { dir: { output: '../docs' } };\n",
        )],
    ] {
        let mut all = files.clone();
        all.push(("docs/index.html", &page));
        let dir = project(&all);
        track(dir.path());
        let output = rasp(dir.path(), &["docs", "--static-only", "--fix"], &[]);
        assert_eq!(
            output.status.code(),
            Some(2),
            "{files:?}: {}",
            said(&output)
        );
        assert_eq!(read(dir.path(), "docs/index.html"), page, "{files:?}");
    }
}

#[test]
fn a_class_that_a_script_takes_from_the_page_makes_the_size_unsafe() {
    for (body, script) in [
        (
            "<select id=\"s\"><option value=\"large\">L</option></select>",
            "s.onchange = e => g.className = e.target.value",
        ),
        ("<button>large</button>", "g.classList.add(b.textContent)"),
        ("", "document.body.className = 'on ' + localStorage.size"),
        ("", "g.classList.add('on', state.size)"),
        ("", "$(g).attr('class', size)"),
        (
            "<a href=\"#large\">L</a>",
            "g.setAttribute('class', location.hash.slice(1))",
        ),
        ("", "g.className = ['large', s].join('-')"),
    ] {
        let page = whole(
            "<style>.large img{ width:80% } .large-x img{ width:80% }</style>\n",
            &format!(
                "{body}<div id=\"g\"><img src=\"a.png\" alt=\"x\"></div><script>{script}</script>"
            ),
        );
        assert_eq!(kept(&[], &page), None, "{script}");
    }
}

#[test]
fn a_caption_heading_or_title_about_something_else_is_not_used() {
    for body in [
        "<figure><img src=\"a.png\" width=\"4\" height=\"3\"><table><tr><td>1</td></tr></table><figcaption>Sales by quarter</figcaption></figure>",
        "<figure><img src=\"a.png\" width=\"4\" height=\"3\"><pre>x</pre><figcaption>The main loop</figcaption></figure>",
        "<img src=\"a.png\" width=\"4\" height=\"3\" title=\"IMG_2031.JPG\">",
    ] {
        let dir = project(&[("index.html", &whole("", body))]);
        track(dir.path());
        assert!(
            !left(&proposed(&dir, "."), "image-alt").is_empty(),
            "{body}"
        );
    }
    let titled = |body: &str| whole("", body).replace("<title>x</title>\n", "");
    for body in [
        "<h1>Tea <s>10</s> 8</h1>",
        "<h1>Hello <span data-user>Guest</span></h1><script>document.querySelector('[data-user]').textContent = name</script>",
        "<div id=\"top\"><h1>Guest</h1></div><script>document.getElementById('top').firstElementChild.textContent = name</script>",
        "<div class=\"hero\"><h1>Hello, <span>Guest</span></h1></div><script>document.querySelector('.hero h1 span').textContent = name</script>",
        "<h1 id=\"who\">Guest</h1><script>who.textContent = name</script>",
        "<h1>Inbox (<span id=\"n\">0</span>)</h1><script>document.getElementById('n').textContent = 3</script>",
    ] {
        let dir = project(&[("index.html", &titled(body))]);
        track(dir.path());
        assert!(
            !left(&proposed(&dir, "."), "document-title").is_empty(),
            "{body}"
        );
    }
    let page = titled("<header><h1>Acme Shop</h1></header>");
    let dir = project(&[("index.html", &page), ("tea.html", &page)]);
    track(dir.path());
    let why = left(&proposed(&dir, "."), "document-title");
    assert!(why.contains("also on other pages"), "{why}");
}

#[cfg(unix)]
#[test]
fn a_stop_at_the_end_never_leaves_half_of_the_fixes() {
    signals::are_heard();
    let page = whole("", LINK);
    let names: Vec<String> = (0..120).map(|at| format!("docs/p{at}.html")).collect();
    let files: Vec<(&str, &str)> = names
        .iter()
        .map(|name| (name.as_str(), page.as_str()))
        .collect();
    let dir = project(&files);
    track(dir.path());
    for round in 0..8_u64 {
        let mut child = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["audit", "web", "docs", "--static-only", "--fix"])
            .current_dir(dir.path())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let lines = std::io::BufRead::lines(std::io::BufReader::new(child.stderr.take().unwrap()));
        for line in lines.map_while(Result::ok) {
            if line.contains("auditing again") {
                std::thread::sleep(std::time::Duration::from_millis(round * 12));
                let id = child.id().to_string();
                drop(Command::new("kill").args(["-TERM", &id]).status());
            }
        }
        let status = child.wait().unwrap();
        let fixed = names
            .iter()
            .filter(|name| read(dir.path(), name).contains("noopener"))
            .count();
        assert!(fixed == 0 || fixed == names.len(), "{fixed} in {round}");
        assert!(fixed > 0 || !status.success(), "{round}");
        let left_over = std::fs::read_dir(dir.path().join("docs")).unwrap().count();
        assert_eq!(left_over, names.len(), "{round}");
        for name in &names {
            write(dir.path(), name, &page);
        }
    }
}

#[test]
fn a_generated_part_is_left_wherever_its_maker_stands() {
    let page = whole("", LINK);
    let jsdoc = |to: &str| format!("{{\"scripts\":{{\"api\":\"jsdoc src -d {to}\"}}}}");
    let (near, far) = (jsdoc("api"), jsdoc("docs/api"));
    for (file, text, folder, part, more) in [
        ("package.json", near.as_str(), ".", "api/a.html", ""),
        (
            "docs/package.json",
            near.as_str(),
            "docs",
            "docs/api/a.html",
            "",
        ),
        (
            "package.json",
            far.as_str(),
            "docs",
            "docs/api/a.html",
            "[audit.web]\nbuilt = false\n",
        ),
        (
            "build.sh",
            "OUT=docs/api\r\npandoc a.md -o \"$OUT/a.html\"\r\n",
            "docs",
            "docs/api/a.html",
            "",
        ),
        (
            "package.json",
            "{\"scripts\":{\"build\":\"marked README.md -o about.html\"}}",
            ".",
            "about.html",
            "",
        ),
        (
            "tools/build.mjs",
            "writeFileSync(path.join(__dirname, '../about.html'), html)",
            ".",
            "about.html",
            "",
        ),
    ] {
        let index = if folder == "." {
            "index.html"
        } else {
            "docs/index.html"
        };
        let dir = project(&[
            (file, text),
            (index, &page),
            (part, &page),
            ("rasp.toml", more),
        ]);
        track(dir.path());
        let output = rasp(dir.path(), &[folder, "--static-only", "--fix"], &[]);
        let text = said(&output);
        assert!(
            read(dir.path(), index).contains("noopener"),
            "{file}: {text}"
        );
        assert_eq!(read(dir.path(), part), page, "{file}: {text}");
    }
}

#[test]
fn a_folder_that_other_tools_only_read_or_fill_with_assets_is_fixed() {
    let page = whole("", LINK);
    for (file, text) in [
        ("check.sh", "[ -d docs ] || exit 1\n"),
        (
            "Makefile",
            "css:\n\tcp src/*.css docs/\n\trm -f docs/*.map\n",
        ),
        (
            "esbuild.config.mjs",
            "build({ entryPoints: ['a.ts'], outdir: 'docs' })\n",
        ),
        (
            "tsconfig.json",
            "{ \"compilerOptions\": { \"outDir\": \"./docs\" } }\n",
        ),
        ("serve.mjs", "const out = 'docs'\nserve(out)\n"),
        (
            "packages/api/package.json",
            "{ \"scripts\": { \"docs\": \"rm -rf docs && typedoc --out docs src\" } }\n",
        ),
        (
            "bump.mjs",
            "const f = 'docs/index.html'\nwriteFileSync(f, readFileSync(f, 'utf8').replace(/v1/, 'v2'))\n",
        ),
    ] {
        let dir = project(&[(file, text), ("docs/index.html", &page)]);
        track(dir.path());
        let output = rasp(dir.path(), &["docs", "--static-only", "--fix"], &[]);
        let fixed = read(dir.path(), "docs/index.html");
        assert!(fixed.contains("noopener"), "{file}: {}", said(&output));
    }
}

#[cfg(unix)]
#[test]
fn a_build_that_asks_on_the_terminal_does_not_wait_for_ever() {
    let dir = astro();
    let output = fix(&dir, "dist", &format!("{ASTRO} && kill -TTIN 0"));
    let text = said(&output);
    assert_eq!(output.status.code(), Some(2), "{text}");
    assert!(
        text.contains("waits for an answer on the terminal"),
        "{text}"
    );
}

#[cfg(unix)]
#[test]
fn a_build_that_leaves_something_running_does_not_hold_rasp() {
    let page = whole("", LINK);
    let dir = built(&[("src/index.html", &page)], &page);
    let started = std::time::Instant::now();
    let output = rasp(
        dir.path(),
        &[
            "dist",
            "--static-only",
            "--fix",
            "--build",
            "cp src/index.html dist/; sleep 600 </dev/null & echo $! >> dist/left.id",
        ],
        &[],
    );
    assert!(started.elapsed().as_secs() < 500, "{}", said(&output));
    for id in read(dir.path(), "dist/left.id").lines() {
        assert!(Command::new("kill").arg(id).status().unwrap().success());
    }
    assert!(said(&output).contains("1 fix made"), "{}", said(&output));
}

#[test]
fn a_fix_that_renames_a_large_stylesheet_stays() {
    let large = format!(
        "@font-face{{font-family:Acme;src:url(acme.woff2)}}\nbody{{font-family:Acme}}\n{}",
        ".a{color:red}\n".repeat(12_000)
    );
    let source = whole(
        "<link rel=\"stylesheet\" href=\"a-NAME.css\">\n",
        "<p>x</p>",
    );
    let page = source.replace("NAME", "one1one1");
    let dir = built(&[("src/index.html", &source), ("src/a.css", &large)], &page);
    write(dir.path(), "dist/a-one1one1.css", &large);
    write(dir.path(), "dist/acme.woff2", "x");
    let build = "rm -f dist/a-*.css; name=one1one1; if grep -q font-display src/a.css; then name=two2two2; fi; cp src/a.css dist/a-$name.css; sed s/NAME/$name/ src/index.html > dist/index.html";
    let output = rasp(
        dir.path(),
        &["dist", "--static-only", "--fix", "--build", build],
        &[],
    );
    let css = read(dir.path(), "src/a.css");
    assert!(css.contains("font-display:swap"), "{}", said(&output));
    assert!(said(&output).contains("two2two2.css"), "{}", said(&output));
}

#[cfg(unix)]
#[test]
fn a_committed_fix_in_a_file_with_brackets_stays() {
    let page = whole("", LINK);
    let dir = built(
        &[("src/[i]ndex.html", &page), ("src/index.html", "x\n")],
        &page,
    );
    let build = "cp 'src/[i]ndex.html' dist/index.html; if grep -q noopener dist/index.html; then kill -9 $PPID; fi";
    let output = rasp(
        dir.path(),
        &["dist", "--static-only", "--fix", "--build", build],
        &[],
    );
    assert_eq!(output.status.code(), None, "{}", said(&output));
    let edited = read(dir.path(), "src/[i]ndex.html");
    assert!(edited.contains("noopener"), "{}", said(&output));
    track(dir.path());
    git(dir.path(), &["commit", "-qm", "x"]);
    write(dir.path(), "src/index.html", "y\n");
    let output = rasp(
        dir.path(),
        &["dist", "--static-only", "--fix", "--build", "false"],
        &[],
    );
    assert!(
        said(&output).contains("committed since"),
        "{}",
        said(&output)
    );
    assert_eq!(read(dir.path(), "src/[i]ndex.html"), edited);
}

#[test]
fn a_list_of_nested_selectors_stays_below_its_parent() {
    let page = |css: &str| {
        whole(
            &format!("<style>\nimg{{max-width:100%}}\n{css}\n</style>\n"),
            "<img src=\"a.png\" alt=\"x\">",
        )
    };
    for (css, sized) in [
        (".card { svg, img { width: 100%; height: auto } }", false),
        (".card { &:hover, img { height: auto } }", false),
        (".card { p, & img { height: auto } }", false),
        ("body { svg, img { height: auto } }", true),
        ("img { .x, & { height: auto } }", true),
    ] {
        let page = page(css);
        let dir = project(&[("site/index.html", &page)]);
        write(dir.path(), "site/a.png", png(300, 200));
        track(dir.path());
        let output = rasp(dir.path(), &["site", "--static-only", "--fix"], &[]);
        let now = read(dir.path(), "site/index.html");
        assert_eq!(
            now.contains("width=\"300\""),
            sized,
            "{css}: {}",
            said(&output)
        );
    }
}

#[test]
fn deep_nesting_and_many_fonts_take_little_time() {
    use std::fmt::Write as _;

    let deep = format!("a{{{}width:1px{}}}", "& &{".repeat(45), "}".repeat(45));
    let mut fonts = String::new();
    for number in 0..1500 {
        write!(fonts, "@font-face{{font-family:F{number};src:url(f{number}.woff2)}}.f{number}{{font-family:F{number}}}").unwrap();
    }
    for css in [deep, fonts] {
        let page = whole(
            &format!("<style>{css}</style>\n"),
            "<img src=\"a.png\" alt=\"x\">",
        );
        let dir = project(&[("site/index.html", &page)]);
        write(dir.path(), "site/a.png", png(300, 200));
        track(dir.path());
        let args = ["site", "--static-only", "--fix", "--dry-run"];
        let output = work::output(20, &mut command(dir.path(), &args, &[]));
        assert!(output.status.code().is_some(), "{}", said(&output));
    }
}

#[test]
fn code_and_comments_are_no_source_and_the_real_tag_is_found() {
    let image = "<img src=\"/a.png\" title=\"A fox\">";
    let after_comment =
        format!("---\n---\n{{true && (\n  // the hero\n  /* big */\n  {image}\n)}}\n");
    let stray = format!("It`s an example `{image}` here.\n\n{image}\n");
    let listed = format!("Write `{image}` here.\n\n- item\n\n    {image}\n");
    let fenced =
        format!("1. Do\n   ````html\n   {image}\n   ```\n   {image}\n   ````\n\n{image}\n");
    let escaped = format!("A \\` tick {image} and `x`\n");
    let marked =
        format!("\u{feff}---\nconst s = `<img src=\"/b.png\" title=\"Bird\">`;\n---\n{image}\n");
    for (path, source, line) in [
        ("src/pages/index.astro", &after_comment, 6),
        ("src/pages/index.astro", &marked, 4),
        ("src/pages/index.md", &listed, 5),
        ("src/pages/index.md", &fenced, 8),
        ("src/pages/index.md", &escaped, 1),
    ] {
        let page = whole("", &format!("<p>{image}</p>"));
        let dir = built(&[(path, source)], &page);
        let output = proposed(&dir, "dist");
        let lines: Vec<u64> = report(&output)["fixes"]["repairs"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|repair| repair["file"] == path)
            .filter_map(|repair| repair["line"].as_u64())
            .collect();
        assert!(!lines.is_empty(), "{source}: {}", said(&output));
        assert!(
            lines.iter().all(|at| *at == line),
            "{source}: {lines:?}: {}",
            said(&output)
        );
    }
    let page = whole("", &format!("<p>{image}</p>"));
    let dir = built(&[("src/pages/index.md", &stray)], &page);
    let output = proposed(&dir, "dist");
    let diff = report(&output)["fixes"]["diff"].to_string();
    assert!(!diff.contains("+It`s"), "{diff}");
    let held = format!("---\nconst html = `{image}`;\n---\n<p set:html={{html}} />\n");
    let dir = built(
        &[
            ("src/pages/index.astro", &held),
            ("src/components/Old.astro", image),
        ],
        &page,
    );
    let output = proposed(&dir, "dist");
    assert!(files(&output).is_empty(), "{}", said(&output));
}

#[test]
fn a_page_that_loads_what_a_bundler_names_is_built() {
    let page = |src: &str| whole(&format!("<script src=\"{src}\"></script>\n"), LINK);
    let bundled = page("/assets/index-DuzSrAbW.js");
    let dir = project(&[
        ("web/index.html", &bundled),
        ("web/assets/index-DuzSrAbW.js", "x()"),
        (
            "frontend/vite.config.js",
            "export default { build: { outDir: resolve(import.meta.dirname, '..', 'web') } }",
        ),
        ("frontend/index.html", &page("/src/m.js")),
    ]);
    track(dir.path());
    let output = rasp(dir.path(), &["web", "--static-only", "--fix"], &[]);
    assert_eq!(output.status.code(), Some(2), "{}", said(&output));
    assert!(
        said(&output).contains("which a bundler names"),
        "{}",
        said(&output)
    );
    assert_eq!(read(dir.path(), "web/index.html"), bundled);
    write(dir.path(), "rasp.toml", "[audit.web]\nbuilt = false\n");
    let output = rasp(dir.path(), &["web", "--static-only", "--fix"], &[]);
    assert!(said(&output).contains("1 fix made"), "{}", said(&output));

    let own = whole("", LINK);
    let dir = project(&[
        ("site/index.html", &own),
        ("site/demo/index.html", &bundled),
    ]);
    track(dir.path());
    let output = rasp(dir.path(), &["site", "--static-only", "--fix"], &[]);
    assert!(said(&output).contains("1 fix made"), "{}", said(&output));
    assert_eq!(read(dir.path(), "site/demo/index.html"), bundled);
    assert!(read(dir.path(), "site/index.html").contains("noopener"));
}

fn paths_and_lines(output: &Output, rule: &str) -> Vec<(String, u64)> {
    report(output)["fixes"]["repairs"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|repair| repair["rule"] == rule)
        .map(|repair| {
            (
                repair["file"].as_str().unwrap().to_owned(),
                repair["line"].as_u64().unwrap(),
            )
        })
        .collect()
}

#[test]
fn a_component_that_takes_any_address_may_be_the_source() {
    let image = "<img src=\"/a.png\" alt=\"Logo\">";
    let link = "<a href=\"https://x.example/fox\" target=\"_blank\">Fox</a>";
    let any = "---\nconst { src, alt, slug, title } = Astro.props;\n---\n";
    let card = format!(
        "{any}<img src={{`/${{slug}}.png`}} alt={{alt}}><a href={{`https://x.example/${{slug}}`}} target=\"_blank\">{{title}}</a>\n"
    );
    for dead in ["src/components/Dead.astro", "src/pages/other.astro"] {
        let dir = built(
            &[
                (dead, &format!("{image}{link}\n")),
                ("src/components/Card.astro", &card),
                ("src/data.json", r#"[{"slug":"fox"},{"slug":"a"}]"#),
            ],
            &whole("", &format!("{image}{link}")),
        );
        let output = proposed(&dir, "dist");
        assert!(files(&output).is_empty(), "{}", said(&output));
        for file in [dead, "src/components/Card.astro"] {
            assert!(said(&output).contains(file), "{file}: {}", said(&output));
        }
    }
}

#[test]
fn a_page_is_matched_to_the_file_at_its_own_path() {
    let page = |body: &str, script: &str| whole(script, body);
    let source = "<script type=\"module\" src=\"/src/m.js\"></script>\n";
    let made = "<script type=\"module\" src=\"/assets/m.js\"></script>\n";
    let names = ["index.html", "sub/index.html", "about.html"];
    let files_of: Vec<(&str, String)> = names
        .iter()
        .map(|name| (*name, page(LINK, source)))
        .collect();
    let mut all: Vec<(&str, &str)> = files_of
        .iter()
        .map(|(name, text)| (*name, text.as_str()))
        .collect();
    all.push(("src/m.js", "console.log(1)"));
    let dir = built(&all, &page(LINK, made));
    write(dir.path(), "dist/sub/index.html", page(LINK, made));
    write(dir.path(), "dist/about.html", page(LINK, made));
    write(dir.path(), "dist/assets/m.js", "console.log(1)");
    let output = proposed(&dir, "dist");
    let mut found = paths_and_lines(&output, "noopener");
    found.sort();
    assert_eq!(
        found,
        [
            ("about.html".to_owned(), 10),
            ("index.html".to_owned(), 10),
            ("sub/index.html".to_owned(), 10)
        ],
        "{}",
        said(&output)
    );
}

#[test]
fn a_tag_in_a_comment_does_not_hide_the_real_one() {
    let real = format!(
        "export default function P() {{\n  return <main>\n    {{/* {LINK} */}}\n    {LINK}\n  </main>;\n}}\n"
    );
    let page = whole("", &format!("<main>{LINK}</main>"));
    let dir = built(&[("app/page.jsx", &real)], &page);
    let output = proposed(&dir, "dist");
    assert_eq!(
        paths_and_lines(&output, "noopener"),
        [("app/page.jsx".to_owned(), 4)],
        "{}",
        said(&output)
    );
    let dir = built(
        &[
            ("app/page.jsx", &real),
            ("app/old.js", &format!("// {LINK}\nexport const a = 1;\n")),
            (
                "src/Old.astro",
                &format!("---\n// {LINK}\nconst a = 1;\n---\n<p>{{a}}</p>\n"),
            ),
        ],
        &page,
    );
    let output = proposed(&dir, "dist");
    assert_eq!(files(&output), ["app/page.jsx"], "{}", said(&output));
    let quoted = real.replace("{/* ", "{'").replace(" */}", "'}");
    let dir = built(&[("app/page.jsx", &quoted)], &page);
    let output = proposed(&dir, "dist");
    assert!(files(&output).is_empty(), "{}", said(&output));
}

#[test]
fn an_imported_image_named_like_a_word_gets_its_size() {
    let source = |use_it: &str| {
        format!(
            "---\nimport logo from '../logo.png';\n{use_it}---\n{}",
            whole(
                "",
                "<p>The logo of us</p><img src={logo.src} alt=\"Company logo\">"
            )
        )
    };
    let page = whole(
        "",
        "<p>The logo of us</p><img src=\"/_astro/logo.ds1pDTqw.png\" alt=\"Company logo\">",
    );
    for (use_it, sized) in [
        ("", true),
        ("const size = 'big';\n", true),
        ("logo = other;\n", false),
        ("let logo = other;\n", false),
        ("change(logo);\n", false),
    ] {
        let dir = built(&[("src/pages/index.astro", &source(use_it))], &page);
        write(dir.path(), "src/logo.png", png(300, 200));
        write(dir.path(), "dist/_astro/logo.ds1pDTqw.png", png(300, 200));
        let output = proposed(&dir, "dist");
        assert_eq!(
            !paths_and_lines(&output, "image-dimensions").is_empty(),
            sized,
            "{use_it}: {}",
            said(&output)
        );
    }
}

#[test]
fn a_font_link_is_told_from_other_stylesheets() {
    let head = |own: &str| {
        format!(
            "<link href=\"https://fonts.googleapis.com/css2?family=Inter\" rel=\"stylesheet\">\n<link rel=\"stylesheet\" href=\"{own}\">\n"
        )
    };
    let dir = built(
        &[("src/index.html", &whole(&head("s.css"), "BODY"))],
        &whole(&head("s.css"), "<p>x</p>"),
    );
    write(dir.path(), "dist/s.css", "p{color:red}");
    let output = proposed(&dir, "dist");
    assert_eq!(
        paths_and_lines(&output, "font-display"),
        [("src/index.html".to_owned(), 7)],
        "{}",
        said(&output)
    );
}

#[test]
fn a_theme_in_a_hidden_folder_is_a_source() {
    let page = whole("", LINK);
    let layout = format!("<template>\n  {LINK}\n</template>\n");
    let dir = project(&[
        (
            "package.json",
            r#"{"scripts":{"build":"vitepress build docs"}}"#,
        ),
        (".gitignore", "dist/\ncache/\n"),
        ("docs/.vitepress/dist/index.html", &page),
        ("docs/.vitepress/cache/Layout.vue", &layout),
        ("docs/.vitepress/theme/Layout.vue", &layout),
        ("docs/index.md", "# Hi\n"),
    ]);
    track(dir.path());
    let output = proposed(&dir, "docs/.vitepress/dist");
    assert_eq!(
        paths_and_lines(&output, "noopener"),
        [("docs/.vitepress/theme/Layout.vue".to_owned(), 2)],
        "{}",
        said(&output)
    );
}

#[test]
fn an_image_in_a_row_or_a_grid_gets_its_size_when_nothing_stretches_it() {
    for (parent, image, sized) in [
        ("display:flex;align-items:center", "", true),
        (
            "display:flex;align-items:flex-start;flex-direction:column",
            "",
            true,
        ),
        ("display:grid", "", true),
        (
            "display:grid;grid-template-columns:1fr 1fr;align-items:center",
            "",
            true,
        ),
        ("display:flex", "", false),
        ("display:flex;align-items:stretch", "", false),
        ("display:flex;align-items:var(--a)", "", false),
        (
            "display:flex;align-items:center",
            "align-self:stretch",
            false,
        ),
        ("display:flex;align-items:center", "flex:1", false),
        ("display:flex;align-items:center", "min-width:0", false),
        ("display:flex;align-items:center", "max-height:40px", false),
        ("display:grid;justify-items:stretch", "", false),
        ("display:grid;place-items:stretch", "", false),
        ("display:grid", "justify-self:stretch", false),
        ("display:grid", "height:unset", true),
    ] {
        let style = format!(
            "<style>.r{{{parent}}}\n.r img{{max-width:100%;height:auto;{image}}}</style>\n"
        );
        let page = whole(
            &style,
            "<div class=\"r\"><img src=\"a.png\" alt=\"x\"><p>Text</p></div>",
        );
        let dir = project(&[("site/index.html", &page)]);
        write(dir.path(), "site/a.png", png(300, 200));
        track(dir.path());
        let output = rasp(dir.path(), &["site", "--static-only", "--fix"], &[]);
        let now = read(dir.path(), "site/index.html");
        assert_eq!(
            now.contains("width=\"300\""),
            sized,
            "{parent} | {image}: {}",
            said(&output)
        );
    }
    let only_wide = "<style>.r{display:flex;}\n@media (min-width:600px){.r{align-items:center;}}\nimg{max-width:100%;height:auto}</style>\n";
    let page = whole(
        only_wide,
        "<div class=\"r\"><img src=\"a.png\" alt=\"x\"></div>",
    );
    let dir = project(&[("site/index.html", &page)]);
    write(dir.path(), "site/a.png", png(300, 200));
    track(dir.path());
    drop(rasp(dir.path(), &["site", "--static-only", "--fix"], &[]));
    assert_eq!(read(dir.path(), "site/index.html"), page);
}

#[test]
fn the_code_of_a_framework_does_not_make_a_fix_unsafe() {
    let runtime = "function f(e){e.setAttribute('width','1');document.querySelector('a[rel]')}";
    let framework = format!(
        "(self.webpackChunk_N_E=self.webpackChunk_N_E||[]).push([[1],{{1:(e,t)=>{{Object.defineProperty(t,\"__esModule\",{{value:!0}});{runtime};c(\"next-route-announcer\").attachShadow({{}})}}}}]);"
    );
    let body = "<main><img src=\"/a.png\" alt=\"Fox\"><a href=\"https://x.example/\" target=\"_blank\">X</a></main>";
    let page = |file: &str| {
        whole(
            &format!("<script src=\"/_next/static/chunks/{file}\" async></script>\n"),
            &format!("{body}<script>self.__next_f.push([1,\"rel width href\"])</script>"),
        )
    };
    let source = "export default function P() {\n  return <main><img src=\"/a.png\" alt=\"Fox\" /><a href=\"https://x.example/\" target=\"_blank\">X</a></main>;\n}\n";
    let named = framework.replace(".attachShadow({})", "");
    let copied = framework.replace("Object.defineProperty(t,\"__esModule\",{value:!0});", "");
    for (file, text, safe) in [
        ("chunk-1.js", framework.as_str(), true),
        ("webpack-1.js", framework.as_str(), true),
        ("chunk-2.js", named.as_str(), false),
        ("chunk-3.js", copied.as_str(), false),
        ("app.js", runtime, false),
    ] {
        let dir = built(&[("app/page.jsx", source)], &page(file));
        write(
            dir.path(),
            &format!("dist/_next/static/chunks/{file}"),
            text,
        );
        let output = rasp(
            dir.path(),
            &[
                "dist",
                "--static-only",
                "--fix",
                "--dry-run",
                "--output-format",
                "json",
            ],
            &[],
        );
        assert_eq!(
            count(&output, "planned") == 2,
            safe,
            "{file}: {}",
            said(&output)
        );
        if !safe {
            let why = left(&output, "image-dimensions");
            assert!(
                why.contains("needs --unsafe, because a script of the page"),
                "{why}"
            );
        }
    }
}

#[test]
fn a_next_project_is_told_where_its_description_belongs() {
    let page = "<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width\"><title>x</title><meta property=\"og:description\" content=\"All about foxes\"></head><body><p>All about foxes</p><script>self.__next_f.push([0])</script></body></html>";
    let dir = built(
        &[
            (
                "package.json",
                r#"{"scripts":{"build":"next build"},"dependencies":{"next":"16.0.0"}}"#,
            ),
            (
                "app/page.jsx",
                "export default function P() { return <p>All about foxes</p>; }\n",
            ),
        ],
        page,
    );
    let output = proposed(&dir, "dist");
    let why = left(&output, "meta-description");
    assert!(why.contains("`metadata`"), "{why}: {}", said(&output));
    let dir = built(
        &[(
            "pages/index.jsx",
            "export default function P() { return <p>All about foxes</p>; }\n",
        )],
        &page.replace("<script>self.__next_f.push([0])</script>", ""),
    );
    let why = left(&proposed(&dir, "dist"), "meta-description");
    assert!(!why.is_empty() && !why.contains("`metadata`"), "{why}");
}

#[test]
fn a_failed_build_shows_its_error_and_its_folder() {
    let page = whole("", LINK);
    let dir = built(&[("src/index.html", &page)], &page);
    let noise = "echo noise; ".repeat(20);
    let command = format!("echo 'x.js: Syntax ERROR near }}'; {noise} exit 3");
    let output = rasp(
        dir.path(),
        &["dist", "--static-only", "--fix", "--build", &command],
        &[],
    );
    assert_eq!(output.status.code(), Some(2), "{}", said(&output));
    let text = said(&output);
    assert!(text.contains("Syntax ERROR near"), "{text}");
    assert!(text.contains(" failed in "), "{text}");
}

#[test]
fn a_leftover_page_is_never_the_source_of_a_component() {
    let footer = format!("{LINK}\n");
    let layout = "---\nconst { locale, title } = Astro.props;\n---\n<!doctype html>\n<html>\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width\">\n<title>{title}</title>\n<meta property=\"og:locale\" content={locale}>\n</head>\n<body><slot /></body>\n</html>\n";
    let page = |locale: &str, title: &str| {
        whole(
            &format!("<meta property=\"og:locale\" content=\"{locale}\">\n"),
            &format!("<h1>{title}</h1>"),
        )
        .replace("<html lang=\"en\">", "<html>")
        .replace("<title>x<", &format!("<title>{title}<"))
    };
    let old = whole("", "<p>Old</p>").replace("<html lang=\"en\">", "<html>");
    let dir = built(
        &[
            ("src/layouts/Layout.astro", layout),
            ("legacy/contact.html", &old),
        ],
        &page("de_DE", "Start"),
    );
    write(dir.path(), "dist/contact.html", page("en_US", "Contact"));
    let output = proposed(&dir, "dist");
    assert!(
        paths_and_lines(&output, "html-lang").is_empty(),
        "{}",
        said(&output)
    );

    for names in [&["index.html"][..], &["index.html", "about.html"]] {
        let dir = built(
            &[("src/components/Footer.astro", &footer)],
            &whole("", LINK),
        );
        for name in names {
            write(dir.path(), &format!("dist/{name}"), whole("", LINK));
            write(
                dir.path(),
                &format!("legacy/{name}"),
                whole("", &format!("<p>Old</p>{LINK}")),
            );
        }
        track(dir.path());
        let output = proposed(&dir, "dist");
        assert!(files(&output).is_empty(), "{names:?}: {}", said(&output));
        assert!(
            said(&output).contains("src/components/Footer.astro"),
            "{}",
            said(&output)
        );
    }
}

#[test]
fn data_in_the_project_does_not_make_an_unused_component_the_source() {
    let image = "<img src=\"/a.png\" alt=\"Fox\">";
    let card = "---\nconst { src, alt } = Astro.props;\n---\n<img src={src} alt={alt}>\n";
    for (path, text) in [
        ("src/pages/a.astro", "<Card src=\"/a.png\" alt=\"Fox\" />\n"),
        ("src/data.json", "[{\"src\":\"a.png\",\"alt\":\"Fox\"}]"),
        ("src/data.ts", "export const all = [{ src: '/a.png' }];\n"),
    ] {
        let dir = built(
            &[
                ("src/components/Card.astro", card),
                ("src/components/Dead.astro", image),
                (path, text),
            ],
            &whole("", image),
        );
        let output = proposed(&dir, "dist");
        assert!(files(&output).is_empty(), "{path}: {}", said(&output));
    }
}

#[test]
fn a_switched_alignment_or_a_clipped_image_keeps_the_size_from_being_safe() {
    let body = "<section class=\"r\"><img src=\"a.png\" alt=\"x\"><p>Text</p></section>";
    let base = ".r{display:flex;align-items:center;}\n.r img{max-width:100%;height:auto;}";
    let add = "<script>document.querySelector('section').classList.add('full')</script>";
    for (css, script) in [
        (".r.full{align-items:stretch;}", add),
        (".full img{align-self:normal;}", add),
        (".r.full{display:grid;}", add),
        (
            "",
            "<script>document.querySelector('section').style.alignItems='normal'</script>",
        ),
        (
            "",
            "<script>document.querySelector('section').classList.toggle('r')</script>",
        ),
        ("section.r{all:revert;display:flex;}", ""),
        (".r img{overflow:hidden;}", ""),
        ("*{overflow-y:auto;}", ""),
        (".r[aria-expanded=true]{align-items:normal;}", add),
        (
            "@keyframes k{to{align-items:stretch;}}\n.r{animation:k 1s;}",
            "",
        ),
        ("@import url(\"late.css\");", ""),
        (".r{align\\-items:stretch;}", ""),
        (
            ".x::-ms-clear,.r{align-items:center;}\n.r{align-items:normal;}",
            "",
        ),
        ("", "<script>console.log(1)</script>"),
        (".r img{flex-shrink:0;}", ""),
        (
            ".r:before:after,.r{align-items:center;}\n.r{align-items:normal;}",
            "",
        ),
        (
            "body:not([open]) .r{align-items:stretch;}\ndialog[open]{display:flex;}",
            "",
        ),
        (":is(body, [open]) .r{align-items:stretch;}", ""),
        (".r{display:fl\\65x;}\n.r{align-items:normal;}", ""),
        (".r{align-items:normal;};\n.r{align-items:center;}", ""),
        (
            ".r{display:grid;grid-template-columns:minmax(auto,100px) 1fr;}\n.r img{max-width:none;}",
            "",
        ),
        (".r img{-webkit-align-self:stretch;}", ""),
        ("body{writing-mode:vertical-rl;}", ""),
    ] {
        let page = whole(
            &format!("<style>{base}\n{css}</style>\n"),
            &format!("{body}{script}"),
        );
        let dir = project(&[("site/index.html", &page)]);
        write(dir.path(), "site/a.png", png(300, 200));
        track(dir.path());
        let output = rasp(dir.path(), &["site", "--static-only", "--fix"], &[]);
        assert_eq!(
            read(dir.path(), "site/index.html"),
            page,
            "{css} {script}: {}",
            said(&output)
        );
        assert!(said(&output).contains("image-dimensions"));
    }
}

#[test]
fn a_style_for_some_screens_is_no_promise() {
    let css = ".r{display:flex;height:300px;}\n.r img{max-width:100%;height:auto;}";
    let center = ".r{align-items:center;}";
    for (condition, safe) in [
        ("", true),
        (" layer(base)", true),
        (" (min-width:600px)", false),
        (" print", false),
        (" supports(display:foo)", false),
    ] {
        let page = whole(
            &format!("<style>@import url(\"c.css\"){condition};\n{css}</style>\n"),
            "<section class=\"r\"><img src=\"a.png\" alt=\"x\"><p>Text</p></section>",
        );
        let dir = project(&[("site/index.html", &page), ("site/c.css", center)]);
        write(dir.path(), "site/a.png", png(300, 200));
        track(dir.path());
        let output = rasp(dir.path(), &["site", "--static-only", "--fix"], &[]);
        assert_eq!(
            read(dir.path(), "site/index.html").contains("width=\"300\""),
            safe,
            "{condition}: {}",
            said(&output)
        );
    }
}

#[test]
fn styles_that_browsers_ignore_do_not_make_a_size_safe() {
    let image = "<img class=\"p\" src=\"a.png\" alt=\"x\">";
    let auto = "<style>img{height:auto;}</style>\n";
    let small = "<style>.p{width:200px;}</style>\n";
    let script = |code: &str| format!("{small}{auto}<script>{code}</script>\n");
    for (head, safe) in [
        (format!("{small}{auto}"), true),
        (script("console.log(1)"), true),
        (
            format!("{auto}<style>*{{box-sizing:border-box;border-style:solid;}}</style>\n"),
            false,
        ),
        (
            format!(
                "{small}{auto}<meta http-equiv=\"Default-Style\" content=\"b\"><style title=\"a\">p{{color:red;}}</style>\n"
            ),
            false,
        ),
        (
            format!("{small}{auto}<style>@import url(gone.css)</style>\n"),
            false,
        ),
        (
            "<style>.p{width:200px;height:calc(100% - 20);}</style>\n".to_owned(),
            false,
        ),
        (
            script("const s=document.createElement('script');s.src='/r.js'"),
            false,
        ),
        (script("const u='/r.js';import(u)"), false),
        (script("document.write('<script src=/r.js>')"), false),
        (
            "<style>.p{width:200px;};\nimg{height:auto;}</style>\n".to_owned(),
            false,
        ),
        (
            "<style>.p{width:200px;height:calc(100%-2rem);}</style>\n".to_owned(),
            false,
        ),
        (
            format!(
                "{small}{}",
                auto.replace("<style", "<style media=\"PRINT\"")
            ),
            false,
        ),
        (
            format!(
                "{small}{}",
                auto.replace("<style", "<style media=\"print \"")
            ),
            false,
        ),
        (
            format!(
                "{small}{}",
                auto.replace("<style", "<style type=\"text/less\"")
            ),
            false,
        ),
        (
            format!(
                "{}{}",
                small.replace("<style", "<style title=\"a\""),
                auto.replace("<style", "<style title=\"b\"")
            ),
            false,
        ),
        (
            format!(
                "<meta http-equiv=\"Content-Security-Policy\" content=\"style-src 'self'\">\n{small}{auto}"
            ),
            false,
        ),
        (
            format!("{small}{auto}<style>img{{container-type:size;}}</style>\n"),
            false,
        ),
        (
            format!("{small}{auto}<style>img{{justify-self:stretch;}}</style>\n"),
            false,
        ),
        (
            format!("{small}{auto}<style>body{{justify-items:stretch;}}</style>\n"),
            false,
        ),
        (
            format!("<style>html{{display:flex;}}body{{display:inherit;}}</style>\n{auto}"),
            false,
        ),
    ] {
        let page = whole(&head, image);
        let dir = project(&[("site/index.html", &page)]);
        write(dir.path(), "site/a.png", png(300, 200));
        track(dir.path());
        let output = rasp(dir.path(), &["site", "--static-only", "--fix"], &[]);
        assert_eq!(
            read(dir.path(), "site/index.html").contains("width=\"300\""),
            safe,
            "{head}: {}",
            said(&output)
        );
    }
}

#[test]
fn data_on_a_page_without_scripts_is_not_a_script() {
    let head =
        "<style>.r{display:flex;align-items:center;}img{max-width:100%;height:auto;}</style>\n";
    let body = "<div class=\"r\" data-astro-cid-abc=\"\"><img src=\"a.png\" alt=\"x\"></div>";
    for (script, safe) in [("", true), ("<script>run()</script>", false)] {
        let dir = project(&[("site/index.html", &whole(head, &format!("{body}{script}")))]);
        write(dir.path(), "site/a.png", png(300, 200));
        track(dir.path());
        let output = rasp(dir.path(), &["site", "--static-only", "--fix"], &[]);
        assert_eq!(
            read(dir.path(), "site/index.html").contains("width=\"300\""),
            safe,
            "{script}: {}",
            said(&output)
        );
    }
}

#[test]
fn a_script_that_moves_an_image_or_sets_an_id_needs_a_yes() {
    let auto = "<style>img{height:auto;}</style>\n";
    let small = "<style>.p{width:200px;}</style>\n";
    for head in [
        format!(
            "{small}{auto}<style>#dark img{{height:50px;}}</style>\n<script>document.body.id = \"dark\"</script>\n"
        ),
        format!(
            "{small}{auto}<style>aside img{{height:50px;}}</style><script>document.querySelector(\"aside\").append(document.querySelector(\"img\"))</script>\n"
        ),
        format!(
            "{small}<style>.w img{{height:auto;}}</style><script>const w=document.querySelector(\"div\");w.replaceWith(...w.childNodes)</script>\n"
        ),
        format!(
            "{small}{auto}<style>aside img{{height:50px;}}</style><script>class X extends HTMLElement{{connectedCallback(){{document.querySelector(\"aside\").append(this)}}}}</script>\n"
        ),
        format!(
            "{small}{auto}<script>document.images[0].attributeStyleMap.set(\"height\", 1)</script>\n"
        ),
        format!(
            "{small}<style>.w img{{height:auto;}}</style><script>const w=document.querySelector(\"div\"),b=document.body;b.append(w.firstChild)</script>\n"
        ),
        format!(
            "{small}<style>.w img{{height:auto;}}</style><script>const w=document.querySelector(\"div\"),b=document.body;while(w.firstChild)w.before(w.firstChild)</script>\n"
        ),
        format!(
            "{small}<style>.w img{{height:auto;}}</style><script>const w=document.querySelector(\"div\"),b=document.body;Array.from(w.childNodes).forEach(n=>b.append(n))</script>\n"
        ),
        format!(
            "{small}<style>.w img{{height:auto;}}</style><script>const w=document.querySelector(\"div\"),b=document.body;b.append(w)</script>\n"
        ),
        format!(
            "{small}<style>div:first-child img{{height:auto;}}</style><script>document.querySelector(\"aside\").remove()</script>\n"
        ),
        format!(
            "{small}<style>.w img:first-child{{height:auto;}}</style><script>document.querySelector(\"aside\").textContent=\"\"</script>\n"
        ),
        format!(
            "{small}{auto}<link rel=\"stylesheet\" id=\"late\" media=\"print\" href=\"x.css\"><script>document.getElementById(\"late\").media=\"all\"</script>\n"
        ),
        format!(
            "{small}<style>.w .p{{width:100%;height:auto;}}</style><script>document.body.append(document.querySelector(\"img\"))</script>\n"
        ),
        format!(
            "{small}<style>.p:last-child{{width:100px;height:100px;}}</style><script>document.querySelector(\".w\").append(\"x\",document.createElement(\"i\"))</script>\n"
        ),
        format!(
            "{small}<style>.w .p[alt=\"x\"]:last-child{{height:auto;}}</style><script>document.querySelector(\"aside\").remove()</script>\n"
        ),
        format!(
            "{small}<style>.w img{{height:auto;}}</style><script>document.querySelector(\"aside\").append(document.body.children[0])</script>\n"
        ),
        format!(
            "{small}<style>.w img{{height:auto;}}</style><script>document.querySelector(\"aside\").append(document.querySelector(\"h1\").nextElementSibling)</script>\n"
        ),
        format!(
            "{small}{auto}<style>#g2 img{{width:50px;}}</style><script>document.querySelector(\"div\").id=\"g\".concat(2)</script>\n"
        ),
    ] {
        let page = whole(
            &head,
            "<div class=\"w\"><img class=\"p\" src=\"a.png\" alt=\"x\"></div><aside></aside>",
        );
        let dir = project(&[("site/index.html", &page)]);
        write(dir.path(), "site/a.png", png(300, 200));
        track(dir.path());
        let output = rasp(dir.path(), &["site", "--static-only", "--fix"], &[]);
        assert_eq!(
            read(dir.path(), "site/index.html"),
            page,
            "{head}: {}",
            said(&output)
        );
    }
}

#[test]
fn a_menu_button_keeps_a_size_safe_and_a_new_place_or_sheet_does_not() {
    const MENU: &str = "<style>.nav,#side{display:flex}</style>\
        <nav class=\"nav\"><a href=\"/\">x</a></nav><div id=\"side\"></div>";
    const SHEET: &str = "<link rel=\"stylesheet\" id=\"theme\" href=\"light.css\">";
    for (before, script, safe) in [
        (
            MENU,
            "document.querySelector(\".nav\").classList.toggle(\"open\")",
            true,
        ),
        (MENU, "document.body.classList.toggle(\"nav\")", false),
        (
            MENU,
            "document.querySelector(\".nav\").append(document.querySelector(\".pic\"))",
            false,
        ),
        (
            MENU,
            "document.getElementById(\"side\").append(document.querySelector(\".pic\"))",
            false,
        ),
        (
            SHEET,
            "document.getElementById(\"theme\").href=\"dark.css\"",
            false,
        ),
        (
            SHEET,
            "document.getElementById(\"theme\").setAttribute(\"href\", u)",
            false,
        ),
        (SHEET, "document.querySelector(\"a\").href=\"/x\"", true),
        (
            "<style>.box.open{ display:flex }</style><div class=\"box\"></div>",
            "const b=document.querySelector(\".box\");b.replaceChildren(document.querySelector(\".pic\"));b.classList.add(\"open\")",
            false,
        ),
        (
            "<style>#box.open{ display:flex }</style><div id=\"box\"></div>",
            "const b=document.getElementById(\"box\");b.append(document.querySelector(\".pic\"));b.classList.add(\"open\")",
            false,
        ),
        (
            "<style>.drawer p{display:flex;height:120px}</style><div class=\"drawer\"></div>",
            "document.querySelector(\".drawer\").append(document.querySelector(\".pic\").parentElement)",
            false,
        ),
        (
            "<style>main{ display:flex }</style>",
            "document.querySelector(\"main\").append(document.querySelector(\".pic\"))",
            false,
        ),
    ] {
        let page = whole(
            "",
            &format!(
                "{before}<p><img class=\"pic\" src=\"a.png\" alt=\"x\"></p><script>{script}</script>"
            ),
        );
        let dir = project(&[
            ("site/index.html", &page),
            ("site/light.css", "p{color:red}"),
            ("site/dark.css", "img{height:80px}"),
        ]);
        write(dir.path(), "site/a.png", png(300, 200));
        track(dir.path());
        let output = rasp(dir.path(), &["site", "--static-only", "--fix"], &[]);
        assert_eq!(
            read(dir.path(), "site/index.html").contains("width=\"300\""),
            safe,
            "{script}: {}",
            said(&output)
        );
    }
}

fn sizes_beside(attribute: &str, script: &str) -> (bool, String) {
    let page = whole(
        "",
        &format!("<img {attribute} src=\"a.png\" alt=\"x\"><script>{script}</script>"),
    );
    let dir = project(&[("site/index.html", &page)]);
    write(dir.path(), "site/a.png", png(300, 200));
    track(dir.path());
    let output = rasp(dir.path(), &["site", "--static-only", "--fix"], &[]);
    let sized = read(dir.path(), "site/index.html").contains("width=\"300\"");
    (sized, said(&output))
}

#[test]
fn a_script_that_finds_the_image_by_an_attribute_needs_a_yes() {
    for (attribute, script, safe) in [
        (
            "data-main",
            "document.querySelector(\"[data-main]\").src=u",
            false,
        ),
        (
            "data-dark=\"b.png\"",
            "for(const i of all)i.src=i.dataset.dark",
            false,
        ),
        (
            "role=\"img\"",
            "document.querySelector(\"[role=img]\").src=u",
            false,
        ),
        ("onclick=\"swap(this)\"", "function swap(i){i.src=u}", false),
        ("id=\"big\"", "big.srcset=\"b.png 1x\"", false),
        ("id=\"big\"", "big.setAttribute(\"srcset\",u)", false),
        ("id=\"big\"", "big.setAttribute(\"SRC\",u)", false),
        ("id=\"big\"", "big.setAttribute(name,u)", false),
        (
            "id=\"big\"",
            "big.setAttribute(far?\"data-src\":\"src\",u)",
            false,
        ),
        (
            "id=\"big\"",
            "const s=[{ src:u }];Object.assign(big,s[0])",
            false,
        ),
        (
            "id=\"big\"",
            "big.outerHTML=big.outerHTML.replace(\"a\",\"b\")",
            false,
        ),
        ("id=\"big\"", "open(big.getAttribute(\"src\"))", true),
        ("id=\"big\"", "if(big.hasAttribute(\"src\"))go()", true),
        ("id=\"big\"", "big.getAttributeNode(\"src\").value=u", false),
        (
            "id=\"big\"",
            "big.setAttributeNode(document.createAttribute(\"src\"))",
            false,
        ),
        ("id=\"big\"", "big.style.content=u", false),
        ("id=\"big\"", "[big.src,o.src]=[o.src,big.src]", false),
        ("id=\"big\"", "({u:big.src}=x)", false),
        ("id=\"big\"", "seen[big.src]=true", true),
        (
            "id=\"big\"",
            "const i=[big,o];[i[0].src,i[1].src]=[i[1].src,i[0].src]",
            false,
        ),
        (
            "id=\"big\"",
            "if (on) [big.src, o.src] = [o.src, big.src]",
            false,
        ),
        ("id=\"big\"", "[i[o[n][0]].src,big.src]=x", false),
        (
            "id=\"big\"",
            "const all=[big];show([all[0].src]);on=1",
            true,
        ),
        ("id=\"big\"", "const u=[big.src,1];open(u)", true),
        (":src=\"now\"", "start()", false),
        (
            "data-main",
            "document.querySelector(\"[data-other]\").src=u",
            true,
        ),
        (
            "class=\"main\"",
            "document.querySelector( \".main\" ).setAttribute( \"src\", u );",
            false,
        ),
        (
            "class=\"main\"",
            "document.querySelector(\n  \".main\"\n).setAttribute(\n  \"srcset\",\n  u\n)",
            false,
        ),
        ("name=\"slide\"", "document.slide.src=u", false),
        (
            "onclick=\"show(this.src)\"",
            "function show(u){big.src=u}",
            true,
        ),
        ("data-main", "console.log(\"[data-main]\")", true),
        (
            "id=\"one\" onclick=\"show(this.id)\"",
            "function show(i){document.getElementById(i).src=u}",
            false,
        ),
        ("id=\"big\"", "big[\"src\"]=u", false),
        (
            "onclick=\"show()\"",
            "function show(){window.event.srcElement.src=u}",
            false,
        ),
    ] {
        let (sized, output) = sizes_beside(attribute, script);
        assert_eq!(sized, safe, "{attribute} {script}: {output}");
    }
}

#[test]
fn a_script_that_plays_a_film_and_reads_a_link_keeps_a_size_safe() {
    let load = "const s=document.createElement(\"video\");s.src=u;";
    for script in [
        "a.target=\"_blank\"",
        "if(a.target===\"_blank\")go()",
        "open({ target:\"_blank\" })",
        "document.querySelector(\":root\").lang=l",
        "document.querySelector(\":scope > a\").focus()",
        "go(a.targetUrl)",
        "on(\"click\",e=>{if(!e.target.closest(\".menu\"))shut()})",
        "document.querySelector(\"input:checked\").value",
        "document.querySelector(\":focus\").blur()",
        "document.getElementById(\"menu\").focus()",
    ] {
        let (sized, output) = sizes_beside("", &format!("{load}{script}"));
        assert!(sized, "{script}: {output}");
    }
}

#[test]
fn a_script_that_may_reach_any_image_needs_a_yes() {
    for script in [
        "document.querySelector(\"h1\").nextElementSibling.src=u",
        "on(\"click\",e=>{e.target.src=u})",
        "on(\"click\",e=>{const t=e.target;t.src=u})",
        "for(const i of document.querySelector(\"main\").children)i.src=u",
        "$(\"h1\").next().attr(\"src\",u)",
        "$(\"h1\").next().attr({ src: u })",
        "on(\"click\",e=>{const t=e[\"target\"];t.src=u})",
        "document.evaluate(p,document).singleNodeValue.src=u",
        "document.querySelector(\"main > :first-child\").src=u",
        "document.elementsFromPoint(1,1)[0].src=u",
        "$(\"h1\").nextAll().attr(\"src\",u)",
        "const w=document.createTreeWalker(document.body,1);w.nextNode().src=u",
        "document[\"images\"][0].src=u",
        "const one=s=>document.querySelector(s);one(\"main > *\").src=u",
        "document.body.innerHTML=document.body.innerHTML.replace(\"a\",\"b\")",
        "document.getElementById(\"slide\"+n).src=u",
        "document.getElementById(`slide${n}`).src=u",
        "document.querySelector(name).src=u",
        "const { images }=document;images[0].src=u",
        "const { children:[i] }=document.querySelector(\"p\");i.src=u",
        "on(\"click\",e=>{Reflect.set(near(e.target),\"src\",u)})",
        "const k=\"src\";document.querySelector(\"h1\").nextElementSibling[k]=u",
        "document.activeElement.src=u",
        "on(\"click\",e=>{e.composedPath()[0].src=u})",
        "document.all[9].src=u",
        "getSelection().anchorNode.src=u",
        "on(\"click\",e=>{Reflect.set(e.target,\"src\",u)})",
        "on(\"click\",e=>{e.target.setAttributeNS(null,\"src\",u)})",
        "on(\"click\",e=>{$.attr(e.target,\"src\",u)})",
        "on(\"click\",e=>{e.target.src&&=u})",
        "on(\"click\",e=>{e.target.attributes.src.value=u})",
        "function next(b){const i=b.previousElementSibling;i.src=u}",
        "const [i]=document.querySelector(\"p\").children;i.src=u",
        "on(\"click\",({ target: t })=>{if(t.src)t.src=u})",
        "for(const i of document.querySelectorAll(\"body *\"))i.src=u",
        "document.querySelector(\"[alt=x]\").src=u",
        "on(\"click\",e=>{if(e.target.tagName===\"IMG\")e.target.src=u})",
        "on(\"click\",({target})=>{const t=target;if(t instanceof HTMLImageElement)t.src=u})",
    ] {
        let (sized, output) = sizes_beside("", script);
        assert!(!sized, "{script}: {output}");
    }
}

#[test]
fn a_script_that_cannot_size_the_image_keeps_a_size_safe() {
    let auto = "<style>img{height:auto;}</style>\n";
    let small = "<style>.p{width:200px;}</style>\n";
    for head in [
        format!(
            "{small}{auto}<style>.card img{{width:100%;height:auto;}}</style><script>const box=document.createElement(\"div\");document.querySelector(\".w\").append(box)</script>\n"
        ),
        format!(
            "{small}{auto}<style>#logo img{{width:40px;height:40px;}}</style><script>document.querySelectorAll(\"h2\").forEach(h=>{{h.id=h.textContent}})</script>\n"
        ),
        format!(
            "{small}{auto}<style>aside img{{height:auto;}}</style><script>const box=document.createElement(\"div\");document.body.append(box)</script>\n"
        ),
        format!(
            "{small}{auto}<style>#logo img{{height:50px;}}</style><script>document.getElementById(\"logo\").addEventListener(\"click\",e=>console.log(e))</script>\n"
        ),
        format!(
            "{small}{auto}<style>p{{color:red;}}</style><script>fetch(\"/s.json\").then(r=>r.json()).then(j=>{{document.querySelector(\"aside\").innerHTML=j.title}})</script>\n"
        ),
        format!(
            "{small}{auto}<style>p{{color:red;}}</style><script>var root=self||Function(\"return this\")();root.x=1</script>\n"
        ),
        format!(
            "{small}{auto}<style>.w img{{width:200px;height:auto;}}</style><script>const box=document.createElement(\"div\");document.querySelector(\".w\").append(box)</script>\n"
        ),
        format!(
            "{small}{auto}<link rel=\"stylesheet\" media=\"print\" onload=\"this.media='all'\" href=\"https://fonts.googleapis.com/css2?family=A\">\n"
        ),
    ] {
        let page = whole(
            &head,
            "<div class=\"w\"><img class=\"p\" src=\"a.png\" alt=\"x\"></div><aside></aside>",
        );
        let dir = project(&[("site/index.html", &page)]);
        write(dir.path(), "site/a.png", png(300, 200));
        track(dir.path());
        let output = rasp(dir.path(), &["site", "--static-only", "--fix"], &[]);
        assert!(
            read(dir.path(), "site/index.html").contains("width=\"300\" height=\"200\""),
            "{head}: {}",
            said(&output)
        );
    }
}

#[test]
fn styles_that_leave_the_image_alone_keep_a_size_safe() {
    let auto = "<style>img{height:auto;}</style>\n";
    let small = "<style>.p{width:200px;}</style>\n";
    let heads = [
        format!(
            "{small}{auto}<style>dialog[open]{{display:flex;}}\n[open] summary{{height:40px;}}</style>\n"
        ),
        format!("{small}{auto}<style title=\"one\">p{{color:red;}}</style>\n"),
        format!(
            "<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'self' 'unsafe-inline'\">\n{small}{auto}"
        ),
        format!(
            "{small}{auto}<style>*{{box-sizing:border-box;border-width:0;border-style:solid;}}</style>\n"
        ),
        format!(
            "{small}{auto}<link rel=\"stylesheet\" href=\"https://fonts.googleapis.com/css2?family=Inter\">\n"
        ),
        format!(
            "{small}{auto}<style>@import url(https://fonts.googleapis.com/css?family=Inter);</style>\n"
        ),
    ];
    for head in heads {
        let page = whole(&head, "<img class=\"p\" src=\"a.png\" alt=\"x\">");
        let dir = project(&[("site/index.html", &page)]);
        write(dir.path(), "site/a.png", png(300, 200));
        track(dir.path());
        let output = rasp(dir.path(), &["site", "--static-only", "--fix"], &[]);
        assert!(
            read(dir.path(), "site/index.html").contains("width=\"300\""),
            "{head}: {}",
            said(&output)
        );
    }
}

#[test]
fn an_open_element_in_a_longer_not_keeps_its_rule() {
    let head = "<style>img{max-width:100%;height:auto;}</style>\n";
    let body =
        "<details class=\"d\"><summary><img src=\"a.png\" alt=\"x\"></summary><p>x</p></details>";
    for selector in [
        "details:not( [open] ) summary img",
        "details:not([open],.x) img",
        ":not(details[open])>summary>img",
        ".d:not(.d[open]) img",
        ".d:not(:not([open])) img",
    ] {
        let page = whole(
            &format!("{head}<style>{selector}{{height:50px;}}</style>\n"),
            body,
        );
        let dir = project(&[("site/index.html", &page)]);
        write(dir.path(), "site/a.png", png(300, 200));
        track(dir.path());
        let output = rasp(dir.path(), &["site", "--static-only", "--fix"], &[]);
        assert_eq!(
            read(dir.path(), "site/index.html"),
            page,
            "{selector}: {}",
            said(&output)
        );
    }
}

#[test]
fn a_style_that_waits_for_a_click_does_not_make_a_size_safe() {
    let auto = "<style>img{height:auto;}</style>\n";
    let small = "<style>.p{width:200px;}</style>\n";
    let image = "<img class=\"p\" src=\"a.png\" alt=\"x\">";
    let opened = whole(
        &format!(
            "{auto}<style>.r{{display:flex;align-items:center;}}\ndetails[open] .r{{align-items:stretch;}}</style>\n<style>.y img{{width:50px;}}</style>\n"
        ),
        "<details class=\"r\"><summary>s</summary><div class=\"r\"><img src=\"a.png\" alt=\"x\"></div></details>",
    );
    let link = whole(
        &format!("{auto}<style>.y img{{width:50px;}}</style>\n"),
        "<div id=\"q\"><img src=\"a.png\" alt=\"x\"></div><a href=\"javascript:void(q.className='y')\">y</a>",
    );
    for page in [opened, link] {
        let dir = project(&[("site/index.html", &page)]);
        write(dir.path(), "site/a.png", png(300, 200));
        track(dir.path());
        let output = rasp(dir.path(), &["site", "--static-only", "--fix"], &[]);
        assert!(
            !read(dir.path(), "site/index.html").contains("width=\"300\""),
            "{}",
            said(&output)
        );
    }
    for (class, safe) in [("p", true), ("P", false)] {
        let page = whole(&format!("{small}{auto}"), image)
            .replace("<!doctype html>\n", "")
            .replace("class=\"p\"", &format!("class=\"{class}\""));
        let dir = project(&[("site/index.html", &page)]);
        write(dir.path(), "site/a.png", png(300, 200));
        track(dir.path());
        let output = rasp(dir.path(), &["site", "--static-only", "--fix"], &[]);
        assert_eq!(
            read(dir.path(), "site/index.html").contains("width=\"300\""),
            safe,
            "{class}: {}",
            said(&output)
        );
    }
}

#[cfg(unix)]
#[test]
fn a_file_behind_a_linked_folder_does_not_stop_the_others() {
    let page = whole("", LINK);
    let linked = page.replace("https://x.example/", "https://y.example/");
    let dir = built(&[("src/a.html", &page)], &page);
    let far = tempfile::tempdir().unwrap();
    std::fs::write(
        far.path().join("b.vue"),
        "<template>\n<a href=\"https://y.example/\" target=\"_blank\">X</a>\n</template>\n",
    )
    .unwrap();
    std::fs::create_dir_all(dir.path().join("docs")).unwrap();
    std::os::unix::fs::symlink(far.path(), dir.path().join("docs/.vitepress")).unwrap();
    write(dir.path(), "dist/b.html", &linked);
    track(dir.path());
    let output = proposed(&dir, "dist");
    assert_eq!(files(&output), ["src/a.html"], "{}", said(&output));
    assert!(!said(&output).contains("fatal"), "{}", said(&output));
}

#[test]
fn a_folder_whose_template_is_in_the_project_is_built() {
    let one = whole("", &format!("<h1>One</h1>{LINK}"));
    let two = whole("", &format!("<h1>Two</h1>{LINK}"));
    let template = |link: &str| whole("", &format!("<h1>{{{{ title }}}}</h1>{link}"));
    for (path, text, edited) in [
        ("tpl/page.gohtml", template(LINK), false),
        ("tpl/page.j2", template(LINK), false),
        (
            "tpl/page.php",
            template(LINK).replace("{{ title }}", "<?= $title ?>"),
            false,
        ),
        (
            "tpl/page.j2",
            template("<a class=\"other\" href=\"/x\">Y</a>"),
            true,
        ),
        ("tpl/page.j2", template(""), true),
    ] {
        let dir = project(&[
            ("docs/index.html", one.as_str()),
            ("docs/two.html", two.as_str()),
            (path, text.as_str()),
        ]);
        track(dir.path());
        let output = rasp(dir.path(), &["docs", "--static-only", "--fix"], &[]);
        assert_eq!(
            read(dir.path(), "docs/two.html") != two,
            edited,
            "{path}: {}",
            said(&output)
        );
        if !edited {
            assert_eq!(output.status.code(), Some(2), "{}", said(&output));
            assert!(
                said(&output).contains(&format!(
                    "its pages have every tag and text of {path}, which seems to write them"
                )),
                "{}",
                said(&output)
            );
        }
    }
}

#[test]
fn a_shared_look_does_not_make_a_written_page_a_built_one() {
    let nav = |links: &str| {
        format!(
            "<nav class=\"navbar bg-light\"><div class=\"container\"><a class=\"navbar-brand\" href=\"/\">Tracker</a><button class=\"toggler\" type=\"button\"><span class=\"icon\"></span></button><ul class=\"nav\">{links}</ul></div></nav>"
        )
    };
    let written = whole(
        "",
        &format!(
            "{}<h1>Guide</h1>{LINK}",
            nav("<li><a class=\"l\" href=\"#i\">Install</a></li>")
        ),
    );
    let layout = whole(
        "",
        &format!(
            "{}{{{{ body }}}}",
            nav("<li><a class=\"l\" href=\"/in\">Log in</a></li>")
        ),
    );
    let plain = "<div class=\"container\"><h1 class=\"title\">T</h1><p class=\"lead\">L</p></div>";
    let error = plain
        .replace(">T<", ">{{ t }}<")
        .replace(">L<", ">{{ l }}<");
    let down = whole("", &format!("{plain}{LINK}"));
    let dir = project(&[
        ("app/base.html", &layout),
        ("app/500.html", &whole("", &error)),
        ("docs/index.html", &written),
        ("docs/down.html", &down),
    ]);
    track(dir.path());
    let output = rasp(dir.path(), &["docs", "--static-only", "--fix"], &[]);
    let now = |name: &str| read(dir.path(), name);
    assert!(now("docs/index.html") != written, "{}", said(&output));
    assert!(now("docs/down.html") != down, "{}", said(&output));
}

#[test]
fn a_layout_made_of_parts_makes_its_pages() {
    let nav = "<header class=\"h\"><a class=\"logo\" href=\"/\">Lib</a></header>";
    let foot = format!("<footer class=\"f\">{LINK}</footer>");
    let page = whole("", &format!("{nav}<main class=\"m\"><p>x</p></main>{foot}"));
    for (layout, part, top, end) in [
        (
            "_layouts/a.html",
            "_includes/{}.html",
            "{% include nav.html %}",
            "{% include foot.html %}",
        ),
        (
            "tpl/a.html",
            "tpl/{}.html",
            "{% include \"nav.html\" %}",
            "{%- include 'foot.html' -%}",
        ),
        (
            "layouts/a.html",
            "layouts/partials/{}.html",
            "{{ partial \"nav.html\" . }}",
            "{{- partial \"foot.html\" . -}}",
        ),
        (
            "views/a.blade.php",
            "views/in/{}.blade.php",
            "@include('in.nav')",
            "@include('in.foot')",
        ),
        (
            "views/a.ejs",
            "views/{}.ejs",
            "<%- include(\"nav\") %>",
            "<%- include('./foot') %>",
        ),
        ("src/a.hbs", "src/_{}.hbs", "{{> nav}}", "{{> foot }}"),
        (
            "a.php",
            "in/{}.php",
            "<?php include 'in/nav.php'; ?>",
            "<?php require_once('in/foot.php') ?>",
        ),
    ] {
        let source = whole(
            "",
            &format!("{top}<main class=\"m\">{{{{ x }}}}</main>{end}"),
        );
        let dir = project(&[
            (layout, &source),
            (&part.replace("{}", "nav"), nav),
            (&part.replace("{}", "foot"), &foot),
            ("docs/index.html", &page),
        ]);
        track(dir.path());
        let output = rasp(dir.path(), &["docs", "--static-only", "--fix"], &[]);
        assert_eq!(read(dir.path(), "docs/index.html"), page, "{layout}");
        assert!(
            said(&output).contains(&format!("every tag and text of {layout}")),
            "{layout}: {}",
            said(&output)
        );
    }
}

#[test]
fn a_bare_layout_of_an_app_does_not_claim_written_pages() {
    let page = whole(
        "<link rel=\"stylesheet\" href=\"style.css\">\n",
        &format!("<h1>Guide</h1>{LINK}"),
    );
    let missing = whole("", &format!("<h1>Gone</h1>{LINK}"));
    let nav = "<nav class=\"n\"><a href=\"/a\">A</a><a href=\"/b\">B</a></nav>";
    let made = whole("", &format!("{nav}<p>One</p>{LINK}"));
    let bare = "<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\"><title>{{ title }}</title>\n<link rel=\"stylesheet\" href=\"{{ url_for('static', filename='a.css') }}\"></head><body>{% block content %}{% endblock %}</body></html>\n";
    let layout = whole(
        "",
        &format!("{nav}{{% if x %}}<aside class=\"z\">z</aside>{{% endif %}}{{{{ body }}}}"),
    );
    let dir = project(&[
        ("templates/base.html", bare),
        ("templates/site.j2", &layout),
        ("docs/index.html", &page),
        ("docs/404.html", &missing),
        ("docs/made.html", &made),
        ("docs/style.css", "p{color:red;}\n"),
    ]);
    track(dir.path());
    let output = rasp(dir.path(), &["docs", "--static-only", "--fix"], &[]);
    let now = |name: &str| read(dir.path(), name);
    assert!(now("docs/index.html") != page, "{}", said(&output));
    assert!(now("docs/404.html") != missing, "{}", said(&output));
    assert_eq!(now("docs/made.html"), made, "{}", said(&output));
    assert_eq!(now("templates/base.html"), bare);
    assert!(
        said(&output).contains(
            "it has every tag and text of templates/site.j2, which seems to write the file"
        ),
        "{}",
        said(&output)
    );
}

#[test]
fn an_unused_vertical_style_only_asks_for_unsafe() {
    let head = "<style>.z{writing-mode:vertical-rl;}</style>\n<script>console.log(1)</script>\n";
    for (body, flags, sized) in [
        ("<img src=\"a.png\" alt=\"x\">", &[][..], false),
        ("<img src=\"a.png\" alt=\"x\">", &["--unsafe"], true),
        (
            "<img src=\"a.png\" alt=\"x\" style=\"width:50px;height:50px\">",
            &[],
            true,
        ),
        (
            "<p class=\"z\"><img src=\"a.png\" alt=\"x\"></p>",
            &["--unsafe"],
            false,
        ),
    ] {
        let dir = project(&[("site/index.html", &whole(head, body))]);
        write(dir.path(), "site/a.png", png(300, 200));
        track(dir.path());
        let args = [&["site", "--static-only", "--fix"][..], flags].concat();
        let output = rasp(dir.path(), &args, &[]);
        assert_eq!(
            read(dir.path(), "site/index.html").contains("width=\"300\""),
            sized,
            "{body} {flags:?}: {}",
            said(&output)
        );
    }
}

#[test]
fn an_image_that_is_not_there_is_named_so() {
    for (address, reason) in [
        ("gone.png", "its image file is not in the folder"),
        ("blob:x", "rasp cannot read the size of the image file"),
        (
            "https://x.example/a.png",
            "the image is on another server, so rasp cannot read its size",
        ),
    ] {
        let page = whole("", &format!("<img src=\"{address}\" alt=\"x\">"));
        let dir = project(&[("site/index.html", &page)]);
        let output = rasp(dir.path(), &["site", "--static-only", "--fix"], &[]);
        assert!(said(&output).contains(reason), "{}", said(&output));
    }
}

#[test]
fn a_tag_in_a_comment_after_a_return_does_not_count() {
    let page =
        format!("---\n// {LINK}\nif (Astro.url) return Astro.redirect('/');\n---\n<p>Hi</p>\n");
    let dir = built(
        &[
            ("src/pages/old.astro", &page),
            ("src/pages/index.astro", &whole("", LINK)),
        ],
        &whole("", LINK),
    );
    let output = proposed(&dir, "dist");
    assert_eq!(
        files(&output),
        ["src/pages/index.astro"],
        "{}",
        said(&output)
    );
}

#[test]
fn a_script_that_makes_a_row_changes_what_is_safe() {
    let image = "<img src=\"a.png\" alt=\"x\">";
    let switch =
        "<script>const e=document.querySelector('section');e.className=e.dataset.x</script>";
    for (css, script, safe) in [
        (".r{overflow:hidden;}", switch, true),
        (".r{flex:1;}", switch, true),
        (".r.row{display:flex;}", switch, false),
        (
            "",
            "<script>document.querySelector('section').style.display='flex'</script>",
            false,
        ),
        (".r{writing-mode:vertical-rl;}", "", false),
        ("body{-webkit-writing-mode:vertical-rl;}", "", false),
        ("aside{writing-mode:vertical-rl;}", "", true),
        ("aside{writing-mode:vertical-rl;}", switch, false),
    ] {
        let page = whole(
            &format!("<style>img{{max-width:100%;height:auto;}}\n{css}</style>\n"),
            &format!("<section class=\"r\">{image}</section>{script}"),
        );
        let dir = project(&[("site/index.html", &page)]);
        write(dir.path(), "site/a.png", png(300, 200));
        track(dir.path());
        let output = rasp(dir.path(), &["site", "--static-only", "--fix"], &[]);
        assert_eq!(
            read(dir.path(), "site/index.html").contains("width=\"300\""),
            safe,
            "{css} {script}: {}",
            said(&output)
        );
    }
}

#[test]
fn a_leftover_page_is_never_the_source_of_a_layout() {
    let old = whole("", &format!("<p>Old</p>{LINK}"));
    let layout = whole("", &format!("{{{{ content }}}}{LINK}"));
    for path in [
        "_layouts/default.html",
        "src/_includes/base.njk",
        "src/layout.hbs",
        "src/base.liquid",
        "src/base.ejs",
        "src/app.html",
    ] {
        for names in [&["index.html"][..], &["index.html", "about.html"]] {
            let dir = built(&[(path, &layout)], &whole("", LINK));
            for name in names {
                write(dir.path(), &format!("dist/{name}"), whole("", LINK));
                write(dir.path(), &format!("old/{name}"), &old);
            }
            track(dir.path());
            let output = proposed(&dir, "dist");
            assert!(files(&output).is_empty(), "{path}: {}", said(&output));
            assert!(said(&output).contains(path), "{path}: {}", said(&output));
        }
    }
}

#[test]
fn a_language_never_comes_from_a_leftover_page() {
    let page = |class: &str, locale: &str, body: &str| {
        whole(
            &format!("<meta property=\"og:locale\" content=\"{locale}\">\n"),
            body,
        )
        .replace("<html lang=\"en\">", &format!("<html class=\"{class}\">"))
    };
    let layout = page("page-{{ slug }}", "{{ locale }}", "{{ content }}");
    let dir = built(
        &[
            ("_layouts/default.html", &layout),
            ("legacy/index.html", &page("start", "de_DE", "<p>Alt</p>")),
            (
                "legacy/contact.html",
                &page("page-contact", "en_US", "<p>Old</p>"),
            ),
        ],
        &page("page-index", "de_DE", "<h1>Start</h1>"),
    );
    let contact = page("page-contact", "en_US", "<h1>Contact</h1>");
    write(dir.path(), "dist/contact.html", contact);
    let output = proposed(&dir, "dist");
    assert!(files(&output).is_empty(), "{}", said(&output));
    assert!(
        said(&output).contains("_layouts/default.html"),
        "{}",
        said(&output)
    );
}

#[test]
fn a_copy_of_the_built_page_is_not_the_source_of_a_component() {
    let page = whole("", LINK);
    let layout = format!("<template>\n  {LINK}\n</template>\n");
    let dir = built(
        &[("src/Layout.vue", &layout), ("copy/index.html", &page)],
        &page,
    );
    let output = proposed(&dir, "dist");
    assert!(files(&output).is_empty(), "{}", said(&output));
    assert!(said(&output).contains("src/Layout.vue"));
}

#[test]
fn an_unreadable_alignment_matters_only_in_a_row_or_a_grid() {
    let css = ".menu:foo(.x){align-items:center;}\nimg{max-width:100%;height:auto;}";
    let page = whole(
        &format!("<style>{css}</style>\n"),
        "<p><img src=\"a.png\" alt=\"x\"></p>",
    );
    let dir = project(&[("site/index.html", &page)]);
    write(dir.path(), "site/a.png", png(300, 200));
    track(dir.path());
    let output = rasp(dir.path(), &["site", "--static-only", "--fix"], &[]);
    assert!(
        read(dir.path(), "site/index.html").contains("width=\"300\""),
        "{}",
        said(&output)
    );
}

#[test]
fn own_code_and_lazy_chunks_of_a_next_site_still_count() {
    let resize = "document.querySelector('img').setAttribute('width','600')";
    let source = "export default function P() {\n  return <main><img src=\"/a.png\" alt=\"Fox\" /></main>;\n}\n";
    let runtime = "self.webpackChunk_N_E=self.webpackChunk_N_E||[]";
    let docs =
        format!("push([[1],{{4711:(e,t)=>{{{resize};l=\"https://nextjs.org/docs?a=b\"}}}}])");
    let loader = "push([[1],{4711:(e,t,n)=>{n.e(123).then(n.bind(n,9))}}])";
    let lazy = format!("push([[123],{{9:(e,t)=>{{{resize}}}}}])");
    for (chunks, safe) in [
        (vec![("webpack-1a.js", runtime)], true),
        (vec![("app.js", docs.as_str())], false),
        (vec![("pages/webpack-guide-1a.js", resize)], false),
        (vec![("webpack-1a.js", runtime), ("app.js", loader)], false),
        (
            vec![
                ("webpack-1a.js", runtime),
                ("app.js", loader),
                ("123.f0.js", lazy.as_str()),
            ],
            false,
        ),
    ] {
        let tags: Vec<String> = chunks
            .iter()
            .filter(|(name, _)| !name.starts_with("123"))
            .map(|(name, _)| {
                format!("<script src=\"/_next/static/chunks/{name}\" async></script>\n")
            })
            .collect();
        let tags = tags.concat();
        let page = whole(&tags, "<main><img src=\"/a.png\" alt=\"Fox\"></main>");
        let dir = built(&[("app/page.jsx", source)], &page);
        for (name, text) in &chunks {
            write(
                dir.path(),
                &format!("dist/_next/static/chunks/{name}"),
                text,
            );
        }
        let output = rasp(
            dir.path(),
            &[
                "dist",
                "--static-only",
                "--fix",
                "--dry-run",
                "--output-format",
                "json",
            ],
            &[],
        );
        assert_eq!(
            count(&output, "planned") == 1,
            safe,
            "{chunks:?}: {}",
            said(&output)
        );
    }
}

#[test]
fn code_that_next_loads_in_other_ways_counts() {
    let resize = "document.querySelector('img').setAttribute('width','600')";
    let chunk = "<script src=\"/_next/static/chunks/a.js\" async></script>\n";
    let push = |text: &str| {
        let text = serde_json::to_string(text).unwrap();
        format!("{chunk}<script>self.__next_f.push([1,{text}])</script>\n")
    };
    let lazy = "static/chunks/55.js";
    let cases = [
        (push("0:[\"$\",\"p\",null,{\"children\":\"Hi\"}]"), true),
        (
            push(&format!("{{\"id\":\"r\",\"children\":\"{resize}\"}}")),
            false,
        ),
        (push("{\"src\":\"/resize.js\"}"), false),
        (push(&format!("4:I[9,[\"55\",\"{lazy}\"],\"\"]")), false),
        (
            push("2:HL[\"/_next/static/css/late.css\",\"style\"]"),
            false,
        ),
        (
            format!(
                "{chunk}<script>(self.__next_s=self.__next_s||[]).push([\"/resize.js\",{{}}])</script>\n"
            ),
            false,
        ),
        (
            format!("{chunk}<link rel=\"preload\" href=\"/resize.js\" as=\"script\">\n"),
            false,
        ),
        (
            format!("<script defer src=\"/theme.js\"></script>\n{chunk}"),
            true,
        ),
    ];
    for (head, safe) in cases {
        let page = whole(&head, "<main><img src=\"/a.png\" alt=\"Fox\"></main>");
        let dir = built(
            &[(
                "app/page.jsx",
                "export default function P() {\n  return <main><img src=\"/a.png\" alt=\"Fox\" /></main>;\n}\n",
            )],
            &page,
        );
        for (name, text) in [
            ("_next/static/chunks/a.js", "push([[1],{7:e=>{ok()}}])"),
            ("_next/static/chunks/55.js", resize),
            ("_next/static/css/late.css", "img{height:100px;}"),
            ("resize.js", resize),
            ("theme.js", "ok()"),
        ] {
            write(dir.path(), &format!("dist/{name}"), text);
        }
        let output = rasp(
            dir.path(),
            &[
                "dist",
                "--static-only",
                "--fix",
                "--dry-run",
                "--output-format",
                "json",
            ],
            &[],
        );
        let planned = !paths_and_lines(&output, "image-dimensions").is_empty();
        assert_eq!(planned, safe, "{head}: {}", said(&output));
    }
}

#[test]
fn only_the_app_router_of_next_is_named_for_the_head() {
    let page = "export default function P() {\n  return <p>Hi</p>;\n}\n";
    for (script, named) in [
        ("<script>self.__next_f.push([0])</script>\n", true),
        (
            "<script id=\"__NEXT_DATA__\" type=\"application/json\">{}</script>\n",
            false,
        ),
        ("", false),
    ] {
        let dir = built(&[("app/page.jsx", page)], &whole(script, "<p>Hi</p>"));
        let output = proposed(&dir, "dist");
        assert_eq!(
            said(&output).contains("Next.js writes it"),
            named,
            "{script}: {}",
            said(&output)
        );
    }
}

#[test]
fn a_theme_next_to_its_own_output_is_read_once() {
    let page = whole("", LINK);
    let layout = format!("<template>\n  {LINK}\n</template>\n");
    for ignored in ["cache/\n", ".*\n!.vitepress\n!.gitignore\n"] {
        let dir = project(&[
            (
                "package.json",
                r#"{"scripts":{"build":"vitepress build docs"}}"#,
            ),
            (".gitignore", ignored),
            ("docs/.vitepress/out/index.html", &page),
            ("docs/.vitepress/theme/Layout.vue", &layout),
            ("docs/index.md", "# Hi\n"),
        ]);
        track(dir.path());
        write(dir.path(), "rasp.toml", "[audit.web]\nbuilt = true\n");
        let output = proposed(&dir, "docs/.vitepress/out");
        assert_eq!(
            files(&output),
            ["docs/.vitepress/theme/Layout.vue"],
            "{ignored}: {}",
            said(&output)
        );
    }
}

#[test]
fn a_failed_build_keeps_its_last_lines() {
    let page = whole("", LINK);
    let dir = built(&[("src/index.html", &page)], &page);
    let noise = "echo step; ".repeat(20);
    let command =
        format!("echo 'Found 0 errors'; {noise} echo 'Could not resolve ./gone.css'; exit 3");
    let output = rasp(
        dir.path(),
        &["dist", "--static-only", "--fix", "--build", &command],
        &[],
    );
    assert_eq!(output.status.code(), Some(2), "{}", said(&output));
    assert!(
        said(&output).contains("\nCould not resolve ./gone.css"),
        "{}",
        said(&output)
    );
}

#[test]
fn a_file_named_error_is_not_the_error_of_a_build() {
    let page = whole("", LINK);
    let dir = built(&[("src/index.html", &page)], &page);
    let noise = |word: &str| format!("echo {word}; ").repeat(20);
    let command = format!(
        "echo 'src/error.tsx compiled'; {} echo 'TypeError: boom'; {} exit 3",
        noise("early"),
        noise("late")
    );
    let quiet =
        "echo '0 errors in lint'; echo 'error TS1: boom'; echo 'npm error code 2' >&2; exit 2";
    for (command, first) in [
        (command.as_str(), "TypeError: boom"),
        (quiet, "error TS1: boom"),
    ] {
        let output = rasp(
            dir.path(),
            &["dist", "--static-only", "--fix", "--build", command],
            &[],
        );
        assert_eq!(output.status.code(), Some(2), "{}", said(&output));
        assert!(
            said(&output).contains(&format!("{first}\n")),
            "{}",
            said(&output)
        );
        assert!(!said(&output).contains("\nearly"), "{}", said(&output));
    }
}

#[test]
fn a_shadowed_import_is_not_the_imported_image() {
    let image = "<img src=\"/logo.png\" alt=\"Logo\">";
    for (path, source) in [
        (
            "src/A.vue",
            "<script setup>\nimport logo from './logo.png'\n</script>\n<template><img v-for=\"logo in logos\" :src=\"logo\" alt=\"Logo\"></template>\n",
        ),
        (
            "src/A.jsx",
            "import logo from './logo.png';\nexport default logo => <img src={logo} alt=\"Logo\" />;\n",
        ),
        (
            "src/A.svelte",
            "<script>\nimport logo from './logo.png';\n</script>\n{#await x}w{:then logo}<img src={logo} alt=\"Logo\">{/await}\n",
        ),
        (
            "src/B.vue",
            "<script setup>\nimport logo from './logo.png'\n</script>\n<template><Row v-slot=\"logo\"><img :src=\"logo\" alt=\"Logo\"></Row></template>\n",
        ),
        (
            "src/B.svelte",
            "<script>\nimport logo from './logo.png';\n</script>\n<Row let:item={logo}><img src={logo} alt=\"Logo\"></Row>\n",
        ),
        (
            "src/B.jsx",
            "import logo from './logo.png';\nexport default function P({\n  title, // the title\n  logo,\n}) {\n  return <img src={logo} alt=\"Logo\" />;\n}\n",
        ),
        (
            "src/C.jsx",
            "import logo from './logo.png';\nexport default function P({ ...logo }) {\n  return <img src={logo} alt=\"Logo\" />;\n}\n",
        ),
    ] {
        let dir = built(&[(path, source)], &whole("", image));
        write(dir.path(), "src/logo.png", png(300, 200));
        write(dir.path(), "dist/logo.png", png(300, 200));
        let output = proposed(&dir, "dist");
        assert!(
            paths_and_lines(&output, "image-dimensions").is_empty(),
            "{path}: {}",
            said(&output)
        );
    }
}

#[cfg(all(debug_assertions, unix))]
mod saves {
    use std::fs;
    use std::os::unix::fs::PermissionsExt as _;
    use std::path::{Path, PathBuf};
    use std::process::{Child, Command, Output, Stdio};
    use std::time::{Duration, Instant};

    use super::{built, read, said, whole, write};

    const PAGE: &str = "src/index.html";

    struct Run {
        dir: tempfile::TempDir,
        pauses: tempfile::TempDir,
        child: Child,
    }

    impl Run {
        fn new(armed: &[&str], once_fixed: &str) -> Self {
            let page = page();
            let dir = built(&[(PAGE, &page)], &page);
            let private = fs::Permissions::from_mode(0o600);
            fs::set_permissions(dir.path().join(PAGE), private).unwrap();
            let pauses = tempfile::tempdir().unwrap();
            for point in armed {
                write(pauses.path(), point, "");
            }
            let build = format!(
                "[ -f {PAGE} ] || exit 1; cp {PAGE} dist/; if grep -q noopener {PAGE}; then cd {}; {once_fixed}; fi",
                pauses.path().display()
            );
            let child = Command::new(env!("CARGO_BIN_EXE_rasp"))
                .args(["audit", "web", "dist", "--static-only", "--fix"])
                .args(["--build", &build])
                .current_dir(dir.path())
                .env("NO_COLOR", "1")
                .env("RASP_PAUSE_SAVES", pauses.path())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap();
            Self { dir, pauses, child }
        }

        fn edit_at(&self, point: &str, text: &str) {
            let reached = self.pauses.path().join(point).with_extension("reached");
            wait_for(&reached);
            write(self.dir.path(), PAGE, text);
            fs::remove_file(reached).unwrap();
        }

        fn end(self) -> (tempfile::TempDir, Output) {
            (self.dir, self.child.wait_with_output().unwrap())
        }
    }

    fn wait_for(path: &Path) {
        let asked = Instant::now();
        while !path.exists() {
            assert!(asked.elapsed() < Duration::from_mins(1), "{path:?}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn page() -> String {
        whole(
            "",
            "<a href=\"https://x.example/\" target=\"_blank\">More</a>",
        )
    }

    #[test]
    fn an_edit_saved_while_a_fix_is_written_stays() {
        let run = Run::new(&["checked"], "true");
        run.edit_at("checked", "typed");
        let (dir, output) = run.end();
        assert_eq!(output.status.code(), Some(2), "{}", said(&output));
        assert_eq!(read(dir.path(), PAGE), "typed");
        assert!(said(&output).contains("changed while"), "{}", said(&output));
    }

    #[test]
    fn an_edit_saved_while_a_stopped_run_puts_a_fix_back_stays() {
        super::signals::are_heard();
        let run = Run::new(&[], "touch checked; kill -TERM $PPID; sleep 9");
        run.edit_at("checked", "typed");
        let (dir, output) = run.end();
        assert_eq!(output.status.code(), None, "{}", said(&output));
        assert_eq!(read(dir.path(), PAGE), "typed");
        assert!(
            said(&output).contains(&format!("{PAGE}: the file changed while")),
            "{}",
            said(&output)
        );
    }

    #[test]
    fn the_text_from_before_is_never_lost_when_a_build_that_was_stopped_broke_a_page() {
        super::signals::are_heard();
        for (broken, is_back) in [
            ("printf half > index.html", false),
            ("rm index.html", true),
            ("mv index.html ../moved.html", true),
            ("cd ..; rm -r src", true),
            ("rm index.html; mkfifo index.html", false),
        ] {
            let run = Run::new(
                &[],
                &format!("cd \"$OLDPWD/src\"; {broken}; kill -INT $PPID; sleep 9"),
            );
            let (dir, output) = run.end();
            assert_eq!(output.status.code(), None, "{broken}: {}", said(&output));
            if is_back {
                assert_is_back(dir.path(), &output);
                continue;
            }
            let journal = dir.path().join(".git/rasp/fix");
            let mode = fs::metadata(&journal).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o700, "the kept text is private");
            let texts: Vec<String> = ignore::WalkBuilder::new(journal)
                .standard_filters(false)
                .build()
                .filter_map(|entry| fs::read_to_string(entry.unwrap().path()).ok())
                .collect();
            let whole_page = serde_json::to_string(&page()).unwrap();
            assert!(
                texts
                    .iter()
                    .any(|text| *text == page() || text.contains(&whole_page)),
                "{broken}: {}",
                said(&output)
            );
            assert!(said(&output).contains(PAGE), "{}", said(&output));
        }
    }

    #[test]
    fn a_page_that_a_build_takes_away_before_it_fails_comes_back() {
        let run = Run::new(&[], "rm -r \"$OLDPWD/src\"; exit 1");
        let (dir, output) = run.end();
        assert_eq!(output.status.code(), Some(2), "{}", said(&output));
        assert_is_back(dir.path(), &output);
        let run = Run::new(
            &[],
            "cd \"$OLDPWD\"; rm src/index.html; mkfifo src/index.html; exit 1",
        );
        let (dir, output) = run.end();
        assert_eq!(output.status.code(), Some(2), "{}", said(&output));
        assert!(
            said(&output).contains("could not put back"),
            "{}",
            said(&output)
        );
        fs::remove_file(dir.path().join(PAGE)).unwrap();
    }

    fn assert_is_back(root: &Path, output: &Output) {
        assert_eq!(read(root, PAGE), page(), "{}", said(output));
        let mode = fs::metadata(root.join(PAGE)).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600, "{}", said(output));
    }

    #[test]
    fn an_edit_that_an_undo_took_out_is_named() {
        let run = Run::new(&[], "touch checked swapped; exit 1");
        run.edit_at("checked", "typed first");
        run.edit_at("swapped", "typed next");
        let (dir, output) = run.end();
        assert_eq!(output.status.code(), Some(2), "{}", said(&output));
        assert_eq!(read(dir.path(), PAGE), "typed next");
        let kept: Vec<PathBuf> = fs::read_dir(dir.path().join("src"))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| fs::read_to_string(path).unwrap() == "typed first")
            .collect();
        assert_eq!(kept.len(), 1, "{}", said(&output));
        let name = kept[0].file_name().unwrap().to_str().unwrap();
        assert!(said(&output).contains(name), "{}", said(&output));
    }
}
