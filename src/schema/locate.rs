use std::collections::HashMap;

use jsonc_parser::ast;
use jsonc_parser::common::Ranged as _;
use saphyr_parser::{Event, Parser};

use super::Syntax;

fn unescape(segment: &str) -> String {
    segment.replace("~1", "/").replace("~0", "~")
}

fn joined(pointer: &str, key: &str) -> String {
    format!("{pointer}/{}", key.replace('~', "~0").replace('/', "~1"))
}

type Places = HashMap<(usize, String), usize>;

fn json_places(
    value: &ast::Value<'_>,
    pointer: &str,
    line: &dyn Fn(usize) -> usize,
    out: &mut Places,
) {
    match value {
        ast::Value::Object(object) => {
            for member in &object.properties {
                let pointer = joined(pointer, member.name.as_str());
                json_places(&member.value, &pointer, line, out);
                _ = out.insert((0, pointer), line(member.start()));
            }
        }
        ast::Value::Array(array) => {
            for (index, item) in array.elements.iter().enumerate() {
                let pointer = format!("{pointer}/{index}");
                json_places(item, &pointer, line, out);
                _ = out.insert((0, pointer), line(item.start()));
            }
        }
        _ => {}
    }
}

enum Open {
    Map(String, Option<String>),
    List(String, usize),
}

fn yaml_places(text: &str) -> Places {
    let mut out = Places::new();
    let mut open: Vec<Open> = Vec::new();
    let mut next_document = 0;
    for event in Parser::new_from_str(text) {
        let Ok((event, span)) = event else {
            break;
        };
        match &event {
            Event::DocumentStart(_) => {
                next_document += 1;
                open.clear();
                continue;
            }
            Event::SequenceEnd | Event::MappingEnd => {
                drop(open.pop());
                continue;
            }
            Event::Scalar(..)
            | Event::Alias(_)
            | Event::SequenceStart(..)
            | Event::MappingStart(..) => {}
            _ => continue,
        }
        let mut is_new = true;
        let pointer = match open.last_mut() {
            None => String::new(),
            Some(Open::List(pointer, index)) => {
                *index += 1;
                format!("{pointer}/{}", *index - 1)
            }
            Some(Open::Map(pointer, key @ None)) => {
                let name = match &event {
                    Event::Scalar(name, ..) => name.to_string(),
                    _ => String::new(),
                };
                let whole = joined(pointer, &name);
                *key = Some(name);
                whole
            }
            Some(Open::Map(pointer, key)) => {
                is_new = false;
                joined(pointer, &key.take().unwrap_or_default())
            }
        };
        if is_new {
            let place = (next_document - 1, pointer.clone());
            _ = out.entry(place).or_insert_with(|| span.start.line());
        }
        match event {
            Event::SequenceStart(..) => open.push(Open::List(pointer, 0)),
            Event::MappingStart(..) => open.push(Open::Map(pointer, None)),
            _ => {}
        }
    }
    out
}

#[derive(Clone, Copy)]
enum Node<'a> {
    Item(&'a toml_edit::Item),
    Table(&'a toml_edit::Table),
    Value(&'a toml_edit::Value),
}

fn entry<'a>(table: &'a dyn toml_edit::TableLike, key: &str) -> Option<(Option<usize>, Node<'a>)> {
    let (name, item) = table.get_key_value(key)?;
    Some((name.span().map(|span| span.start), Node::Item(item)))
}

fn step<'a>(node: Node<'a>, key: &str) -> Option<(Option<usize>, Node<'a>)> {
    let index = key.parse::<usize>().ok();
    match node {
        Node::Item(toml_edit::Item::ArrayOfTables(tables)) => {
            let table = tables.get(index?)?;
            Some((table.span().map(|span| span.start), Node::Table(table)))
        }
        Node::Item(toml_edit::Item::Value(value)) | Node::Value(value) => match value {
            toml_edit::Value::Array(array) => {
                let value = array.get(index?)?;
                Some((value.span().map(|span| span.start), Node::Value(value)))
            }
            toml_edit::Value::InlineTable(table) => entry(table, key),
            _ => None,
        },
        Node::Item(item) => entry(item.as_table_like()?, key),
        Node::Table(table) => entry(table, key),
    }
}

fn toml_offset(text: &str, pointer: &str) -> usize {
    let Ok(document) = toml_edit::Document::parse(text) else {
        return 0;
    };
    let mut node = Node::Item(document.as_item());
    let mut found = 0;
    for segment in pointer.split('/').skip(1) {
        let Some((start, next)) = step(node, &unescape(segment)) else {
            break;
        };
        found = start.unwrap_or(found);
        node = next;
    }
    found
}

