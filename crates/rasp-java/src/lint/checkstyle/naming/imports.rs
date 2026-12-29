use crate::ast::{Data, Id};
use crate::lint::{File, Finding};

struct Import {
    start: u32,
    end: u32,
    is_static: bool,
    name: Id,
}

fn all(file: &File<'_>, modules: bool) -> Vec<Import> {
    let Data::CompilationUnit { imports, .. } = file.data(file.root) else {
        return Vec::new();
    };
    imports
        .iter()
        .filter_map(|id| match file.data(*id) {
            Data::Import {
                is_static,
                is_module,
                name,
            } if *is_module == modules => Some(Import {
                start: file.ast[*id].start,
                end: file.ast[*id].end,
                is_static: *is_static,
                name: *name,
            }),
            _ => None,
        })
        .collect()
}

pub(super) fn avoided_imports(file: &File<'_>, found: &mut Vec<Finding>) {
    for import in all(file, false) {
        if let Data::MemberSelect { expr, name: "*" } = file.data(import.name)
            && let Some(dot) = file.next(file.ast[*expr].end)
        {
            let message = "Import each name, not `*`".to_owned();
            found.push(file.token_finding("AvoidStarImport", dot.start, message));
        }
    }
    for import in all(file, true) {
        let message = "Import each name, not a module".to_owned();
        found.push(file.token_finding("AvoidModuleImport", import.start, message));
    }
}

fn path<'s>(file: &File<'s>, import: &Import) -> Vec<&'s str> {
    let node = &file.ast[import.name];
    file.tokens(node.start, node.end)
        .iter()
        .step_by(2)
        .map(|token| file.token_text(*token))
        .collect()
}

fn units(path: &[&str]) -> Vec<Vec<u16>> {
    path.iter()
        .map(|part| part.encode_utf16().collect())
        .collect()
}

fn is_before(path: &[&str], other: &[&str]) -> bool {
    if path.iter().chain(other).all(|part| part.is_ascii()) {
        path < other
    } else {
        units(path) < units(other)
    }
}

pub(super) fn import_order(file: &File<'_>, found: &mut Vec<Finding>) {
    let mut before: Option<Import> = None;
    let mut in_static = true;
    let mut highest: Option<Vec<&str>> = None;
    for import in all(file, false) {
        let first = before.is_none();
        let blank = before
            .as_ref()
            .map_or(0, |before| file.blank_lines(before.end, import.start));
        let path = path(file, &import);
        let same_group = import.is_static == in_static;
        let sorted = !same_group
            || highest
                .as_ref()
                .is_none_or(|highest| !is_before(&path, highest));
        let messages = if import.is_static && !in_static {
            [
                Some("Put the static imports before all other imports"),
                None,
            ]
        } else if !same_group {
            let is_apart = first || blank == 1;
            [
                (!is_apart).then_some("Put one blank line between the import groups"),
                None,
            ]
        } else {
            [
                (blank > 0).then_some("Remove the blank line between imports of the same group"),
                (!sorted).then_some("Sort the imports of a group in ASCII order"),
            ]
        };
        for message in messages.into_iter().flatten() {
            found.push(file.token_finding("CustomImportOrder", import.start, message.to_owned()));
        }
        if same_group || in_static {
            if sorted {
                highest = Some(path);
            }
            in_static = import.is_static;
        }
        before = Some(import);
    }
}
