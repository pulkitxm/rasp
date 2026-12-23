mod references;

use std::collections::HashSet;

use super::super::comments::javadocs;
use super::super::report::{Kind, report};
use super::super::tree;
use super::super::types::{ClassId, FieldId, MethodId, NameKind, Scope, Variable, access};
use super::super::{File, Violation};
use crate::ast::{Data, Id};

const RULE: Kind = ("UnnecessaryImport", 4);
const IMPLICIT: &str = "java.lang";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Group {
    Single,
    Demand,
    Module,
}

struct Import {
    node: Id,
    name: String,
    is_static: bool,
    group: Group,
    is_used: bool,
}

impl Import {
    fn simple(&self) -> &str {
        self.name.rsplit('.').next().unwrap_or_default()
    }

    fn package(&self) -> Option<&str> {
        match self.group {
            Group::Module => None,
            Group::Demand => Some(&self.name),
            Group::Single => Some(self.name.rsplit_once('.').map_or("", |(owner, _)| owner)),
        }
    }

    fn is_single(&self) -> bool {
        self.group == Group::Single
    }

    fn is_on_demand(&self, is_static: bool) -> bool {
        self.group == Group::Demand && self.is_static == is_static
    }

    fn shown(&self) -> String {
        if self.group == Group::Demand {
            format!("{}.*", self.name)
        } else {
            self.name.clone()
        }
    }
}

struct Symbol {
    name: String,
    package: String,
    owner: Option<ClassId>,
    is_static: bool,
}

struct Usage<'f, 's> {
    file: &'f File<'s>,
    imports: Vec<Import>,
}

pub(super) fn unnecessary(file: &File<'_>, found: &mut Vec<Violation>) {
    let Data::CompilationUnit {
        imports, package, ..
    } = file.data(file.root)
    else {
        return;
    };
    if imports.is_empty() {
        return;
    }
    let here = package.map_or_else(String::new, |package| match file.data(package) {
        Data::Package { name, .. } => dotted(file, *name),
        _ => String::new(),
    });
    let mut say = |node: Id, message: String| {
        report(file, found, RULE, tree::span(file, node), message);
    };
    let mut usage = Usage {
        file,
        imports: Vec::new(),
    };
    let mut seen = HashSet::new();
    for node in imports {
        let Some(import) = read(file, *node) else {
            continue;
        };
        if seen.insert((import.name.clone(), import.group, import.is_static)) {
            usage.imports.push(import);
        } else {
            say(*node, format!("Duplicate import '{}'", import.shown()));
        }
    }
    let implicit: Vec<bool> = usage
        .imports
        .iter()
        .map(|import| {
            import.is_single() && import.package() == Some(IMPLICIT) && !hides(file, import)
        })
        .collect();
    usage.visit();
    usage.visit_comments();
    for (import, is_implicit) in usage.imports.iter().zip(implicit) {
        let shown = import.shown();
        if !import.is_used {
            let kind = match (import.group, import.is_static) {
                (Group::Module, _) => "module ",
                (_, true) => "static ",
                _ => "",
            };
            say(import.node, format!("Unused {kind}import '{shown}'"));
            continue;
        }
        if is_implicit {
            let message = format!("Unnecessary import from the java.lang package '{shown}'");
            say(import.node, message);
        }
        if import.package() == Some(&here) {
            let message = format!("Unnecessary import from the current package '{shown}'");
            say(import.node, message);
        }
    }
}

pub(super) fn dotted(file: &File<'_>, name: Id) -> String {
    let (start, end) = tree::span(file, name);
    let tokens = file.tokens(start, end).iter();
    tokens.map(|token| file.token_text(*token)).collect()
}

fn read(file: &File<'_>, node: Id) -> Option<Import> {
    let Data::Import {
        is_static,
        is_module,
        name,
    } = *file.data(node)
    else {
        return None;
    };
    let mut name = dotted(file, name);
    let group = if is_module {
        Group::Module
    } else if name.ends_with(".*") {
        name.truncate(name.len() - 2);
        Group::Demand
    } else {
        Group::Single
    };
    Some(Import {
        node,
        name,
        is_static,
        group,
        is_used: false,
    })
}

