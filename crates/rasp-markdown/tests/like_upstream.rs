const PARTS: &[&str] = &[
    "*",
    "**",
    "***",
    "_",
    "__",
    "~",
    "~~",
    "`",
    "``",
    "[",
    "]",
    "![",
    "](",
    ")",
    "(",
    "](b)",
    "][a]",
    "[]",
    "[a]",
    "[b c]",
    "[^a]",
    "[^ a",
    "\\",
    "&amp;",
    "&",
    "<",
    ">",
    "<A>",
    "</A>",
    "<A/>",
    "<a b={c}>",
    "<!-- a -->",
    "{",
    "}",
    "{a}",
    "a",
    "b",
    "\u{e9}",
    "\u{212a}",
    "1.",
    ".",
    "!",
    "\"",
    "'",
    " ",
    "  ",
    "\t",
    "\n",
    "\n\n",
    "  \n",
    "\\\n",
    "    ",
    "- ",
    "* ",
    "1. ",
    "> ",
    "# ",
    "- [ ] ",
    "```\n",
    "---\n",
    "===\n",
    "| a | b |\n|-|:-:|\n",
    "| c |\n",
    "[a]: b\n",
    "[k]: <b> 'c'\n",
    "[^a]: b\n",
    "[a](b (",
    "[a](b (c) d",
    "www.a_",
    "http://a_",
    "http://a.b/c",
    "www.a.b",
    "a@b.c",
    "import a from 'b'\n",
];

struct Numbers(u64);

impl Numbers {
    fn below(&mut self, most: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 >> 33).unwrap() % most
    }

    fn text(&mut self) -> String {
        let few = 2 + self.below(10);
        let chosen: Vec<&str> = (0..few).map(|_| PARTS[self.below(PARTS.len())]).collect();
        (0..1 + self.below(50))
            .map(|_| match self.below(8) {
                0 => "\n",
                1 => PARTS[self.below(PARTS.len())],
                _ => chosen[self.below(few)],
            })
            .collect()
    }
}

macro_rules! read {
    ($parser:ident, $text:expr, $mdx:expr) => {{
        let mut options = $parser::ParseOptions::gfm();
        if $mdx {
            options.constructs = $parser::Constructs {
                gfm_autolink_literal: true,
                gfm_footnote_definition: true,
                gfm_label_start_footnote: true,
                gfm_strikethrough: true,
                gfm_table: true,
                gfm_task_list_item: true,
                ..$parser::Constructs::mdx()
            };
        }
        options.gfm_strikethrough_single_tilde = $text.len() % 2 == 0;
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            format!("{:?}", $parser::to_mdast($text, &options))
        }))
        .ok()
    }};
}

#[test]
fn every_text_is_read_like_upstream() {
    std::panic::set_hook(Box::new(|_| {}));
    let mut found = None;
    let mut numbers = Numbers(0x9e37_79b9_7f4a_7c15);
    for _ in 0..12_000 {
        let text = numbers.text();
        for mdx in [false, true] {
            let ours = read!(markdown, &text, mdx);
            if ours != read!(upstream, &text, mdx) {
                found.get_or_insert_with(|| text.clone());
            }
        }
    }
    drop(std::panic::take_hook());
    assert_eq!(found, None, "this text reads differently");
}
