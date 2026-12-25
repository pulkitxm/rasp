use std::collections::HashSet;

use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::util::by_whole_lines;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Gvar, Kind::Send],
    methods: &["require"],
    autocorrect: true,
    make: |_| Box::new(SpecialGlobalVars::default()),
    ..CopDef::new("Style/SpecialGlobalVars")
};

#[derive(Default)]
struct SpecialGlobalVars<'a> {
    required: HashSet<&'a str>,
    is_english_required: bool,
}

const LIBRARY: &str = "English";

const ENGLISH_NAMES: &[(&str, &[&str])] = &[
    ("$:", &["$LOAD_PATH"]),
    ("$\"", &["$LOADED_FEATURES"]),
    ("$0", &["$PROGRAM_NAME"]),
    ("$!", &["$ERROR_INFO"]),
    ("$@", &["$ERROR_POSITION"]),
    ("$;", &["$FIELD_SEPARATOR", "$FS"]),
    ("$,", &["$OUTPUT_FIELD_SEPARATOR", "$OFS"]),
    ("$/", &["$INPUT_RECORD_SEPARATOR", "$RS"]),
    ("$\\", &["$OUTPUT_RECORD_SEPARATOR", "$ORS"]),
    ("$.", &["$INPUT_LINE_NUMBER", "$NR"]),
    ("$_", &["$LAST_READ_LINE"]),
    ("$>", &["$DEFAULT_OUTPUT"]),
    ("$<", &["$DEFAULT_INPUT"]),
    ("$$", &["$PROCESS_ID", "$PID"]),
    ("$?", &["$CHILD_STATUS"]),
    ("$~", &["$LAST_MATCH_INFO"]),
    ("$=", &["$IGNORECASE"]),
    ("$*", &["$ARGV", "ARGV"]),
];

fn is_builtin(name: &str) -> bool {
    ["$LOAD_PATH", "$LOADED_FEATURES", "$PROGRAM_NAME", "ARGV"].contains(&name)
}

fn preferred_names(style: &str, name: &str) -> Option<Vec<&'static str>> {
    let (perl, english) = ENGLISH_NAMES
        .iter()
        .find(|(perl, english)| *perl == name || english.contains(&name))?;
    let itself = english.iter().copied().find(|other| *other == name);
    Some(match style {
        "use_english_names" => itself.map_or_else(|| english.to_vec(), |name| vec![name]),
        "use_builtin_english_names" => {
            let builtin = english.first().filter(|english| is_builtin(english));
            vec![*builtin.unwrap_or(perl)]
        }
        _ => vec![perl],
    })
}

fn message(style: &str, name: &str, preferred: &[&str]) -> String {
    let (regular, english): (Vec<_>, Vec<_>) = preferred
        .iter()
        .copied()
        .partition(|name| style != "use_english_names" || is_builtin(name));
    let regular = regular.join("` or `");
    if english.is_empty() {
        return format!("Prefer `{regular}` over `{name}`.");
    }
    let english = format!(
        "Prefer `{}` from the stdlib 'English' module (don't forget to require it)",
        english.join("` or `")
    );
    if regular.is_empty() {
        format!("{english} over `{name}`.")
    } else {
        format!("{english} or `{regular}` over `{name}`.")
    }
}

fn required_library(node: Node<'_>) -> Option<&str> {
    let argument = node.first_argument().filter(|argument| {
        node.is(Kind::Send)
            && node.child_count() == 3
            && node.is_method("require")
            && argument.is(Kind::Str)
            && node
                .receiver()
                .is_none_or(|receiver| receiver.is_global_const("Kernel"))
    });
    argument?.str_value()
}

fn replacement(style: &str, node: Node<'_>, name: &str) -> String {
    let is_interpolated = node
        .parent()
        .is_some_and(|parent| parent.is_any(&[Kind::Dstr, Kind::Xstr, Kind::Regexp]));
    if !is_interpolated {
        name.to_owned()
    } else if style != "use_english_names" {
        format!("#{name}")
    } else if node.is(Kind::Begin) {
        format!("#{{{name}}}")
    } else {
        format!("{{{name}}}")
    }
}

impl<'a> SpecialGlobalVars<'a> {
    fn require_english(&self, fix: &mut Corrector<'a>, node: Node<'a>) {
        let statement = std::iter::successors(Some(node), |node| node.parent())
            .find(|node| node.parent().is_none_or(Node::is_root))
            .unwrap_or(node);
        let block = statement.parent().filter(|parent| parent.is(Kind::Begin));
        if block.is_some() {
            if self.required.contains(LIBRARY) {
                return;
            }
            for sibling in statement.right_siblings() {
                if let Some(sibling) = sibling.node()
                    && required_library(sibling) == Some(LIBRARY)
                {
                    fix.remove(by_whole_lines(sibling, true));
                }
            }
        }
        let root = statement.parent().unwrap_or(statement);
        let first = Some(root)
            .filter(|root| root.is(Kind::Begin))
            .and_then(|root| root.node(0))
            .unwrap_or(root);
        fix.insert_before(first, format!("require '{LIBRARY}'\n"));
    }

    fn check(&mut self, cx: &Cx<'a>, node: Node<'a>) {
        let name = node.sym(0).unwrap_or_default();
        let style = cx.style();
        let Some(preferred) = preferred_names(style, name) else {
            return;
        };
        let Some(&first) = preferred.first().filter(|_| !preferred.contains(&name)) else {
            return;
        };
        let is_require_missing = style == "use_english_names"
            && cx.config.truthy("RequireEnglish")
            && !self.is_english_required
            && !is_builtin(first);
        cx.add(node, message(style, name, &preferred), |fix| {
            let is_sole_part = |node: &Node<'a>| {
                node.parent()
                    .filter(|parent| parent.is(Kind::Begin) && parent.child_count() == 1)
            };
            let target = std::iter::successors(Some(node), is_sole_part)
                .last()
                .unwrap_or(node);
            if is_require_missing {
                self.require_english(fix, target);
                self.is_english_required = true;
            }
            fix.replace(target, replacement(style, target, first));
        });
    }
}

impl<'a> Cop<'a> for SpecialGlobalVars<'a> {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.is(Kind::Gvar) {
            if !node.parent().is_some_and(|parent| parent.is(Kind::Alias)) {
                self.check(cx, node);
            }
        } else if node.parent().is_none_or(Node::is_root) {
            self.required.extend(required_library(node));
        }
    }
}
