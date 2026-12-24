use std::collections::BTreeSet;

use super::super::super::super::tree::{Kind, Ref};
use super::super::super::Check;
use super::super::super::options::Options;
use super::super::super::source::Source;

struct Names(BTreeSet<String>);

impl Names {
    fn new(words: Vec<String>) -> Self {
        let mut names = BTreeSet::new();
        for word in words {
            let short = word.rsplit('.').next().unwrap_or_default();
            _ = names.insert(short.to_owned());
            _ = names.insert(word);
        }
        Self(names)
    }

    fn has(&self, source: &Source<'_, '_>, at: Ref) -> bool {
        matches!(source.kind(at), Kind::Ident | Kind::Dot) && self.0.contains(&source.dotted(at))
    }
}

pub(super) fn illegal_throws(options: &mut Options<'_>) -> Check {
    let names = Names::new(options.words(
        "illegalClassNames",
        "Error, RuntimeException, Throwable, java.lang.Error, java.lang.RuntimeException, \
         java.lang.Throwable",
    ));
    let ignored = options.words("ignoredMethodNames", "finalize");
    let ignores_overrides = options.flag("ignoreOverriddenMethods", true);
    let overrides = ["Override".to_owned(), "java.lang.Override".to_owned()];
    Box::new(move |source, found| {
        for throws in source.all(Kind::LiteralThrows) {
            let Some(method) = source.parent(throws) else {
                continue;
            };
            let is_ignored = ignored.iter().any(|name| name == source.name(method))
                || (ignores_overrides && source.is_annotated(method, &overrides));
            if is_ignored {
                continue;
            }
            for at in source.children(throws).filter(|at| names.has(source, *at)) {
                let name = source.dotted(at);
                found.node(source, at, format!("Declare a narrower type than `{name}`"));
            }
        }
    })
}

pub(super) fn illegal_catch(options: &mut Options<'_>) -> Check {
    let names = Names::new(options.words(
        "illegalClassNames",
        "Error, Exception, RuntimeException, Throwable, java.lang.Error, java.lang.Exception, \
         java.lang.RuntimeException, java.lang.Throwable",
    ));
    Box::new(move |source, found| {
        for catch in source.all(Kind::LiteralCatch) {
            let parameter = source.child(catch, Kind::ParameterDef);
            let mut open: Vec<Ref> = parameter
                .and_then(|parameter| source.child(parameter, Kind::Type))
                .into_iter()
                .collect();
            while let Some(at) = open.pop() {
                for child in source.children(at) {
                    if source.kind(child) == Kind::Bor {
                        open.push(child);
                    } else if names.has(source, child) {
                        let name = source.dotted(child);
                        found.node(
                            source,
                            catch,
                            format!("Catch a narrower type than `{name}`"),
                        );
                    }
                }
            }
        }
    })
}