pub(crate) struct Lines<'t> {
    toml: Option<&'t str>,
    places: Places,
}

impl<'t> Lines<'t> {
    pub(crate) fn new(text: &'t str, syntax: Syntax) -> Self {
        let mut places = Places::new();
        match syntax {
            Syntax::Json | Syntax::Json5 => {
                let ends: Vec<usize> = text.match_indices('\n').map(|(at, _)| at).collect();
                let line = |at: usize| ends.partition_point(|end| *end < at) + 1;
                let read = jsonc_parser::parse_to_ast(
                    text,
                    &jsonc_parser::CollectOptions::default(),
                    &jsonc_parser::ParseOptions::default(),
                );
                if let Some(value) = read.ok().and_then(|read| read.value) {
                    json_places(&value, "", &line, &mut places);
                }
            }
            Syntax::Yaml => places = yaml_places(text),
            Syntax::Toml => {}
        }
        Self {
            toml: (syntax == Syntax::Toml).then_some(text),
            places,
        }
    }

    pub(crate) fn line(&self, pointer: &str, document: usize) -> usize {
        if let Some(text) = self.toml {
            let before = text.get(..toml_offset(text, pointer));
            return before.map_or(1, |before| before.matches('\n').count() + 1);
        }
        let mut place = (document, pointer.to_owned());
        loop {
            if let Some(line) = self.places.get(&place) {
                return *line;
            }
            let Some(at) = place.1.rfind('/') else {
                return 1;
            };
            place.1.truncate(at);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Lines, Syntax};

    fn line(text: &str, pointer: &str, syntax: Syntax, document: usize) -> usize {
        Lines::new(text, syntax).line(pointer, document)
    }

    #[test]
    fn finds_nested_keys() {
        let json = "{\n  \"name\": \"x\",\n  \"db\": {\n    \"port\": 0\n  }\n}\n";
        assert_eq!(line(json, "/db/port", Syntax::Json, 0), 4, "json");
        let yaml = "name: x\nservices:\n  - name: web\n    port: 0\n";
        assert_eq!(line(yaml, "/services/0/port", Syntax::Yaml, 0), 4, "yaml");
        let toml = "name = 'x'\n[db]\nport = 0\n";
        assert_eq!(line(toml, "/db/port", Syntax::Toml, 0), 3, "toml");
        let dotted = "[a]\nx = 1\n[audit.web]\nruns = 'x'\n[[hooks.pre-commit.commands]]\nrun = 'make'\nglob = 3\n";
        assert_eq!(
            line(dotted, "/audit/web/runs", Syntax::Toml, 0),
            4,
            "dotted header"
        );
        assert_eq!(
            line(dotted, "/hooks/pre-commit/commands/0/glob", Syntax::Toml, 0),
            7,
            "array of tables"
        );
        assert_eq!(line(json, "", Syntax::Json, 0), 1, "root");
        let tables = "[[hooks.pre-commit.commands]]\nrun = 'a'\nglob = '*.ts'\n[[hooks.pre-commit.commands]]\nrun = 'b'\nglob = 3\n";
        assert_eq!(
            line(tables, "/hooks/pre-commit/commands/1/glob", Syntax::Toml, 0),
            6,
            "second table of an array"
        );
        assert_eq!(
            line(tables, "/hooks/pre-commit/commands/1", Syntax::Toml, 0),
            4,
            "header of the second table"
        );
        let suffix = "[audit]\n[tasks.web]\nrun = 'x'\n[audit.web]\nbad = 1\n";
        assert_eq!(
            line(suffix, "/audit/web", Syntax::Toml, 0),
            4,
            "full dotted header"
        );
        let keys = "[tasks]\nbuild.run = 3\n[loc]\ncolumns = { width = 1 }\nlist = [1, 'x']\n";
        assert_eq!(
            line(keys, "/tasks/build/run", Syntax::Toml, 0),
            2,
            "dotted key"
        );
        assert_eq!(
            line(keys, "/loc/columns/width", Syntax::Toml, 0),
            4,
            "inline table"
        );
        assert_eq!(line(keys, "/loc/list/1", Syntax::Toml, 0), 5, "array value");
        assert_eq!(
            line(keys, "/loc/missing", Syntax::Toml, 0),
            3,
            "missing key"
        );
    }
}
