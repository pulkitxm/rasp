use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const STYLES: &[&str] = &[
    "BasedOnStyle: LLVM\n",
    "BasedOnStyle: Google\n",
    "BasedOnStyle: Chromium\n",
    "BasedOnStyle: Mozilla\n",
    "BasedOnStyle: WebKit\n",
    "BasedOnStyle: GNU\n",
    "BasedOnStyle: Microsoft\n",
    "BasedOnStyle: LLVM\nColumnLimit: 0\n",
    "BasedOnStyle: LLVM\nColumnLimit: 40\nReflowComments: Always\n",
    "BasedOnStyle: Google\nIndentWidth: 4\nColumnLimit: 120\nDerivePointerAlignment: false\n",
    "BasedOnStyle: LLVM\nUseTab: Always\nTabWidth: 8\nIndentWidth: 8\nBreakBeforeBraces: Linux\n",
    "BasedOnStyle: LLVM\nUseTab: ForContinuationAndIndentation\nTabWidth: 4\nIndentWidth: 4\nBreakBeforeBraces: Allman\nAlignEscapedNewlines: Left\n",
    "BasedOnStyle: LLVM\nAlignConsecutiveAssignments: Consecutive\nAlignConsecutiveDeclarations: Consecutive\nAlignConsecutiveMacros: Consecutive\nAlignConsecutiveBitFields: Consecutive\nAlignArrayOfStructures: Right\n",
    "BasedOnStyle: LLVM\nInsertBraces: true\nQualifierAlignment: Right\nPointerAlignment: Left\nSeparateDefinitionBlocks: Always\nInsertNewlineAtEOF: true\n",
    "BasedOnStyle: LLVM\nRemoveBracesLLVM: true\nRemoveSemicolon: true\nPackConstructorInitializers: Never\nBreakConstructorInitializers: BeforeComma\nBreakInheritanceList: BeforeComma\n",
    "BasedOnStyle: Google\nBinPackArguments: false\nBinPackParameters: false\nAlignAfterOpenBracket: BlockIndent\nAllowShortFunctionsOnASingleLine: None\nAllowShortLambdasOnASingleLine: None\n",
    "BasedOnStyle: LLVM\nBreakBeforeBraces: Whitesmiths\nIndentCaseLabels: true\nNamespaceIndentation: All\nIndentPPDirectives: AfterHash\nSpaceBeforeParens: Always\n",
    "BasedOnStyle: LLVM\nBreakBeforeBinaryOperators: All\nBreakBeforeTernaryOperators: false\nAlwaysBreakTemplateDeclarations: Yes\nIncludeBlocks: Regroup\nSortUsingDeclarations: Lexicographic\nAccessModifierOffset: 0\n",
    "BasedOnStyle: Chromium\nCpp11BracedListStyle: false\nMaxEmptyLinesToKeep: 3\nIndentGotoLabels: false\nFixNamespaceComments: false\nCompactNamespaces: true\n",
    "BasedOnStyle: Mozilla\nUseCRLF: true\nLineEnding: CRLF\nPenaltyReturnTypeOnItsOwnLine: 1\nAlwaysBreakAfterReturnType: All\n",
];

const PASSES: usize = 16;

fn clang_format() -> Option<PathBuf> {
    let path = std::env::var_os("RASP_PARITY_CLANG_FORMAT").map(PathBuf::from);
    assert!(
        path.is_some() || std::env::var_os("CI").is_none(),
        "RASP_PARITY_CLANG_FORMAT must point at the official clang-format in CI"
    );
    path
}

fn sources() -> BTreeMap<String, String> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/cfamily");
    std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| {
            let entry = entry.unwrap();
            (
                entry.file_name().into_string().unwrap(),
                std::fs::read_to_string(entry.path()).unwrap(),
            )
        })
        .collect()
}

fn official(program: &Path, path: &Path, text: &str) -> String {
    let mut child = Command::new(program)
        .arg(format!("--assume-filename={}", path.display()))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(text.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "clang-format on {}",
        path.display()
    );
    String::from_utf8(output.stdout).unwrap()
}

