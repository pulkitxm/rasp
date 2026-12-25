mod common;

use std::fmt::Write as _;
use std::time::Duration;

use common::formatted;
use rasp_cfamily::budget::Limits;

const SECTIONS: usize = 8;
const BRANCHES: usize = 7;

fn section(depth: usize) -> String {
    let mut text = format!("int  before_{depth} ;  // \u{e9}t\u{e9}\n");
    for level in 0..depth {
        let _ = writeln!(
            text,
            "#  if   LEVEL_{level}  /* {depth} */\nint  at_{depth}_{level} ;"
        );
    }
    for branch in 0..BRANCHES {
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
fn laid_out(name: &str, code: &str) -> String {
    let limits = Limits {
        time: Some(Duration::from_secs(60)),
        ..Limits::default()
    };
    formatted("BasedOnStyle: LLVM\n", name, code, limits).unwrap()
}

#[test]
fn millions_of_branch_combinations_are_laid_out_like_each_part_alone() {
    let sections: Vec<String> = (0..SECTIONS).map(section).collect();
    let wanted: Vec<String> = sections
        .iter()
        .map(|section| laid_out("part.c", section))
        .collect();
    let plain = sections.concat();
    let wanted = wanted.join("\n");
    for (name, code, wanted) in [
        ("plain.c", plain.clone(), wanted.clone()),
        ("header.h", plain.clone(), wanted.clone()),
        (
            "windows.c",
            plain.replace('\n', "\r\n"),
            wanted.replace('\n', "\r\n"),
        ),
        (
            "cut.c",
            plain.trim_end().to_owned(),
            wanted.trim_end().to_owned(),
        ),
        (
            "mark.c",
            format!("\u{feff}{plain}"),
            format!("\u{feff}{wanted}"),
        ),
    ] {
        let text = laid_out(name, &code);
        assert_eq!(text, wanted, "{name}");
        assert_eq!(laid_out(name, &text), text, "{name}");
    }
}

#[test]
fn code_that_opens_in_one_branch_and_closes_after_all_of_them_is_laid_out_in_each() {
    let mut code = String::new();
    let mut wanted = String::new();
    for depth in 0..SECTIONS {
        for level in 0..depth {
            let line = format!("#if LEVEL_{level}\n");
            code.push_str(&line);
            wanted.push_str(&line);
        }
        let _ = writeln!(code, "int f{depth}(int a){{\n#if A\nif(a){{");
        let _ = writeln!(wanted, "int f{depth}(int a) {{\n#if A\n  if (a) {{");
        for branch in 0..5 * BRANCHES {
            let _ = writeln!(code, "#elif B{branch}\nwhile(a>{branch}){{");
            let _ = writeln!(wanted, "#elif B{branch}\n  while (a > {branch}) {{");
        }
        code.push_str("#else\n{\n#endif\ng( a );}\nreturn  0;}\n#if 0\nnot  code\n#endif\n");
        wanted.push_str(
            "#else\n  {\n#endif\n    g(a);\n  }\n  return 0;\n}\n#if 0\nnot  code\n#endif\n",
        );
        for _ in 0..depth {
            code.push_str("#endif\n");
            wanted.push_str("#endif\n");
        }
    }
    assert_eq!(laid_out("open.c", &code), wanted);
}
