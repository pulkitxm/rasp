use std::borrow::Cow;
use std::ops::Range;
use std::path::Path;

use rustc_hash::{FxHashMap, FxHashSet};

use super::environment::Environment;
use super::gems::GemVersion;
use super::path::{expand, join};
use crate::ast::{Child, Node};
use crate::kind::Kind;

const RUBOCOP_VERSION: &str = "1.93.0";
const RUBY: u16 = 40;
const WRITES: [&str; 11] = [
    "<<",
    "[]=",
    "concat",
    "replace",
    "insert",
    "prepend",
    "clear",
    "store",
    "delete",
    "update",
    "force_encoding",
];

pub(super) struct Scope<'a> {
    pub(super) environment: &'a Environment,
    pub(super) cwd: &'a str,
}

pub(super) struct Rendered<'a> {
    pub(super) text: Cow<'a, str>,
    pub(super) sure: String,
    pub(super) unknown: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
enum Data {
    Nil,
    Bool(bool),
    Int(i64),
    Float(f64),
    Text(String),
    Version(String),
    Environment,
    Gems,
    Gem(String),
}

impl Data {
    const fn is_truthy(&self) -> bool {
        !matches!(self, Self::Nil | Self::Bool(false))
    }

    fn print(&self) -> Option<String> {
        Some(match self {
            Self::Nil => String::new(),
            Self::Bool(value) => value.to_string(),
            Self::Int(value) => value.to_string(),
            Self::Float(value) => super::value::float_text(*value),
            Self::Text(text) | Self::Version(text) => text.clone(),
            Self::Environment | Self::Gems | Self::Gem(_) => return None,
        })
    }

    const fn number(&self) -> Option<f64> {
        match self {
            Self::Int(value) => Some(*value as f64),
            Self::Float(value) => Some(*value),
            _ => None,
        }
    }

    fn compare(&self, other: &Self) -> Option<std::cmp::Ordering> {
        match (self, other) {
            (Self::Text(one), Self::Text(two)) => Some(one.cmp(two)),
            (Self::Version(one), Self::Version(two) | Self::Text(two))
            | (Self::Text(one), Self::Version(two)) => {
                Some(GemVersion::parse(one)?.cmp(&GemVersion::parse(two)?))
            }
            _ => self.number()?.partial_cmp(&other.number()?),
        }
    }
}

fn leading_number(text: &str, float: bool) -> f64 {
    let text = text.trim_start();
    let mut end = 0;
    let mut dots = 0;
    for (at, c) in text.char_indices() {
        let is_sign = at == 0 && matches!(c, '-' | '+');
        let is_dot = c == '.'
            && float
            && dots == 0
            && text[at + 1..].starts_with(|next: char| next.is_ascii_digit());
        if !(c.is_ascii_digit() || is_sign || is_dot) {
            break;
        }
        dots += usize::from(is_dot);
        end = at + c.len_utf8();
    }
    text[..end].parse().unwrap_or(0.0)
}

enum Part<'a> {
    Text(&'a str),
    Code(&'a str),
    Print(&'a str),
}

fn split(text: &str) -> Vec<Part<'_>> {
    let mut parts = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find("<%") {
        parts.push(Part::Text(&rest[..at]));
        let tag = &rest[at + 2..];
        if let Some(after) = tag.strip_prefix('%') {
            parts.push(Part::Text("<%"));
            rest = after;
            continue;
        }
        let end = tag.find("%>").unwrap_or(tag.len());
        let code = &tag[..end];
        if let Some(printed) = code.strip_prefix('=') {
            parts.push(Part::Print(printed));
        } else if !code.starts_with('#') {
            parts.push(Part::Code(code));
        }
        rest = tag.get(end + 2..).unwrap_or_default();
    }
    parts.push(Part::Text(rest));
    parts
}

struct Run<'a> {
    scope: &'a Scope<'a>,
    parts: &'a [Part<'a>],
    locals: FxHashMap<String, Data>,
    changed_variables: FxHashSet<String>,
    changes_environment: bool,
    out: String,
    gaps: Vec<usize>,
    branches: Vec<Range<usize>>,
    unknown: Vec<String>,
}

