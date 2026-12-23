use super::filters::{Active, Files, Subject};
use super::{Config, Module, Severity, Source, classes};
use crate::lint::{File, Finding};
use crate::token::SyntaxError;
use std::collections::BTreeMap;
use std::collections::btree_map::Entry;

pub struct Suppressions(Config);

impl std::fmt::Debug for Suppressions {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Suppressions")
            .finish_non_exhaustive()
    }
}

fn filter(name: &str, file: &str) -> Module {
    let own = |(name, value): (&str, &str)| (name.to_owned(), value.to_owned());
    Module {
        name: name.to_owned(),
        properties: [("file", file), ("optional", "true")].map(own).into(),
        ..Module::default()
    }
}

fn group(name: &str, children: Vec<Module>) -> Module {
    Module {
        name: name.to_owned(),
        children,
        ..Module::default()
    }
}

impl Suppressions {
    #[expect(clippy::missing_errors_doc, reason = "the error type says what failed")]
    pub fn new(plain: &str, xpath: &str, files: Files<'_>) -> Result<Self, Vec<String>> {
        let tree = group("TreeWalker", vec![filter("SuppressionXpathFilter", xpath)]);
        let root = group("Checker", vec![filter("SuppressionFilter", plain), tree]);
        let config = Config::with_files(&root, files)?;
        if config
            .filters
            .iter()
            .all(super::filters::Filter::reads_only_names)
        {
            Ok(Self(config))
        } else {
            Err(vec!["SuppressionFilter.file".to_owned()])
        }
    }

    #[expect(clippy::missing_errors_doc, reason = "the error type says what failed")]
    pub fn keep(
        &self,
        path: &str,
        text: &str,
        findings: Vec<Finding>,
    ) -> Result<Vec<Finding>, SyntaxError> {
        let file = File::new(path, text)?;
        let source = Source::new(&file, &[], true);
        let filters = Active::new(&self.0.filters, &source)?;
        let mut hidden = BTreeMap::new();
        let mut kept = Vec::new();
        for finding in findings {
            let class = classes::class_name(finding.rule);
            let subject = Subject {
                class: &class,
                id: None,
                severity: Severity::Warning,
                is_tree: classes::is_in_place(finding.rule, true),
            };
            let hidden = match hidden.entry(finding.rule) {
                Entry::Occupied(known) => known.into_mut(),
                Entry::Vacant(place) => place.insert(filters.hidden(&subject)),
            };
            if !hidden.has(&finding, &subject, &source)? {
                kept.push(finding);
            }
        }
        Ok(kept)
    }
}
