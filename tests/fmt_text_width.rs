#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

use std::fmt::Write as _;

use prettier::assert_matches_prettier;

const CELLS: &[&str] = &[
    "\u{644}\u{627}",
    "\u{644}\u{625}\u{644}\u{623}\u{644}\u{622}",
    "\u{627}\u{644}\u{639}\u{62f}\u{62f} \u{627}\u{644}\u{625}\u{62c}\u{645}\u{627}\u{644}\u{64a}",
    "\u{915}\u{94d}\u{937}\u{947}\u{924}\u{94d}\u{930}",
    "\u{e01}\u{e47}",
    "e\u{301}",
    "\u{d55c}\u{ae00} \u{4e2d}\u{6587}",
    "\u{ff71}\u{ff72}\u{ff73} \u{ff21}",
    "a\u{200b}b\u{200d}c\u{ad}d",
    "\u{a9} \u{a9}\u{fe0f} \u{2764} \u{2764}\u{fe0f}",
    "1\u{fe0f}\u{20e3} 1\u{20e3} 12",
    "\u{1f44d} \u{1f44d}\u{1f3fd} \u{1f5d1} \u{1f5d1}\u{fe0f}",
    "\u{1f469}\u{200d}\u{1f4bb} \u{2764}\u{fe0f}\u{200d}\u{1f525}",
    "\u{1f1fa}\u{1f1f8} \u{1f1fa}",
    "\u{1f3f4}\u{e0067}\u{e0062}\u{e0065}\u{e006e}\u{e0067}\u{e007f}",
    "a\u{fe0f} \u{2460}",
    "\u{261d} \u{270c}\u{1f3fd} \u{1f590}",
    "a\u{1f3fd}\u{1f3fd}",
];

const ARABIC_KEYS: &str = "export default {\n  stats: {\n    vectors: {\n      description: \"\u{627}\u{644}\u{639}\u{62f}\u{62f} \u{627}\u{644}\u{625}\u{62c}\u{645}\u{627}\u{644}\u{64a} \u{644}\u{644}\u{645}\u{62a}\u{62c}\u{647}\u{627}\u{62a} \u{641}\u{64a} \u{642}\u{627}\u{639}\u{62f}\u{629} \u{628}\u{64a}\u{627}\u{646}\u{627}\u{62a} \u{627}\u{644}\u{645}\u{62a}\u{62c}\u{647}\u{627}\u{62a} \u{627}\u{644}\u{62e}\u{627}\u{635}\u{629} \u{628}\u{643}.\",\n    },\n  },\n};\n";

const AFTER_A_TEMPLATE: &str = "const a = `\n\u{644}\u{627}\u{644}\u{627}\u{644}\u{627}\u{644}\u{627} \u{2764}\u{fe0f}`.concat(firstArgument, secondArgument, thirdArgument);\n";

#[test]
fn table_cells_are_as_wide_as_prettier_measures_them() {
    for cell in CELLS {
        let mut table =
            String::from("| a | b |\n| --- | --- |\n| 0123456789012345678901234567 | y |\n");
        writeln!(table, "| {cell} | x |").unwrap_or_else(|error| panic!("{error}"));
        assert_matches_prettier("table.md", &table);
    }
}

#[test]
fn long_strings_break_where_prettier_breaks_them() {
    assert_matches_prettier("ar.js", ARABIC_KEYS);
    assert_matches_prettier("template.js", AFTER_A_TEMPLATE);
}