fn hides(file: &File<'_>, import: &Import) -> bool {
    let scopes = file.types().unit_scopes(import.simple(), 2);
    matches!(scopes.as_slice(), [(Scope::Single, _), (next, _)] if *next != Scope::JavaLang)
}

impl<'s> Usage<'_, 's> {
    fn visit(&mut self) {
        let file = self.file;
        for (id, node) in file.nodes() {
            match &node.data {
                Data::Identifier { name } => {
                    if file.types().is_type(id) || is_in_module(file, id) {
                        self.visit_type(id, name);
                    } else {
                        self.visit_name(id, name);
                    }
                }
                Data::MethodInvocation { .. } => {
                    if let Some((None, name, _)) = tree::called(file, id) {
                        self.visit_call(id, name);
                    }
                }
                _ => {}
            }
        }
    }

    fn visit_type(&mut self, id: Id, name: &'s str) {
        let types = self.file.types();
        let found = if types.is_type(id) || !is_in_module(self.file, id) {
            types.named_class(id)
        } else {
            types.type_scope(id, name).and_then(|(_, found)| {
                let class = types.class_of(*found.first()?)?;
                Some((class, false))
            })
        };
        if let Some((class, false)) = found
            && let Some((scope, _)) = types.type_scope(id, name)
        {
            self.settle(scope, false, || class_symbol(self.file, class));
        }
    }

    fn visit_name(&mut self, id: Id, name: &'s str) {
        let types = self.file.types();
        match types.name_kind(id) {
            NameKind::Type => self.visit_type(id, name),
            NameKind::Unresolved if is_ambiguous(self.file, id) => self.record_failed(name, false),
            NameKind::Variable if self.may_need_static(name) => match types.reference(id) {
                None => self.record_failed(name, true),
                Some(Variable::Field { field, .. }) => self.visit_field(id, name, field),
                Some(Variable::Local(_)) => {}
            },
            _ => {}
        }
    }

    fn visit_field(&mut self, id: Id, name: &'s str, field: FieldId) {
        let types = self.file.types();
        let field = types.field(field);
        if field.flags & access::STATIC == 0 || is_enum_label(self.file, id) {
            return;
        }
        if let Some((scope, _)) = types.variable_scope(id, name) {
            self.settle(scope, true, || Symbol {
                name: field.name,
                package: types.class(field.owner).package,
                owner: Some(field.owner),
                is_static: true,
            });
        }
    }

    fn visit_call(&mut self, id: Id, name: &'s str) {
        if !self.may_need_static(name) {
            return;
        }
        let types = self.file.types();
        let call = types.call(id);
        if call.is_failed || call.sig.sym == MethodId::UNRESOLVED {
            self.record_failed(name, true);
            return;
        }
        if let Some(scope) = types.method_scope(id, name, call.sig.sym) {
            let method = types.method(call.sig.sym);
            self.settle(scope, true, || Symbol {
                name: method.name,
                package: types.class(method.owner).package,
                owner: Some(method.owner),
                is_static: method.flags & access::STATIC != 0,
            });
        }
    }

    fn may_need_static(&self, name: &str) -> bool {
        self.imports.iter().any(|import| {
            import.is_static && !import.is_used && (!import.is_single() || import.simple() == name)
        })
    }

    fn mark(&mut self, is_meant: impl Fn(&Import) -> bool) -> bool {
        let mut has_any = false;
        for import in &mut self.imports {
            if !import.is_used && is_meant(import) {
                import.is_used = true;
                has_any = true;
            }
        }
        has_any
    }

    fn record_failed(&mut self, name: &str, only_static: bool) {
        let is_named = self.mark(|import| {
            import.is_single() && (!only_static || import.is_static) && import.simple() == name
        });
        if !is_named {
            _ = self
                .mark(|import| import.group == Group::Demand && (import.is_static || !only_static));
        }
    }

    fn settle(&mut self, scope: Scope, only_static: bool, symbol: impl FnOnce() -> Symbol) {
        let is_open = |is_meant: &dyn Fn(&Import) -> bool| {
            self.imports
                .iter()
                .any(|import| !import.is_used && is_meant(import))
        };
        match scope {
            Scope::Single if is_open(&Import::is_single) => {
                let symbol = symbol();
                _ = self.mark(|import| {
                    import.is_single()
                        && (import.is_static || !only_static)
                        && import.simple() == symbol.name
                });
            }
            Scope::OnDemand if is_open(&|import| import.group == Group::Demand) => {
                let symbol = symbol();
                let file = self.file;
                for is_static in [false, true] {
                    let has_any = (is_static || !only_static)
                        && self.mark(|import| {
                            import.is_on_demand(is_static) && brings(file, import, &symbol)
                        });
                    if has_any {
                        break;
                    }
                }
            }
            _ => {}
        }
    }

    fn visit_comments(&mut self) {
        if self.imports.iter().all(|import| import.is_used) {
            return;
        }
        for doc in javadocs(self.file) {
            let text = references::filtered(self.file.text(doc.start, doc.end));
            for reference in references::all(&text) {
                if let Some(name) = reference.name {
                    self.refer(name);
                }
                for param in reference.params() {
                    self.refer(param);
                }
                if !self
                    .imports
                    .iter()
                    .any(|import| import.is_single() && !import.is_used)
                {
                    return;
                }
            }
        }
    }

    fn refer(&mut self, name: &str) {
        let first = name.split('.').next().unwrap_or_default();
        _ = self.mark(|import| import.is_single() && import.simple() == first);
        if name.is_empty() {
            return;
        }
        let types = self.file.types();
        _ = self.mark(|import| {
            import.is_on_demand(false) && {
                let name = name.replace(char::is_whitespace, "");
                types
                    .find_class(&format!("{}.{name}", import.name))
                    .is_some()
            }
        });
        _ = self.mark(|import| {
            import.is_on_demand(true)
                && types
                    .find_class(&import.name)
                    .is_some_and(|class| types.member_class(class, name).is_some())
        });
    }
}

