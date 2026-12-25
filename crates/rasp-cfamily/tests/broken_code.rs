use rasp_cfamily::budget::Limits;
use rasp_cfamily::safe::{Failure, format};
use rasp_cfamily::tool::Outcome;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

const STYLES: [&str; 5] = [
    "BasedOnStyle: Google\nInsertBraces: true\nRemoveSemicolon: true\nEnumTrailingComma: Insert\nRawStringFormats:\n  - Language: Cpp\n    Delimiters: [cc]\n    BasedOnStyle: google\n",
    "BasedOnStyle: LLVM\nRemoveBracesLLVM: true\nRemoveParentheses: MultipleParentheses\nEnumTrailingComma: Remove\nCompactNamespaces: true\n",
    "BasedOnStyle: Mozilla\nRemoveParentheses: ReturnStatement\nQualifierAlignment: Left\nSortUsingDeclarations: Lexicographic\nReflowComments: Always\n",
    "BasedOnStyle: Microsoft\nQualifierAlignment: Right\nInsertBraces: true\nColumnLimit: 40\nIntegerLiteralSeparator: {Decimal: 3, Hex: 2}\n",
    "BasedOnStyle: WebKit\nColumnLimit: 60\nRemoveSemicolon: true\nNumericLiteralCase: {Prefix: Lower, HexDigit: Upper, Suffix: Upper}\nAlignConsecutiveAssignments: true\n",
];

const PIECES: &[&str] = &[
    "if (a) ",
    "else ",
    "LOG(x)\n",
    "return (a);",
    "T x((A()));",
    "A<b, (c > d)> ",
    "auto l = [](auto x) -> decltype(auto) {",
    "#include <a/3D.h>\n",
    "__asm {",
    "{",
    "}",
    "(",
    ")",
    "[",
    "]",
    "<",
    ">",
    ";",
    ",",
    ":",
    "::",
    "?",
    "\"",
    "'",
    "/*",
    "*/",
    "//",
    "\\\n",
    "\n",
    "\r\n",
    "\t",
    "#",
    "#if 0\n",
    "#else\n",
    "#endif\n",
    "#define A ",
    "R\"(",
    ")\"",
    "template <",
    "namespace a {",
    "@",
    "@interface ",
    "^",
    "&&",
    "->",
    "=>",
    "...",
    "\u{e9}",
    "\u{4e2d}",
    "\0",
    "// clang-format off\n",
    "// clang-format on\n",
    "operator",
    "case a:",
    "public:",
    "enum {",
    "= {",
    "[[",
    "]]",
    "requires ",
    "co_await ",
    "import ",
    "asm(",
];

struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, limit: usize) -> usize {
        usize::try_from(self.next() >> 8).unwrap_or(usize::MAX) % limit.max(1)
    }

    fn piece(&mut self) -> &'static str {
        let index = self.below(PIECES.len());
        PIECES.get(index).copied().unwrap_or_default()
    }

    fn place(&mut self, text: &str) -> usize {
        let mut at = self.below(text.len() + 1);
        while !text.is_char_boundary(at) {
            at -= 1;
        }
        at
    }

    fn span(&mut self, text: &str, longest: usize) -> std::ops::Range<usize> {
        let start = self.place(text);
        let mut end = (start + self.below(longest)).min(text.len());
        while !text.is_char_boundary(end) {
            end += 1;
        }
        start..end
    }
}

fn broken(random: &mut Random, code: &str, other: &str) -> String {
    let mut text = code.to_owned();
    for _ in 0..=random.below(4) {
        match random.below(7) {
            0 => {
                let at = random.place(&text);
                text.truncate(at);
            }
            1 => {
                let span = random.span(&text, 60);
                text.replace_range(span, "");
            }
            2 => {
                let span = random.span(&text, 400);
                let piece = text.get(span).unwrap_or_default().to_owned();
                let at = random.place(&text);
                text.insert_str(at, &piece);
            }
            3 => {
                let span = random.span(other, 400);
                let at = random.place(&text);
                text.insert_str(at, other.get(span).unwrap_or_default());
            }
            4 => {
                let span = random.span(&text, 3);
                text.replace_range(span, random.piece());
            }
            _ => {
                let at = random.place(&text);
                text.insert_str(at, random.piece());
            }
        }
    }
    text
}

#[cfg(test)]
fn number(name: &str, default: usize) -> usize {
    std::env::var(name).map_or(default, |value| value.parse().unwrap())
}

#[cfg(test)]
fn sources() -> Vec<PathBuf> {
    if let Some(list) = std::env::var_os("RASP_BROKEN_FILES") {
        return std::fs::read_to_string(list)
            .unwrap()
            .lines()
            .map(PathBuf::from)
            .collect();
    }
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/cfamily");
    let mut files: Vec<PathBuf> = std::fs::read_dir(fixtures)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.is_file())
        .collect();
    files.sort();
    files
}

fn problem(path: &Path, text: &str) -> Option<String> {
    let limits = Limits {
        time: Some(Duration::from_secs(600)),
        memory: Some(1024),
        stack: None,
    };
    let once = match format(path, text, limits) {
        Ok(Outcome::Formatted(once)) => once,
        Ok(Outcome::Ignored) | Err(Failure::Refused(_)) => return None,
        Err(failure) => return Some(failure.to_string()),
    };
    match format(path, &once, limits) {
        Ok(Outcome::Formatted(twice)) if twice == once => None,
        Ok(_) => Some("a second run changes the text".to_owned()),
        Err(failure) => Some(format!("a second run fails: {failure}")),
    }
}

#[test]
fn broken_code_never_crashes_and_settles() {
    let count = number("RASP_BROKEN_COUNT", 400);
    let seed = number("RASP_BROKEN_SEED", 1);
    let styles = tempfile::tempdir().unwrap();
    let folders: Vec<PathBuf> = (0..STYLES.len())
        .map(|index| styles.path().join(index.to_string()))
        .collect();
    for (folder, style) in folders.iter().zip(STYLES) {
        std::fs::create_dir(folder).unwrap();
        std::fs::write(folder.join(".clang-format"), style).unwrap();
    }
    let files: Vec<(PathBuf, String)> = sources()
        .into_iter()
        .filter_map(|path| Some((path.clone(), std::fs::read_to_string(path).ok()?)))
        .collect();
    assert_ne!(files.len(), 0);
    let next = AtomicUsize::new(0);
    let problems = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..std::thread::available_parallelism()
            .map_or(2, usize::from)
            .min(8)
        {
            scope.spawn(|| {
                loop {
                    let index = next.fetch_add(1, Ordering::Relaxed);
                    if index >= count {
                        return;
                    }
                    let start = ((seed as u64) << 32 | index as u64) + 1;
                    let mut random = Random(start.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
                    let (path, code) = &files[random.below(files.len())];
                    let (_, other) = &files[random.below(files.len())];
                    let text = broken(&mut random, code, other);
                    let styled = folders
                        .get(index % (STYLES.len() + 1))
                        .zip(path.file_name())
                        .map(|(folder, name)| folder.join(name));
                    let path = styled.as_ref().unwrap_or(path);
                    if let Some(problem) = problem(path, &text) {
                        let name = path.display();
                        problems
                            .lock()
                            .unwrap()
                            .push(format!("{index} from {name}: {problem}\n{text:?}"));
                    }
                }
            });
        }
    });
    let problems = problems.into_inner().unwrap();
    assert!(problems.is_empty(), "{}", problems.join("\n\n"));
}
