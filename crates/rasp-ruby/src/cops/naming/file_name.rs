use std::path::Path;

use crate::ast::{Child, Node};
use crate::config::Value;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::ruby_regex::Regexp;

pub static COP: CopDef = CopDef {
    make: |_| Box::new(FileName),
    ..CopDef::new("Naming/FileName")
};

crate::regexes! {
    SNAKE_CASE = r"^[\d[[:lower:]]_.?!]+$";
    EXTENSION = r"\.[^.]+$";
}

struct FileName;

fn capitalize(word: &str) -> String {
    let mut chars = word.chars();
    chars.next().map_or_else(String::new, |first| {
        first
            .to_uppercase()
            .chain(chars.flat_map(char::to_lowercase))
            .collect()
    })
}

fn module_name(file: &str) -> String {
    file.split('.')
        .next()
        .unwrap_or_default()
        .split('_')
        .map(capitalize)
        .collect()
}

fn namespace_of(path: &str, roots: &[String]) -> Vec<String> {
    let parts: Vec<&str> = path.split('/').filter(|part| !part.is_empty()).collect();
    let start = parts
        .iter()
        .rposition(|part| roots.iter().any(|root| root == part))
        .map_or(parts.len().saturating_sub(1), |root| root + 1);
    parts[start..]
        .iter()
        .map(|part| module_name(part))
        .collect()
}

fn definition<'a>(node: Node<'a>, constructors: &[&str]) -> Option<(Child<'a>, &'a str)> {
    let named = if node.is(Kind::Casgn) {
        let value = node.expression()?;
        let send = if value.is(Kind::Block) {
            value.send_node()?
        } else {
            value
        };
        let receiver = send.receiver().filter(|_| send.is(Kind::Send))?;
        let is_constructor = send.is_method("new")
            && constructors
                .iter()
                .any(|name| receiver.is_global_const(name));
        is_constructor.then_some(node)?
    } else {
        node.node(0).filter(|name| name.is(Kind::Const))?
    };
    Some((named.child(0), named.sym(1)?))
}

struct Matcher<'a, 'c> {
    cx: &'c Cx<'a>,
    acronyms: Vec<String>,
}

impl<'a> Matcher<'a, '_> {
    fn is_same(&self, expected: Option<&String>, name: Option<&str>) -> bool {
        let Some(expected) = expected else {
            return name.is_none();
        };
        let name = name.unwrap_or_default();
        expected == name
            || *expected
                == self.acronyms.iter().fold(name.to_owned(), |name, acronym| {
                    name.replace(acronym.as_str(), &capitalize(acronym))
                })
    }

    fn strip(&self, expected: &mut Vec<String>, mut namespace: Child<'a>) {
        while !namespace.is_none() {
            let Some(node) = namespace.node() else {
                self.cx.abort();
                return;
            };
            if node.is(Kind::Cbase) {
                return;
            }
            if self.is_same(expected.last(), node.sym(1)) {
                expected.pop();
            }
            namespace = node.child(0);
        }
    }

    fn is_in_namespace(
        &self,
        node: Node<'a>,
        namespace: Child<'a>,
        expected: &mut Vec<String>,
    ) -> bool {
        self.strip(expected, namespace);
        for ancestor in node.ancestors() {
            match ancestor.kind() {
                Kind::Sclass => return false,
                Kind::Class | Kind::Module | Kind::Casgn => {
                    if let Some((outer, name)) = definition(ancestor, &["Class", "Module"]) {
                        if self.is_same(expected.last(), Some(name)) {
                            expected.pop();
                        }
                        self.strip(expected, outer);
                    }
                }
                _ => {}
            }
        }
        expected.is_empty() || matches!(expected.as_slice(), [only] if only == "Object")
    }

    fn defines(&self, mut namespace: Vec<String>) -> bool {
        let expected = namespace.pop();
        let Some(root) = self.cx.root else {
            return false;
        };
        root.each_node()
            .filter(|node| node.is_any(&[Kind::Class, Kind::Module, Kind::Casgn]))
            .filter_map(|node| Some((node, definition(node, &["Class", "Module", "Struct"])?)))
            .any(|(node, (outer, name))| {
                expected.is_some()
                    && self.is_same(expected.as_ref(), Some(name))
                    && (namespace.is_empty() || self.is_in_namespace(node, outer, &mut namespace))
            })
    }
}

fn definition_message(cx: &Cx<'_>, base: &str) -> Option<String> {
    if !cx.config.truthy("ExpectMatchingDefinition") {
        return None;
    }
    let roots = cx.config.strings("CheckDefinitionPathHierarchyRoots");
    let matcher = Matcher {
        cx,
        acronyms: cx.config.strings("AllowedAcronyms"),
    };
    let paths = [
        cx.config
            .truthy("CheckDefinitionPathHierarchy")
            .then(|| cx.path()),
        Some(base),
    ];
    paths
        .into_iter()
        .flatten()
        .map(|path| namespace_of(path, &roots))
        .find(|namespace| !matcher.defines(namespace.clone()))
        .map(|namespace| {
            format!(
                "`{base}` should define a class or module called `{}`.",
                namespace.join("::")
            )
        })
}

fn is_good_name(base: &str, pattern: Option<&Regexp>) -> bool {
    let name = base.strip_prefix('.').unwrap_or(base);
    let name = EXTENSION
        .find(name)
        .map_or(name, |found| &name[..found.start()]);
    pattern
        .unwrap_or(&SNAKE_CASE)
        .is_match(&name.replacen('+', "_", 1))
}

impl<'a> Cop<'a> for FileName {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        let path = Path::new(cx.path());
        if cx.all.file_excluded(path) || cx.all.allowed_camel_case_file(path) {
            return;
        }
        let base = cx.path().rsplit('/').next().unwrap_or_default();
        let setting = cx.config.get("Regex").filter(|value| value.truthy());
        let pattern = match setting.map(|value| Regexp::compile(&value.to_string(), "")) {
            Some(Err(_)) => return cx.abort(),
            Some(Ok(pattern)) => Some(pattern),
            None => None,
        };
        let message = if is_good_name(base, pattern.as_ref()) {
            definition_message(cx, base)
        } else if cx.config.truthy("IgnoreExecutableScripts") && cx.line(1).starts_with("#!") {
            None
        } else {
            Some(setting.map(Value::to_string).map_or_else(
                || format!("The name of this source file (`{base}`) should use snake_case."),
                |pattern| format!("`{base}` should match `{pattern}`."),
            ))
        };
        if let Some(message) = message {
            cx.offense(cx.range(0, 0), message);
        }
    }
}
