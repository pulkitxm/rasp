#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

#[test]
fn a_comment_between_the_name_of_a_class_and_its_type_parameters_stays() {
    let source = "class A // a
<T> { a = 1 }
abstract class B /* b */ <T extends D = E> {}
f(class // c
<T> {});
";
    let formatted = "class A<T> {
  // a
  a = 1;
}
abstract class B</* b */ T extends D = E> {}
f(
  class<
    // c
    T,
  > {},
);
";
    let rasp = std::path::Path::new(env!("CARGO_BIN_EXE_rasp"));
    for source in [source, formatted] {
        let output = prettier::format_stdin(rasp, &["fmt"], "class.ts", source);
        assert_eq!(output.status.code(), Some(0));
        assert_eq!(String::from_utf8_lossy(&output.stdout), formatted);
    }
}

#[test]
fn a_line_comment_behind_the_name_of_a_class_goes_where_prettier_puts_it() {
    prettier::assert_matches_prettier(
        "class.ts",
        "class A // a\n<T> {}\nabstract class B // b\n<T> extends C {}\n",
    );
}
