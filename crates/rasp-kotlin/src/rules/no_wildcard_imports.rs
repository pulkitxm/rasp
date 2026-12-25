use crate::config::{CodeStyle, Config};
use crate::engine::{Emitter, Rule};
use crate::ext::Flow;
use crate::kind::{IMPORT_DIRECTIVE, KindSet};
use crate::tree::{Node, Tree};

use super::import_ordering::{ImportPath, PatternEntry};

const DEFAULT_ALLOWED: &str = "java.util.*,kotlinx.android.synthetic.**";

#[derive(Default)]
pub struct NoWildcardImportsRule {
    allowed: Vec<PatternEntry>,
}

fn parse_allowed(imports: &str) -> Vec<PatternEntry> {
    imports
        .split(',')
        .map(|import| {
            import.strip_suffix("**").map_or_else(
                || PatternEntry::new(import, false, false),
                |package| PatternEntry::new(&format!("{package}*"), true, false),
            )
        })
        .collect()
}

impl Rule for NoWildcardImportsRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[IMPORT_DIRECTIVE])
    }

    fn before_first_node(&mut self, config: &Config) {
        self.allowed = match config.property("ij_kotlin_packages_to_use_import_on_demand") {
            Some(imports) => parse_allowed(imports),
            None if config.code_style == CodeStyle::KtlintOfficial => Vec::new(),
            None => parse_allowed(DEFAULT_ALLOWED),
        };
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if tree.kind(node) != IMPORT_DIRECTIVE {
            return Ok(());
        }
        let Some(path) = ImportPath::of(tree, node).filter(ImportPath::is_all_under) else {
            return Ok(());
        };
        if !self.allowed.iter().any(|entry| entry.matches(&path)) {
            emitter.report(tree.start(node), "Wildcard import");
        }
        Ok(())
    }
}
