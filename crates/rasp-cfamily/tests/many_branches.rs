mod common;

use common::formatted;
use rasp_cfamily::budget::Limits;
use std::fmt::Write;
use std::time::Duration;

const STYLE: &str = "BasedOnStyle: LLVM\n";

const LIMITS: Limits = Limits {
    time: Some(Duration::from_secs(60)),
    memory: Some(1024),
    stack: None,
};

#[cfg(test)]
fn laid_out(name: &str, code: &str) -> String {
    formatted(STYLE, name, code, LIMITS).unwrap()
}

fn section(depth: usize, branches: usize) -> String {
    let mut text = format!("int  before_{depth} ;  // \u{e9}\n");
    for level in 0..depth {
        let _ = writeln!(
            text,
            "#  if   LEVEL_{level}  /* {depth} */\nint  at_{depth}_{level} ;"
        );
    }
    for branch in 0..branches {
        let word = if branch == 0 { "if" } else { "elif" };
        let _ = writeln!(
            text,
            "#{word} defined( CHOICE_{branch} )&&A>{branch}\n  #define  PICK_{depth}   {branch}\nstatic int pick_{depth}_{branch}(int a,int b){{return a*{branch}+b;}}"
        );
    }
    let _ = writeln!(text, "#else\n# error   \"no   choice\"\n#endif");
    for level in 0..depth {
        let _ = writeln!(
            text,
            "int  after_{depth}_{level} ;\n#else\nint  not_{depth}_{level} ;\n#endif // {level}"
        );
    }
    text + "\n"
}

#[cfg(test)]
fn sections() -> (String, String) {
    let parts: Vec<String> = (0..8).map(|depth| section(depth, 7)).collect();
    let wanted: Vec<String> = parts.iter().map(|part| laid_out("part.c", part)).collect();
    (parts.concat(), wanted.join("\n"))
}

#[test]
fn a_file_with_millions_of_branch_combinations_is_laid_out_as_its_parts_are() {
    let (code, wanted) = sections();
    for (name, code, wanted) in [
        ("plain.c", code.clone(), wanted.clone()),
        ("header.h", code.clone(), wanted.clone()),
        (
            "windows.c",
            code.replace('\n', "\r\n"),
            wanted.replace('\n', "\r\n"),
        ),
        (
            "mark.c",
            format!("\u{feff}{code}"),
            format!("\u{feff}{wanted}"),
        ),
        (
            "cut.c",
            code.trim_end().to_owned(),
            wanted.trim_end().to_owned(),
        ),
    ] {
        let once = laid_out(name, &code);
        assert_eq!(once, wanted, "{name}");
        assert_eq!(laid_out(name, &once), once, "{name}");
    }
}

#[test]
fn a_switch_in_a_later_branch_still_holds_for_the_code_below() {
    let (many, _) = sections();
    let kept = "int   table[ ] = { 1,0,\n                 0,1 };\n";
    let code = format!(
        "#if A\n#if B\nint  a;\n#else\n// clang-format off\n#endif\n#endif\n{kept}// clang-format on\nint  c;\n{many}"
    );
    let text = laid_out("off.c", &code);
    assert!(text.contains(kept), "{text}");
    assert!(text.contains("\nint c;\n"), "{text}");
}

#[test]
fn many_branches_without_an_end_are_laid_out() {
    let (many, wanted) = sections();
    let code = format!("{many}#if OPEN\nint  a ;\n#elif OTHER\nint  b ;\n");
    assert_eq!(
        laid_out("open.c", &code),
        format!("{wanted}\n#if OPEN\nint a;\n#elif OTHER\nint b;\n")
    );
}

const OTHER_BRANCHES: &str =
    "#ifdef ONE\nint one;\n#else\n#ifdef TWO\nint two;\n#else\nint three;\n#endif\n#endif\n";

#[test]
fn a_namespace_whose_braces_match_only_without_a_nested_branch_gets_its_comment() {
    let code = format!(
        "{OTHER_BRANCHES}#ifdef __cplusplus\nnamespace demo {{\n#ifdef PLAIN\nextern \"C\" {{\n#endif\nint x;\nint y;\n#ifdef PLAIN\nEND_PLAIN\n#endif\n}}\n#endif\n"
    );
    let text = laid_out("demo.h", &code);
    assert!(text.ends_with("\n} // namespace demo\n#endif\n"), "{text}");
}

#[test]
fn a_definition_below_a_nested_branch_is_set_apart() {
    let code = format!(
        "{OTHER_BRANCHES}#ifdef SIZES\n#ifdef TEMPLATES\ntemplate <class T>\n#endif\nT size(T a);\nstatic int area(int a, int b) {{\n  int c = a * b;\n  return c;\n}}\n#endif\n"
    );
    let style = "BasedOnStyle: LLVM\nSeparateDefinitionBlocks: Always\n";
    let text = formatted(style, "demo.cpp", &code, LIMITS).unwrap();
    assert!(text.contains("T size(T a);\n\nstatic int area"), "{text}");
}

#[test]
fn a_macro_call_that_only_a_later_branch_closes_is_laid_out() {
    let code = "int  y ;\nfoo( a,\n#if A\n#else\nb ) ;\n#endif\n";
    let style = "BasedOnStyle: LLVM\nMacros: ['foo(x)=x']\n";
    let text = formatted(style, "demo.cpp", code, LIMITS).unwrap();
    assert_eq!(text, "int y;\nfoo( a,\n#if A\n#else\n    b);\n#endif\n");
}

#[test]
fn a_call_that_goes_on_in_a_later_branch_keeps_its_indent() {
    let code = "#if 0\n#if A\n#else\n#endif\n#endif\ncall( a\n#if A\n#error x\n#else\n+ b ) ;\n#endif\nint  f1( int a ){\ncall( a,\nc ) ;\n}\n";
    let wanted = "#if 0\n#if A\n#else\n#endif\n#endif\ncall( a\n#if A\n#error x\n#else\n    + b);\n#endif\nint  f1( int a ){\n  call(a, c);\n}\n";
    let text = laid_out("demo.cpp", code);
    assert_eq!(text, wanted);
}
