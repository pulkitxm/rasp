use std::error::Error;
use std::panic::catch_unwind;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use rasp_kotlin::{Config, Failure, format, lint};

const SLOW: Duration = Duration::from_secs(5);
const JUNK: &[&str] = &[
    "{",
    "}",
    "(",
    ")",
    "[",
    "]",
    "<",
    ">",
    "\"",
    "\"\"\"",
    "'",
    "`",
    "/*",
    "*/",
    "/**",
    "//",
    "${",
    "$",
    "@",
    "@[",
    "@file:",
    "->",
    "=",
    "==",
    "::",
    "?.",
    "!!",
    "..",
    "..<",
    ";",
    ",",
    ":",
    "|",
    "\\",
    "\u{0}",
    "\u{feff}",
    "\r",
    "\r\n",
    "\n",
    "\t",
    "\u{e9}",
    "\u{1f600}",
    "\u{2028}",
    "#!",
    "if (",
    "else ",
    "when {",
    "fun ",
    "class ",
    "object ",
    "val ",
    "return ",
    "import ",
    "package ",
    "try {",
    "catch (",
    "by ",
    "get() ",
    "where ",
    "typealias ",
    "suspend ",
    "0x",
    "1e",
    "1_",
    "// ktlint-disable ",
    "/* ktlint-disable */",
    "@Suppress(\"ktlint\")",
];

struct Random(u64);

impl Random {
    const fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut value = self.0;
        value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        value ^ (value >> 31)
    }

    fn below(&mut self, end: usize) -> usize {
        let end = u64::try_from(end.max(1)).unwrap_or(u64::MAX);
        usize::try_from(self.next() % end).unwrap_or(0)
    }

    fn position(&mut self, text: &str) -> usize {
        let mut at = self.below(text.len() + 1);
        while !text.is_char_boundary(at) {
            at -= 1;
        }
        at
    }

    fn range(&mut self, text: &str, most: usize) -> std::ops::Range<usize> {
        let start = self.position(text);
        let mut end = (start + 1 + self.below(most)).min(text.len());
        while !text.is_char_boundary(end) {
            end += 1;
        }
        start..end
    }
}

fn broken(source: &str, other: &str, random: &mut Random) -> String {
    let mut text = source.to_owned();
    for _ in 0..=random.below(3) {
        match random.below(9) {
            0 => text.truncate(random.position(&text)),
            1 => drop(text.drain(..random.position(&text))),
            2 => {
                let range = random.range(&text, 40);
                text.replace_range(range, "");
            }
            3 => {
                let range = random.range(&text, 200);
                let copy = text.get(range).unwrap_or_default().to_owned();
                text.insert_str(random.position(&text), &copy);
            }
            4 => {
                let part = other.get(random.range(other, 200)).unwrap_or_default();
                text.insert_str(random.position(&text), part);
            }
            5 => {
                let brackets: Vec<usize> = text
                    .match_indices(['(', ')', '{', '}', '[', ']', '"', ',', '='])
                    .map(|(at, _)| at)
                    .collect();
                if let Some(at) = brackets.get(random.below(brackets.len())) {
                    text.remove(*at);
                }
            }
            6 => {
                let lines: Vec<&str> = text.split_inclusive('\n').collect();
                let (a, b) = (random.below(lines.len()), random.below(lines.len()));
                let mut lines = lines;
                if a < lines.len() && b < lines.len() {
                    lines.swap(a, b);
                }
                text = lines.concat();
            }
            _ => {
                let junk = JUNK.get(random.below(JUNK.len())).unwrap_or(&"");
                text.insert_str(random.position(&text), junk);
            }
        }
    }
    text
}

fn is_unexpected(failure: &Failure) -> bool {
    failure.message.contains("unexpectedly") || failure.message.contains("on every run")
}

fn problem(text: &str, config: &Config) -> (Option<String>, bool) {
    let start = Instant::now();
    let (_, failure) = lint(text, "A.kt", config);
    if let Some(failure) = failure.filter(is_unexpected) {
        return (Some(format!("lint: {}", failure.message)), false);
    }
    let formatted = format(text, "A.kt", config);
    let took = start.elapsed();
    if took > SLOW {
        return (Some(format!("slow: {took:?}")), formatted.is_ok());
    }
    let Ok(once) = formatted else {
        let failure = formatted.err().filter(is_unexpected);
        return (
            failure.map(|failure| format!("format: {}", failure.message)),
            false,
        );
    };
    let wrong = match format(&once, "A.kt", config) {
        Ok(twice) if twice == once => None,
        Ok(_) => Some("changes again".to_owned()),
        Err(failure) => Some(format!("second run: {}", failure.message)),
    };
    (wrong, true)
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [list, count, seed, threads, output] = args.as_slice() else {
        return Err(
            "listfile count seed threads|0 output-directory (0: only write the inputs)".into(),
        );
    };
    let (count, seed): (usize, u64) = (count.parse()?, seed.parse()?);
    let files: Vec<String> = std::fs::read_to_string(list)?
        .lines()
        .filter_map(|file| std::fs::read_to_string(file).ok())
        .filter(|text| (1..20_000).contains(&text.len()))
        .collect();
    if files.is_empty() {
        return Err("the list names no readable file of 1 to 19,999 bytes".into());
    }
    std::fs::create_dir_all(output)?;
    let threads: usize = threads.parse()?;
    let only_write = threads == 0;
    let config = Config::from_properties(std::collections::HashMap::default());
    let (next, bad, valid) = (
        AtomicUsize::new(0),
        AtomicUsize::new(0),
        AtomicUsize::new(0),
    );
    std::thread::scope(|scope| {
        for _ in 0..threads.max(1) {
            let work = || loop {
                let index = next.fetch_add(1, Ordering::Relaxed);
                if index >= count {
                    break;
                }
                let first = Random(seed).next();
                let mut random = Random(first ^ u64::try_from(index).unwrap_or(0));
                random.0 = random.next();
                let (Some(source), Some(other)) = (
                    files.get(random.below(files.len())),
                    files.get(random.below(files.len())),
                ) else {
                    break;
                };
                let text = broken(source, other, &mut random);
                if only_write {
                    let _ = std::fs::write(format!("{output}/B{index}.kt"), &text);
                    continue;
                }
                let (wrong, is_valid) = catch_unwind(|| problem(&text, &config))
                    .unwrap_or_else(|_| (Some("panic".to_owned()), false));
                valid.fetch_add(usize::from(is_valid), Ordering::Relaxed);
                if let Some(wrong) = wrong {
                    bad.fetch_add(1, Ordering::Relaxed);
                    println!("{index} {wrong}");
                    let _ = std::fs::write(format!("{output}/{index}.kt"), &text);
                }
            };
            let builder = std::thread::Builder::new().stack_size(256 << 20);
            builder.spawn_scoped(scope, work)?;
        }
        Ok::<_, std::io::Error>(())
    })?;
    println!(
        "{count} inputs from {} files with seed {seed}: {} still valid, {} problems",
        files.len(),
        valid.into_inner(),
        bad.into_inner()
    );
    Ok(())
}
