use super::Edits;
use crate::ast::Node;
use crate::lint::comments::{self, Doc};
use crate::lint::fix::Edit;
use crate::lint::rules::directives;
use crate::lint::{Finding, Linter};
use crate::options::Version;
use crate::scanner::position;
use crate::token::{TokenId, TokenKind};

const UNNAMED_LIBRARIES: Version = Version::new(2, 19);
const CODE_INDENT: usize = 4;

fn slash_line(line: &str) -> Option<String> {
    let Some(content) = line.strip_prefix('*') else {
        let gap = if line.is_empty() { "" } else { " " };
        return Some(format!("///{gap}{line}"));
    };
    let is_emphasis = !content.starts_with(' ') && content.contains('*');
    (!is_emphasis).then(|| format!("///{content}"))
}

fn has_deep_lines(lines: &[&str]) -> bool {
    let depths = lines.iter().filter_map(|line| {
        let content = line.trim_start();
        let is_text = !content.is_empty() && !content.starts_with('*');
        is_text.then_some(line.len() - content.len())
    });
    let least = depths.clone().min().unwrap_or(0);
    depths.max().is_some_and(|most| most >= least + CODE_INDENT)
}

fn slash_lines(text: &str, prefix: &str, eol: &str) -> Option<String> {
    let body = text.strip_prefix("/**")?;
    let mut lines: Vec<&str> = body.strip_suffix("*/").unwrap_or("").split(eol).collect();
    if lines.len() > 1 && lines.last()?.trim().bytes().all(|c| c == b'*') {
        _ = lines.pop();
    }
    if has_deep_lines(&lines[1..]) {
        return None;
    }
    let first = lines[0].trim();
    let first = (!first.is_empty()).then(|| format!("/// {first}"));
    let rest = lines[1..].iter().map(|line| slash_line(line.trim()));
    let found: Option<Vec<String>> = first.into_iter().map(Some).chain(rest).collect();
    Some(found?.join(&format!("{eol}{prefix}")))
}

impl Linter<'_> {
    fn first_block(&self, doc: &Doc, token: TokenId) -> Option<(u32, u32)> {
        let ast = self.ast;
        let (first, last) = (doc.comments.first()?, doc.comments.last()?);
        let all = ast.comments_before(token);
        for pair in all.windows(2) {
            let is_part = pair[0].offset >= first.offset && pair[0].offset <= last.offset;
            if is_part && ast.line(pair[1].offset) > ast.line(pair[0].end) + 1 {
                return Some(self.lines(first.offset, pair[0].end));
            }
        }
        Some(self.lines(first.offset, last.end))
    }

    pub(super) fn library_documentation(&self) -> Edits {
        let ast = self.ast;
        let Node::CompilationUnit(unit) = ast.node(ast.root) else {
            return None;
        };
        if self.language_version < UNNAMED_LIBRARIES {
            return None;
        }
        let directive = directives(ast).next();
        let first = directive.or_else(|| ast.list(unit.declarations).first().copied())?;
        let (doc, token) = comments::attached(ast, first)?;
        let (mut start, mut end) = self.first_block(&doc, token)?;
        let metadata = directive.map_or(&[][..], |node| ast.list(ast.metadata(node)));
        if let [first, .., last] | [first @ last] = metadata {
            let (first, last) = self.lines(ast.offset(*first), ast.end_offset(*last));
            start = start.min(first);
            end = end.max(last);
        }
        let eol = self.eol();
        let mut at = 0;
        let mut prefix = String::new();
        let mut token = ast.first_token;
        if ast.kind(token) == TokenKind::ScriptTag {
            let script = ast.lexeme(token).trim_end();
            at = self.token_start(token) + position(script.len());
            eol.clone_into(&mut prefix);
            token = ast.next(token);
        }
        let headers = ast.comments_before(token);
        let header = headers.iter().rfind(|comment| comment.end <= start);
        if let Some(header) = header {
            at = header.end;
            prefix = eol.repeat(2);
        }
        let between = &ast.source[at as usize..start as usize];
        let blank = between.len() - between.trim_start().len();
        if blank == between.len() {
            let has_gap = header.is_some() || !metadata.is_empty();
            let gap = eol.repeat(if has_gap { 2 } else { 1 });
            return Some(vec![Edit::insert(end, format!("library;{gap}"))]);
        }
        let content = &ast.source[start as usize..end as usize];
        let moved = format!("{prefix}{content}library;{eol}{eol}");
        Some(vec![
            Edit::replace(at, at + position(blank), moved),
            Edit::delete(start, end),
        ])
    }

    pub(super) fn slashes(&self, finding: &Finding) -> Edits {
        let source = &self.ast.source;
        let text = &source[finding.start as usize..finding.end as usize];
        let rest = &source[finding.end as usize..];
        let is_alone = rest.lines().next().unwrap_or_default().trim().is_empty();
        let eol = match text.find('\n') {
            Some(at) if text[..at].ends_with('\r') => "\r\n",
            Some(_) => "\n",
            None => self.eol(),
        };
        let blank = self.blank_before(finding.start) as usize;
        let prefix = &source[blank..finding.start as usize];
        let is_split = text.contains('\n') && blank != self.line_start(finding.start) as usize;
        let new = slash_lines(text, prefix, eol).filter(|_| is_alone && !is_split)?;
        Some(vec![Edit::replace(finding.start, finding.end, new)])
    }
}
