use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use ruff_linter::UnresolvedRuleSelector;
use ruff_linter::registry::Rule;
use ruff_linter::rule_selector::Specificity;
use ruff_linter::settings::types::PreviewMode;
use ruff_workspace::configuration::{Configuration, RuleSelection};
use ruff_workspace::resolver::{
    ConfigurationOrigin, ConfigurationTransformer, Project, resolve_configuration,
};

use crate::args::ConfigArguments;

#[derive(Debug)]
pub(crate) struct Repairs {
    selections: Vec<RuleSelection>,
    preview: PreviewMode,
    is_known: bool,
}

static OF_PROJECTS: Mutex<Option<HashMap<Option<PathBuf>, Arc<Repairs>>>> = Mutex::new(None);

pub(crate) fn forget() {
    *OF_PROJECTS.lock().unwrap_or_else(PoisonError::into_inner) = None;
}

impl Repairs {
    fn of(configuration: &Configuration) -> Self {
        let lint = &configuration.lint;
        Self {
            selections: lint.rule_selections.clone(),
            preview: lint.preview.or(configuration.preview).unwrap_or_default(),
            is_known: true,
        }
    }

    pub(crate) fn of_project(project: &Project, asked: &ConfigArguments) -> Arc<Self> {
        let path = project.config_path();
        let mut known = OF_PROJECTS.lock().unwrap_or_else(PoisonError::into_inner);
        let known = known.get_or_insert_default();
        if let Some(found) = known.get(&path.map(PathBuf::from)) {
            return Arc::clone(found);
        }
        let configuration = path.map_or_else(
            || Ok(Configuration::default()),
            |path| resolve_configuration(path, ConfigurationOrigin::Unknown),
        );
        let found = Arc::new(configuration.map_or_else(
            |_| Self {
                selections: Vec::new(),
                preview: PreviewMode::default(),
                is_known: false,
            },
            |configuration| Self::of(&asked.transform(configuration)),
        ));
        drop(known.insert(path.map(PathBuf::from), Arc::clone(&found)));
        found
    }

    fn named(&self, rule: Rule, selectors: &[UnresolvedRuleSelector]) -> Option<Specificity> {
        selectors
            .iter()
            .filter_map(|selector| selector.resolve(self.preview).ok())
            .filter(|selector| selector.all_rules().any(|other| other == rule))
            .map(|selector| selector.specificity())
            .max()
    }

    pub(crate) fn may_fix(&self, rule: Rule) -> bool {
        let mut may_fix = true;
        let mut carried: &[UnresolvedRuleSelector] = &[];
        for selection in &self.selections {
            let fixable = selection.fixable.as_deref();
            let wanted = self
                .named(rule, fixable.unwrap_or_default())
                .max(self.named(rule, &selection.extend_fixable));
            let refused = self
                .named(rule, &selection.unfixable)
                .max(self.named(rule, carried));
            may_fix = match (wanted, refused) {
                (None, None) => may_fix && fixable.is_none(),
                _ => wanted > refused,
            };
            let names_none = fixable.is_some_and(<[_]>::is_empty);
            carried = if names_none && selection.extend_fixable.is_empty() {
                &selection.unfixable
            } else {
                &[]
            };
        }
        self.is_known && may_fix
    }
}

pub(crate) struct Watched<'a> {
    asked: &'a ConfigArguments,
    seen: RefCell<Option<Arc<Repairs>>>,
}

impl<'a> Watched<'a> {
    pub(crate) fn new(asked: &'a ConfigArguments) -> Self {
        Self {
            asked,
            seen: RefCell::default(),
        }
    }

    pub(crate) fn repairs(&self, project: &Project) -> Arc<Repairs> {
        let seen = self.seen.borrow().clone();
        seen.unwrap_or_else(|| Repairs::of_project(project, self.asked))
    }
}

impl ConfigurationTransformer for Watched<'_> {
    fn transform(&self, config: Configuration) -> Configuration {
        let config = self.asked.transform(config);
        *self.seen.borrow_mut() = Some(Arc::new(Repairs::of(&config)));
        config
    }
}
