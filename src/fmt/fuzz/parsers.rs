use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use super::mutate::{Random, case, smallest};
use super::{QUICK_CASES, STACK_SIZE, Target, Watch, caught, number, record_panics};
use crate::lang::Lang;

const FOLDERS: [&str; 2] = ["tests/fixtures/fuzz-parsers", "tests/fixtures/fuzz-seeds"];
const SAVED: &str = "tests/fixtures/fuzz-parsers-saved";
const SLOW: Duration = Duration::from_secs(3);
const MOST_FINDINGS: usize = 12;

const TARGET: Target = Target {
    name: "parsers",
    file: "f",
    comments: &[("/* ", " */"), (" # ", "\n"), ("<!-- ", " -->")],
    nest: ("[", "]"),
    same: |_, _| Ok(true),
};

type Parser = (&'static str, fn(&Path, &str));

const PARSERS: &[Parser] = &[
    ("comments", comments),
    ("lines of code", lines_of_code),
    ("page markup", page_markup),
    ("sitemaps", sitemaps),
    ("env files", env_files),
    ("translations", translations),
    ("documents", documents),
    ("settings", settings),
    ("Docker images", |path, text| {
        _ = crate::tools::docker::is_image(path, text);
    }),
    ("Kotlin tokens", |_, text| {
        drop(crate::tools::kotlin_tokens::accessor_semicolons(text));
        _ = crate::tools::kotlin_tokens::empty_else_branches(text);
    }),
    #[cfg(feature = "js")]
    ("modules", modules),
];

fn comments(path: &Path, text: &str) {
    let own = Lang::detect(&path.to_string_lossy());
    let all = [
        Lang::Rust,
        Lang::JavaScript,
        Lang::Python,
        Lang::Shell,
        Lang::Php,
        Lang::Swift,
        Lang::Css,
        Lang::Html,
        Lang::Vue,
        Lang::Sql,
        Lang::Dockerfile,
    ];
    for lang in std::iter::once(own).chain(all) {
        let lexed = crate::comments::lex(text, lang);
        let mut end = 0;
        for comment in &lexed.comments {
            assert!(end <= comment.start, "{lang:?} comments overlap");
            assert!(comment.start < comment.end, "{lang:?} comment is empty");
            assert!(
                text.get(comment.start..comment.end).is_some(),
                "{lang:?} comment outside the text"
            );
            end = comment.end;
        }
        for &(start, end) in &lexed.strings {
            assert!(text.get(start..end).is_some(), "{lang:?} string outside");
        }
    }
}

fn lines_of_code(path: &Path, text: &str) {
    use crate::loc::{language, syntax};
    let options = syntax::Options {
        doc_strings_as_comments: text.len().is_multiple_of(2),
    };
    let count = language::Lang::all().count();
    let any = language::Lang::all().nth(text.len() % count);
    for lang in language::Lang::from_path(path).into_iter().chain(any) {
        drop(syntax::parse(lang, text.as_bytes(), options));
    }
    drop(syntax::decode(text.as_bytes().to_vec()));
}

fn page_markup(path: &Path, text: &str) {
    use crate::audit::markup;
    drop(markup::tags(text, &|_| true));
    drop(markup::tag(text));
    drop(markup::decoded(text.as_bytes()));
    _ = markup::kind(text, &path.to_string_lossy());
    _ = markup::is_html(text.as_bytes());
    if let Ok(page) = url::Url::parse("https://example.com/a/") {
        drop(markup::redirect(text, &page));
    }
}

fn sitemaps(_: &Path, text: &str) {
    use crate::audit::sitemap;
    drop(sitemap::robots_sitemaps(text));
    if let Ok(base) = url::Url::parse("https://example.com/") {
        drop(sitemap::listed(text.as_bytes(), &base));
    }
    drop([
        sitemap::quoted(text),
        sitemap::short(text),
        sitemap::long(text),
    ]);
}

fn env_files(_: &Path, text: &str) {
    drop(crate::env::dotenv::parse(text));
    let (specs, _) = crate::env::spec::parse_schema(text);
    for spec in specs.values() {
        drop(spec.check_definition());
        drop(spec.validate(text.lines().next().unwrap_or_default()));
    }
}

fn translations(path: &Path, text: &str) {
    use crate::i18n::formats;
    let names = [
        "a.json",
        "a.yaml",
        "a.po",
        "a.arb",
        "a.xliff",
        "strings.xml",
        "a.strings",
        "a.xcstrings",
    ];
    for name in std::iter::once(path).chain(names.iter().map(Path::new)) {
        if let Some(kind) = formats::Kind::from_path(name) {
            drop(formats::parse(kind, text, Some("de"), "."));
        }
    }
    for json in [true, false] {
        if let Err((at, _)) = formats::parse_node(text, json) {
            _ = formats::line_at(text, at);
        }
    }
    drop(formats::json_lines(text, "."));
    drop(formats::yaml_lines(text, "."));
    drop(formats::po_escape(text));
    drop(formats::decode(text.as_bytes()));
}

fn documents(_: &Path, text: &str) {
    for name in ["a.json", "a.yaml", "a.toml"] {
        drop(crate::schema::fetch::parse_text(text, name));
    }
}

fn settings(_: &Path, text: &str) {
    drop(crate::config::Config::parse(text, Path::new("rasp.toml")));
    if let Some(found) = super::super::editorconfig::EditorConfig::parse(text, Path::new("/a")) {
        let path = Path::new("/a/b1/c.ts");
        drop(super::super::editorconfig::properties(path, [&found]));
    }
}

#[cfg(feature = "js")]
fn modules(path: &Path, text: &str) {
    use crate::deadcode::js::{html, parse};
    for name in [path, Path::new("a.mdx"), Path::new("a.tsx")] {
        drop(parse::script_source(name, text));
        drop(parse::parse(name, text, true));
        _ = parse::is_module(name, text);
        drop(parse::config_aliases(name, text));
        drop(parse::config_object(name, text));
    }
    drop(html::page(text));
}

fn seeds(folder: &str) -> Vec<(String, String)> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join(folder);
    let mut seeds: Vec<(String, String)> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let text = std::fs::read_to_string(entry.path()).ok()?;
            Some((entry.file_name().to_string_lossy().into_owned(), text))
        })
        .collect();
    seeds.sort();
    seeds
}

