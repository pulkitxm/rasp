use std::cmp::Ordering;

use super::{Edits, Owners};
use crate::ast::{Node, NodeId};
use crate::lint::fix::Edit;
use crate::lint::imports::is_after;
use crate::lint::rules::directives;
use crate::lint::{Finding, Linter};
use crate::token::TokenId;

const PAIRED: [&str; 10] = [
    "begin",
    "close",
    "disable",
    "enable",
    "end",
    "endregion",
    "open",
    "region",
    "start",
    "stop",
];
const MARKS: [&str; 9] = [
    "#region",
    "#endregion",
    "#docregion",
    "#enddocregion",
    "ignore-start",
    "ignore-end",
    "editor-fold",
    "{{{",
    "}}}",
];
const SWITCHES: [&str; 2] = ["off", "on"];

struct Moved<'a> {
    start: u32,
    end: u32,
    gap: &'a str,
    text: &'a str,
}

fn is_documentation(comment: &str) -> bool {
    comment.starts_with("///") || comment.starts_with("/**")
}

fn is_one_of_a_pair(comment: &str) -> bool {
    if is_documentation(comment) {
        return false;
    }
    let text = comment.to_ascii_lowercase();
    let is_word = |c: char| c.is_ascii_alphanumeric();
    let mut words = text.split(|c| !is_word(c)).filter(|word| !word.is_empty());
    let first = words.next().unwrap_or_default();
    let last = words.next_back().unwrap_or(first);
    let shouts = |word: &&str| PAIRED.contains(&word.to_ascii_lowercase().as_str());
    MARKS.iter().any(|mark| text.contains(mark))
        || comment
            .split(|c| !is_word(c))
            .filter(|word| !word.contains(|c: char| c.is_ascii_lowercase()))
            .any(|word| shouts(&word))
        || [first, last].iter().any(|word| PAIRED.contains(word))
        || SWITCHES.contains(&last)
}

impl Moved<'_> {
    fn on_own_line(&self) -> String {
        let line = self.gap.rfind('\n').unwrap_or(0);
        let line = self.gap[..line].strip_suffix('\r').map_or(line, str::len);
        format!("{}{}", &self.gap[line..], self.text)
    }

    fn is_apart(&self) -> bool {
        self.gap.matches('\n').count() > 1
    }
}

