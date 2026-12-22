use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::Value;

fn rasp(dir: &Path, args: &[&str], env: &[(&str, &Path)]) -> Output {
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
    command.output().unwrap()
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

fn photo(width: u32, height: u32) -> Vec<u8> {
    picture(width, height, |column, row| {
        let ramp = |value: u32| (value % 510).min(510 - value % 510) >> 2;
        u8::try_from(60 + ramp(column) + ramp(row) + (column * 7 + row * 13) % 5).unwrap()
    })
}

fn picture(width: u32, height: u32, color: impl Fn(u32, u32) -> u8) -> Vec<u8> {
    let mut pixels = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
    for row in 0..height {
        let mut line = vec![0];
        line.extend((0..width).map(|column| color(column, row)));
        pixels.write_all(&line).unwrap();
    }
    let mut header = width.to_be_bytes().to_vec();
    header.extend(height.to_be_bytes());
    header.extend([8, 0, 0, 0, 0]);
    let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
    for (kind, data) in [
        (b"IHDR", header),
        (b"IDAT", pixels.finish().unwrap()),
        (b"IEND", Vec::new()),
    ] {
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

fn problems(output: &Output) -> Vec<Value> {
    let report: Value = serde_json::from_slice(&output.stdout)
        .unwrap_or_else(|error| panic!("{error}: {}", said(output)));
    report["problems"].as_array().unwrap().clone()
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

const REPAIRED: &str = r#"<!doctype html>
<html lang="en-US">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <title>Garden notes</title>
  <meta property="og:locale" content="en_US">
  <link rel="canonical" href="https://garden.example/">
</head>
<body>
  <nav><a href="https://garden.example/plants">Plants</a></nav>
  <p id="note">One</p>
  <p>Two</p>
  <img src="rose.png" alt="A rose" width="640" height="480">
  <img src="line.png" role="presentation" width="4" height="4" alt="">
  <button type="button">Water</button>
  <input aria-labelledby="x" title="q">
  <a href="https://other.example/" target="_blank" rel="nofollow noopener">Other</a>
</body>
</html>
"#;

fn garden() -> tempfile::TempDir {
    let dir = project(&[("site/index.html", BROKEN)]);
    write(dir.path(), "site/rose.png", png(640, 480));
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
    assert!(said(&first).contains("Fixed "), "{}", said(&first));
    let second = rasp(dir.path(), &["site", "--static-only", "--fix"], &[]);
    assert_eq!(read(dir.path(), "site/index.html"), REPAIRED, "again");
    assert!(!said(&second).contains("Fixed "), "{}", said(&second));
}

#[test]
fn windows_line_ends_stay() {
    let dir = project(&[]);
    write(
        dir.path(),
        "site/index.html",
        "<html lang=\"en\">\r\n<head>\r\n  <title>x</title>\r\n</head>\r\n<body></body>\r\n</html>\r\n",
    );
    track(dir.path());
    drop(rasp(dir.path(), &["site", "--static-only", "--fix"], &[]));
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
        &["site", "--static-only", "--fix", "--diff"],
        &[],
    );
    assert_eq!(read(dir.path(), "site/index.html"), BROKEN, "untouched");
    let text = said(&output);
    assert!(text.contains("+<!doctype html>"), "{text}");
    assert!(
        text.contains("+  <button type=\"button\">Water</button>"),
        "{text}"
    );
    assert!(text.contains("Would fix "), "{text}");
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
    let all = problems(&output);
    let size = all
        .iter()
        .find(|problem| problem["rule"] == "image-dimensions")
        .unwrap();
    assert!(
        size["reason"].as_str().unwrap().contains("not in git"),
        "{size}"
    );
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
    assert_eq!(
        read(dir.path(), "site/a.css"),
        css.replace("{\n", "{\n  font-display: swap;\n"),
        "font"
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
    let ids = "<p id=\"note\">One</p><p id=\"note\">Two</p>";
    let image = "<img id=\"big\" src=\"a.png\" alt=\"x\">";
    let list = "<ul role=\"list\"><li>One</li></ul>";
    let table = "<table role=\"table\"><tr role=\"row\"><td role=\"cell\">1</td></tr></table>";
    for (head, body) in [
        ("<style>[id^='no']{color: red}</style>\n", ids),
        (
            "<style>#n\\6f te{color: red}</style>\n",
            "<p id=\"no.te\">1</p><p id=\"no.te\">2</p>",
        ),
        ("<script>for (const h of all) go(h.id)</script>\n", ids),
        (
            "<script type=\"module\">import \"./more.js\"</script>\n",
            ids,
        ),
        ("", "<p><a id=\"intro\">Intro\n<p>First\n<p>Second</a>"),
        (
            "",
            "<table><form action=\"/go\"><tr><td><button>Go</button></td></tr></form></table>",
        ),
        (
            "<style>button[type]{color: red}</style>\n",
            "<button>Go</button>",
        ),
        ("", list),
        ("", table),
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
            "<link rel=\"canonical\" href=\"https://own.example/\">\n<style>a[href^=\"http://\"]{color: red}</style>\n",
            "<a href=\"http://own.example/x\">x</a>",
        ),
    ] {
        let page = whole(head, body);
        let dir = project(&[
            ("site/index.html", &page),
            ("site/wide.css", "img{max-width:100%}"),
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
    }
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

#[test]
fn newer_edits_in_the_source_are_kept() {
    for (page, source) in [
        (
            "<img class=\"hero\" src=\"/a.png\" role=\"presentation\" width=\"3\" height=\"2\">",
            "<img class=\"hero\" src=\"/a.png\" role=\"presentation\" width=\"3\" height=\"2\" alt=\"A rose\">",
        ),
        (
            "<a class=\"h\" href=\"https://o.example/\" target=\"_blank\">Get</a>",
            "<a class=\"h\" href=\"https://o.example/\" target=\"_blank\" rel=\"nofollow\">Get</a>",
        ),
        (
            "<button class=\"h\">Get</button>",
            "<button class=\"h\" type=\"submit\">Get</button>",
        ),
        (
            "<nav class=\"h\" role=\"navigation\">Get</nav>",
            "<nav class=\"h\" role=\"menubar\">Get</nav>",
        ),
        (
            "<img class=\"hero\" src=\"/a.png\" alt=\"x\">",
            "<img class=\"hero\" src=\"/a.png\" alt=\"x\" width=\"150\" height=\"100\">",
        ),
    ] {
        let dir = built(&[("src/a.astro", source)], &whole("", page));
        let output = rasp(
            dir.path(),
            &["dist", "--static-only", "--fix", "--unsafe"],
            &[],
        );
        assert_eq!(read(dir.path(), "src/a.astro"), source, "{}", said(&output));
    }
}

#[test]
fn a_look_alike_is_not_the_source() {
    let button = "<button class=\"btn\">Save</button>\n";
    let page = whole("", button);
    for (alike, text, real) in [
        (
            "README.md",
            button,
            ("src/B.astro", "<button class={c}><slot/></button>\n"),
        ),
        (
            "old/index.html",
            button,
            ("src/index.pug", "button.btn Save\n"),
        ),
        (
            "old/index.html",
            button,
            (
                "src/index.php",
                "<button class=\"<?= $c ?>\">Save</button>\n",
            ),
        ),
        (
            "old/index.html",
            button,
            (
                "src/a.js",
                "root.innerHTML = `<button class=\"btn\">Save</button>`;\n",
            ),
        ),
        (
            "docs/a.md",
            "~~~html\n<button class=\"btn\">Save</button>\n~~~\n",
            ("src/a.txt", ""),
        ),
        (
            "docs/a.md",
            "Text\n\n    <button class=\"btn\">Save</button>\n",
            ("src/a.txt", ""),
        ),
        (
            "v/a.liquid",
            "{% comment %}<button class=\"btn\">Save</button>{% endcomment %}\n",
            ("src/a.txt", ""),
        ),
        (
            "v/a.hbs",
            "{{!-- {{x}} <button class=\"btn\">Save</button> --}}\n",
            ("src/a.txt", ""),
        ),
        (
            "packages/b/a.html",
            button,
            ("packages/b/package.json", "{\"name\":\"b\"}"),
        ),
        (
            "themes/b/a.html",
            button,
            ("themes/b/.git", "gitdir: ../../modules/b\n"),
        ),
    ] {
        let dir = built(&[(alike, text)], &page);
        write(dir.path(), real.0, real.1);
        let output = rasp(dir.path(), &["dist", "--static-only", "--fix"], &[]);
        assert_eq!(
            read(dir.path(), alike),
            text,
            "{} {}",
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
            ("packages/b/a.html", button),
        ],
        &page,
    );
    let output = rasp(used.path(), &["dist", "--static-only", "--fix"], &[]);
    assert!(
        read(used.path(), "packages/b/a.html").contains("type=\"button\""),
        "a package of the site: {}",
        said(&output)
    );
}

#[test]
fn a_file_with_a_head_is_the_layout_only_when_it_shares_more() {
    let page = "<!doctype html><html><head><meta property=\"og:locale\" content=\"de_DE\"><title>x</title></head><body><nav class=\"top\">Start</nav></body></html>";
    let letter = "<html>\n<head>\n</head>\n<body>\n<p>Welcome aboard</p>\n</body>\n</html>\n";
    let layout = "<html>\n<head>\n<title>{{ title }}</title>\n</head>\n<body>\n<nav class=\"top\">Start</nav>\n{{ content }}\n</body>\n</html>\n";
    let dir = built(&[("mail/welcome.html", letter)], page);
    let output = rasp(dir.path(), &["dist", "--static-only", "--fix"], &[]);
    assert_eq!(
        read(dir.path(), "mail/welcome.html"),
        letter,
        "{}",
        said(&output)
    );
    let dir = built(
        &[("mail/welcome.html", letter), ("src/layout.njk", layout)],
        page,
    );
    let output = rasp(dir.path(), &["dist", "--static-only", "--fix"], &[]);
    assert_eq!(
        read(dir.path(), "mail/welcome.html"),
        letter,
        "{}",
        said(&output)
    );
    assert!(
        read(dir.path(), "src/layout.njk").contains("<html lang=\"de-DE\">"),
        "{}",
        said(&output)
    );
}

#[test]
fn an_attribute_does_not_land_in_a_condition() {
    let source = "<button class=\"b\" {% if off %}disabled{% endif %}>Go</button>\n";
    let dir = built(
        &[("src/a.njk", source)],
        &whole("", "<button class=\"b\" disabled>Go</button>"),
    );
    drop(rasp(dir.path(), &["dist", "--static-only", "--fix"], &[]));
    assert_eq!(
        read(dir.path(), "src/a.njk"),
        source.replace("%}>", "%} type=\"button\">")
    );
}

const BUILT: &str = "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width\"><title>Shop</title></head><body><a class=\"help astro-x1\" href=\"https://help.example/\" target=\"_blank\">Get help</a></body></html>";

#[test]
fn the_source_is_fixed_and_the_build_is_not() {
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
        let output = rasp(dir.path(), &["dist", "--static-only", "--fix"], &[]);
        assert_eq!(
            read(dir.path(), name),
            source.replace("target=\"_blank\"", "target=\"_blank\" rel=\"noopener\""),
            "{name}: {}",
            said(&output)
        );
        assert_eq!(read(dir.path(), "dist/index.html"), BUILT, "{name}");
        assert!(said(&output).contains("npm run build"), "{}", said(&output));
        let fixed = read(dir.path(), name);
        drop(rasp(dir.path(), &["dist", "--static-only", "--fix"], &[]));
        assert_eq!(read(dir.path(), name), fixed, "{name} twice");
    }
}

#[test]
fn jsx_gets_jsx_names() {
    let source = "import photo from \"./photo.png\";\n\nexport default function Layout({ children }) {\n  return (\n    <html>\n      <head>\n        <title>Shop</title>\n      </head>\n      <body>\n        <img className=\"photo\" src={photo} alt=\"Shop\" />\n        {children}\n      </body>\n    </html>\n  );\n}\n";
    let dir = project(&[
        ("package.json", "{\"scripts\":{\"build\":\"make-site\"}}"),
        ("rasp.toml", ""),
        ("src/layout.tsx", source),
        (
            "out/index.html",
            "<!doctype html><html><head><title>Shop</title><meta http-equiv=\"content-language\" content=\"nl\"></head><body><img class=\"photo\" src=\"/assets/photo-Bx81kQ2z.png\" alt=\"Shop\"><p>Hi</p></body></html>",
        ),
    ]);
    write(dir.path(), "out/assets/photo-Bx81kQ2z.png", png(120, 80));
    track(dir.path());
    let output = rasp(
        dir.path(),
        &["out", "--static-only", "--fix", "--unsafe"],
        &[],
    );
    let after = read(dir.path(), "src/layout.tsx");
    for part in [
        "<html lang=\"nl\">",
        "<meta charSet=\"utf-8\" />",
        "alt=\"Shop\" width=\"120\" height=\"80\" />",
    ] {
        assert!(after.contains(part), "{part}: {after}\n{}", said(&output));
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
    let output = rasp(dir.path(), &["dist", "--static-only", "--fix"], &[]);
    assert_eq!(read(dir.path(), "src/a.astro"), source, "{}", said(&output));
    assert_eq!(read(dir.path(), "dist/index.html"), BUILT, "build");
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
    let image = "<img class=\"hero\" src=\"/hero.png\">\n";
    let page = BUILT.replace("</body>", "<img class=\"hero\" src=\"/hero.png\"></body>");
    let dir = project(&[
        ("package.json", "{\"scripts\":{\"build\":\"make-site\"}}"),
        ("dist/index.html", &page),
        ("src/a.astro", &format!("{link}{image}")),
        ("src/b.astro", &format!("{link}\n{image}")),
        ("ignored/c.astro", link),
        (".gitignore", "ignored/\n"),
    ]);
    track(dir.path());
    let output = rasp(
        dir.path(),
        &["dist", "--static-only", "--fix", "--output-format", "json"],
        &[],
    );
    assert_eq!(
        read(dir.path(), "src/a.astro"),
        format!("{link}{image}"),
        "a"
    );
    assert_eq!(
        read(dir.path(), "src/b.astro"),
        format!("{link}\n{image}"),
        "b"
    );
    let all = problems(&output);
    let missing = all
        .iter()
        .find(|problem| problem["rule"] == "image-alt")
        .unwrap();
    assert_eq!(missing["page"], "dist/index.html", "{missing}");
    assert_eq!(missing["file"], Value::Null, "{missing}");
    let places: Vec<String> = missing["candidates"]
        .as_array()
        .unwrap()
        .iter()
        .map(|place| format!("{}:{}", place["file"].as_str().unwrap(), place["line"]))
        .collect();
    assert_eq!(places, ["src/a.astro:2", "src/b.astro:3"], "{missing}");
}

#[test]
fn a_problem_says_where_it_is_and_what_would_be_enough() {
    let page = BUILT.replace("</body>", "<img class=\"hero\" src=\"/hero.png\"></body>");
    let dir = project(&[
        ("package.json", "{\"scripts\":{\"build\":\"make-site\"}}"),
        ("dist/index.html", &page),
        ("src/a.astro", "\n<img class=\"hero\" src=\"/hero.png\">\n"),
    ]);
    track(dir.path());
    let output = rasp(
        dir.path(),
        &["dist", "--static-only", "--output-format", "json"],
        &[],
    );
    let all = problems(&output);
    let missing = all
        .iter()
        .find(|problem| problem["rule"] == "image-alt")
        .unwrap();
    assert_eq!(missing["selector"], "body > img.hero", "{missing}");
    assert_eq!(missing["file"], "src/a.astro", "{missing}");
    assert_eq!(missing["line"], 2, "{missing}");
    assert!(
        missing["message"].as_str().unwrap().contains("no alt"),
        "{missing}"
    );
    assert!(
        missing["expected"].as_str().unwrap().contains("alt"),
        "{missing}"
    );
    assert_eq!(missing["fix"], Value::Null, "never invented");
}

#[test]
fn a_source_tag_that_makes_different_elements_is_left_alone() {
    let source = "{items.map((item) => <img class=\"card\" src={item.src} alt=\"\" />)}\n<button class=\"go\">{label}</button>\n";
    let dir = project(&[
        ("package.json", "{\"scripts\":{\"build\":\"make-site\"}}"),
        (
            "dist/index.html",
            "<!doctype html><html lang=en><head><meta charset=utf-8><meta name=viewport content=width=device-width><title>x</title></head><body><img class=card src=/a.png alt=\"\"><img class=card src=/b.png alt=\"\"><button class=go>One</button><form><button class=go>Two</button></form></body></html>",
        ),
        ("src/a.astro", source),
    ]);
    write(dir.path(), "dist/a.png", png(10, 10));
    write(dir.path(), "dist/b.png", png(20, 10));
    track(dir.path());
    let output = rasp(
        dir.path(),
        &["dist", "--static-only", "--fix", "--unsafe"],
        &[],
    );
    assert_eq!(read(dir.path(), "src/a.astro"), source, "{}", said(&output));
}

#[cfg(unix)]
mod lighthouse {
    use std::os::unix::fs::PermissionsExt as _;

    use super::{
        Path, PathBuf, git, photo, png, problems, project, rasp, read, said, track, write,
    };

    const FAKE: &str = r#"#!/bin/sh
url="$1"
ff=mobile
saved=
for arg in "$@"; do
  case "$arg" in
    --preset=desktop) ff=desktop ;;
    -GA=*) saved="${arg#-GA=}" ;;
  esac
done
page="$FAKE_SITE/index.html"
speed=0.80
grep -q defer "$page" && speed=0.95
access=0.90
grep -q 'aria-labelledby' "$page" && access="$FAKE_ACCESS"
echo "$ff" >> "$FAKE_LOG"
if [ -f "$FAKE_SITE/../.git/flaky" ]; then
  rm "$FAKE_SITE/../.git/flaky"
  echo "The page did not paint any content. (NO_FCP)" >&2
  exit 1
fi
big=
[ -f "$FAKE_SITE/big.png" ] && big=',{"id":"image-delivery-insight","weight":0}'
if [ -n "$saved" ]; then
  mkdir -p "$saved"
  cat > "$saved/artifacts.json" <<JSON
{"ViewportDimensions":{"innerHeight":800,"devicePixelRatio":1},"ImageElements":[
{"src":"${url}a.png","displayedWidth":300,"displayedHeight":200,"clientRect":{"top":0},"isCss":false,"loading":"auto","node":{"devtoolsNodePath":"1,HTML,1,BODY,0,IMG","selector":"body > img.top"}},
{"src":"${url}a.png","displayedWidth":300,"displayedHeight":200,"clientRect":{"top":2000},"isCss":false,"loading":"auto","node":{"devtoolsNodePath":"1,HTML,1,BODY,1,IMG","selector":"body > img.low"}},
{"src":"${url}big.png","displayedWidth":100,"displayedHeight":50,"clientRect":{"top":300},"isCss":false,"loading":"auto","node":{"devtoolsNodePath":"1,HTML,1,BODY,4,IMG","selector":"body > img"}}]}
JSON
fi
cat <<JSON
{"lighthouseVersion":"13.9.0","finalDisplayedUrl":"$url",
"categories":{"performance":{"score":$speed,"auditRefs":[{"id":"lcp-discovery-insight","weight":0}$big]},"accessibility":{"score":$access,"auditRefs":[{"id":"color-contrast","weight":7}]},"best-practices":{"score":1},"seo":{"score":1}},
"audits":{
"image-delivery-insight":{"score":0,"scoreDisplayMode":"metricSavings","title":"Improve image delivery","description":"d","details":{"type":"table","items":[{"url":"${url}big.png","totalBytes":9,"wastedBytes":8}]}},
"color-contrast":{"score":0,"scoreDisplayMode":"binary","title":"Contrast is too low","description":"Low-contrast text is hard to read. [Learn more](https://x.test).","details":{"type":"table","items":[{"node":{"type":"node","path":"1,HTML,1,BODY,2,P","selector":"body > p","snippet":"<p>","explanation":"Expected contrast ratio of 4.5:1"}}]}},
"lcp-discovery-insight":{"score":0,"scoreDisplayMode":"numeric","title":"LCP","description":"d","details":{"type":"list","items":[{"type":"checklist","items":{"priorityHinted":{"value":false},"eagerlyLoaded":{"value":true}}},{"type":"node","path":"1,HTML,1,BODY,0,IMG","selector":"body > img.top"}]}},
"network-dependency-tree-insight":{"score":0,"scoreDisplayMode":"numeric","details":{"type":"list","items":[{"type":"list-section","value":{"type":"table","items":[{"origin":"https://cdn.example","wastedMs":300}]}}]}}
}}
JSON
"#;

    const PAGE: &str = "<!doctype html>\n<html lang=\"en\">\n<head>\n  <meta charset=\"utf-8\">\n  <meta name=\"viewport\" content=\"width=device-width\">\n  <title>x</title>\n  <script src=\"a.js\"></script>\n</head>\n<body>\n  <img class=\"top\" src=\"a.png\" alt=\"a\" width=\"300\" height=\"200\">\n  <img class=\"low\" src=\"a.png\" alt=\"b\" width=\"300\" height=\"200\">\n  <p>Pale words</p>\n  <input aria-labeledby=\"x\" title=\"q\">\n</body>\n</html>\n";

    struct Setup {
        dir: tempfile::TempDir,
        fake: PathBuf,
        log: PathBuf,
    }

    fn setup() -> Setup {
        let dir = project(&[("site/index.html", PAGE), ("site/a.js", "window.a = 1;")]);
        write(dir.path(), "site/a.png", png(300, 200));
        track(dir.path());
        let fake = dir.path().join(".git/fake-lighthouse");
        std::fs::write(&fake, FAKE).unwrap();
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
        let log = dir.path().join(".git/log");
        Setup { dir, fake, log }
    }

    impl Setup {
        fn run(&self, args: &[&str], access: &str) -> std::process::Output {
            let mut all = vec!["site", "--runs", "1"];
            all.extend(args);
            rasp(
                self.dir.path(),
                &all,
                &[
                    ("RASP_LIGHTHOUSE", &self.fake),
                    ("CHROME_PATH", &self.fake),
                    ("FAKE_SITE", &self.dir.path().join("site")),
                    ("FAKE_LOG", &self.log),
                    ("FAKE_ACCESS", Path::new(access)),
                ],
            )
        }

        fn page(&self) -> String {
            read(self.dir.path(), "site/index.html")
        }
    }

    #[test]
    fn a_run_that_painted_nothing_is_repeated() {
        let setup = setup();
        write(setup.dir.path(), ".git/flaky", "");
        let output = setup.run(&["--form-factor", "mobile"], "1");
        assert!(
            said(&output).contains("performance 80"),
            "{}",
            said(&output)
        );
        let runs = std::fs::read_to_string(&setup.log).unwrap();
        assert_eq!(runs.lines().count(), 2, "{runs}");
    }

    #[test]
    fn scores_before_and_after_are_shown() {
        let setup = setup();
        let output = setup.run(&["--fix"], "1");
        assert_eq!(
            setup.page(),
            PAGE.replace("labeledby", "labelledby"),
            "{}",
            said(&output)
        );
        assert!(
            said(&output).contains("/ [mobile]: performance 80 to 80, accessibility 90 to 100"),
            "{}",
            said(&output)
        );
    }

    #[test]
    fn a_fix_that_lowers_a_score_is_undone_and_the_others_stay() {
        let setup = setup();
        let output = setup.run(&["--fix", "--unsafe"], "0.5");
        let page = setup.page();
        assert!(page.contains("aria-labeledby"), "{page}");
        assert!(page.contains("<script src=\"a.js\" defer>"), "{page}");
        assert!(
            said(&output).contains(
                "Undid aria-attribute in 1 place: accessibility on / [mobile] went from 90 to 50"
            ),
            "{}",
            said(&output)
        );
        git(setup.dir.path(), &["add", "-A"]);
        drop(setup.run(&["--fix", "--unsafe"], "0.5"));
        assert_eq!(setup.page(), page, "twice");
    }

    #[test]
    fn what_lighthouse_measured_is_used() {
        let setup = setup();
        let output = setup.run(&["--fix", "--unsafe"], "1");
        let page = setup.page();
        for part in [
            "alt=\"a\" width=\"300\" height=\"200\" fetchpriority=\"high\">",
            "alt=\"b\" width=\"300\" height=\"200\" loading=\"lazy\">",
            "  <link rel=\"preconnect\" href=\"https://cdn.example\">\n  <script src=\"a.js\" defer>",
        ] {
            assert!(page.contains(part), "{part}: {page}\n{}", said(&output));
        }
        drop(setup.run(&["--fix", "--unsafe"], "1"));
        assert_eq!(setup.page(), page, "twice");
    }

    #[test]
    fn an_image_far_larger_than_shown_is_shrunk_once() {
        let setup = setup();
        let root = setup.dir.path();
        let page = PAGE.replace(
            "</body>",
            "<img src=\"big.png\" alt=\"c\" width=\"100\" height=\"50\">\n</body>",
        );
        write(root, "site/index.html", &page);
        write(root, "site/big.png", photo(1600, 800));
        git(root, &["add", "-A"]);
        let before = std::fs::metadata(root.join("site/big.png")).unwrap().len();
        drop(setup.run(&["--fix"], "1"));
        let same = std::fs::metadata(root.join("site/big.png")).unwrap().len();
        assert_eq!(same, before, "only with --unsafe");
        let output = setup.run(&["--fix", "--unsafe"], "1");
        let small = std::fs::read(root.join("site/big.png")).unwrap();
        assert!((small.len() as u64) < before, "{}", said(&output));
        let width = u32::from_be_bytes(small[16..20].try_into().unwrap());
        assert!((200..=300).contains(&width), "{width}");
        assert!(
            setup.page().contains("width=\"100\" height=\"50\""),
            "attributes"
        );
        drop(setup.run(&["--fix", "--unsafe"], "1"));
        assert_eq!(
            std::fs::read(root.join("site/big.png")).unwrap(),
            small,
            "twice"
        );
    }

    #[test]
    fn an_image_that_git_cannot_restore_is_left_alone() {
        let setup = setup();
        let root = setup.dir.path();
        let page = PAGE.replace(
            "</body>",
            "<img src=\"big.png\" alt=\"c\" width=\"100\" height=\"50\">\n</body>",
        );
        write(root, "site/index.html", &page);
        write(root, "site/big.png", photo(1500, 750));
        git(root, &["add", "-A"]);
        let changed = photo(1600, 800);
        write(root, "site/big.png", &changed);
        drop(setup.run(&["--fix", "--unsafe"], "1"));
        assert_eq!(
            std::fs::read(root.join("site/big.png")).unwrap(),
            changed,
            "not in git"
        );
    }

    #[test]
    #[ignore = "downloads Chrome for Testing and Lighthouse; run with --ignored"]
    fn real_lighthouse_scores_rise() {
        let has_node = std::process::Command::new("node")
            .arg("--version")
            .output()
            .is_ok();
        if !has_node {
            return;
        }
        let dir = super::garden();
        track(dir.path());
        let output = rasp(
            dir.path(),
            &["site", "--runs", "1", "--fix", "--output-format", "json"],
            &[],
        );
        let report: serde_json::Value = serde_json::from_slice(&output.stdout)
            .unwrap_or_else(|error| panic!("{error}: {}", said(&output)));
        for (before, after) in report["before"]
            .as_array()
            .unwrap()
            .iter()
            .zip(report["results"].as_array().unwrap())
        {
            for category in ["accessibility", "best-practices"] {
                let score = |result: &serde_json::Value| {
                    result["median"]["scores"][category].as_f64().unwrap()
                };
                assert!(score(after) > score(before), "{category}: {report}");
            }
        }
        assert_eq!(read(dir.path(), "site/index.html"), super::REPAIRED);
    }

    #[test]
    fn problems_from_lighthouse_have_a_place() {
        let setup = setup();
        let output = setup.run(&["--output-format", "json"], "1");
        let all = problems(&output);
        let contrast: Vec<_> = all
            .iter()
            .filter(|problem| problem["rule"] == "color-contrast")
            .collect();
        assert_eq!(contrast.len(), 1, "one for both form factors: {all:?}");
        let contrast = contrast[0];
        assert_eq!(contrast["from"], "lighthouse", "{contrast}");
        assert_eq!(contrast["file"], "site/index.html", "{contrast}");
        assert_eq!(contrast["line"], 12, "{contrast}");
        assert_eq!(contrast["message"], "Expected contrast ratio of 4.5:1");
        assert_eq!(contrast["expected"], "Low-contrast text is hard to read.");
        assert_eq!(setup.page(), PAGE, "an audit never edits");
    }
}
