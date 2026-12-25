use std::collections::BTreeSet;
use std::path::Path;

#[derive(Clone)]
pub(super) struct Import {
    pub(super) line: usize,
    pub(super) name: String,
}

#[derive(Default)]
pub(super) struct Source {
    pub(super) imports: Vec<Import>,
    package: String,
    names: BTreeSet<String>,
}

#[derive(PartialEq, Eq)]
enum Token<'text> {
    Word(&'text str),
    Text(&'text str),
    Sign(char),
}

fn tokens(text: &str) -> Vec<(usize, Token<'_>)> {
    let mut tokens = Vec::new();
    let mut line = 1;
    let mut rest = text;
    while let Some(first) = rest.chars().next() {
        let after = rest.get(first.len_utf8()..).unwrap_or("");
        let (length, token) = if rest.starts_with("//") {
            (rest.find('\n').unwrap_or(rest.len()), None)
        } else if rest.starts_with("/*") {
            let end = rest.get(2..).and_then(|rest| rest.find("*/"));
            (end.map_or(rest.len(), |end| end + 4), None)
        } else if matches!(first, '"' | '\'') {
            let mut escaped = false;
            let end = after.find(|c| {
                let ends = !escaped && (c == first || c == '\n');
                escaped = !escaped && c == '\\';
                ends
            });
            let end = end.unwrap_or(after.len());
            let closing = usize::from(after.get(end..).is_some_and(|rest| rest.starts_with(first)));
            (
                1 + end + closing,
                Some(Token::Text(after.get(..end).unwrap_or(""))),
            )
        } else if first.is_alphanumeric() || matches!(first, '_' | '.') {
            let end = rest
                .find(|c: char| !(c.is_alphanumeric() || matches!(c, '_' | '.')))
                .unwrap_or(rest.len());
            (end, Some(Token::Word(rest.get(..end).unwrap_or(""))))
        } else if first.is_whitespace() || first == '\u{feff}' {
            (first.len_utf8(), None)
        } else {
            (first.len_utf8(), Some(Token::Sign(first)))
        };
        tokens.extend(token.map(|token| (line, token)));
        let (skipped, next) = rest.split_at_checked(length).unwrap_or((rest, ""));
        line += skipped.matches('\n').count();
        rest = next;
    }
    tokens
}

enum Block {
    Enum,
    Extend,
    Other,
}

pub(super) fn read(text: &str) -> Source {
    let mut source = Source::default();
    let mut names = Vec::new();
    let mut blocks: Vec<Block> = Vec::new();
    let mut statement: Vec<Token<'_>> = Vec::new();
    let mut started = 1;
    for (line, token) in tokens(text) {
        let Token::Sign(sign @ ('{' | '}' | ';')) = token else {
            if statement.is_empty() {
                started = line;
            }
            statement.push(token);
            continue;
        };
        let words = match statement.as_slice() {
            [Token::Word("export" | "local"), rest @ ..]
                if matches!(rest, [Token::Word("message" | "enum"), ..]) =>
            {
                rest
            }
            words => words,
        };
        let mut opened = Block::Other;
        match (blocks.last(), words) {
            (None, [Token::Word("import"), rest @ ..]) => {
                let parts = rest.iter().filter_map(|part| match part {
                    Token::Text(text) => Some(*text),
                    _ => None,
                });
                if matches!(rest.last(), Some(Token::Text(_))) {
                    source.imports.push(Import {
                        line: started,
                        name: parts.collect(),
                    });
                }
            }
            (None, [Token::Word("package"), Token::Word(name)]) => {
                (*name).clone_into(&mut source.package);
            }
            (None, [Token::Word("enum"), Token::Word(name), ..]) if sign == '{' => {
                names.push((*name).to_owned());
                opened = Block::Enum;
            }
            (None, [Token::Word("message" | "service"), Token::Word(name), ..]) if sign == '{' => {
                names.push((*name).to_owned());
            }
            (_, [Token::Word("extend"), ..]) if sign == '{' => opened = Block::Extend,
            (Some(Block::Enum), [Token::Word(name), Token::Sign('='), ..]) => {
                names.push((*name).to_owned());
            }
            (Some(Block::Extend), tokens) if blocks.len() == 1 => {
                let at = tokens.iter().position(|token| *token == Token::Sign('='));
                let before = at.and_then(|at| tokens.get(..at));
                if let Some(Token::Word(name)) = before.and_then(<[_]>::last) {
                    names.push((*name).to_owned());
                }
            }
            _ => {}
        }
        match sign {
            '{' => blocks.push(opened),
            '}' => drop(blocks.pop()),
            _ => {}
        }
        statement.clear();
    }
    let package = &source.package;
    source.names = names
        .into_iter()
        .map(|name| format!("{package}.{name}"))
        .collect();
    source
}

impl Source {
    pub(super) fn package(&self) -> Option<&str> {
        Some(self.package.as_str()).filter(|package| !package.is_empty())
    }

    pub(super) fn imports_itself_as(&self, import: &str) -> bool {
        self.imports.iter().any(|own| own.name == import)
    }

    pub(super) fn names(&self) -> impl Iterator<Item = &String> {
        self.names.iter()
    }
}

pub(super) fn stays_inside(import: &str) -> bool {
    let parts: Option<Vec<&str>> = Path::new(import)
        .components()
        .map(|part| match part {
            std::path::Component::Normal(part) => part.to_str(),
            _ => None,
        })
        .collect();
    parts.is_some_and(|parts| !parts.is_empty() && parts.join("/") == import)
}

#[cfg(test)]
mod tests {
    use super::{read, stays_inside};

    #[test]
    fn a_source_names_its_imports_and_what_it_declares() {
        let source = read(concat!(
            "\u{feff}syntax = \"proto3\"; package a.b;\r\n",
            "/* import \"no/one.proto\";\n*/ import public \"x/y.proto\"; import 'z.proto';\r\n",
            "// import \"no/two.proto\";\n",
            "message M { option (o) = { a: \"}\" }; enum Inner { IN = 0; } M m = 1; }\n",
            "enum E { option allow_alias = true; ZERO = 0 [(o) = { b: 1 }]; ONE = 1; }\n",
            "extend .google.protobuf.FileOptions { string s = 0x1F5; }\n",
            "message N { extend google.protobuf.EnumOptions { string t = 0502; } }\n",
            "export message X {} local enum L { LOW = 0; }\n",
            "service S { rpc R (M) returns (M) {} }",
        ));
        let imports: Vec<(usize, &str)> = source
            .imports
            .iter()
            .map(|import| (import.line, import.name.as_str()))
            .collect();
        assert_eq!(imports, [(3, "x/y.proto"), (3, "z.proto")]);
        assert_eq!(source.package(), Some("a.b"));
        assert_eq!(
            source.names.iter().map(String::as_str).collect::<Vec<_>>(),
            [
                "a.b.E", "a.b.L", "a.b.LOW", "a.b.M", "a.b.N", "a.b.ONE", "a.b.S", "a.b.X",
                "a.b.ZERO", "a.b.s",
            ]
        );
    }

    #[test]
    fn an_import_in_several_strings_is_one_name() {
        let source = read("import \"a/\" 'b/' /* c */\n\"d.proto\"; import public \"e.proto\";");
        let names: Vec<&str> = source.imports.iter().map(|one| &*one.name).collect();
        assert_eq!(names, ["a/b/d.proto", "e.proto"]);
        assert!(source.imports_itself_as("e.proto"));
        assert!(!source.imports_itself_as("d.proto"));
    }

    #[test]
    fn broken_text_is_read_to_its_end() {
        for text in [
            "",
            "/*",
            "\"",
            "message {",
            "}}}};",
            "import",
            "import weak",
            "enum 日本 { 日 =",
        ] {
            assert!(read(text).imports.is_empty(), "{text}");
        }
    }

    #[test]
    fn an_import_that_leaves_its_root_is_not_followed() {
        for import in ["a.proto", "a/b c/größe.proto", "..a/b.proto"] {
            assert!(stays_inside(import), "{import}");
        }
        for import in [
            "",
            "../a.proto",
            "a/../../b.proto",
            "/a.proto",
            "./a.proto",
            "a//b.proto",
            "a/",
        ] {
            assert!(!stays_inside(import), "{import}");
        }
    }
}
