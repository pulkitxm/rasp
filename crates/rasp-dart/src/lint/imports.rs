use std::collections::HashSet;
use std::path::PathBuf;

use super::rules::directives;
use super::uris::Uri;
use super::{Linter, comments};
use crate::ast::{Node, NodeId, NodeList};
use crate::config::Presence;
use crate::project::Project;

const PACKAGE_IMPORTS: &str = "always_use_package_imports";
const CONDITIONAL: &str = "conditional_uri_does_not_exist";
const DEPENDENCIES: &str = "depend_on_referenced_packages";
const ORDER: &str = "directives_ordering";
const IMPLEMENTATION: &str = "implementation_imports";
const SIMPLE: &str = "simple_directive_paths";
const WITHOUT_DEPENDENCY: &str = "flutter_gen";
const DART: &str = "dart:";
const PACKAGE: &str = "package:";
const DART_LIBRARIES: &str = "_http _internal _js_annotations _js_types _wasm async cli collection concurrent convert core developer ffi html indexed_db io isolate js js_interop js_interop_unsafe js_util math mirrors nativewrappers svg typed_data web_audio web_gl";

#[derive(Debug)]
struct Link {
    start: u32,
    end: u32,
    uri: Option<String>,
}

impl Link {
    fn starts_with(&self, start: &str) -> bool {
        self.uri.as_ref().is_some_and(|uri| uri.starts_with(start))
    }

    fn is_absolute(&self) -> bool {
        self.uri.as_ref().is_some_and(|uri| uri.contains(':'))
    }
}

struct Placed {
    project: Project,
    library: Option<String>,
    file: Option<String>,
}

impl Placed {
    fn is_in_library_folder(&self) -> bool {
        self.library
            .as_ref()
            .is_some_and(|path| path.starts_with("lib/"))
    }
}

fn sorting_key(uri: &str) -> (&str, Option<&str>) {
    uri.split_once('/')
        .map_or((uri, None), |(package, rest)| (package, Some(rest)))
}

pub(super) fn is_after(first: &str, second: &str) -> bool {
    let compares_packages = first.starts_with(PACKAGE) && second.starts_with(PACKAGE)
        || first.starts_with('/')
        || second.starts_with('/');
    let (left, right) = (sorting_key(first), sorting_key(second));
    if compares_packages && left.1.is_some() && right.1.is_some() {
        left.0
            .encode_utf16()
            .cmp(right.0.encode_utf16())
            .then_with(|| {
                let rest = |key: Option<&str>| key.unwrap_or_default().encode_utf16().collect();
                let (left, right): (Vec<u16>, Vec<u16>) = (rest(left.1), rest(right.1));
                left.cmp(&right)
            })
            .is_gt()
    } else {
        first.encode_utf16().gt(second.encode_utf16())
    }
}

