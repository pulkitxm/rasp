use std::ffi::OsString;
use std::path::Path;
use std::process::Command;

use super::mutate::{Random, case, smallest};
use super::{GO, number, seeds};
use crate::config::FmtConfig;
use crate::tools::{Formatter, format_all};

const BATCH: usize = 200;
const MOVED_CONSTRAINT: &str = "a build constraint that has no effect where it stands";

fn official(gofmt: &OsString, texts: &[&str]) -> Vec<Option<String>> {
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
    let refused: Vec<usize> = errors
        .lines()
        .filter_map(|line| line.split_once(".go:")?.0.parse().ok())
        .collect();
    (0..texts.len())
        .map(|at| {
            (!refused.contains(&at)).then(|| {
                std::fs::read_to_string(place(at)).unwrap_or_else(|error| panic!("{error}"))
            })
        })
        .collect()
}

fn settled(gofmt: &OsString, mut text: String) -> Option<String> {
    for _ in 0..16 {
        let next = official(gofmt, &[&text]).remove(0)?;
        if next == text {
            return Some(text);
        }
        text = next;
    }
    None
}

fn differs(gofmt: &OsString, texts: &[&str]) -> Vec<(usize, String)> {
    let files: Vec<(&Path, &str)> = texts
        .iter()
        .map(|text| (Path::new("f.go"), *text))
        .collect();
    let ours = format_all(Formatter::Gofmt, &files, &FmtConfig::default())
        .unwrap_or_else(|error| panic!("{error:#}"));
    ours.into_iter()
        .zip(official(gofmt, texts))
        .enumerate()
        .filter_map(|(at, pair)| {
            let why = match (pair.0.map(|ours| ours.text), pair.1) {
                (Ok(ours), Some(theirs)) if ours == theirs => return None,
                (Err(_), None) => return None,
                (Ok(ours), Some(theirs)) => match settled(gofmt, theirs) {
                    Some(theirs) if ours == theirs => return None,
                    theirs => format!("rasp  {ours:?}\ngofmt {theirs:?}"),
                },
                (Err(error), Some(theirs)) => {
                    let why = format!("{error:#}");
                    if why.contains(MOVED_CONSTRAINT)
                        && settled(gofmt, theirs).is_some_and(|text| text.contains("//go:build "))
                    {
                        return None;
                    }
                    format!("only rasp refuses it: {why}")
                }
                (Ok(ours), None) => format!("only gofmt refuses it, rasp prints {ours:?}"),
            };
            Some((at, why))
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