fn problem(parser: &Parser, name: &str, text: &str) -> Option<String> {
    let start = Instant::now();
    let found = caught(|| parser.1(Path::new(name), text)).err();
    let slow = || {
        let took = start.elapsed();
        (took > SLOW).then(|| format!("took {took:?}"))
    };
    found.or_else(slow)
}

#[test]
fn parsers() {
    let work = || {
        record_panics();
        for (name, text) in seeds(SAVED) {
            for parser in PARSERS {
                assert_eq!(problem(parser, &name, &text), None, "{} {name}", parser.0);
            }
        }
        let files: Vec<(String, String)> =
            FOLDERS.iter().flat_map(|folder| seeds(folder)).collect();
        assert!(!files.is_empty(), "no seeds");
        let limit = number("RASP_FUZZ_SECONDS").map(Duration::from_secs);
        let seed = number("RASP_FUZZ_SEED").unwrap_or(1);
        let mut random = Random::new(seed);
        let start = Instant::now();
        let mut cases = 0;
        let mut findings: Vec<(String, String)> = Vec::new();
        let stop = AtomicBool::new(false);
        while limit.map_or(cases < QUICK_CASES, |limit| start.elapsed() < limit)
            && !stop.load(Ordering::Relaxed)
        {
            let (name, seed) = &files[random.below(files.len())];
            let text = case(&TARGET, &[seed.as_str()], &[], false, &mut random);
            cases += 1;
            let _watch = Watch::start(text.clone(), "parsers");
            for parser in PARSERS {
                let Some(found) = problem(parser, name, &text) else {
                    continue;
                };
                let place = |found: &str| found.split(':').take(3).collect::<String>();
                let kind = format!("{} {}", parser.0, place(&found));
                if findings.iter().any(|(known, _)| *known == kind) {
                    continue;
                }
                let text = smallest(&text, |shorter| {
                    problem(parser, name, shorter)
                        .is_some_and(|other| place(&other) == place(&found))
                });
                println!("parsers: {kind}\n{name} {text:?}\n{found}\n");
                findings.push((kind, text));
                stop.store(findings.len() >= MOST_FINDINGS, Ordering::Relaxed);
            }
        }
        println!(
            "parsers: {cases} files through {} parsers in {} s, seed {seed}",
            PARSERS.len(),
            start.elapsed().as_secs()
        );
        assert!(findings.is_empty(), "{} findings", findings.len());
    };
    let thread = std::thread::Builder::new()
        .stack_size(STACK_SIZE)
        .spawn(work);
    let thread = thread.unwrap_or_else(|error| panic!("{error}"));
    if let Err(panic) = thread.join() {
        std::panic::resume_unwind(panic);
    }
}