impl Linter<'_> {
    pub(super) fn sorted_names(&self, owners: &Owners<'_>, finding: &Finding) -> Edits {
        let ast = self.ast;
        let node = owners.exact(ast, finding, |node| {
            matches!(node, Node::ShowCombinator(_) | Node::HideCombinator(_))
        })?;
        let names = match ast.node(node) {
            Node::ShowCombinator(combinator) => combinator.names,
            Node::HideCombinator(combinator) => combinator.names,
            _ => return None,
        };
        let names = ast.list(names);
        let mut sorted = names.to_vec();
        sorted.sort_by_key(|&name| ast.text(name));
        self.in_order(owners, names, &sorted)
    }

    fn in_order(&self, owners: &Owners<'_>, nodes: &[NodeId], sorted: &[NodeId]) -> Edits {
        let ast = self.ast;
        let (first, last) = (*nodes.first()?, *nodes.last()?);
        let (start, end) = (ast.offset(first), ast.end_offset(last));
        let from = self.stop(ast.previous(ast.begin(first)));
        let until = self.token_start(ast.next(ast.end(last)));
        let is_plain = !self.has_comments(from, until) && self.can_move_text(owners, start, end);
        is_plain.then(|| {
            nodes
                .iter()
                .zip(sorted)
                .filter(|(old, new)| old != new)
                .map(|(&old, &new)| {
                    Edit::replace(ast.offset(old), ast.end_offset(old), ast.text(new))
                })
                .collect()
        })
    }

    fn has_comments(&self, start: u32, end: u32) -> bool {
        let comments = &self.ast.comments;
        let first = comments.partition_point(|comment| comment.end <= start);
        comments
            .get(first)
            .is_some_and(|comment| comment.offset < end)
    }

    pub(super) fn required_first(&self, owners: &Owners<'_>, finding: &Finding) -> Edits {
        let ast = self.ast;
        let (_, owner) = owners.owner(finding)?;
        let list = self
            .with_ancestors(owner)
            .find_map(|node| match ast.node(node) {
                Node::FormalParameterList(list) => Some(list),
                _ => None,
            })?;
        let parameters = ast.list(list.parameters);
        let mut sorted = parameters.to_vec();
        sorted.sort_by_key(|&parameter| self.is_optional_named(parameter));
        self.in_order(owners, parameters, &sorted)
    }

    fn is_optional_named(&self, parameter: NodeId) -> bool {
        let (kind, required) = match self.ast.node(parameter) {
            Node::RegularFormalParameter(formal) => (formal.kind, formal.required_keyword),
            Node::FieldFormalParameter(formal) => (formal.kind, formal.required_keyword),
            Node::SuperFormalParameter(formal) => (formal.kind, formal.required_keyword),
            _ => return false,
        };
        kind.is_named() && required.is_none()
    }

    fn end_of_line(&self, token: TokenId) -> Option<u32> {
        let ast = self.ast;
        let next = ast.next(token);
        let end = self.stop(token);
        let line = ast.line(end);
        let comments = ast.comments_before(next);
        let beside = comments
            .iter()
            .take_while(|comment| ast.line(comment.offset) == line)
            .last();
        let end = beside.map_or(end, |comment| comment.end);
        (ast.line(end) == line && ast.line(self.token_start(next)) > line).then_some(end)
    }

    fn passes_a_region(&self, top: u32, last: NodeId) -> bool {
        let ast = self.ast;
        let next = ast.next(ast.end(last));
        let from = ast.comments.partition_point(|comment| comment.offset < top);
        let until = self.token_start(next);
        ast.comments[from..]
            .iter()
            .take_while(|comment| comment.offset < until)
            .any(|comment| is_one_of_a_pair(ast.comment_text(comment)))
    }

    fn moved(&self, member: NodeId) -> Option<Moved<'_>> {
        let ast = self.ast;
        let first = ast.begin(member);
        let start = self.end_of_line(ast.previous(first))?;
        let end = self.end_of_line(ast.end(member))?;
        let after = ast.comments_before(ast.next(ast.end(member)));
        let before = ast.comments_before(first).iter();
        let beside = before.filter(|comment| comment.offset < start);
        let mut beside = beside.chain(after.iter().filter(|comment| comment.offset < end));
        if beside.any(|comment| is_documentation(ast.comment_text(comment))) {
            return None;
        }
        let own = ast.comments_before(first).iter();
        let own: Vec<(u32, u32)> = own
            .filter(|comment| comment.offset > start)
            .map(|comment| (comment.offset, comment.end))
            .chain([(ast.offset(member), 0)])
            .collect();
        let belongs = own.windows(2).all(|pair| {
            let between = &ast.source[pair[0].1 as usize..pair[1].0 as usize];
            between.matches('\n').count() < 2
        });
        let text = own.first()?.0;
        belongs.then(|| Moved {
            start,
            end,
            gap: &ast.source[start as usize..text as usize],
            text: &ast.source[text as usize..end as usize],
        })
    }

    fn is_unnamed(&self, member: NodeId) -> Option<bool> {
        let Node::ConstructorDeclaration(constructor) = self.ast.node(member) else {
            return None;
        };
        let name = constructor.name;
        Some(name.is_none_or(|name| self.ast.lexeme(name) == "new"))
    }

    fn body_and_member(&self, finding: &Finding, owners: &Owners<'_>) -> Option<(NodeId, NodeId)> {
        let (_, owner) = owners.owner(finding)?;
        let mut member = owner;
        for ancestor in self.ancestors(owner) {
            if matches!(
                self.ast.node(ancestor),
                Node::BlockClassBody(_) | Node::BlockEnumBody(_)
            ) {
                return Some((ancestor, member));
            }
            member = ancestor;
        }
        None
    }

    fn top(&self, body: NodeId) -> Option<(&[NodeId], u32, bool)> {
        let ast = self.ast;
        let (members, open, is_enum) = match ast.node(body) {
            Node::BlockClassBody(body) => (body.members, body.left_bracket, false),
            Node::BlockEnumBody(body) => (body.members, body.semicolon?, true),
            _ => return None,
        };
        Some((ast.list(members), self.end_of_line(open)?, is_enum))
    }

    fn at_top(&self, moved: &[Moved<'_>], top: u32, is_enum: bool) -> Vec<Edit> {
        let after = &self.ast.source[top as usize..];
        let gap = after.len() - after.trim_start().len();
        let has_blank_line = after[..gap].matches('\n').count() > 1;
        let eol = self.eol();
        let mut text = String::new();
        for member in moved {
            if is_enum && member.is_apart() {
                text.push_str(eol);
            }
            text.push_str(&member.on_own_line());
            if member.is_apart() && !has_blank_line {
                text.push_str(eol);
            }
        }
        let deleted = moved
            .iter()
            .map(|member| Edit::delete(member.start, member.end));
        std::iter::once(Edit::insert(top, text))
            .chain(deleted)
            .collect()
    }

    pub(super) fn sorted_directives(&self) -> Edits {
        let ast = self.ast;
        let mut links = Vec::new();
        let mut others = Vec::new();
        for directive in directives(ast) {
            let (uri, metadata, is_export) = match ast.node(directive) {
                Node::ImportDirective(import) => (import.uri, import.metadata, false),
                Node::ExportDirective(export) => (export.uri, export.metadata, true),
                _ => {
                    others.push(ast.offset(directive));
                    continue;
                }
            };
            let uri = ast.string_value(uri).filter(|_| metadata.is_empty())?;
            let kind = match uri.split_once(':') {
                Some(("dart", _)) => 0,
                Some(("package", _)) => 1,
                Some(_) => return None,
                None => 2,
            };
            links.push(((is_export, kind), uri, ast.text(directive), directive));
        }
        let (first, last) = (links.first()?.3, links.last()?.3);
        let (start, end) = (ast.offset(first), ast.end_offset(last));
        let has_own_comment = ast
            .comments_before(ast.begin(first))
            .last()
            .is_some_and(|comment| ast.line(comment.end) + 1 >= ast.line(start));
        if has_own_comment
            || self.has_comments(start, end)
            || others.iter().any(|other| (start..end).contains(other))
            || self.end_of_line(ast.end(last)) != Some(end)
        {
            return None;
        }
        links.sort_by(|left, right| {
            let by_uri = || match (is_after(&left.1, &right.1), is_after(&right.1, &left.1)) {
                (true, false) => Ordering::Greater,
                (false, true) => Ordering::Less,
                _ => Ordering::Equal,
            };
            left.0.cmp(&right.0).then_with(by_uri)
        });
        let eol = self.eol();
        let mut text = String::new();
        let mut section = None;
        for (kind, _, directive, _) in &links {
            if let Some(before) = section.replace(kind) {
                text.push_str(eol);
                if before != kind {
                    text.push_str(eol);
                }
            }
            text.push_str(directive);
        }
        Some(vec![Edit::replace(start, end, text)])
    }

    pub(super) fn constructors_first(&self, owners: &Owners<'_>, finding: &Finding) -> Edits {
        let ast = self.ast;
        let (body, member) = self.body_and_member(finding, owners)?;
        let (members, top, is_enum) = self.top(body)?;
        let is_constructor = |&&member: &&NodeId| {
            matches!(
                ast.node(member),
                Node::ConstructorDeclaration(_) | Node::PrimaryConstructorBody(_)
            )
        };
        let mut late = members
            .iter()
            .skip_while(is_constructor)
            .filter(is_constructor)
            .peekable();
        if late.peek() != Some(&&member) {
            return None;
        }
        let late: Vec<NodeId> = late.copied().collect();
        if self.passes_a_region(top, *late.last()?) {
            return None;
        }
        let moved: Option<Vec<_>> = late.iter().map(|&member| self.moved(member)).collect();
        Some(self.at_top(&moved?, top, is_enum))
    }

    pub(super) fn unnamed_first(&self, owners: &Owners<'_>, finding: &Finding) -> Edits {
        let (body, member) = self.body_and_member(finding, owners)?;
        let (members, top, is_enum) = self.top(body)?;
        let first = members
            .iter()
            .position(|&member| self.is_unnamed(member) == Some(false))?;
        if self.passes_a_region(top, member) {
            return None;
        }
        let moved = self.moved(member)?;
        let Some(before) = first.checked_sub(1) else {
            return Some(self.at_top(&[moved], top, is_enum));
        };
        let end = self.end_of_line(self.ast.end(members[before]))?;
        Some(vec![
            Edit::insert(end, format!("{}{}", moved.gap, moved.text)),
            Edit::delete(moved.start, moved.end),
        ])
    }
}
