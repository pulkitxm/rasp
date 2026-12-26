use std::{cell::RefCell, collections::BTreeMap};

thread_local! {
    static SEEN: RefCell<BTreeMap<&'static str, usize>> = const { RefCell::new(BTreeMap::new()) };
}

pub fn seen(name: &'static str) {
    SEEN.with_borrow_mut(|seen| *seen.entry(name).or_default() += 1);
}

pub fn times_seen(name: &'static str) -> usize {
    SEEN.with_borrow(|seen| seen.get(name).copied().unwrap_or(0))
}

pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    pub fn below(&mut self, bound: usize) -> usize {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        let value = self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 32;
        usize::try_from(value).unwrap_or(0) % bound.max(1)
    }

    pub fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }

    pub fn pick<'a>(&mut self, items: &[&'a str]) -> &'a str {
        items[self.below(items.len())]
    }
}

const LINES: &[&str] = &[
    "",
    "",
    "",
    "   ",
    "\t",
    "text",
    "more words here  ",
    "hard break\\",
    "```",
    "```js",
    "~~~",
    "````",
    "    indented code",
    "\tx",
    "# heading",
    "## heading ##",
    "===",
    "---",
    "***",
    "- - -",
    "<div>",
    "</div>",
    "<pre>",
    "</pre>",
    "<script>",
    "</script>",
    "<x-tag a=\"1\">",
    "<a b='c'>",
    "<!-- comment",
    "-->",
    "<!-- whole -->",
    "<!--",
    "<?php",
    "?>",
    "<![CDATA[",
    "]]>",
    "<!DOCTYPE html",
    ">",
    "{% if a %}",
    "{% endif %}",
    "{% raw",
    "%}",
    "{{ value",
    "}}",
    "$$",
    "$$ meta",
    ":::",
    "::::",
    ":::::",
    ":::note",
    "::: tip Title",
    "[^1]: note",
    "[^long]:",
    "[^1] and [^long]",
    "| a | b |",
    "| - | :-: |",
    "a | b",
    "--|--",
    "|",
    "[x]: /url",
    "[x]: <u> 'title",
    "title'",
    "[x] and [x][] and [y][x]",
    "![image](/i.png \"t\")",
    "*a **b** c*",
    "_a_ __b__ ~~c~~",
    "www.example.com a@b.cd",
    "<http://x.y> <a@b.cd>",
    "`code",
    "`",
    "$$x$$ [[wiki]]",
    "中文 段落",
    "ß é 😀",
    "\u{a0}x",
    "\u{feff}y",
    "1.",
    "-",
    "*",
    "+",
    "10. ten",
    "2) two",
    "- [x] task",
];

const FRAGMENTS: &[&str] = &[
    "word",
    "a <!-- b",
    "c --> d",
    "<!-->",
    "<!--->",
    "<!-- e -->",
    "<![CDATA[ f",
    "]]> g",
    "<![CDATA[h]]>",
    "<? i",
    "j ?> k",
    "<?l?>",
    "<!A m",
    "n > o",
    "<!B>",
    "<!",
    "<!-",
    "<",
    ">",
    "<a",
    "href='x'>",
    "</a>",
    "<br/>",
    "[link](<!--)",
    "[l <!-- ](u) -->",
    "`<!--`",
    "![<?](?>)",
    "<http://<!--",
    "{% t <!-- %}",
    "{{ v",
    "}}",
    "*em",
    "ph*",
    "**st",
    "rong**",
    "_u_",
    "~~s~~",
    "[",
    "](",
    ")",
    "\\",
    "\\<!--",
    "|",
    "&amp;",
    "é中",
    "  ",
    "\t",
    "www.a.b",
    "x@y.zz",
    "[^1]",
    "$$",
    ":::",
];

const SOUP: &[&str] = &[
    ">",
    ">",
    " ",
    " ",
    "  ",
    "    ",
    "\t",
    "\n",
    "\n",
    "\n",
    "\n",
    "\r\n",
    "\r",
    "- ",
    "1. ",
    "* ",
    ":::",
    "::::",
    ":::a",
    "a",
    "b c",
    "<!--",
    "-->",
    "<![CDATA[",
    "]]>",
    "<?",
    "?>",
    "<!A",
    "<",
    ">",
    "<div>",
    "`",
    "```",
    "~~~",
    "{%",
    "%}",
    "{{",
    "}}",
    "$$",
    "|",
    "-|-",
    "---",
    "===",
    "[^a]:",
    "[^a]",
    "[",
    "]",
    "(",
    ")",
    "*",
    "_",
    "~~",
    "#",
    "!",
    "\\",
    "&amp;",
    "é",
    "中",
    "\u{a0}",
    "\u{feff}",
];

#[derive(Clone, Copy)]
enum Open {
    Quote,
    Item(usize),
    Footnote,
    Directive(usize, usize),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    Mixed,
    Directives,
    Inline,
}

