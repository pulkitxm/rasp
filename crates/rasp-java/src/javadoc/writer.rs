/*! Ported from google-java-format 2.0.0 (Copyright Google Inc.), Apache License 2.0, modified: rewritten in Rust. See LICENSE-google-java-format. */
use super::markdown::FencedCode;
use super::text::{is_space, is_word, lines, run_end, utf16_len};
use super::token::{Kind, Token};
use crate::arena::Arena;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Requested {
    Nothing,
    Whitespace,
    Newline,
    BlankLine,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Indent {
    List(usize),
    ListItem(usize),
    BlockQuote,
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag is an independent setting or fact"
)]
pub(super) struct Writer {
    block_indent: usize,
    classic: bool,
    line_width: isize,
    output: String,
    continuing_list_item: bool,
    continuing_footer_tag: bool,
    indents: Vec<Indent>,
    open_lists: usize,
    remaining_on_line: isize,
    at_start_of_line: bool,
    requested: Requested,
    requested_moe_begin: Option<String>,
    moe_end_indent: String,
    wrote_anything: bool,
}

impl Writer {
    #[expect(
        clippy::integer_division,
        reason = "the division is meant to round down"
    )]
    pub(super) fn new(
        block_indent: usize,
        classic: bool,
        max_line_length: usize,
        size: usize,
    ) -> Self {
        let prefix = block_indent.saturating_add(if classic { 3 } else { 4 });
        Self {
            block_indent,
            classic,
            line_width: isize::try_from(max_line_length)
                .unwrap_or(isize::MAX)
                .saturating_sub_unsigned(prefix),
            output: String::with_capacity(size + size / 4 + 16),
            continuing_list_item: false,
            continuing_footer_tag: false,
            indents: Vec::new(),
            open_lists: 0,
            remaining_on_line: 0,
            at_start_of_line: false,
            requested: Requested::Nothing,
            requested_moe_begin: None,
            moe_end_indent: String::new(),
            wrote_anything: false,
        }
    }

    pub(super) fn render(mut self, tokens: &[Token<'_>], fences: &Arena<FencedCode<'_>>) -> String {
        for token in tokens {
            if token.kind == Kind::End {
                break;
            }
            self.write(token, fences);
        }
        if self.classic {
            self.output.push('\n');
            self.push_spaces(self.block_indent + 1);
            self.output.push_str("*/");
        }
        self.output
    }

    fn write(&mut self, token: &Token<'_>, fences: &Arena<FencedCode<'_>>) {
        let text = &*token.text;
        match token.kind {
            Kind::Begin => self.write_begin(),
            Kind::FooterTag => self.write_footer_tag(text),
            Kind::ListOpen => self.write_list_open(text),
            Kind::ListClose => self.write_list_close(text),
            Kind::ListItemOpen => self.write_list_item_open(text),
            Kind::ParagraphOpen if !self.wrote_anything => {}
            Kind::ParagraphOpen => {
                self.request(Requested::BlankLine);
                self.write_start_of_line(if is_simple_tag(text) { "<p>" } else { text });
            }
            Kind::HeaderOpen => {
                self.request(Requested::BlankLine);
                self.write_start_of_line(text);
            }
            Kind::SnippetBegin | Kind::PreOpen | Kind::TableOpen => {
                self.request(Requested::BlankLine);
                self.write_text(text);
            }
            Kind::SnippetEnd | Kind::HeaderClose | Kind::PreClose | Kind::TableClose => {
                self.write_text(text);
                self.request(Requested::BlankLine);
            }
            Kind::BlockQuoteOpen => {
                self.request(Requested::BlankLine);
                self.write_start_of_line(text);
                self.request(Requested::Newline);
            }
            Kind::BlockQuoteClose => {
                self.request(Requested::Newline);
                self.write_text(text);
                self.request(Requested::BlankLine);
            }
            Kind::MarkdownBlockQuoteOpen => {
                if !self.at_start_of_line {
                    self.request(Requested::Newline);
                }
                self.write_start_of_line("> ");
                self.indents.push(Indent::BlockQuote);
            }
            Kind::MarkdownBlockQuoteClose => {
                self.pop_indents_until(|indent| indent == Indent::BlockQuote);
            }
            Kind::MoeBegin => self.requested_moe_begin = Some(text.to_owned()),
            Kind::MoeEnd => self.write_moe_end(text),
            Kind::HtmlComment => self.write_html_comment(text),
            Kind::Break => {
                self.write_text(if is_simple_tag(text) { "<br>" } else { text });
                self.request(Requested::Newline);
            }
            Kind::Whitespace if !self.classic && token.has_multiple_newlines() => {
                self.request(Requested::BlankLine);
            }
            Kind::Whitespace => self.request(Requested::Whitespace),
            Kind::ForcedNewline => self.write_newline_without_indent(),
            Kind::HardLineBreak => {
                self.write_text("\\");
                self.write_newline();
            }
            Kind::Literal | Kind::CodeOpen | Kind::CodeClose => self.write_text(text),
            Kind::FencedCode(index) => self.write_fenced_code(&fences[index]),
            Kind::MarkdownTable => self.write_markdown_table(text),
            Kind::End
            | Kind::ListItemClose
            | Kind::OptionalLineBreak
            | Kind::ParagraphClose
            | Kind::CodeSpanStart
            | Kind::CodeSpanEnd
            | Kind::BlockQuoteMarker => {}
        }
    }

    fn request(&mut self, requested: Requested) {
        self.requested = self.requested.max(requested);
    }

    fn write_begin(&mut self) {
        if self.classic {
            self.output.push_str("/**");
            self.write_newline();
        } else {
            self.output.push_str("/// ");
            self.remaining_on_line = self.line_width;
        }
    }

    fn write_footer_tag(&mut self, text: &str) {
        self.continuing_list_item = false;
        self.indents.clear();
        self.open_lists = 0;
        if self.continuing_footer_tag {
            self.continuing_footer_tag = false;
            self.request(Requested::Newline);
        } else {
            self.request(Requested::BlankLine);
        }
        self.write_text(text);
        self.continuing_footer_tag = true;
    }

    fn write_list_open(&mut self, text: &str) {
        if self.classic {
            self.request(Requested::BlankLine);
        }
        self.write_text(text);
        self.continuing_list_item = false;
        self.indents
            .push(Indent::List(if text.is_empty() { 0 } else { 2 }));
        self.open_lists += 1;
        self.request(Requested::Newline);
    }

    fn write_list_close(&mut self, text: &str) {
        if self.classic {
            self.request(Requested::Newline);
        }
        self.pop_indents_until(|indent| matches!(indent, Indent::List(_)));
        self.write_text(text);
        self.open_lists = self.open_lists.saturating_sub(1);
        if self.classic {
            self.request(Requested::BlankLine);
        }
    }

    fn write_list_item_open(&mut self, text: &str) {
        self.request(Requested::Newline);
        if self.continuing_list_item {
            self.continuing_list_item = false;
            self.pop_indents_until(|indent| matches!(indent, Indent::ListItem(_)));
        }
        self.write_start_of_line(text);
        self.continuing_list_item = true;
        self.indents.push(Indent::ListItem(utf16_len(text)));
    }

    fn write_moe_end(&mut self, text: &str) {
        self.requested = Requested::Nothing;
        self.write_newline_without_indent();
        self.output.push_str(&self.moe_end_indent);
        self.write_text(text);
        self.request(Requested::Newline);
    }

    fn write_html_comment(&mut self, text: &str) {
        self.request(Requested::Newline);
        for (index, line) in lines(text).enumerate() {
            if index == 0 {
                self.write_text(line);
            } else {
                self.write_newline_without_indent();
                self.output.push_str(line);
                self.remaining_on_line -= utf16_len(line).cast_signed();
            }
        }
        self.request(Requested::Newline);
    }

    fn write_fenced_code(&mut self, code: &FencedCode<'_>) {
        self.begin_verbatim();
        self.output.push_str(&code.start);
        for line in &code.lines {
            self.write_newline();
            self.output.push_str(line);
        }
        self.write_newline();
        self.output.push_str(&code.end);
        self.end_verbatim();
    }

    fn write_markdown_table(&mut self, text: &str) {
        self.begin_verbatim();
        for (index, line) in lines(text).enumerate() {
            if index > 0 {
                self.write_newline_without_indent();
            }
            self.output.push_str(line);
        }
        self.end_verbatim();
    }

    fn begin_verbatim(&mut self) {
        if !self.at_start_of_line {
            self.request(Requested::BlankLine);
        }
        self.flush_whitespace();
    }

    fn end_verbatim(&mut self) {
        self.wrote_anything = true;
        self.request(Requested::BlankLine);
    }

    fn pop_indents_until(&mut self, matches: impl Fn(Indent) -> bool) {
        if let Some(index) = self.indents.iter().rposition(|&indent| matches(indent)) {
            self.indents.truncate(index);
        }
    }

    fn flush_whitespace(&mut self) {
        if self.requested_moe_begin.is_some() {
            self.request(Requested::Newline);
        }
        if !self.wrote_anything {
            self.requested = Requested::Nothing;
        }
        if self.classic
            && self.requested == Requested::BlankLine
            && (self.open_lists > 0 || self.continuing_footer_tag)
        {
            self.requested = Requested::Newline;
        }
        match self.requested {
            Requested::BlankLine => self.write_blank_line(),
            Requested::Newline => self.write_newline(),
            Requested::Whitespace | Requested::Nothing => return,
        }
        self.requested = Requested::Nothing;
    }

    fn write_text(&mut self, text: &str) {
        self.write_start_of_line(text);
        if !text.is_empty() {
            self.at_start_of_line = false;
        }
    }

    fn write_start_of_line(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        self.begin_token(text);
        if let Some(moe_begin) = self.requested_moe_begin.take() {
            self.output.push_str(&moe_begin);
            self.moe_end_indent.clear();
            let mut indent = std::mem::take(&mut self.moe_end_indent);
            self.push_inner_indent(&mut indent);
            self.moe_end_indent = indent;
            self.wrote_anything = true;
            self.request(Requested::Newline);
            self.begin_token(text);
        }
        self.output.push_str(text);
        self.remaining_on_line -= utf16_len(text).cast_signed();
        self.requested = Requested::Nothing;
        self.wrote_anything = true;
    }

    fn begin_token(&mut self, text: &str) {
        self.flush_whitespace();
        let needs_space = self.requested == Requested::Whitespace;
        let width = utf16_len(text).cast_signed() + isize::from(needs_space);
        if !self.at_start_of_line && width > self.remaining_on_line {
            self.write_newline();
        }
        if !self.at_start_of_line && needs_space {
            self.output.push(' ');
            self.remaining_on_line -= 1;
        }
    }

    fn write_newline_start(&mut self) {
        self.output.push('\n');
        self.push_spaces(self.block_indent + usize::from(self.classic));
        self.output.push_str(if self.classic { "*" } else { "///" });
    }

    fn write_blank_line(&mut self) {
        self.write_newline_start();
        if self.indents.contains(&Indent::BlockQuote) {
            self.output.push(' ');
            self.write_inner_indent();
            let trimmed = self.output.trim_end_matches(' ').len();
            self.output.truncate(trimmed);
        }
        self.write_newline();
    }

    fn write_newline(&mut self) {
        self.write_newline_without_indent();
        self.write_inner_indent();
    }

    fn write_newline_without_indent(&mut self) {
        self.write_newline_start();
        self.output.push(' ');
        self.remaining_on_line = self.line_width;
        self.at_start_of_line = true;
    }

    fn write_inner_indent(&mut self) {
        let mut output = std::mem::take(&mut self.output);
        let before = output.len();
        self.push_inner_indent(&mut output);
        self.remaining_on_line -= (output.len() - before).cast_signed();
        self.output = output;
    }

    fn push_inner_indent(&self, output: &mut String) {
        if self.continuing_footer_tag {
            output.push_str(if self.classic { "    " } else { "  " });
        }
        for indent in &self.indents {
            match *indent {
                Indent::List(width) | Indent::ListItem(width) => {
                    output.extend(std::iter::repeat_n(' ', width));
                }
                Indent::BlockQuote => output.push_str("> "),
            }
        }
    }

    fn push_spaces(&mut self, count: usize) {
        self.output.extend(std::iter::repeat_n(' ', count));
    }
}

fn is_simple_tag(text: &str) -> bool {
    let bytes = text.as_bytes();
    if bytes.first() != Some(&b'<') {
        return false;
    }
    let name_end = run_end(bytes, 1, is_word);
    let mut end = run_end(bytes, name_end, is_space);
    if bytes.get(end) == Some(&b'/') {
        end = run_end(bytes, end + 1, is_space);
    }
    name_end > 1 && end + 1 == bytes.len() && bytes.get(end) == Some(&b'>')
}