fn class_symbol(file: &File<'_>, class: ClassId) -> Symbol {
    let info = file.types().class(class);
    Symbol {
        name: info.simple,
        package: info.package,
        owner: file.types().outer_class(class),
        is_static: info.flags & access::STATIC != 0,
    }
}

fn brings(file: &File<'_>, import: &Import, symbol: &Symbol) -> bool {
    let types = file.types();
    let Some(owner) = symbol.owner else {
        return import.name == symbol.package;
    };
    if types.class(owner).canonical.as_deref() == Some(&import.name) {
        return !import.is_static || symbol.is_static;
    }
    types
        .find_binary(&import.name)
        .is_none_or(|class| types.is_below(class, owner))
}

pub(super) fn is_in_module(file: &File<'_>, id: Id) -> bool {
    let root = file.data(file.root);
    if !matches!(
        root,
        Data::CompilationUnit {
            module: Some(_),
            ..
        }
    ) {
        return false;
    }
    let mut child = id;
    for above in file.ancestors(id) {
        match file.data(above) {
            Data::MemberSelect { .. } => child = above,
            Data::Uses { name } => return *name == child,
            Data::Provides { .. } => return true,
            _ => return false,
        }
    }
    false
}

fn is_ambiguous(file: &File<'_>, id: Id) -> bool {
    let mut above = file.parent(id);
    while let Some(node) = above {
        if !matches!(file.data(node), Data::MemberSelect { .. }) {
            return true;
        }
        match file.types().name_kind(node) {
            NameKind::Unresolved => above = file.parent(node),
            NameKind::Type => return false,
            _ => return true,
        }
    }
    true
}

fn is_enum_label(file: &File<'_>, id: Id) -> bool {
    let Some(label) = tree::parent(file, id) else {
        return false;
    };
    if !matches!(file.data(label), Data::ConstantCaseLabel { .. }) {
        return false;
    }
    let switch = file.ancestors(label).nth(1).map(|switch| file.data(switch));
    let Some(Data::Switch { selector, .. } | Data::SwitchExpression { selector, .. }) = switch
    else {
        return false;
    };
    let types = file.types();
    let class = types.class_of(types.type_of(*selector));
    class.is_some_and(|class| types.class(class).flags & access::ENUM != 0)
}
