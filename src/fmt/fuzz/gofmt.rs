use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::Path;
use std::process::Command;

use super::mutate::{Random, case, smallest};
use super::{GO, number, seeds};
use crate::config::FmtConfig;
use crate::tools::{Formatter, format_all};

const BATCH: usize = 200;
const MOVED_CONSTRAINT: &str = "a build constraint that has no effect where it stands";
const UNSAFE: &str = "formatting would change the meaning of the code";
const DOTS: &str = "...";
const DOTS_BEFORE_THE_END: &str = "can only use ... with final parameter";

type Official = Result<String, Vec<String>>;

fn official(gofmt: &OsString, texts: &[&str]) -> Vec<Official> {
    let directory = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let place = |at: usize| directory.path().join(format!("{at}.go"));
    for (at, text) in texts.iter().enumerate() {
        std::fs::write(place(at), text).unwrap_or_else(|error| panic!("{error}"));
    }
    let output = Command::new(gofmt)
        .args(["-w", "."])
        .current_dir(directory.path())
        .output()
        .unwrap_or_else(|error| panic!("{error}"));
    let errors = String::from_utf8_lossy(&output.stderr);
    let mut refused: BTreeMap<usize, Vec<String>> = BTreeMap::new();
    for line in errors.lines() {
        if let Some((name, why)) = line.split_once(".go:")
            && let Ok(at) = name.parse()
        {
            refused.entry(at).or_default().push(why.to_owned());
        }
    }
    (0..texts.len())
        .map(|at| {
            refused.remove(&at).map_or_else(
                || Ok(std::fs::read_to_string(place(at)).unwrap_or_else(|error| panic!("{error}"))),
                Err,
            )
        })
        .collect()
}

fn settled(gofmt: &dyn Fn(&str) -> Official, mut text: String) -> Option<String> {
    for _ in 0..16 {
        let next = gofmt(&text).ok()?;
        if next == text {
            return Some(text);
        }
        text = next;
    }
    None
}

fn without_early_dots(text: &str, reasons: &[String]) -> Option<String> {
    if reasons.is_empty() {
        return None;
    }
    let mut lines: Vec<String> = text.split('\n').map(str::to_owned).collect();
    for reason in reasons.iter().rev() {
        let mut parts = reason.splitn(3, ':');
        let mut number = || parts.next()?.parse::<usize>().ok()?.checked_sub(1);
        let (line, column) = (number()?, number()?);
        if !parts.next()?.contains(DOTS_BEFORE_THE_END) {
            return None;
        }
        let line = lines.get_mut(line)?;
        if !line.get(column..)?.starts_with(DOTS) {
            return None;
        }
        line.replace_range(column..column + DOTS.len(), "");
    }
    Some(lines.join("\n"))
}

fn disagreement(
    source: &str,
    ours: &dyn Fn(&str) -> Result<String, String>,
    gofmt: &dyn Fn(&str) -> Official,
) -> Option<String> {
    disagree(source, ours(source), gofmt(source), ours, gofmt)
}

fn disagree(
    source: &str,
    printed: Result<String, String>,
    official: Official,
    ours: &dyn Fn(&str) -> Result<String, String>,
    gofmt: &dyn Fn(&str) -> Official,
) -> Option<String> {
    match (printed, official) {
        (Ok(ours), Ok(theirs)) if ours == theirs => None,
        (Err(_), Err(_)) => None,
        (Ok(ours), Ok(theirs)) => match settled(gofmt, theirs) {
            Some(theirs) if ours == theirs => None,
            theirs => Some(format!("rasp  {ours:?}\ngofmt {theirs:?}")),
        },
        (Err(why), Ok(theirs)) => {
            let breaks = gofmt(&theirs).is_err() && why.contains(UNSAFE);
            let is_moved = why.contains(MOVED_CONSTRAINT)
                && settled(gofmt, theirs).is_none_or(|text| text.contains("//go:build "));
            (!breaks && !is_moved).then(|| format!("only rasp refuses it: {why}"))
        }
        (Ok(printed), Err(reasons)) => {
            let is_same_without_dots = without_early_dots(source, &reasons).is_some_and(|plain| {
                let same = |other: String| other.replace(DOTS, "") == printed.replace(DOTS, "");
                disagreement(&plain, ours, gofmt).is_none() && ours(&plain).is_ok_and(same)
            });
            (!is_same_without_dots)
                .then(|| format!("only gofmt refuses it, rasp prints {printed:?}"))
        }
    }
}

fn printed(texts: &[&str]) -> Vec<Result<String, String>> {
    let files: Vec<(&Path, &str)> = texts
        .iter()
        .map(|text| (Path::new("f.go"), *text))
        .collect();
    format_all(Formatter::Gofmt, &files, &FmtConfig::default())
        .unwrap_or_else(|error| panic!("{error:#}"))
        .into_iter()
        .map(|output| match output {
            Ok(output) => Ok(output.text),
            Err(error) => Err(format!("{error:#}")),
        })
        .collect()
}