impl Linter<'_> {
    pub(super) fn imported_files(&mut self) {
        self.order();
        let rules = [
            PACKAGE_IMPORTS,
            CONDITIONAL,
            DEPENDENCIES,
            IMPLEMENTATION,
            SIMPLE,
        ];
        let ast = self.ast;
        if directives(ast).next().is_none() || !rules.iter().any(|rule| self.is_enabled(rule)) {
            return;
        }
        let placed = self.placed();
        for directive in directives(ast) {
            let (uri, configurations) = match ast.node(directive) {
                Node::ImportDirective(import) => (Some(import.uri), import.configurations),
                Node::ExportDirective(export) => (Some(export.uri), export.configurations),
                Node::PartDirective(part) => (Some(part.uri), part.configurations),
                Node::PartOfDirective(part) => (part.uri, NodeList::default()),
                _ => continue,
            };
            let Some(node) = uri else {
                continue;
            };
            let text = ast.string_value(node).unwrap_or_default();
            self.simple_path(&placed, node, &text);
            for &configuration in ast.list(configurations) {
                if let Node::Configuration(configuration) = ast.node(configuration) {
                    let text = ast.string_value(configuration.uri).unwrap_or_default();
                    self.simple_path(&placed, configuration.uri, &text);
                    self.conditional_uri(configuration.uri, &text);
                }
            }
            match ast.node(directive) {
                Node::ImportDirective(_) => {
                    self.package_import(&placed, node, &text);
                    self.implementation_import(&placed, node, &text);
                    self.dependency(&placed, node, &text);
                }
                Node::ExportDirective(_) => self.dependency(&placed, node, &text),
                _ => {}
            }
        }
    }

    fn placed(&self) -> Placed {
        let library: Option<PathBuf> = self.library_of_part();
        let library = library.as_deref().unwrap_or(self.path);
        let project = self.settings.project_of(library);
        let within = |path: &std::path::Path| {
            let path = path.strip_prefix(project.folder.as_deref()?).ok()?;
            let names: Vec<_> = path
                .components()
                .map(|part| part.as_os_str().to_string_lossy())
                .collect();
            Some(names.join("/"))
        };
        Placed {
            library: within(library),
            file: within(self.path),
            project,
        }
    }

    pub(super) fn is_in_library_folder(&self) -> bool {
        self.placed().is_in_library_folder()
    }

    fn package_import(&mut self, placed: &Placed, node: NodeId, uri: &str) {
        if placed.is_in_library_folder() && Uri::new(uri).is_some_and(|uri| uri.scheme.is_none()) {
            self.report_node(
                PACKAGE_IMPORTS,
                node,
                "Use 'package:' imports for files in the 'lib' directory.",
            );
        }
    }

    fn implementation_import(&mut self, placed: &Placed, node: NodeId, uri: &str) {
        let Some((package, path)) = uri
            .strip_prefix(PACKAGE)
            .and_then(|uri| uri.split_once('/'))
        else {
            return;
        };
        if !self.is_enabled(IMPLEMENTATION)
            || !placed.is_in_library_folder()
            || !path.starts_with("src/")
            || placed.project.is_named(package)
        {
            return;
        }
        match self.settings.presence(package) {
            Presence::Present => self.report_node(
                IMPLEMENTATION,
                node,
                "Import of a library in the 'lib/src' directory of another package.",
            ),
            Presence::Absent => {}
            Presence::Unknown => self.mark_uncertain(IMPLEMENTATION, node),
        }
    }

    fn dependency(&mut self, placed: &Placed, node: NodeId, uri: &str) {
        let Some((package, _)) = uri
            .strip_prefix(PACKAGE)
            .and_then(|uri| uri.split_once('/'))
        else {
            return;
        };
        if !self.is_enabled(DEPENDENCIES) || package == WITHOUT_DEPENDENCY {
            return;
        }
        let is_public = placed.library.as_deref().is_some_and(|path| {
            path.starts_with("lib/")
                || path.starts_with("bin/")
                || matches!(path, "hook/build.dart" | "hook/link.dart")
        });
        match placed.project.depends_on(package, !is_public) {
            Some(false) => self.report_node(
                DEPENDENCIES,
                node,
                format!(
                    "The imported package '{package}' isn't a dependency of the importing package."
                ),
            ),
            Some(true) => {}
            None => self.mark_uncertain(DEPENDENCIES, node),
        }
    }

    fn conditional_uri(&mut self, node: NodeId, uri: &str) {
        if !self.is_enabled(CONDITIONAL) {
            return;
        }
        let exists = match uri.strip_prefix(DART) {
            Some("ui" | "ui_web") => Presence::Unknown,
            Some(name) if DART_LIBRARIES.split(' ').any(|known| known == name) => Presence::Present,
            Some(name) if name.starts_with('_') => Presence::Unknown,
            Some(_) => Presence::Absent,
            None => self.settings.file_presence(uri, self.path),
        };
        match exists {
            Presence::Present => {}
            Presence::Absent => self.report_node(
                CONDITIONAL,
                node,
                format!("The target of the conditional URI '{uri}' doesn't exist."),
            ),
            Presence::Unknown => self.mark_uncertain(CONDITIONAL, node),
        }
    }

    fn simple_path(&mut self, placed: &Placed, node: NodeId, text: &str) {
        if !self.is_enabled(SIMPLE) || text.is_empty() {
            return;
        }
        let Some(uri) = Uri::new(text) else {
            return;
        };
        let library = placed.file.as_deref().and_then(|file| {
            let name = placed.project.name()?;
            Some((name, file.strip_prefix("lib")?))
        });
        let whole = self.path.to_string_lossy().replace('\\', "/");
        let (package, file) = library
            .filter(|(_, file)| file.starts_with('/'))
            .unwrap_or(("", &whole));
        match uri.is_simple(text, package, file) {
            Some(false) => {
                self.report_node(SIMPLE, node, "Use the simplest path for the directive.");
            }
            Some(true) => {}
            None => self.mark_uncertain(SIMPLE, node),
        }
    }

    fn directive_link(&self, directive: NodeId) -> Link {
        let ast = self.ast;
        let start = ast.offset(directive);
        let doc = comments::of(ast, directive);
        let first = doc.and_then(|doc| Some(doc.comments.first()?.offset));
        Link {
            start: first.map_or(start, |first| first.min(start)),
            end: ast.end_offset(directive),
            uri: None,
        }
    }

    fn order(&mut self) {
        if !self.is_enabled(ORDER) {
            return;
        }
        let ast = self.ast;
        let link = |directive: NodeId, uri: NodeId| Link {
            uri: ast.string_value(uri),
            ..self.directive_link(directive)
        };
        let mut imports = Vec::new();
        let mut exports = Vec::new();
        for directive in directives(ast) {
            match ast.node(directive) {
                Node::ImportDirective(import) => imports.push(link(directive, import.uri)),
                Node::ExportDirective(export) => exports.push(link(directive, export.uri)),
                _ => {}
            }
        }
        let documented = directives(ast)
            .find(|&directive| {
                matches!(
                    ast.node(directive),
                    Node::LibraryDirective(_) | Node::PartOfDirective(_)
                )
            })
            .and_then(|directive| comments::of(ast, directive));
        let doc_imports: Vec<Link> = documented
            .map(|doc| comments::doc_imports(&ast.source, &doc))
            .into_iter()
            .flatten()
            .map(|(start, end, uri)| Link {
                start,
                end,
                uri: Some(uri),
            })
            .collect();
        let mut reported = HashSet::new();
        let sections = [
            (&imports, "import"),
            (&exports, "export"),
            (&doc_imports, "@docImport"),
        ];
        for (links, kind) in sections {
            let is_dart = |link: &&Link| link.starts_with(DART);
            for link in links.iter().skip_while(is_dart).filter(is_dart) {
                self.misplaced(
                    &mut reported,
                    link,
                    &format!("Place 'dart:' {kind}s before other {kind}s."),
                );
            }
        }
        for (links, kind) in sections {
            let late = links
                .iter()
                .filter(|link| !link.starts_with(DART))
                .skip_while(|link| link.is_absolute())
                .filter(|link| link.starts_with(PACKAGE));
            for link in late {
                let message = format!("Place 'package:' {kind}s before relative {kind}s.");
                self.misplaced(&mut reported, link, &message);
            }
        }
        self.early_exports(&mut reported);
        for (links, _) in sections {
            for is_of_section in [
                (|link: &Link| link.starts_with(DART)) as fn(&Link) -> bool,
                |link| !link.is_absolute(),
                |link| link.starts_with(PACKAGE),
            ] {
                let section: Vec<&Link> = links.iter().filter(|link| is_of_section(link)).collect();
                for pair in section.windows(2) {
                    if let (Some(first), Some(second)) = (&pair[0].uri, &pair[1].uri)
                        && is_after(first, second)
                    {
                        self.misplaced(
                            &mut reported,
                            pair[1],
                            "Sort directive sections alphabetically.",
                        );
                    }
                }
            }
        }
    }

    fn early_exports(&mut self, reported: &mut HashSet<u32>) {
        let ast = self.ast;
        let all: Vec<NodeId> = directives(ast).collect();
        let is_export =
            |directive: &NodeId| matches!(ast.node(*directive), Node::ExportDirective(_));
        let early: Vec<NodeId> = all
            .into_iter()
            .rev()
            .skip_while(|&directive| matches!(ast.node(directive), Node::PartDirective(_)))
            .skip_while(is_export)
            .filter(is_export)
            .collect();
        for directive in early {
            let link = self.directive_link(directive);
            self.misplaced(
                reported,
                &link,
                "Specify exports in a separate section after all imports.",
            );
        }
    }

    fn misplaced(&mut self, reported: &mut HashSet<u32>, link: &Link, message: &str) {
        if reported.insert(link.start) {
            self.report(ORDER, link.start, link.end, message);
        }
    }
}