fn settled(program: &Path, path: &Path, text: &str) -> (String, usize) {
    let mut seen = vec![official(program, path, text)];
    loop {
        let next = official(program, path, &seen[seen.len() - 1]);
        if seen.last() == Some(&next) {
            return (next, seen.len());
        }
        assert!(
            !seen.contains(&next) && seen.len() < PASSES,
            "clang-format never settles on {}",
            path.display()
        );
        seen.push(next);
    }
}

fn rasp(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(root)
        .env("NO_COLOR", "1")
        .env("RASP_NO_CACHE", "1")
        .env("RASP_OFFLINE", "1")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap()
}

fn printed(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

#[test]
fn fmt_matches_clang_format_in_every_style() {
    let Some(clang_format) = clang_format() else {
        return;
    };
    let sources = sources();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let mut files = Vec::new();
    for (index, style) in STYLES.iter().enumerate() {
        let style_dir = root.join(format!("style{index:02}"));
        std::fs::create_dir_all(&style_dir).unwrap();
        std::fs::write(style_dir.join(".clang-format"), style).unwrap();
        for (name, text) in &sources {
            let path = style_dir.join(name);
            std::fs::write(&path, text).unwrap();
            files.push((path, text));
        }
    }
    let threads = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    let chunk = files.len().div_ceil(threads);
    let expected: Vec<(String, usize)> = std::thread::scope(|scope| {
        let workers: Vec<_> = files
            .chunks(chunk)
            .map(|files| {
                let clang_format = &clang_format;
                scope.spawn(move || {
                    files
                        .iter()
                        .map(|(path, text)| settled(clang_format, path, text))
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|worker| worker.join().unwrap())
            .collect()
    });

    let output = rasp(&root, &["fmt", "."]);
    assert!(output.status.success(), "{}", printed(&output));
    let mut once = 0;
    for ((path, original), (want, passes)) in files.iter().zip(&expected) {
        let got = std::fs::read_to_string(path).unwrap();
        assert!(
            got == *want,
            "{} differs from clang-format\n--- rasp\n{got}\n--- clang-format\n{want}",
            path.display()
        );
        assert_ne!(got, **original, "{} needs formatting", path.display());
        once += usize::from(*passes == 1);
    }
    assert!(
        once * 10 > files.len() * 9,
        "one pass of clang-format settles most files, {once} of {}",
        files.len()
    );
    let output = rasp(&root, &["fmt", "--check", "."]);
    assert!(output.status.success(), "{}", printed(&output));
}

#[test]
fn ignored_and_disabled_files_stay_as_written() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let text = "int   a;\n";
    for (rel, text) in [
        (".clang-format-ignore", "generated/*\n"),
        ("generated/a.c", text),
        (
            "off/.clang-format",
            "DisableFormat: true\nSortIncludes: false\n",
        ),
        ("off/a.c", text),
        ("on/a.c", text),
    ] {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let output = rasp(&root, &["fmt", "."]);
    assert!(output.status.success(), "{}", printed(&output));
    let read = |rel: &str| std::fs::read_to_string(root.join(rel)).unwrap();
    assert_eq!(read("generated/a.c"), text);
    assert_eq!(read("off/a.c"), text);
    assert_eq!(read("on/a.c"), "int a;\n");
}

#[test]
fn a_file_that_would_lose_code_is_reported_and_left_as_written() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let text = "int a = b <<< c;\n";
    std::fs::write(root.join("shift.cpp"), text).unwrap();
    let output = rasp(&root, &["fmt", "."]);
    assert_eq!(output.status.code(), Some(2), "{}", printed(&output));
    assert!(
        printed(&output).contains("formatting would change the code, the file is left as it is"),
        "{}",
        printed(&output)
    );
    assert_eq!(
        std::fs::read_to_string(root.join("shift.cpp")).unwrap(),
        text
    );
}
