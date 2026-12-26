use super::super::super::Check;
use super::super::super::options::Options;
use super::super::super::source::{Found, Source};
use super::docs::references;
use super::{Import, imports, no_tokens};
use crate::lint::checkstyle::javadoc::{Docs, tree::Doc};
use crate::lint::checkstyle::tree::{Kind, Ref};
use std::collections::{HashMap, HashSet};

pub(super) fn build(options: &mut Options<'_>) -> Check {
    no_tokens(options);
    let reads_docs = options.flag("processJavadoc", true);
    Box::new(move |source, found| {
        let mut imports = imports(source);
        imports.retain(|import| !import.is_star() && import.kind != Kind::ModuleImport);
        let mut names = Names::new(source, &imports);
        names.code(source);
        if reads_docs {
            names.docs(source, found);
        }
        for import in imports {
            if (!names.used.contains(simple_name(source, &import))
                || is_from_java_lang(&import.name))
                && let Some(first) = import.parts.first()
            {
                let message = format!("The import `{}` is not used", import.name);
                found.node(source, *first, message);
            }
        }
    })
}

fn is_from_java_lang(name: &str) -> bool {
    name.strip_prefix("java.lang.")
        .is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|byte| byte.is_ascii_alphabetic()))
}

fn simple_name<'s>(source: &Source<'_, 's>, import: &Import) -> &'s str {
    import.parts.last().map_or("", |last| source.text(*last))
}

struct Names<'s> {
    wanted: HashSet<&'s str>,
    hidden: HashMap<&'s str, Vec<(u32, u32)>>,
    used: HashSet<&'s str>,
}

impl<'s> Names<'s> {
    fn new(source: &Source<'_, 's>, imports: &[Import]) -> Self {
        let names = imports.iter().map(|import| simple_name(source, import));
        let mut names = Self {
            wanted: names.collect(),
            hidden: HashMap::new(),
            used: HashSet::new(),
        };
        for at in source.tree.walk() {
            if is_type(source.kind(at)) && names.wanted.contains(source.name(at)) {
                let scope = scope(source, at);
                names.hidden.entry(source.name(at)).or_default().push(scope);
            }
        }
        for scopes in names.hidden.values_mut() {
            scopes.sort_unstable();
            scopes.dedup_by(|inner, outer| inner.1 <= outer.1);
        }
        names
    }

    fn add(&mut self, name: &str, at: u32) {
        let Some(name) = self.wanted.get(name) else {
            return;
        };
        let is_hidden = self.hidden.get(name).is_some_and(|scopes| {
            let next = scopes.partition_point(|(start, _)| *start <= at);
            next > 0 && at < scopes[next - 1].1
        });
        if !is_hidden {
            self.used.insert(name);
        }
    }

    fn code(&mut self, source: &Source<'_, 's>) {
        for at in source.tree.walk() {
            if source.kind(at) == Kind::Ident && is_use(source, at) {
                self.add(source.text(at), source.start(at));
            }
        }
    }

    fn docs(&mut self, source: &Source<'_, 's>, found: &mut Found<'_>) {
        let file = source.file;
        let docs = Docs::new(file);
        let mut line = 0;
        for (index, comment) in file.lexed.comments.iter().enumerate() {
            if !docs.is_valid(index) || file.line(comment.start) == line {
                continue;
            }
            line = file.line(comment.start);
            match Doc::parse(file, comment.start + 3, comment.end - 2) {
                Ok(doc) => references(&doc, &mut |name| self.add(name, comment.start)),
                Err(at) => {
                    let message = "The Javadoc comment has a syntax error here";
                    found.line(file.line(at), message);
                }
            }
        }
    }
}

fn is_type(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::ClassDef | Kind::InterfaceDef | Kind::EnumDef | Kind::RecordDef | Kind::AnnotationDef
    )
}

fn scope(source: &Source<'_, '_>, declaration: Ref) -> (u32, u32) {
    let mut above = source.tree.ancestors(declaration);
    let block = above.find(|at| matches!(source.kind(*at), Kind::Slist | Kind::Objblock));
    let Some(block) = block else {
        return (0, u32::MAX);
    };
    (source.leftmost(block), source.end(source.deepest(block)))
}

fn is_use(source: &Source<'_, '_>, ident: Ref) -> bool {
    match source.parent_kind(ident) {
        Some(Kind::Dot) => {
            let before = source.previous(ident).map(|before| source.kind(before));
            source.next(ident).is_some() && before != Some(Kind::Dot)
        }
        Some(Kind::MethodRef) => source.previous(ident).is_none(),
        Some(Kind::MethodDef) => false,
        _ => true,
    }
}