impl Run<'_> {
    fn forget_assigned(&mut self, node: Node<'_>) {
        let changed = if node.is_any(&[Kind::Send, Kind::Csend]) {
            let receiver = node.node(0).filter(|receiver| receiver.is(Kind::Lvar));
            receiver.filter(|_| node.sym(1).is_some_and(is_write))
        } else {
            Some(node).filter(|node| node.is(Kind::Lvasgn))
        };
        if let Some(name) = changed.and_then(|node| node.sym(0)) {
            self.locals.remove(name);
        }
        self.forget_variables(node);
        for child in node.child_nodes() {
            self.forget_assigned(child);
        }
    }

    fn forget_variables(&mut self, node: Node<'_>) {
        let call = if node.is_any(&[Kind::OrAsgn, Kind::AndAsgn, Kind::OpAsgn]) {
            node.node(0)
        } else {
            Some(node).filter(|node| node.sym(1).is_some_and(is_write))
        };
        let call = call.filter(|call| {
            let receiver = call.node(0);
            receiver.is_some_and(|receiver| ["ENV", "::ENV"].contains(&receiver.source()))
        });
        let Some(call) = call else {
            return;
        };
        let takes_a_name = !["update", "merge!", "replace"].contains(&call.sym(1).unwrap_or(""));
        let name = call.node(2).filter(|_| takes_a_name);
        if let Some(Data::Text(name)) = name.and_then(|name| self.value(name)) {
            self.changed_variables.insert(name);
        } else {
            self.changes_environment = true;
        }
    }

    fn name_unknown(&mut self, node: Node<'_>) {
        if node.is(Kind::Begin)
            && node.child_count() == 1
            && let Some(inner) = node.node(0)
        {
            self.name_unknown(inner);
            return;
        }
        let code = node.source();
        let code = code.split("_rasp_").next().unwrap_or(code);
        let code = code.split_whitespace().collect::<Vec<_>>().join(" ");
        if !self.unknown.contains(&code) {
            self.unknown.push(code);
        }
    }

    fn statement(&mut self, node: Node<'_>) {
        if node.is_any(&[Kind::Begin, Kind::Kwbegin]) {
            for child in node.child_nodes() {
                self.statement(child);
            }
            return;
        }
        if node.is(Kind::If) {
            let Some(condition) = node.node(0) else {
                return;
            };
            let truth = self.value(condition).map(|value| value.is_truthy());
            if truth.is_none() {
                self.name_unknown(condition);
            }
            let taken = if truth == Some(true) { 1 } else { 2 };
            let start = self.out.len();
            if let Some(branch) = node.node(taken) {
                self.statement(branch);
            }
            if truth.is_none() {
                self.branches.push(start..self.out.len());
                self.forget_assigned(node);
            }
            return;
        }
        if node.is(Kind::Lvasgn)
            && let (Some(name), Some(value)) = (node.sym(0), node.node(1))
        {
            match self.value(value) {
                Some(data) => {
                    self.locals.insert(name.to_owned(), data);
                }
                None => self.forget_assigned(node),
            }
            return;
        }
        if node.is(Kind::Send) && node.node(0).is_none() {
            if node.sym(1) == Some("_rasp_text")
                && let Some(Child::Int(index)) = node.node(2).map(|at| at.child(0))
                && let Some(Part::Text(text)) = index
                    .parse::<usize>()
                    .ok()
                    .and_then(|at| self.parts.get(at))
            {
                self.out.push_str(text);
                return;
            }
            if node.sym(1) == Some("_rasp_print") {
                let printed = node.node(2);
                match printed.and_then(|node| self.value(node)?.print()) {
                    Some(text) => self.out.push_str(&text),
                    None => {
                        self.gaps.push(self.out.len());
                        self.name_unknown(printed.unwrap_or(node));
                        self.forget_assigned(node);
                    }
                }
                return;
            }
        }
        self.forget_assigned(node);
        if node.source().contains("_rasp_") {
            self.gaps.push(self.out.len());
            self.name_unknown(node);
        }
    }

    fn value(&self, node: Node<'_>) -> Option<Data> {
        Some(match node.kind() {
            Kind::Nil => Data::Nil,
            Kind::True => Data::Bool(true),
            Kind::False => Data::Bool(false),
            Kind::Int => Data::Int(node.source().replace('_', "").parse().ok()?),
            Kind::Float => Data::Float(node.source().replace('_', "").parse().ok()?),
            Kind::Str => Data::Text(node.child(0).str()?.to_owned()),
            Kind::Dstr => {
                let mut text = String::new();
                for part in node.child_nodes() {
                    text.push_str(&self.value(part)?.print()?);
                }
                Data::Text(text)
            }
            Kind::Begin if node.child_count() == 1 => self.value(node.node(0)?)?,
            Kind::Lvar => self.locals.get(node.sym(0)?)?.clone(),
            Kind::And => {
                let first = self.value(node.node(0)?)?;
                if first.is_truthy() {
                    self.value(node.node(1)?)?
                } else {
                    first
                }
            }
            Kind::Or => {
                let first = self.value(node.node(0)?)?;
                if first.is_truthy() {
                    first
                } else {
                    self.value(node.node(1)?)?
                }
            }
            Kind::If => {
                let taken = if self.value(node.node(0)?)?.is_truthy() {
                    1
                } else {
                    2
                };
                match node.node(taken) {
                    Some(branch) => self.value(branch)?,
                    None => Data::Nil,
                }
            }
            Kind::Const => match node.source() {
                "RUBY_VERSION" | "::RUBY_VERSION" => Data::Text(self.ruby()),
                "RuboCop::Version::STRING" => Data::Text(RUBOCOP_VERSION.to_owned()),
                "ENV" | "::ENV" => Data::Environment,
                _ => return None,
            },
            Kind::Send | Kind::Csend => self.call(node)?,
            _ => return None,
        })
    }

    fn ruby(&self) -> String {
        self.scope.environment.ruby_version(self.scope.cwd)
    }

    fn arguments(&self, node: Node<'_>) -> Option<Vec<Data>> {
        node.children()
            .skip(2)
            .map(|child| self.value(child.node()?))
            .collect()
    }

    fn call(&self, node: Node<'_>) -> Option<Data> {
        let method = node.sym(1)?;
        let Some(receiver) = node.node(0) else {
            return (method == "__dir__").then_some(Data::Nil);
        };
        let arguments = self.arguments(node)?;
        if receiver.is(Kind::Const)
            && let Some(data) = self.call_on_constant(receiver.source(), method, &arguments)
        {
            return data;
        }
        let receiver = self.value(receiver)?;
        match (&receiver, method, arguments.as_slice()) {
            (_, "!", []) => Some(Data::Bool(!receiver.is_truthy())),
            (_, "nil?", []) => Some(Data::Bool(receiver == Data::Nil)),
            (_, "to_s", []) => Some(Data::Text(receiver.print()?)),
            (_, "==", [other]) => Some(Data::Bool(self.is_equal(&receiver, other))),
            (_, "!=", [other]) => Some(Data::Bool(!self.is_equal(&receiver, other))),
            (_, "<" | "<=" | ">" | ">=", [other]) => {
                let order = receiver.compare(other)?;
                Some(Data::Bool(match method {
                    "<" => order.is_lt(),
                    "<=" => order.is_le(),
                    ">" => order.is_gt(),
                    _ => order.is_ge(),
                }))
            }
            (Data::Nil, "to_f", []) => Some(Data::Float(0.0)),
            (Data::Nil, "to_i", []) => Some(Data::Int(0)),
            (Data::Text(text), "to_f", []) => Some(Data::Float(leading_number(text, true))),
            (Data::Text(text), "to_i", []) => Some(Data::Int(leading_number(text, false) as i64)),
            (Data::Text(text), "empty?", []) => Some(Data::Bool(text.is_empty())),
            (Data::Text(text), "strip" | "chomp", []) => Some(Data::Text(text.trim().to_owned())),
            (Data::Text(text), "start_with?", [Data::Text(other)]) => {
                Some(Data::Bool(text.starts_with(other.as_str())))
            }
            (Data::Text(text), "end_with?", [Data::Text(other)]) => {
                Some(Data::Bool(text.ends_with(other.as_str())))
            }
            (Data::Text(text), "include?", [Data::Text(other)]) => {
                Some(Data::Bool(text.contains(other.as_str())))
            }
            (Data::Text(text), "+", [Data::Text(other)]) => {
                Some(Data::Text(format!("{text}{other}")))
            }
            (Data::Environment, "[]", [Data::Text(name)]) => self.variable(name),
            (Data::Environment, "fetch", [Data::Text(name)]) => {
                self.variable(name).filter(|value| *value != Data::Nil)
            }
            (Data::Environment, "fetch", [Data::Text(name), default]) => {
                Some(match self.variable(name)? {
                    Data::Nil => default.clone(),
                    found => found,
                })
            }
            (Data::Environment, "key?" | "has_key?" | "include?", [Data::Text(name)]) => {
                Some(Data::Bool(self.variable(name)? != Data::Nil))
            }
            (Data::Gems, "fetch" | "[]", [Data::Text(name)]) if name == "rubocop" => {
                Some(Data::Gem(RUBOCOP_VERSION.to_owned()))
            }
            (Data::Gem(version), "version", []) => Some(Data::Version(version.clone())),
            _ => None,
        }
    }

    fn call_on_constant(
        &self,
        constant: &str,
        method: &str,
        arguments: &[Data],
    ) -> Option<Option<Data>> {
        let path = |name: &str| expand(name, self.scope.cwd);
        let data = match (constant.trim_start_matches("::"), method, arguments) {
            ("File", "exist?", [Data::Text(name)]) => Data::Bool(Path::new(&path(name)).exists()),
            ("File", "file?", [Data::Text(name)]) => Data::Bool(Path::new(&path(name)).is_file()),
            ("File" | "Dir", "directory?", [Data::Text(name)])
            | ("Dir", "exist?", [Data::Text(name)]) => Data::Bool(Path::new(&path(name)).is_dir()),
            ("File", "expand_path", [Data::Text(name)]) => Data::Text(path(name)),
            ("File", "expand_path", [Data::Text(name), Data::Text(base)]) => {
                Data::Text(expand(name, &path(base)))
            }
            ("File", "join", names) => {
                let mut names = names.iter().map(|name| match name {
                    Data::Text(name) => Some(name.clone()),
                    _ => None,
                });
                let first = names.next()??;
                let joined = names.try_fold(first, |all, name| Some(join(&all, &name?)));
                return Some(joined.map(Data::Text));
            }
            ("File", "read", [Data::Text(name)]) => {
                return Some(rasp_write::own_utf8(Path::new(&path(name))).map(Data::Text));
            }
            ("Dir", "pwd" | "getwd", []) => Data::Text(self.scope.cwd.to_owned()),
            ("RuboCop::Version", "document_version", []) => Data::Text(
                RUBOCOP_VERSION
                    .rsplit_once('.')
                    .map_or(RUBOCOP_VERSION, |(minor, _)| minor)
                    .to_owned(),
            ),
            ("RuboCop::Version", "version", []) => Data::Text(RUBOCOP_VERSION.to_owned()),
            ("Gem", "loaded_specs", []) => Data::Gems,
            ("Gem", "ruby_version", []) => Data::Version(self.ruby()),
            ("Gem::Version", "new" | "create", [Data::Text(text) | Data::Version(text)]) => {
                Data::Version(text.clone())
            }
            _ => return None,
        };
        Some(Some(data))
    }

    fn variable(&self, name: &str) -> Option<Data> {
        if self.changes_environment || self.changed_variables.contains(name) {
            return None;
        }
        let value = self.scope.environment.get(name);
        Some(value.map_or(Data::Nil, |value| Data::Text(value.to_owned())))
    }

    fn is_equal(&self, one: &Data, two: &Data) -> bool {
        match (one, two) {
            (Data::Version(_), Data::Version(_) | Data::Text(_)) => {
                one.compare(two).is_some_and(std::cmp::Ordering::is_eq)
            }
            (Data::Int(_) | Data::Float(_), Data::Int(_) | Data::Float(_)) => {
                one.number() == two.number()
            }
            _ => one == two,
        }
    }
}

