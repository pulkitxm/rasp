use crate::comments;
use crate::keep::Literals;
use crate::kept_spaces::Place;
use crate::lang::Lang;
use crate::rules::FileCtx;

pub(crate) struct Places<'a> {
    lexed: &'a comments::Lexed,
    literals: Option<&'a Literals>,
    yaml_values: &'a [std::ops::Range<usize>],
    outside: Place,
}

impl<'a> Places<'a> {
    pub(crate) fn new(ctx: &'a FileCtx<'_>) -> Self {
        let extension = std::path::Path::new(ctx.path).extension();
        let outside = match ctx.lang {
            Lang::Markdown => Place::Prose,
            Lang::Text
                if extension.is_some_and(|ext| {
                    ["txt", "rst", "adoc"]
                        .iter()
                        .any(|prose| ext.eq_ignore_ascii_case(prose))
                }) =>
            {
                Place::Prose
            }
            lang if lang.is_code() => Place::Code,
            _ => Place::Value,
        };
        let is_lexed = matches!(
            ctx.lang,
            Lang::TypeScript | Lang::JavaScript | Lang::Rust | Lang::Go
        );
        Self {
            lexed: ctx.lexed(),
            literals: (!is_lexed).then(|| ctx.literals()),
            yaml_values: ctx.yaml_values(),
            outside,
        }
    }

    pub(crate) const fn lexed(&self) -> &comments::Lexed {
        self.lexed
    }

    pub(crate) fn at(&self, at: usize) -> Place {
        let after = self.yaml_values.partition_point(|block| block.start <= at);
        let in_value = self
            .yaml_values
            .get(..after)
            .and_then(<[_]>::last)
            .is_some_and(|block| block.contains(&at));
        let in_literal = || self.literals.is_some_and(|literals| literals.holds(at));
        if in_value || self.lexed.in_string(at) || in_literal() {
            Place::Value
        } else if self.lexed.comment_at(at).is_some() {
            Place::Comment
        } else {
            self.outside
        }
    }
}

pub(crate) fn yaml_values(text: &str) -> Vec<std::ops::Range<usize>> {
    let mut values = yaml_blocks(text);
    values.extend(crate::yaml_quotes::over_several_lines(text, &values));
    values.sort_unstable_by_key(|value| value.start);
    values
}

fn block_header(line: &str) -> Option<&str> {
    line.match_indices(" #")
        .filter_map(|(at, _)| line.get(..at))
        .find_map(header)
        .or_else(|| header(line))
}

fn header(code: &str) -> Option<&str> {
    let last = code.split_whitespace().next_back()?;
    let is_header = !code.trim_start().starts_with('#')
        && last.starts_with(['|', '>'])
        && last
            .chars()
            .skip(1)
            .all(|c| c.is_ascii_digit() || matches!(c, '+' | '-'));
    is_header.then_some(last)
}

pub(crate) fn yaml_blocks(text: &str) -> Vec<std::ops::Range<usize>> {
    let mut blocks = Vec::new();
    let mut open: Option<(usize, Option<usize>)> = None;
    let mut offset = 0;
    let mut above = 0;
    for line in text.split_inclusive('\n') {
        let mut rest = line.trim_start_matches(' ');
        let indent = line.len() - rest.len();
        let blank = line.trim().is_empty();
        if let Some((start, parent)) = open
            && !blank
            && parent.map_or_else(
                || line.starts_with("---") || line.starts_with("..."),
                |parent| indent <= parent,
            )
        {
            blocks.push(start..offset);
            open = None;
        }
        offset += line.len();
        if open.is_none() && block_header(line).is_some() {
            let mut parent = indent;
            while let Some(item) = rest.strip_prefix("- ").map(str::trim_start)
                && !item.starts_with(['|', '>'])
            {
                parent += rest.len() - item.len();
                rest = item;
            }
            let keyless = rest.starts_with(['!', '&', '|', '>']);
            let parent = if line.starts_with("--- ") || keyless && indent == 0 {
                None
            } else if keyless && above < indent {
                Some(above)
            } else {
                Some(parent)
            };
            open = Some((offset, parent));
        }
        if !blank && open.is_none() {
            above = indent;
        }
    }
    blocks.extend(open.map(|(start, _)| start..text.len()));
    blocks
}
