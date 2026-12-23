use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use super::problem::{Audits, Place, Problem};
use super::summary::{Cause, MOST_EXAMPLES, Shared, heaviest_first, trim};

#[derive(Debug)]
struct Found {
    place: Place,
    last: Arc<str>,
    pages: usize,
    elements: usize,
    examples: BTreeSet<Arc<str>>,
}

#[derive(Debug, Default)]
struct OneAudit {
    points: BTreeMap<String, f64>,
    results: usize,
    pages: Vec<Arc<str>>,
    causes: HashMap<String, Found>,
}

#[derive(Debug, Default)]
pub(crate) struct Gathered {
    by_audit: BTreeMap<String, OneAudit>,
    about: Audits,
}

impl Found {
    fn on(&mut self, page: &Arc<str>) {
        if self.last == *page {
            return;
        }
        self.last = Arc::clone(page);
        self.pages += 1;
        self.remember(page);
    }

    fn remember(&mut self, page: &Arc<str>) {
        _ = self.examples.insert(Arc::clone(page));
        if self.examples.len() > MOST_EXAMPLES {
            drop(self.examples.pop_last());
        }
    }
}

impl OneAudit {
    fn add(&mut self, page: &Arc<str>, places: Vec<Place>) {
        let mut here: BTreeMap<String, usize> = BTreeMap::new();
        for place in places {
            let signature = place.signature();
            self.causes
                .entry(signature.clone())
                .or_insert_with(|| {
                    let mut found = Found {
                        place,
                        last: Arc::clone(page),
                        pages: 1,
                        elements: 0,
                        examples: BTreeSet::new(),
                    };
                    found.remember(page);
                    found
                })
                .on(page);
            *here.entry(signature).or_default() += 1;
        }
        for (signature, count) in here {
            if let Some(found) = self.causes.get_mut(&signature) {
                found.elements = found.elements.max(count);
            }
        }
    }
}

impl Gathered {
    pub(crate) fn about(&mut self, audits: Audits) {
        for (id, audit) in audits {
            _ = self.about.entry(id).or_insert(audit);
        }
    }

    pub(crate) fn add(&mut self, page: &str, problems: &mut [Problem]) {
        let page: Arc<str> = Arc::from(page);
        for problem in problems {
            let audit = match self.by_audit.get_mut(&problem.audit) {
                Some(audit) => audit,
                None => self.by_audit.entry(problem.audit.clone()).or_default(),
            };
            for (category, lost) in &problem.points {
                *audit.points.entry(category.clone()).or_default() += lost;
            }
            audit.results += 1;
            if audit.pages.last() != Some(&page) {
                audit.pages.push(Arc::clone(&page));
            }
            audit.add(&page, std::mem::take(&mut problem.places));
        }
    }

    pub(crate) fn finish(mut self) -> Vec<Shared> {
        let mut all: Vec<Shared> = self
            .by_audit
            .into_iter()
            .map(|(audit, found)| {
                #[expect(clippy::cast_precision_loss, reason = "page counts are small")]
                let results = found.results as f64;
                let about = self.about.remove(&audit).unwrap_or_default();
                let mut pages: Vec<String> = found.pages.iter().map(ToString::to_string).collect();
                pages.sort();
                pages.dedup();
                let mut causes: Vec<(String, Found)> = found.causes.into_iter().collect();
                causes.sort_by(|(one, _), (other, _)| one.cmp(other));
                let mut causes: Vec<Cause> = causes
                    .into_iter()
                    .map(|(_, found)| Cause {
                        place: found.place,
                        pages: found.pages,
                        elements: found.elements,
                        examples: found.examples.iter().map(ToString::to_string).collect(),
                        source: None,
                    })
                    .collect();
                let more_causes = trim(&mut causes);
                Shared {
                    audit,
                    title: about.title,
                    fix: about.fix,
                    help: about.help,
                    points: found
                        .points
                        .into_iter()
                        .map(|(category, lost)| (category, lost / results))
                        .collect(),
                    results: found.results,
                    pages,
                    causes,
                    more_causes,
                }
            })
            .collect();
        heaviest_first(&mut all);
        all
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::Gathered;
    use crate::audit::problem::{Place, Problem};

    fn problem(selectors: &[&str]) -> Problem {
        Problem {
            audit: "image-alt".to_owned(),
            points: BTreeMap::from([("accessibility".to_owned(), 5.0)]),
            places: selectors
                .iter()
                .map(|selector| Place {
                    selector: Some((*selector).to_owned()),
                    ..Place::default()
                })
                .collect(),
        }
    }

    #[test]
    fn pages_are_counted_once_and_their_places_are_let_go() {
        let mut gathered = Gathered::default();
        for n in 0..200 {
            let page = format!("/{n:03}/");
            for _ in ["mobile", "desktop"] {
                let mut problems = [problem(&["body > img", "body > img", "main > img"])];
                gathered.add(&page, &mut problems[..]);
                assert!(problems[0].places.is_empty(), "nothing stays in memory");
            }
        }
        gathered.add("/x/", &mut [problem(&["footer > img"])]);
        let all = gathered.finish();
        assert_eq!(all.len(), 1);
        let shared = &all[0];
        assert_eq!((shared.results, shared.pages.len()), (401, 201));
        assert_eq!(shared.points["accessibility"], 5.0);
        let causes: Vec<(usize, usize, usize)> = shared
            .causes
            .iter()
            .map(|cause| (cause.pages, cause.elements, cause.examples.len()))
            .collect();
        assert_eq!(causes, [(200, 2, 20), (200, 1, 20), (1, 1, 1)]);
        assert_eq!(shared.causes[0].examples[0], "/000/");
    }
}