fn is_write(method: &str) -> bool {
    let is_named_so = method.ends_with('!') || method.ends_with("_if");
    method != "!" && (is_named_so || WRITES.contains(&method))
}

fn sure_lines(text: &str, gaps: &[usize], branches: &[Range<usize>]) -> String {
    let mut sure = String::new();
    let mut dropped: Option<(usize, bool)> = None;
    let mut start = 0;
    for line in text.split_inclusive('\n') {
        let length = line.len();
        let line = line.trim_end_matches(['\r', '\n']);
        let end = start + line.len();
        let comment = line
            .find(" #")
            .or_else(|| line.starts_with('#').then_some(0));
        let code = start + comment.unwrap_or(line.len());
        let has_gap = gaps.iter().any(|gap| (start..=code).contains(gap));
        let is_in_branch = branches.iter().any(|branch| {
            if branch.is_empty() {
                (start..=end).contains(&branch.start)
            } else {
                branch.start < end && start < branch.end
            }
        });
        let item = line.trim_start();
        let indent = line.len() - item.len();
        let is_item = item.starts_with("- ");
        let is_text = !item.is_empty() && !item.starts_with('#');
        let is_orphan = dropped.is_some_and(|(parent, parent_is_item)| {
            indent > parent || indent == parent && is_item && !parent_is_item
        });
        if has_gap || is_in_branch {
            if is_text && !is_orphan {
                dropped = Some((indent, is_item));
            }
        } else if !is_orphan || !is_text {
            sure.push_str(line);
            if is_text {
                dropped = None;
            }
        }
        sure.push('\n');
        start += length;
    }
    sure
}

