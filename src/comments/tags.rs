use std::path::Path;

use super::{Comment, Lexer, SCRIPT, Syntax, is_word, scan, starts_value};

const LONGEST_BRACKETS: usize = 400;
const HEADS: [&[u8]; 5] = [b"if", b"while", b"for", b"with", b"await"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Tags {
    Ignored,
    Absent,
    Read,
    ReadWithTypes,
}

impl Tags {
    pub(super) const fn are_read(self) -> bool {
        matches!(self, Self::Read | Self::ReadWithTypes)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Inside {
    Template,
    Tag,
    Text,
}

#[derive(Clone, Copy)]
enum Step {
    Open(usize),
    Attributes(usize),
    Text(usize),
    Code(usize),
}

pub(super) fn sure_comments(path: &str, text: &str) -> Option<Vec<Comment>> {
    let tags = match Path::new(path).extension()?.to_str()? {
        "ts" | "mts" | "cts" => Tags::Absent,
        "tsx" => Tags::ReadWithTypes,
        "jsx" | "js" | "mjs" | "cjs" => Tags::Read,
        _ => return None,
    };
    let lexed = scan(text, Syntax { tags, ..SCRIPT });
    (!lexed.is_doubtful).then_some(lexed.comments)
}

const fn starts_name(byte: u8) -> bool {
    byte.is_ascii_alphabetic() || matches!(byte, b'_' | b'$') || !byte.is_ascii()
}

const fn is_in_name(byte: u8) -> bool {
    starts_name(byte) || byte.is_ascii_digit() || matches!(byte, b'.' | b':' | b'-')
}

impl Lexer<'_> {
    const fn give_up(&mut self) -> usize {
        self.found.is_doubtful = true;
        self.bytes.len()
    }

    fn rest(&self, from: usize) -> &[u8] {
        self.bytes.get(from..).unwrap_or(&[])
    }

    fn name_end(&self, start: usize) -> usize {
        let name = self
            .rest(start)
            .iter()
            .take_while(|byte| is_in_name(**byte));
        start + name.count()
    }

    pub(super) fn element(&mut self, start: usize) -> Option<usize> {
        let tags = self.syntax.tags;
        if !tags.are_read() || self.bytes.get(start) != Some(&b'<') {
            return None;
        }
        let has_types = tags == Tags::ReadWithTypes;
        if has_types && (self.opens_type_parameters(start) || self.are_types_of_a_call(start)) {
            return None;
        }
        let next = self.bytes.get(start + 1).copied().unwrap_or(b' ');
        let may_open = starts_name(next) || next == b'>';
        if !starts_value(self.bytes, start, self.last) {
            let is_apart = self.last.is_none_or(|last| {
                last + 1 != start || matches!(self.bytes.get(last), Some(b')' | b'}'))
            });
            let is_unsure = next == b'/' || may_open && is_apart && self.may_be_a_tag(start);
            return is_unsure.then(|| self.give_up());
        }
        if !may_open {
            return Some(self.give_up());
        }
        self.elements.push(None);
        Some(self.markup(Step::Open(start)))
    }

    fn may_be_a_tag(&self, start: usize) -> bool {
        let end = self.name_end(start + 1);
        let name = self.bytes.get(start + 1..end).unwrap_or(&[]);
        let next = self.bytes.get(end + 1);
        !name.is_ascii()
            || match self.bytes.get(end) {
                Some(b'/') => matches!(next, Some(b'>' | b'/' | b'*')),
                Some(byte) => byte.is_ascii_whitespace() || matches!(byte, b'>' | b'{' | b'<'),
                None => true,
            }
    }

    fn opens_type_parameters(&self, start: usize) -> bool {
        let rest = self.rest(start + 1).trim_ascii_start();
        let is_in_word = |byte: &&u8| starts_name(**byte) || byte.is_ascii_digit();
        let length = rest.iter().take_while(is_in_word).count();
        let after = rest.get(length..).unwrap_or(&[]).trim_ascii_start();
        if !rest.first().copied().is_some_and(starts_name) {
            return false;
        }
        let Some(bound) = after.strip_prefix(b"extends") else {
            return matches!(after.first(), Some(b',' | b'='));
        };
        let is_attribute = matches!(
            bound.trim_ascii_start().first(),
            None | Some(b'=' | b'>' | b'/')
        );
        bound.first().is_some_and(u8::is_ascii_whitespace) && !is_attribute
    }

    fn are_types_of_a_call(&self, start: usize) -> bool {
        let name = self.bytes.get(start + 1..self.name_end(start + 1));
        let is_after_a_call = self
            .last
            .is_some_and(|last| last + 1 == start && self.bytes.get(last) == Some(&b')'));
        is_after_a_call
            && self.type_arguments(start).is_some_and(|end| {
                let close = [b"</", name.unwrap_or(&[])].concat();
                memchr::memmem::find(self.rest(end), &close).is_none()
            })
    }

    fn type_arguments(&self, start: usize) -> Option<usize> {
        let mut depth = 0_usize;
        let mut i = start;
        loop {
            match *self.bytes.get(i)? {
                b'<' => depth += 1,
                b'>' if depth <= 1 => return Some(i + 1),
                b'>' => depth -= 1,
                quote @ (b'"' | b'\'') => {
                    let length = memchr::memchr(quote, self.rest(i + 1))?;
                    let text = self.bytes.get(i + 1..i + 1 + length)?;
                    if text.iter().any(|byte| matches!(byte, b'\\' | b'\n')) {
                        return None;
                    }
                    i += length + 1;
                }
                b',' | b'.' | b'|' | b'&' | b'[' | b']' | b'{' | b'}' | b':' | b';' | b'?' => {}
                byte if starts_name(byte)
                    || byte.is_ascii_digit()
                    || byte.is_ascii_whitespace() => {}
                _ => return None,
            }
            i += 1;
        }
    }

    pub(super) fn leave_braces(&mut self, inside: Inside, close: usize) -> usize {
        match inside {
            Inside::Template => self.template(close),
            Inside::Tag => self.markup(Step::Attributes(close + 1)),
            Inside::Text => self.markup(Step::Text(close + 1)),
        }
    }

    fn markup(&mut self, mut step: Step) -> usize {
        loop {
            step = match step {
                Step::Open(start) => self.open(start),
                Step::Attributes(from) => self.attributes(from),
                Step::Text(from) => self.text(from),
                Step::Code(from) => return from,
            };
        }
    }

    fn open(&mut self, start: usize) -> Step {
        let end = self.name_end(start + 1);
        let next = self.bytes.get(start + 1).copied();
        if !next.is_some_and(|byte| starts_name(byte) || byte == b'>') {
            return Step::Code(self.give_up());
        }
        self.elements.push(Some((start + 1, end)));
        let has_types = self.syntax.tags == Tags::ReadWithTypes;
        let types = (has_types && self.bytes.get(end) == Some(&b'<'))
            .then(|| self.type_arguments(end))
            .flatten();
        Step::Attributes(types.unwrap_or(end))
    }

    fn attributes(&mut self, from: usize) -> Step {
        let mut i = from;
        while let Some(&byte) = self.bytes.get(i) {
            let end = match byte {
                b'>' => return Step::Text(i + 1),
                b'{' => return self.enter_braces(Inside::Tag, i),
                b'/' if self.bytes.get(i + 1) == Some(&b'>') => {
                    _ = self.elements.pop();
                    return self.closed(i + 2);
                }
                b'/' => self.comment(i).map(|end| self.keep(i, end)),
                b'"' | b'\'' => memchr::memchr(byte, self.rest(i + 1)).map(|length| i + length + 2),
                b'=' => Some(i + 1),
                _ if byte.is_ascii_whitespace() || is_in_name(byte) => Some(i + 1),
                _ => None,
            };
            let Some(end) = end else { break };
            i = end;
        }
        Step::Code(self.give_up())
    }

    fn text(&mut self, from: usize) -> Step {
        let mut rest = self.rest(from).iter();
        let Some(length) = rest.position(|byte| matches!(byte, b'{' | b'}' | b'<' | b'>')) else {
            return Step::Code(self.give_up());
        };
        let end = from + length;
        match (self.bytes.get(end), self.bytes.get(end + 1)) {
            (Some(b'{'), _) => self.enter_braces(Inside::Text, end),
            (Some(b'<'), Some(b'/')) => self.close(end + 2),
            (Some(b'<'), _) => Step::Open(end),
            _ => Step::Code(self.give_up()),
        }
    }

    fn enter_braces(&mut self, inside: Inside, open: usize) -> Step {
        self.braces.push((inside, 0));
        self.last = Some(open);
        Step::Code(open + 1)
    }

    fn close(&mut self, start: usize) -> Step {
        let end = self.name_end(start);
        let after = self.rest(end);
        let spaces = after.len() - after.trim_ascii_start().len();
        let ends = after.get(spaces) == Some(&b'>');
        let opened = self.elements.pop().flatten();
        let is_same =
            opened.is_some_and(|(from, to)| self.bytes.get(from..to) == self.bytes.get(start..end));
        if is_same && ends {
            self.closed(end + spaces + 1)
        } else {
            Step::Code(self.give_up())
        }
    }

    fn closed(&mut self, end: usize) -> Step {
        if self.elements.pop_if(|outer| outer.is_none()).is_none() {
            return Step::Text(end);
        }
        self.last = end.checked_sub(1);
        Step::Code(end)
    }

    pub(super) fn is_behind_a_value(&self, slash: usize) -> bool {
        let before = self.bytes.get(..slash).unwrap_or(&[]).trim_ascii_end();
        if self.syntax.tags == Tags::Ignored || !before.ends_with(b")") {
            return false;
        }
        let mut depth = 0_usize;
        for (at, byte) in before.iter().enumerate().rev().take(LONGEST_BRACKETS) {
            match byte {
                b'"' | b'\'' | b'`' | b'/' => return false,
                b')' => depth += 1,
                b'(' if depth > 1 => depth -= 1,
                b'(' => {
                    let head = before.get(..at).unwrap_or(&[]).trim_ascii_end();
                    let word = head.iter().rposition(|byte| !is_word(*byte));
                    let word = head.get(word.map_or(0, |at| at + 1)..).unwrap_or(&[]);
                    return !HEADS.contains(&word);
                }
                _ => {}
            }
        }
        false
    }

    pub(super) fn doubt_regex(&mut self, start: usize, end: usize) {
        if self.syntax.tags == Tags::Ignored {
            return;
        }
        let byte = |at: usize| self.bytes.get(at);
        let last = self.last.and_then(byte);
        let is_arrow = self.last.is_some_and(|last| {
            byte(last) == Some(&b'>') && last.checked_sub(1).and_then(byte) == Some(&b'=')
        });
        let is_unsure = end < start + 2
            || byte(end - 1) != Some(&b'/')
            || matches!(byte(end), Some(b'/' | b'*'))
            || matches!(last, Some(b'}' | b'>')) && !is_arrow;
        self.found.is_doubtful |= is_unsure;
    }

    pub(super) fn doubt_string(&mut self, start: usize, end: usize) {
        if self.syntax.tags != Tags::Ignored {
            let is_open = end < start + 2 || self.bytes.get(end - 1) != self.bytes.get(start);
            self.found.is_doubtful |= is_open;
        }
    }

    pub(super) fn line_end(&mut self, start: usize, end: usize) -> usize {
        if self.syntax.tags == Tags::Ignored {
            return end;
        }
        let comment = self.bytes.get(start..end).unwrap_or(&[]);
        if !comment.starts_with(b"//") {
            return end;
        }
        let line = comment.strip_suffix(b"\r").unwrap_or(comment);
        let breaks = ["\r", "\u{2028}", "\u{2029}"];
        let is_split = breaks
            .iter()
            .any(|mark| memchr::memmem::find(line, mark.as_bytes()).is_some());
        self.found.is_doubtful |= is_split;
        start + line.len()
    }
}

#[cfg(test)]
mod tests {
    use super::sure_comments;
    use crate::comments::every::of_code;
    use crate::generate::Random;
    use crate::lang::Lang;
    use crate::rules::FileCtx;

    fn bodies(path: &str, text: &str) -> Option<Vec<String>> {
        let body = |found: &super::Comment| found.body.clone();
        let context = FileCtx::new(path, text, Lang::detect(path));
        let read: Vec<String> = of_code(&context).into_iter().map(body).collect();
        let sure: Option<Vec<String>> =
            sure_comments(path, text).map(|sure| sure.iter().map(body).collect());
        if let Some(sure) = &sure {
            assert_eq!(sure, &read, "{path}: {text}");
        }
        sure
    }

    #[test]
    fn comments_beside_tags_are_found_without_the_parser() {
        for (text, wanted) in [
            ("const a = <p>b // c</p>; // d\n", &["// d"][..]),
            ("const a = <p>don't</p>; // d\n", &["// d"]),
            ("const a = <p>a `b</p>; // d\n", &["// d"]),
            ("const a = <p>/* b */{/* c */}</p>;\n", &["/* c */"]),
            (
                "const a = <p /* b */ c='//' // d\n/>;\n",
                &["/* b */", "// d"],
            ),
            (
                "const a = <p b=\"it's\\\" c={`${<i>//</i>}//`} />; // d\n",
                &["// d"],
            ),
            ("const a = <><b.c>//</b.c><d-e /></>; // f\n", &["// f"]),
            (
                "const a = b => <p {...b}>{b ? <i>'</i> : null}'</p>; // c\n",
                &["// c"],
            ),
            ("const a = <p>{{ b: 1 }.b}//</p >; // c\n", &["// c"]),
            (
                "for (let a = 0; a<9; a++) b(a / 2, <i/>); // c\n",
                &["// c"],
            ),
            (
                "const a = <p>/b</p>, c = /\\/\\/'/.test(d); // e\n",
                &["// e"],
            ),
            (
                "const a = <p/>; // b\r\n/* c\r\n */\r\n",
                &["// b", "/* c\r\n */"],
            ),
        ] {
            for path in ["a.tsx", "a.jsx", "a.js"] {
                let wanted: Vec<String> = wanted.iter().map(ToString::to_string).collect();
                assert_eq!(bodies(path, text), Some(wanted), "{path}: {text}");
            }
        }
        for (path, text, wanted) in [
            ("a.tsx", "const a = <T,>(b: T) => <p>//</p>; // c\n", "// c"),
            (
                "a.tsx",
                "const a = <T extends B>(b: T) => <p>//</p>; // c\n",
                "// c",
            ),
            (
                "a.tsx",
                "const a: B<C<D>> = f<E>(<p>//</p>); // c\n",
                "// c",
            ),
            ("a.ts", "const a = <B>(c) + '</p>'; // d\n", "// d"),
            ("a.jsx", "const a = <B extends C>//</B>; // d\n", "// d"),
            (
                "a.tsx",
                "const a = <B<C | 'd>//', { e?: F<G>[] }> h='//'>//</B>; // i\n",
                "// i",
            ),
            (
                "a.tsx",
                "const a = <\n  B extends\n  | C,\n  D = E,\n>(b: B) => <p>//</p>; // c\n",
                "// c",
            ),
            (
                "a.tsx",
                "const a = async <B,>(b: B) => <p>//</p>; // c\n",
                "// c",
            ),
            ("a.tsx", "type A = <B = C>(b: B) => '</B>'; // c\n", "// c"),
            ("a.tsx", "const a = <B extends c='//' />; // d\n", "// d"),
            (
                "a.tsx",
                "const a = b(c)<D>({ e: '//' }, <p/>); // f\n",
                "// f",
            ),
            ("a.js", "if (b(c)<d&&e <f) g('</h>'); // i\n", "// i"),
            ("a.js", "a = b(c)<d/2 || (b)<e.f(); '</h>'; // i\n", "// i"),
            ("a.js", "a = b(c, (d)) / 2 + '</e>\\'' / 3; // f\n", "// f"),
            ("a.js", "a = (b + 1)/c('</d>'); // e\n", "// e"),
        ] {
            assert_eq!(bodies(path, text), Some(vec![wanted.to_owned()]), "{text}");
        }
    }

    #[test]
    fn a_text_that_may_be_read_in_two_ways_is_left_to_the_parser() {
        for (path, text) in [
            ("a.tsx", "type A = <T>(b: T) => '</T>'; // c\n"),
            ("a.tsx", "const a = <B<(c: C) => D> e='//' />; // f\n"),
            ("a.tsx", "const a = <B<'\\''> c='//' />; // d\n"),
            ("a.tsx", "if (a)<B>(c) // d</B>;\n"),
            ("a.jsx", "const a = <B<C> d='//' />; // e\n"),
            ("a.jsx", "const a = <p>b // c</i>; // d\n"),
            ("a.jsx", "const a = <p>b // c; // d </q>\n"),
            ("a.jsx", "const a = <p>b > c // d</p>;\n"),
            ("a.jsx", "if (a) <p>b // c</p>;\n"),
            ("a.jsx", "if (a)<p/>; // c\n"),
            ("a.js", "if (a) /'/.test('</b>'); // c\n"),
            ("a.js", "while (a(b))/'/.test('</b>'); // c\n"),
            ("a.js", "function a(){}<b.c-1; a('</h>'); // i\n"),
            ("a.js", "a = b('c')/2 + '</d>'; // e\n"),
            ("a.jsx", "if (a)<p{...b}/>; // c\n"),
            ("a.jsx", "if (a)<p/* b */>c</p>; // d\n"),
            ("a.jsx", "if (a)<p\u{a0}b='c'/>; // d\n"),
            ("a.jsx", "const a = <p/>; {} /b/ / 2 // c\n"),
            ("a.jsx", "const a = <p/>; // b\u{2028}c()\n"),
            ("a.jsx", "const a = <p/>; /* b\n"),
            ("a.jsx", "const a = <p/> + 'b\n'; // c\n"),
            ("a.ts", "const a = '</p>' + `${b // c\n"),
            ("a", "const a = <p/>; // b\n"),
        ] {
            assert_eq!(bodies(path, text), None, "{path}: {text}");
        }
    }

    fn pick<'a>(random: &mut Random, pieces: &[&'a str]) -> &'a str {
        pieces[random.below(pieces.len())]
    }

    fn value(random: &mut Random, depth: usize) -> String {
        if depth == 0 || random.chance(40) {
            return pick(
                random,
                &[
                    "a",
                    "a / 2 / b",
                    "a < b",
                    "a<b",
                    "f(a) / 2",
                    "'it\\'s // no'",
                    "\"/* no */\"",
                    "`it's // no`",
                    "a.replace(/['\"]/g, '')",
                    "[/\\/\\//, 1]",
                    "(b) => b // yes\n",
                    "/* yes, it's */ a",
                    "(a /* yes */)",
                    "a++ / 2",
                ],
            )
            .to_owned();
        }
        let inner = value(random, depth - 1);
        match random.below(5) {
            0 => format!("`'${{{inner}}}//`"),
            1 => format!("({{ a: {inner}, b() {{ return {inner}; }} }})"),
            2 => format!("f({inner}, {})", element(random, depth - 1)),
            _ => element(random, depth - 1),
        }
    }

    fn element(random: &mut Random, depth: usize) -> String {
        let name = pick(random, &["p", "A.B", "my-tag", "a:b"]);
        let mut tag = format!("<{name}");
        for _ in 0..random.below(4) {
            let more = match random.below(3) {
                0 if depth > 0 => format!(" c={{{}}}", value(random, depth - 1)),
                1 if depth > 0 => format!(" {{...{}}}", value(random, depth - 1)),
                _ => pick(
                    random,
                    &[
                        " d",
                        " e=\"it's // no\"",
                        " f='<b>/* no */\\'",
                        " /* yes */",
                        " // yes\n",
                    ],
                )
                .to_owned(),
            };
            tag += &more;
        }
        if random.chance(20) {
            return format!("{tag} />");
        }
        let (open, close) = if random.chance(20) {
            ("<>".to_owned(), "</>".to_owned())
        } else {
            (format!("{tag}>"), format!("</{name}>"))
        };
        let mut text = open;
        for _ in 0..random.below(5) {
            let more = match random.below(4) {
                0 if depth > 0 => element(random, depth - 1),
                1 if depth > 0 => format!("{{{}}}", value(random, depth - 1)),
                _ => pick(
                    random,
                    &[
                        "don't ",
                        "https://no.no ",
                        "/* no */",
                        "\n  ",
                        "\"",
                        "`",
                        "{/* yes */}",
                        "{\n// yes\n}",
                        "/ ",
                        "\\",
                    ],
                )
                .to_owned(),
            };
            text += &more;
        }
        text + &close
    }

    #[test]
    fn the_parser_finds_the_same_comments_in_generated_scripts() {
        let (mut sure, mut comments) = (0, 0);
        for seed in 0..4_000 {
            let random = &mut Random::new(seed);
            let text = (0..=random.below(3))
                .map(|at| format!("const v{at} = {}; // yes\n", value(random, 3)))
                .collect::<Vec<_>>()
                .concat();
            for path in ["a.tsx", "a.jsx"] {
                let found = bodies(path, &text);
                let context = FileCtx::new(path, &text, Lang::detect(path));
                let is_read = cfg!(not(feature = "js")) || context.parsed().is_some();
                assert!(is_read, "{path}: {text}");
                sure += usize::from(found.is_some());
                for comment in found.into_iter().flatten() {
                    assert!(comment.contains("yes"), "{path}: {comment} in {text}");
                    comments += 1;
                }
            }
        }
        assert!(sure > 7_500 && comments > 20_000, "{sure} {comments}");
    }
}
