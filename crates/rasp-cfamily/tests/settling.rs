mod common;

use common::formatted;
use rasp_cfamily::budget::Limits;

fn settled(config: &str, code: &str) -> String {
    let limits = Limits::default();
    let text = formatted(config, "x.c", code, limits).unwrap();
    assert_eq!(formatted(config, "x.c", &text, limits).unwrap(), text);
    text
}

#[test]
fn a_form_feed_before_a_comment_is_not_copied_into_it() {
    let code = "int a;\n\x0c\n/* Lock the lock named LFNAME if possible.\n   Return errno value if not.  */\nint b;\n";
    assert_eq!(settled("BasedOnStyle: GNU\n", code), code);
}

#[test]
fn lines_shared_by_many_branches_are_laid_out_like_the_first_time() {
    let mut code = String::new();
    let mut expected = String::new();
    for index in 0..60 {
        code.push_str(&format!(
            "#if A{index}\nint  *a{index}  =  0;\n#else\nint * b{index}=1;\n#endif\nvoid f{index}() {{ if(x) {{ g( {index} ); }} }}\n"
        ));
        expected.push_str(&format!(
            "#if A{index}\nint *a{index} = 0;\n#else\nint *b{index} = 1;\n#endif\nvoid f{index}() {{\n  if (x) {{\n    g({index});\n  }}\n}}\n"
        ));
    }
    assert_eq!(settled("BasedOnStyle: LLVM\n", &code), expected);
}