pub(super) fn render<'a>(text: &'a str, scope: &Scope<'_>) -> Rendered<'a> {
    if !text.contains("<%") {
        return Rendered {
            text: Cow::Borrowed(text),
            sure: String::new(),
            unknown: Vec::new(),
        };
    }
    let parts = split(text);
    let mut program = String::new();
    for (index, part) in parts.iter().enumerate() {
        match part {
            Part::Text(_) => program.push_str(&format!("_rasp_text({index})\n")),
            Part::Code(code) => program.push_str(&format!("{code}\n")),
            Part::Print(code) => program.push_str(&format!("_rasp_print(({code}))\n")),
        }
    }
    let source = crate::source::Source::new("(erb)", program);
    let parsed = crate::parse::parse(&source, RUBY);
    if !parsed.is_valid() {
        let texts = parts.iter().filter_map(|part| match part {
            Part::Text(text) => Some(*text),
            _ => None,
        });
        return Rendered {
            sure: String::new(),
            text: Cow::Owned(texts.collect()),
            unknown: vec!["code with a syntax error".to_owned()],
        };
    }
    let mut run = Run {
        scope,
        parts: &parts,
        locals: FxHashMap::default(),
        changed_variables: FxHashSet::default(),
        changes_environment: false,
        out: String::new(),
        gaps: Vec::new(),
        branches: Vec::new(),
        unknown: Vec::new(),
    };
    if let Some(root) = parsed.tree.root() {
        run.statement(root);
    }
    Rendered {
        sure: sure_lines(&run.out, &run.gaps, &run.branches),
        text: Cow::Owned(run.out),
        unknown: run.unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::{Environment, Scope, render};

    fn rendered(text: &str) -> (String, Vec<String>) {
        let environment = Environment {
            vars: [("CI", "true"), ("RUBY_VERSION", "3.4.1")]
                .map(|(name, value)| (name.to_owned(), value.to_owned()))
                .into_iter()
                .collect(),
        };
        let cwd = env!("CARGO_MANIFEST_DIR").replace('\\', "/");
        let scope = Scope {
            environment: &environment,
            cwd: &cwd,
        };
        let rendered = render(text, &scope);
        (rendered.text.into_owned(), rendered.unknown)
    }

    #[track_caller]
    fn assert_known(text: &str, expected: &str) {
        assert_eq!(rendered(text), (expected.to_owned(), Vec::new()), "{text}");
    }

    #[test]
    fn harmless_expressions_are_evaluated() {
        assert_known("a: <%= false %>\n", "a: false\n");
        assert_known("a: <%= RUBY_VERSION >= \"2.0\" %>\n", "a: true\n");
        assert_known("a: <%= ENV['RUBY_VERSION'].to_f >= 3.4 %>\n", "a: true\n");
        assert_known("a: <%= ENV[\"NO_SUCH\"] || 'none' %>\n", "a: none\n");
        assert_known("a: <%= ENV.fetch('CI', nil) ? 1 : 2 %>\n", "a: 1\n");
        assert_known("a: <%= File.exist?('Cargo.toml') %>\n", "a: true\n");
        assert_known("a: <%= File.exist?(\"no/such\") %>\n", "a: false\n");
        assert_known(
            "a: <%= RUBY_VERSION.to_f > 1 %><%# note %> <%% b\n",
            "a: true <% b\n",
        );
    }

    #[test]
    fn conditions_choose_their_branch() {
        let text = "<%\n  version = Gem.loaded_specs.fetch(\"rubocop\").version\n%>\n\
                    <% if version >= \"1.91.0\" %>\nA:\n<% else %>\nB:\n<% end %>\nC: 1\n";
        assert_known(text, "\n\nA:\n\nC: 1\n");
        assert_known(
            "<% unless File.exist?('Cargo.toml') %>x<% end %><% if false %>y<% elsif true %>z<% end %>",
            "z",
        );
    }

    #[test]
    fn unknown_code_is_named_and_left_out() {
        let (text, unknown) =
            rendered("a: <%= `git  ls-files` %>\nb: 1\n<% if foo? %>c: 1\n<% end %>d: 2\n");
        assert_eq!(text, "a: \nb: 1\nd: 2\n");
        assert_eq!(unknown, ["`git ls-files`", "foo?"]);
    }

    #[test]
    fn code_that_prints_nothing_needs_no_answer() {
        assert_known(
            "# <% File.write('a', 'b') %>\na: <% require 'c' %>1\n",
            "# \na: 1\n",
        );
        let (text, unknown) = rendered("a: 1\n<% %w[b c].each do |name| %>x: 1\n<% end %>");
        assert_eq!(text, "a: 1\n");
        assert_eq!(unknown, ["%w[b c].each do |name|"]);
    }

    #[test]
    fn broken_code_keeps_the_text() {
        let (text, unknown) = rendered("a: 1\n<% if %>b: 2\n");
        assert_eq!(text, "a: 1\nb: 2\n");
        assert_eq!(unknown.len(), 1);
    }
}