fn push_container(rng: &mut Rng, shape: Shape, stack: &mut Vec<Open>, line: &mut String) {
    let kind = if shape == Shape::Directives && rng.chance(60) { 9 } else { rng.below(12) };
    match kind {
        0..=2 => {
            line.push_str(rng.pick(&["> ", "> ", ">", " > ", "   > ", ">\t"]));
            stack.push(Open::Quote);
        }
        3..=6 => {
            let marker = rng.pick(&[
                "- ", "- ", "* ", "+ ", "1. ", "2. ", "10) ", "-\t", "-   ", "- [x] ", " - ",
            ]);
            line.push_str(marker);
            stack.push(Open::Item(marker.len().min(5)));
        }
        7 => {
            line.push_str(rng.pick(&["[^1]: ", "[^n]: ", "[^long]:"]));
            stack.push(Open::Footnote);
        }
        _ => {
            let fence = 3 + rng.below(4);
            let indent = if rng.chance(30) { 1 + rng.below(3) } else { 0 };
            line.push_str(&" ".repeat(indent));
            line.push_str(&":".repeat(fence));
            line.push_str(rng.pick(&["a", "note", " tip", "x[y]{.z}"]));
            stack.push(Open::Directive(fence, indent));
        }
    }
}

fn push_prefix(rng: &mut Rng, open: Open, line: &mut String) {
    match open {
        Open::Quote => line.push_str(rng.pick(&["> ", "> ", "> ", ">", " > ", "   > ", ">\t"])),
        Open::Item(width) => match rng.below(10) {
            0 => line.push('\t'),
            1 => line.push_str(&" ".repeat(width.saturating_sub(1))),
            2 => line.push_str(&" ".repeat(width + 1 + rng.below(4))),
            _ => line.push_str(&" ".repeat(width)),
        },
        Open::Footnote => line.push_str(rng.pick(&["    ", "    ", "\t", "  ", "     "])),
        Open::Directive(_, indent) => {
            let columns = if rng.chance(20) { rng.below(5) } else { indent };
            line.push_str(&" ".repeat(columns));
        }
    }
}

fn fragments(rng: &mut Rng, line: &mut String) {
    for _ in 0..=rng.below(6) {
        line.push_str(rng.pick(FRAGMENTS));
        if rng.chance(60) {
            line.push(' ');
        }
    }
}

fn structured(rng: &mut Rng, shape: Shape, extra: &[&str]) -> String {
    let mut stack: Vec<Open> = Vec::new();
    let mut lines = Vec::new();
    let count = 1 + rng.below(if shape == Shape::Directives { 60 } else { 30 });
    for _ in 0..count {
        let mut line = String::new();
        if rng.chance(12) {
            let keep = rng.below(stack.len() + 1);
            stack.truncate(keep);
        }
        let lazy = rng.chance(20);
        let matched = if lazy { rng.below(stack.len() + 1) } else { stack.len() };
        for (depth, open) in stack.iter().enumerate() {
            if depth < matched || (lazy && rng.chance(15)) {
                push_prefix(rng, *open, &mut line);
            }
        }
        let fences: Vec<usize> = stack
            .iter()
            .filter_map(|open| match open {
                Open::Directive(fence, _) => Some(*fence),
                _ => None,
            })
            .collect();
        if !fences.is_empty() && rng.chance(if shape == Shape::Directives { 18 } else { 8 }) {
            let fence = fences[rng.below(fences.len())] + rng.below(3);
            line.push_str(rng.pick(&["", "", " ", "   ", "    ", "\t"]));
            line.push_str(&":".repeat(fence.saturating_sub(usize::from(rng.chance(20)))));
            line.push_str(rng.pick(&["", "", "  ", " x"]));
            let keep = rng.below(stack.len());
            stack.truncate(keep);
            lines.push(line);
            continue;
        }
        if rng.chance(7) {
            let mut header = line.clone();
            header.push_str(rng.pick(&["| a | b |", "a | b", "| a |"]));
            lines.push(header);
            line.push_str(rng.pick(&["| - | :-: |", "-|-", "|-|", "| --- |"]));
            lines.push(line);
            continue;
        }
        let opens = if shape == Shape::Directives { 45 } else { 30 };
        while stack.len() < 24 && rng.chance(opens) {
            push_container(rng, shape, &mut stack, &mut line);
        }
        if shape == Shape::Inline && rng.chance(70) {
            fragments(rng, &mut line);
        } else if !extra.is_empty() && rng.chance(35) {
            line.push_str(rng.pick(extra));
        } else if rng.chance(15) {
            fragments(rng, &mut line);
        } else {
            line.push_str(rng.pick(LINES));
        }
        lines.push(line);
    }
    join(rng, &lines)
}

fn join(rng: &mut Rng, lines: &[String]) -> String {
    let ending = rng.pick(&["\n", "\n", "\n", "\r\n", "\r", ""]);
    let mut document = String::new();
    if rng.chance(5) {
        document.push('\u{feff}');
    }
    for line in lines {
        document.push_str(line);
        document.push_str(if ending.is_empty() { rng.pick(&["\n", "\r\n", "\r"]) } else { ending });
    }
    if rng.chance(20) {
        while document.ends_with(['\n', '\r']) {
            document.pop();
        }
    }
    document
}

pub fn soup(rng: &mut Rng) -> String {
    let length = 1 + rng.below(120);
    std::iter::repeat_with(|| rng.pick(SOUP)).take(length).collect()
}

pub fn document(rng: &mut Rng, shape: Shape) -> String {
    structured(rng, shape, &[])
}

pub fn document_with(rng: &mut Rng, shape: Shape, extra: &[&str]) -> String {
    structured(rng, shape, extra)
}
