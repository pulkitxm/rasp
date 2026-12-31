use serde::{Deserialize, Serialize};

use super::Found;
use crate::cache::Hasher;
use crate::diagnostic::Fix;
use crate::diagnostic::rows::{Rows, Told};
use crate::text::Text;

#[derive(Debug, Default, Serialize, Deserialize)]
pub(super) struct Kept {
    rows: Rows,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    fixes: Vec<(usize, Vec<Fix>)>,
}

impl<'a> FromIterator<&'a Found> for Kept {
    fn from_iter<I: IntoIterator<Item = &'a Found>>(found: I) -> Self {
        let mut fixes = Vec::new();
        let rows = found
            .into_iter()
            .enumerate()
            .map(|(at, item)| {
                if !item.fixes.is_empty() {
                    fixes.push((at, item.fixes.clone()));
                }
                Told {
                    rule: Text::clone(&item.rule),
                    path: Text::clone(&item.path),
                    message: Text::clone(&item.message),
                    severity: item.severity,
                    start: (item.line, item.column),
                    end: (item.end_line, item.end_column),
                    fixable: item.has_fix,
                    unsafe_fix: false,
                }
            })
            .collect();
        Self { rows, fixes }
    }
}

impl Kept {
    pub(super) const fn len(&self) -> usize {
        self.rows.len()
    }

    pub(super) fn name(&self) -> String {
        let mut hash = Hasher::of_this_build();
        hash.part(format!("{self:?}").as_bytes());
        format!("findings:{:032x}", hash.finish())
    }

    pub(super) fn into_found(self) -> Vec<Found> {
        let mut found = Vec::with_capacity(self.rows.len());
        found.extend(self.rows.read().map(|told| Found {
            rule: told.rule,
            severity: told.severity,
            path: told.path,
            line: told.start.0,
            column: told.start.1,
            end_line: told.end.0,
            end_column: told.end.1,
            message: told.message,
            has_fix: told.fixable,
            fixes: Vec::new(),
        }));
        for (at, fixes) in self.fixes {
            if let Some(item) = found.get_mut(at) {
                item.fixes = fixes;
            }
        }
        found
    }
}
