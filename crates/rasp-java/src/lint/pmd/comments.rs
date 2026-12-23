use super::File;
use super::report::Span;
use super::tree;
use crate::ast::Data;
use crate::token::Comment;

#[derive(Debug, Clone, Copy)]
pub(super) struct Javadoc {
    pub start: u32,
    pub end: u32,
}

pub(super) fn before<'f>(file: &'f File<'_>, at: u32) -> &'f [Comment] {
    let from = file.previous(at).map_or(0, |token| token.end);
    let comments = &file.lexed.comments;
    let first = comments.partition_point(|comment| comment.start < from);
    let last = comments.partition_point(|comment| comment.start < at);
    comments.get(first..last).unwrap_or_default()
}

pub(super) fn in_block(file: &File<'_>, (_, end): Span) -> bool {
    !before(file, end.saturating_sub(1)).is_empty()
}

pub(super) fn javadocs(file: &File<'_>) -> Vec<Javadoc> {
    let all = all(file).into_iter();
    all.filter(|(_, is_javadoc)| *is_javadoc)
        .map(|(comment, _)| comment)
        .collect()
}

pub(super) fn all(file: &File<'_>) -> Vec<(Javadoc, bool)> {
    let mut found: Vec<(Javadoc, bool)> = Vec::new();
    let mut last_line = None;
    for comment in &file.lexed.comments {
        let text = file.text(comment.start, comment.end);
        let line = file.line_index(comment.start);
        let is_markdown = text.starts_with("///");
        let end = if is_markdown {
            line_end(file, comment.end)
        } else {
            comment.end
        };
        let follows = last_line.is_some_and(|last: usize| line <= last + 1);
        match found.last_mut() {
            Some((last, _)) if is_markdown && follows => last.end = end,
            _ => {
                let start = comment.start;
                let is_block = text.starts_with("/**") && !text.starts_with("/**/");
                found.push((Javadoc { start, end }, is_markdown || is_block));
            }
        }
        last_line = is_markdown.then_some(line);
    }
    found
}

fn line_end(file: &File<'_>, end: u32) -> u32 {
    let rest = file.source.get(end as usize..).unwrap_or_default();
    let skipped = if rest.starts_with("\r\n") {
        2
    } else {
        u32::from(rest.starts_with(['\n', '\r']))
    };
    end + skipped
}

pub(super) fn dangling(file: &File<'_>) -> Vec<Javadoc> {
    let mut docs = javadocs(file);
    if docs.is_empty() {
        return docs;
    }
    let mut owned = vec![false; docs.len()];
    for (id, node) in file.nodes() {
        let is_owner = match &node.data {
            Data::Class(class) => !class.name.is_empty(),
            Data::Method(_) | Data::Package { .. } | Data::Module { .. } => true,
            Data::Variable(_) => {
                matches!(
                    tree::role(file, id),
                    tree::Role::Field | tree::Role::EnumConstant
                )
            }
            _ => false,
        };
        if !is_owner {
            continue;
        }
        if let Some(index) = owned_index(file, &docs, node.start)
            && let Some(slot) = owned.get_mut(index)
        {
            *slot = true;
        }
    }
    let mut owned = owned.into_iter();
    docs.retain(|_| !owned.next().unwrap_or(false));
    docs
}

pub(super) fn owned_index(file: &File<'_>, docs: &[Javadoc], start: u32) -> Option<usize> {
    let from = file.previous(start).map_or(0, |token| token.end);
    let index = docs
        .partition_point(|doc| doc.start < start)
        .checked_sub(1)?;
    (docs.get(index)?.start >= from).then_some(index)
}

pub(super) fn has_javadoc(file: &File<'_>, start: u32) -> bool {
    before(file, start).iter().any(|comment| {
        let text = file.text(comment.start, comment.end);
        text.starts_with("///") || text.starts_with("/**") && !text.starts_with("/**/")
    })
}
