fn main() {
    for text in ["a\n-\n- <", "a\n|-|\n- <", "a|\n-|\n- <", "|a|\n|-|\n- <", "|a|\n|-|\n> <b", "|a|\n|-|\n- <b", "|a|\n|-|\n- <b\n", "|a|\n|-|\n- <b>", "|a|\n|-|\n\n- <b", "|a|\n|-|\n- b"] {
        println!("== {text:?}");
        let tree = std::panic::catch_unwind(|| markdown::to_mdast(text, &markdown::ParseOptions::gfm()).map(|_| ()));
        println!("to_mdast {}", if tree.is_err() { "panics" } else { "works" });
        let html = std::panic::catch_unwind(|| markdown::to_html_with_options(text, &markdown::Options::gfm()));
        println!("to_html {:?}", html.ok());
    }
}
