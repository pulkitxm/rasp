use oxc_allocator::Allocator;

use crate::{
    MarkdownFormatOptions, ProseWrap, format,
    generate::{Rng, Shape, document_with, times_seen},
};

const LINES: &[&str] = &[
    "- a",
    "- a",
    "* a",
    "+ a",
    "1. a",
    "1) a",
    "- * *",
    "* - -",
    "- [x] a",
    "  - a",
    "  * a",
    "   - a",
    "  1. a",
    "  text",
    "",
    "",
    "{% if a %}",
    "{% endif %}",
    "  {% tag %}",
    "    inside",
    "   inside",
    "<!-- prettier-ignore -->",
    "<!-- prettier-ignore-start -->",
    "<!-- prettier-ignore-start -->",
    "<!-- prettier-ignore-end -->",
    "<!-- prettier-ignore-end -->",
    "<!-- oxfmt-ignore-start -->",
    "<!-- oxfmt-ignore-end -->",
    "_a_ and __b__",
    "*a*b _c_d",
    "**a _b_ c** ~~d~~",
    "a_b_ _c_*d*",
    "[_a_ **b**](u) *c*",
    "![*a*](u) _b_ [~~c~~][d]",
    "[d]: /u",
    "*a `b*` c*",
    "\\* _a \\__",
    "***a** b*",
    "term",
    ": definition",
    "$$",
];

#[test]
fn prints_generated_documents_like_the_old_scans() {
    let wraps = [ProseWrap::Preserve, ProseWrap::Always, ProseWrap::Never];
    let mut formatted = 0;
    for seed in 0..15_000 {
        let rng = &mut Rng::new(seed);
        let shape = if seed % 4 == 0 { Shape::Directives } else { Shape::Mixed };
        let mut source = document_with(rng, shape, LINES);
        if seed % 2 == 0 {
            let length = 2 + rng.below(20);
            let lines: Vec<&str> =
                std::iter::repeat_with(|| rng.pick(LINES)).take(length).collect();
            source = lines.join("\n");
        }
        let options = MarkdownFormatOptions {
            prose_wrap: wraps[rng.below(wraps.len())],
            ..MarkdownFormatOptions::default()
        };
        let allocator = Allocator::default();
        formatted += usize::from(format(&allocator, &source, options).is_ok());
    }
    assert!(formatted > 14_000, "{formatted}");
    for name in ["paired", "not paired", "tagged list", "ignored range", "list after a list"] {
        assert!(times_seen(name) > 100, "{name}: {}", times_seen(name));
    }
}
