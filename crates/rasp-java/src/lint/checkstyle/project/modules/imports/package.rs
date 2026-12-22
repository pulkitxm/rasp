use super::super::super::Check;
use super::super::super::options::Options;
use super::super::super::source::Source;
use super::no_tokens;
use crate::lint::checkstyle::tree::{Kind, Ref};

fn folder(path: &str) -> Option<String> {
    let path = std::path::absolute(path).ok()?;
    let folder = path.parent()?.to_string_lossy();
    Some(folder.replace('\\', "/"))
}

pub(super) fn declaration(options: &mut Options<'_>) -> Check {
    no_tokens(options);
    let matches_folder = options.flag("matchDirectoryStructure", true);
    Box::new(move |source, found| {
        let root = source.tree.root();
        let Some(package) = source.child(root, Kind::PackageDef) else {
            let is_exempt = source.kind(root) == Kind::CompactCompilationUnit
                || source.has(root, Kind::ModuleDef);
            if !is_exempt {
                found.node(source, root, "Add a package declaration");
            }
            return;
        };
        let name = source.join(&source.full_name(package)).replace('.', "/");
        if matches_folder && folder(source.file.path).is_some_and(|folder| !folder.ends_with(&name))
        {
            found.node(
                source,
                package,
                "Move the file to the folder of its package",
            );
        }
    })
}

const TYPES: [Kind; 5] = [
    Kind::ClassDef,
    Kind::InterfaceDef,
    Kind::EnumDef,
    Kind::AnnotationDef,
    Kind::RecordDef,
];

pub(super) fn outer_type_filename(options: &mut Options<'_>) -> Check {
    no_tokens(options);
    Box::new(|source, found| {
        let root = source.tree.root();
        if source.kind(root) == Kind::CompactCompilationUnit {
            return;
        }
        let types = source.tree.children(root);
        let mut types = types.filter(|child| TYPES.contains(&source.kind(*child)));
        let Some(first) = types.next() else {
            return;
        };
        let is_public = |at: Ref| source.has_modifier(at, Kind::LiteralPublic);
        let name = source.name(first);
        if name != stem(source) && !types.any(is_public) {
            found.node(source, first, format!("Name the file after `{name}`"));
        }
    })
}

fn stem<'f>(source: &Source<'f, '_>) -> &'f str {
    let path = source.file.path;
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    name.rsplit_once('.').map_or(name, |(stem, _)| stem)
}
