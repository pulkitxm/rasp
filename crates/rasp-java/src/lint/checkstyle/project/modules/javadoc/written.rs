use super::super::super::super::javadoc::{Kind as Part, content, has_empty_lines, is_space};
use super::super::super::super::tree::Kind;
use super::super::super::Check;
use super::super::super::options::Options;
use super::content::{each, every};
use super::docs::Reader;
use super::tags;
use super::types::TYPES;
use super::{UNREADABLE, only_tight};
use std::sync::Arc;

pub(super) fn location(options: &mut Options<'_>) -> Check {
    let choices = [("first_line", true), ("second_line", false)];
    let wants_first = options.choice("location", false, &choices);
    Box::new(move |source, found| {
        for comment in source.comments().documented(source) {
            let text = source.file.text(comment.start + 3, comment.end - 2);
            if text.contains(['\n', '\r']) && !has_empty_lines(text, wants_first) {
                let place = if wants_first { "first" } else { "second" };
                let message = format!("Start the text of the comment on the {place} line");
                found.text(comment.start, message);
            }
        }
    })
}

#[expect(
    clippy::similar_names,
    reason = "the names follow the terms of the grammar"
)]
pub(super) fn whitespace(options: &mut Options<'_>) -> Check {
    each(options, |file, doc, found| {
        let stars = doc.nodes.iter().filter(|node| node.kind == Part::Asterisk);
        let starts = std::iter::once(doc.start).chain(stars.map(|star| star.end));
        for start in starts {
            let next = doc.between(start, doc.end).chars().next();
            if next.is_some_and(|next| !is_space(next) && next != '*') {
                let message = "Put a space after the asterisk".to_owned();
                found.push(file.finding("", start, message));
            }
        }
    })
}

const TAGS: &str = "author,deprecated,exception,hidden,param,provides,return,see,serial,serialData,serialField,since,throws,uses,version";

pub(super) fn block_tags(options: &mut Options<'_>) -> Check {
    let tags = options.words("tags", TAGS);
    each(options, move |file, doc, found| {
        for node in doc.nodes.iter().filter(|node| node.kind == Part::Text) {
            for (at, tag) in misplaced(doc.text(node), &tags) {
                let at = node.start + u32::try_from(at).unwrap_or(0);
                let message = format!("Start a line with the block tag `@{tag}`");
                found.push(content::line_finding(file, "", at, &message));
            }
        }
    })
}

fn misplaced<'t>(text: &'t str, tags: &'t [String]) -> impl Iterator<Item = (usize, &'t str)> {
    text.match_indices('@').filter_map(move |(at, _)| {
        let (before, after) = text.split_at_checked(at)?;
        let rest = after.strip_prefix('@')?;
        let end = rest.find(|c: char| !c.is_ascii_alphanumeric() && c != '_');
        let (tag, _) = rest.split_at_checked(end.unwrap_or(rest.len()))?;
        let is_apart = before.ends_with(is_space);
        (is_apart && tags.iter().any(|known| known == tag)).then_some((at, tag))
    })
}

pub(super) fn deprecated(options: &mut Options<'_>) -> Check {
    let annotations = ["Deprecated".to_owned(), "java.lang.Deprecated".to_owned()];
    every(options, move |source, comment, doc, found| {
        let file = source.file;
        let mut lines = Vec::new();
        let mut tags = doc.blocks().filter(|(_, tag)| doc.tag(tag) == "deprecated");
        let has_tag = tags.next().is_some();
        let repeated = "Keep only one `@deprecated`";
        lines.extend(tags.map(|(_, tag)| (file.line(tag.start), repeated)));
        if has_tag != source.is_annotated(comment.owner, &annotations) {
            let message = "Use `@Deprecated` and the tag `@deprecated` together";
            lines.push((source.line(comment.owner), message));
        }
        for (line, message) in lines {
            found.line(line, message);
        }
    })
}

pub(super) fn tag(options: &mut Options<'_>) -> Check {
    only_tight(options);
    let more = [
        Kind::MethodDef,
        Kind::CtorDef,
        Kind::EnumConstantDef,
        Kind::AnnotationFieldDef,
        Kind::CompactCtorDef,
    ];
    let kinds = options.tokens(&TYPES, &more);
    let tag = options.given("tag").map(str::to_owned);
    let format = options.optional_pattern("tagFormat");
    let is_wanted: Reader = Arc::new(move |source, at| kinds.has(source.kind(at)));
    options.reads(Arc::clone(&is_wanted));
    Box::new(move |source, found| {
        for at in source.tree.walk().filter(|at| is_wanted(source, *at)) {
            let Some(comment) = source.comments().of(source, at) else {
                continue;
            };
            let doc = match &*comment.parsed {
                Ok(doc) => doc,
                Err(wrong) => {
                    found.line(source.file.line(*wrong), UNREADABLE);
                    continue;
                }
            };
            let Some(tag) = &tag else {
                continue;
            };
            let name = tag.strip_prefix('@');
            let blocks = doc.blocks();
            let blocks: Vec<_> = blocks
                .filter(|(_, block)| Some(doc.tag(block)) == name)
                .collect();
            if blocks.is_empty() {
                found.node(source, at, format!("Add the tag `{tag}` to the comment"));
            }
            for (index, block) in blocks {
                let format = format.as_ref();
                if format.is_some_and(|format| !format.finds(&tags::written(doc, index))) {
                    let line = source.file.line(block.start);
                    found.line(line, format!("The text of `{tag}` has the wrong format"));
                }
            }
        }
    })
}
