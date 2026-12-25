use super::super::super::Check;
use super::super::super::options::Options;
use super::super::super::source::Source;
use super::{Import, imports, no_tokens};
use crate::lint::checkstyle::tree::{Kind, Ref};

fn dot(source: &Source<'_, '_>, import: &Import) -> Ref {
    source.child(import.at, Kind::Dot).unwrap_or(import.at)
}

pub(super) fn star_import(options: &mut Options<'_>) -> Check {
    no_tokens(options);
    let allows_classes = options.flag("allowClassImports", false);
    let allows_members = options.flag("allowStaticMemberImports", false);
    let excluded = options.words("excludes", "");
    let max = options.number("maxAllowedStarImports", 0);
    Box::new(move |source, found| {
        let mut count = 0;
        for import in imports(source) {
            let is_allowed = match import.kind {
                Kind::Import => allows_classes,
                Kind::StaticImport => allows_members,
                _ => true,
            };
            let Some(owner) = import.name.strip_suffix(".*").filter(|_| !is_allowed) else {
                continue;
            };
            count += 1;
            let is_excluded = excluded
                .iter()
                .any(|known| known.strip_suffix(".*").unwrap_or(known) == owner);
            if count > max && !is_excluded {
                found.node(source, dot(source, &import), "Import each name, not `*`");
            }
        }
    })
}

pub(super) fn static_import(options: &mut Options<'_>) -> Check {
    no_tokens(options);
    let excluded = options.words("excludes", "");
    Box::new(move |source, found| {
        for import in imports(source) {
            if import.kind != Kind::StaticImport {
                continue;
            }
            let owner = import.name.rsplit_once('.').map_or("", |(owner, _)| owner);
            let is_excluded = excluded
                .iter()
                .any(|known| *known == import.name || known.strip_suffix(".*") == Some(owner));
            if !is_excluded {
                let message = format!("Do not import the static member `{}`", import.name);
                found.node(source, dot(source, &import), message);
            }
        }
    })
}