fn differs(gofmt: &OsString, texts: &[&str]) -> Vec<(usize, String)> {
    let ours = |text: &str| printed(&[text]).remove(0);
    let theirs = |text: &str| official(gofmt, &[text]).remove(0);
    let pairs = printed(texts).into_iter().zip(official(gofmt, texts));
    pairs
        .zip(texts)
        .enumerate()
        .filter_map(|(at, ((printed, official), text))| {
            disagree(text, printed, official, &ours, &theirs).map(|why| (at, why))
        })
        .collect()
}

fn moves_lines(text: &str) -> bool {
    text.contains("//line ") || text.contains("/*line ")
}

#[test]
#[ignore = "needs RASP_PARITY_GOFMT"]
fn go_prints_what_gofmt_prints() {
    let gofmt = std::env::var_os("RASP_PARITY_GOFMT").expect("RASP_PARITY_GOFMT names gofmt");
    let seeds = seeds(&GO);
    let seeds: Vec<&str> = seeds.iter().map(String::as_str).collect();
    let mut random = Random::new(number("RASP_FUZZ_SEED").unwrap_or(1));
    let limit = std::time::Duration::from_secs(number("RASP_FUZZ_SECONDS").unwrap_or(2));
    let start = std::time::Instant::now();
    let mut pool = Vec::new();
    let mut files = 0;
    let mut found: Vec<String> = Vec::new();
    while start.elapsed() < limit && found.len() < 6 {
        let texts: Vec<String> = (0..BATCH)
            .map(|_| case(&GO, &seeds, &pool, false, &mut random))
            .collect();
        let texts: Vec<&str> = texts
            .iter()
            .map(String::as_str)
            .filter(|text| !moves_lines(text))
            .collect();
        let different = differs(&gofmt, &texts);
        files += texts.len();
        for (at, _) in &different {
            let fails = |text: &str| !differs(&gofmt, &[text]).is_empty();
            let source = smallest(texts[*at], fails);
            let why = differs(&gofmt, &[&source]).remove(0).1;
            found.push(format!("source {source:?}\n{why}"));
        }
        pool.extend(
            texts
                .iter()
                .enumerate()
                .filter(|(at, text)| {
                    text.len() < 2000 && different.iter().all(|(other, _)| other != at)
                })
                .map(|(_, text)| (*text).to_owned()),
        );
        pool.truncate(4000);
    }
    println!(
        "go against gofmt: {files} files in {} s",
        start.elapsed().as_secs()
    );
    assert!(found.is_empty(), "{}", found.join("\n\n"));
}

#[test]
fn the_check_against_gofmt_excuses_only_what_gofmt_cannot_do() {
    let early = |reasons: &'static [&'static str]| {
        move |text: &str| match text {
            "f(a, b ...int)" | "f(a, b ...int) x(" => {
                Err(reasons.iter().map(|&reason| reason.to_owned()).collect())
            }
            "f(a, b int) x(" => Err(vec!["1:15: expected operand".to_owned()]),
            other => Ok(other.to_owned()),
        }
    };
    let dots: &[&str] = &["1:8: can only use ... with final parameter"];
    let same = |text: &str| Ok(text.to_owned());
    let source = "f(a, b ...int)";
    assert_eq!(disagreement(source, &same, &early(dots)), None);
    let loses = |text: &str| Ok(text.replace("a, ", if text.contains(DOTS) { "" } else { "a, " }));
    assert!(disagreement(source, &loses, &early(dots)).is_some());
    let hidden = "f(a, b ...int) x(";
    assert!(disagreement(hidden, &same, &early(dots)).is_some());
    for reasons in [
        &["1:8: expected operand"][..],
        &[],
        &["1:3: can only use ... with final parameter"],
        &[
            "1:8: can only use ... with final parameter",
            "2:1: expected operand",
        ],
    ] {
        assert!(
            disagreement(source, &same, &early(reasons)).is_some(),
            "{reasons:?}"
        );
    }

    let refuses = |why: &'static str| move |_: &str| Err(why.to_owned());
    let unreadable = |text: &str| match text {
        "source" => Ok("//go:build ignore package p type T int".to_owned()),
        _ => Err(vec!["1:1: expected ';'".to_owned()]),
    };
    assert_eq!(
        disagreement("source", &refuses(MOVED_CONSTRAINT), &unreadable),
        None
    );
    assert_eq!(disagreement("source", &refuses(UNSAFE), &unreadable), None);
    assert!(disagreement("source", &refuses("it is broken"), &unreadable).is_some());
    let readable = |_: &str| Ok("package p".to_owned());
    assert!(disagreement("source", &refuses(MOVED_CONSTRAINT), &readable).is_some());
    assert!(disagreement("source", &refuses(UNSAFE), &readable).is_some());
}
