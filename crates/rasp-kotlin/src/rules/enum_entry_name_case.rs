use super::class_naming::{is_pascal_case, is_upper_snake_case, without_backticks};
use crate::config::Config;
use crate::engine::{Emitter, Rule};
use crate::ext::Flow;
use crate::kind::{ENUM_ENTRY, IDENTIFIER, KindSet};
use crate::tree::{Node, Tree};

#[derive(Clone, Copy, Default)]
enum Casing {
    Upper,
    Camel,
    #[default]
    UpperOrCamel,
}

#[derive(Default)]
pub struct EnumEntryNameCaseRule {
    casing: Casing,
}

impl Casing {
    fn accepts(self, name: &str) -> bool {
        match self {
            Self::Upper => is_upper_snake_case(name),
            Self::Camel => is_pascal_case(name),
            Self::UpperOrCamel => is_upper_snake_case(name) || is_pascal_case(name),
        }
    }

    const fn violation(self) -> &'static str {
        match self {
            Self::Upper => {
                "Enum entry name should be uppercase underscore-separated names like 'ENUM_ENTRY'"
            }
            Self::Camel => "Enum entry name should be upper camel-case like 'EnumEntry'",
            Self::UpperOrCamel => {
                "Enum entry name should be uppercase underscore-separated names like 'ENUM_ENTRY' or upper camel-case like 'EnumEntry'"
            }
        }
    }
}

impl Rule for EnumEntryNameCaseRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[ENUM_ENTRY])
    }

    fn before_first_node(&mut self, config: &Config) {
        self.casing = match config
            .property("ktlint_enum_entry_name_casing")
            .map(|value| value.trim().to_uppercase())
            .as_deref()
        {
            Some("UPPER_CASES") => Casing::Upper,
            Some("CAMEL_CASES") => Casing::Camel,
            _ => Casing::UpperOrCamel,
        };
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if tree.kind(node) == ENUM_ENTRY
            && let Some(identifier) = tree.find_child(node, IDENTIFIER)
            && !self
                .casing
                .accepts(without_backticks(tree.leaf_text(identifier)))
        {
            emitter.report(tree.start(node), self.casing.violation());
        }
        Ok(())
    }
}
