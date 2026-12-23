use crate::ast::{Class, ClassKind, Data, Flags};
use crate::lint::{File, Finding};

pub(super) fn types_and_file(file: &File<'_>, found: &mut Vec<Finding>) {
    let Data::CompilationUnit { types, .. } = file.data(file.root) else {
        return;
    };
    let types: Vec<(u32, &Class<'_>)> = types
        .iter()
        .filter_map(|id| match file.data(*id) {
            Data::Class(class) => Some((file.ast[*id].start, &**class)),
            _ => None,
        })
        .collect();
    let Some((&(first_start, first), others)) = types.split_first() else {
        return;
    };
    if first.kind == ClassKind::Implicit {
        if let Some(token) = file.next(0) {
            let message = "Declare a class, code outside of a class is not allowed".to_owned();
            found.push(file.token_finding("CompactSourceFileNotAllowed", token.start, message));
        }
        return;
    }
    let is_public = |class: &Class<'_>| {
        matches!(file.data(class.modifiers),
            Data::Modifiers { flags, .. } if flags.contains(Flags::PUBLIC))
    };
    let other_public = others.iter().any(|(_, class)| is_public(class));
    let name = file.path.rsplit('/').next().unwrap_or(file.path);
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    if first.name != stem && !other_public {
        let message = format!("Name the file after the type `{}`", first.name);
        found.push(file.token_finding("OuterTypeFilename", first_start, message));
    }
    let skipped = usize::from(!other_public);
    for (start, class) in types.iter().skip(skipped) {
        if !is_public(class) {
            let message = format!("Move the type `{}` to its own file", class.name);
            found.push(file.token_finding("OneTopLevelClass", *start, message));
        }
    }
}

fn is_package_name(name: &str) -> bool {
    let mut parts = name.split('.');
    parts.next().is_some_and(|first| {
        !first.is_empty() && first.bytes().all(|byte| byte.is_ascii_lowercase())
    }) && parts.all(|part| {
        part.starts_with(|first: char| first.is_ascii_lowercase())
            && part
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
    })
}

pub(super) fn package(file: &File<'_>, found: &mut Vec<Finding>) {
    let Data::CompilationUnit {
        package,
        types,
        module,
        ..
    } = file.data(file.root)
    else {
        return;
    };
    let Some(package) = *package else {
        let compact = types.first().is_some_and(
            |id| matches!(file.data(*id), Data::Class(class) if class.kind == ClassKind::Implicit),
        );
        if !compact
            && module.is_none()
            && let Some(token) = file.next(0)
        {
            let message = "Add a package declaration".to_owned();
            found.push(file.token_finding("PackageDeclaration", token.start, message));
        }
        return;
    };
    let Data::Package { name, .. } = file.data(package) else {
        return;
    };
    let node = &file.ast[*name];
    let tokens = file.tokens(node.start, node.end).iter();
    let name: String = tokens.map(|token| file.token_text(*token)).collect();
    if let Some((folder, _)) = file.path.rsplit_once('/')
        && !folder.ends_with(&name.replace('.', "/"))
        && let Some(word) = file.previous(node.start)
    {
        let message = format!("Move the file to the folder of its package `{name}`");
        found.push(file.token_finding("PackageDeclaration", word.start, message));
    }
    if !is_package_name(&name) {
        let message = format!("Write the package name in lower case, without `_`: `{name}`");
        found.push(file.token_finding("PackageName", node.start, message));
    }
}

pub(in super::super) const DIRECTIVES: [&str; 5] =
    ["requires", "exports", "opens", "uses", "provides"];

const fn directive_rank(data: &Data<'_>) -> usize {
    match data {
        Data::Requires { .. } => 0,
        Data::Exports { .. } => 1,
        Data::Opens { .. } => 2,
        Data::Uses { .. } => 3,
        _ => 4,
    }
}

pub(super) fn directive_order(file: &File<'_>, found: &mut Vec<Finding>) {
    directives(file, [0, 1, 2, 3, 4].map(Some), true, found);
}

pub(in super::super) fn directives(
    file: &File<'_>,
    ranks: [Option<usize>; 5],
    in_blocks: bool,
    found: &mut Vec<Finding>,
) {
    let Data::CompilationUnit {
        module: Some(module),
        ..
    } = file.data(file.root)
    else {
        return;
    };
    let Data::Module { directives, .. } = file.data(*module) else {
        return;
    };
    let mut seen = Vec::new();
    let mut last = None;
    for id in directives.iter().copied() {
        let ranked = ranks.get(directive_rank(file.data(id)));
        let Some(rank) = ranked.copied().flatten() else {
            continue;
        };
        let Some((before, previous)) = last.replace((id, rank)) else {
            continue;
        };
        seen.push(previous);
        let start = file.ast[id].start;
        let blank = file.blank_lines(file.ast[before].end, start);
        let message = if rank == previous {
            if blank == 0 || !in_blocks {
                continue;
            }
            "Remove the blank line between module directives of the same kind"
        } else if rank < previous || seen.contains(&rank) {
            "Put the module directives in the order of the rules"
        } else if blank != 1 && in_blocks {
            "Put one blank line between module directives of different kinds"
        } else {
            continue;
        };
        found.push(file.token_finding("ModuleDirectiveOrder", start, message.to_owned()));
    }
}
