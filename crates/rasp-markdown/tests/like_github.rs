mod shape;

use markdown::{CompileOptions, Options, to_html_with_options};

fn rendered(text: &str) -> String {
    let options = Options {
        compile: CompileOptions {
            allow_dangerous_html: true,
            ..CompileOptions::gfm()
        },
        ..Options::gfm()
    };
    shape::of(&to_html_with_options(text, &options).unwrap())
}

#[test]
fn a_container_ends_a_table_when_its_line_stays_open_at_the_end_as_on_github() {
    let table = "<table><thead><tr><th>a</th></tr></thead></table>";
    for (line, html) in [
        ("- <b", "<ul><li>&lt;b</li></ul>"),
        ("> <b", "<blockquote><p>&lt;b</p></blockquote>"),
        ("- **", "<ul><li>**</li></ul>"),
        ("> `b", "<blockquote><p>`b</p></blockquote>"),
        ("1. ~", "<ol><li>~</li></ol>"),
    ] {
        let text = format!("| a |\n|-|\n{line}");
        assert_eq!(
            rendered(&text),
            shape::of(&format!("{table}{html}")),
            "{text:?}"
        );
        markdown::to_mdast(&text, &markdown::ParseOptions::gfm()).unwrap();
    }
    let list = "- | a |\n  | --- |\n- <";
    assert_eq!(
        rendered(list),
        shape::of(&format!("<ul><li>{table}</li><li>&lt;</li></ul>"))
    );
    markdown::to_mdast(list, &markdown::ParseOptions::gfm()).unwrap();
}
