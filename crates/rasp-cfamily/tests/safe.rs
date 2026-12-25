use rasp_cfamily::budget::Limits;
use rasp_cfamily::safe::format;
use rasp_cfamily::tool::{Outcome, format_once};
use std::path::PathBuf;
use std::time::Duration;

struct Project {
    _dir: tempfile::TempDir,
    path: PathBuf,
}

#[cfg(test)]
fn project(config: &str) -> Project {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join(".clang-format"), config).unwrap();
    let path = dir.path().join("x.cpp");
    Project { _dir: dir, path }
}

#[cfg(test)]
fn once(config: &str, code: &str) -> String {
    match format_once(&project(config).path, code).unwrap() {
        Outcome::Formatted(text) => text,
        Outcome::Ignored => panic!("ignored"),
    }
}

fn safe_with(config: &str, code: &str, limits: Limits) -> Result<String, String> {
    let project = project(config);
    match format(&project.path, code, limits).map_err(|failure| failure.to_string())? {
        Outcome::Formatted(text) => Ok(text),
        Outcome::Ignored => Err("ignored".to_owned()),
    }
}

fn safe(config: &str, code: &str) -> Result<String, String> {
    let formatted = safe_with(config, code, Limits::default())?;
    let again = safe_with(config, &formatted, Limits::default())?;
    if again == formatted {
        Ok(formatted)
    } else {
        Err(format!("a second run gives {again}"))
    }
}

#[cfg(test)]
fn refused(config: &str, code: &str, reason: &str) {
    let error = safe(config, code).unwrap_err();
    assert_eq!(
        error,
        format!("formatting would change the code, the file is left as it is: {reason}")
    );
}

#[test]
fn lines_inside_a_broken_macro_are_left_alone() {
    let code = "#define A             \\\n  void f( { int f() { int i; } \\\n  int j;";
    assert_eq!(
        once("BasedOnStyle: Mozilla\n", code),
        format!(
            "#define A{}\\\n  void f( {{ int f() {{ int i; }} \\\n  int j;",
            " ".repeat(70)
        )
    );
}

#[test]
fn official_mistakes_that_change_the_code_are_refused() {
    let llvm = "BasedOnStyle: LLVM\n";
    assert_eq!(once(llvm, "int a = b <<< c;\n"), "int a = b < < < c;\n");
    refused(llvm, "int a = b <<< c;\n", "<< became <");

    let unsorted = "BasedOnStyle: WebKit\nSortIncludes: false\n";
    let include = "#include \\\n\"a.h\"\nint   a;\n";
    assert_eq!(once(unsorted, include), "#include\n    \"a.h\"\nint a;\n");
    refused(unsorted, include, "the includes include \"a.h\" became #");

    let macros = "BasedOnStyle: LLVM\nMacros: [\"M=x\"]\n";
    let comment = "int a = M\n// c\n;\n";
    assert_eq!(once(macros, comment), "int a =\n    M\n    // c ;\n");
    refused(macros, comment, "the comment c became the comment c ;");
}

#[test]
fn moved_code_is_not_a_change() {
    let llvm = "BasedOnStyle: LLVM\n";
    assert_eq!(
        safe(
            llvm,
            "#include \"b.h\"\n#include \"a.h\"\nusing b::c;\nusing a::c;\n"
        )
        .unwrap(),
        "#include \"a.h\"\n#include \"b.h\"\nusing a::c;\nusing b::c;\n"
    );
    assert_eq!(
        safe(
            llvm,
            "namespace a {\nint   a;\nint b;\n}\nauto s = \"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa \
             bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb ccccccccccccc\";\n"
        )
        .unwrap(),
        "namespace a {\nint a;\nint b;\n} // namespace a\nauto s = \
         \"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa \"\n         \
         \"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb ccccccccccccc\";\n"
    );
    assert_eq!(
        safe(
            "BasedOnStyle: LLVM\nInsertBraces: true\nQualifierAlignment: Right\n",
            "void f(const int a) { if (a) g(); }\n"
        )
        .unwrap(),
        "void f(int const a) {\n  if (a) {\n    g();\n  }\n}\n"
    );
}

#[test]
fn removed_semicolons_do_not_hide_other_changes() {
    let config = "BasedOnStyle: LLVM\nRemoveSemicolon: true\n";
    assert_eq!(
        safe(config, "using b;\nusing a;\nvoid f() {};\n").unwrap(),
        "using a;\nusing b;\nvoid f() {}\n"
    );
}

#[test]
fn hostile_nesting_stops_at_the_limits() {
    let llvm = "BasedOnStyle: LLVM\n";
    let code = format!(
        "x = {}c;\n",
        "a ? ".repeat(4000) + "b" + &" : d".repeat(4000)
    );
    let second = Limits {
        time: Some(Duration::from_secs(1)),
        memory: None,
        stack: None,
    };
    assert_eq!(
        safe_with(llvm, &code, second),
        Err("the formatter timed out after 1s".to_owned())
    );
    let small = Limits {
        time: None,
        memory: Some(1),
        stack: None,
    };
    assert_eq!(
        safe_with(llvm, &"int a;\n".repeat(20_000), small),
        Err("the formatter used more than 1 MiB of memory".to_owned())
    );
}
