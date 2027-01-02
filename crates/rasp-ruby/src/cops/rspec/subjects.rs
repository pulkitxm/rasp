use rustc_hash::FxHashMap;

use crate::ast::Node;
use crate::cops::rspec::language::Language;
use crate::cops::rspec::scope::body_statements;
use crate::kind::Kind;

#[derive(Debug)]
pub struct NearestSubject<'a> {
    only_in_groups: bool,
    found: FxHashMap<u32, Option<Node<'a>>>,
}

impl<'a> NearestSubject<'a> {
    #[must_use]
    pub fn new(only_in_groups: bool) -> Self {
        Self {
            only_in_groups,
            found: FxHashMap::default(),
        }
    }

    fn is_searched(&self, language: &Language, block: Node<'a>) -> bool {
        !self.only_in_groups
            || (language.is_example_group(block)
                && block.body().is_some_and(|body| body.is(Kind::Begin)))
    }

    pub fn of(&mut self, language: &Language, node: Node<'a>) -> Option<Node<'a>> {
        let blocks = node.ancestors().filter(|outer| outer.is(Kind::Block));
        for block in blocks {
            let subject = self.found.get(&block.id()).copied().unwrap_or_else(|| {
                let is_searched = self.is_searched(language, block);
                let mut statements = is_searched
                    .then(|| body_statements(block))
                    .into_iter()
                    .flatten();
                let subject = statements.find(|child| language.is_subject(*child));
                self.found.insert(block.id(), subject);
                subject
            });
            if subject.is_some() {
                return subject;
            }
        }
        None
    }
}
