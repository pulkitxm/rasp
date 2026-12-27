use std::collections::BTreeSet;

use super::super::super::super::tree::{Kind, Ref};
use super::super::super::Check;
use super::super::super::options::{Kinds, Options};
use super::super::super::pattern::Pattern;
use super::super::super::source::{Found, Source};

const PRIMITIVES: [Kind; 9] = [
    Kind::LiteralVoid,
    Kind::LiteralBoolean,
    Kind::LiteralByte,
    Kind::LiteralChar,
    Kind::LiteralShort,
    Kind::LiteralInt,
    Kind::LiteralLong,
    Kind::LiteralFloat,
    Kind::LiteralDouble,
];

struct Rule {
    kinds: Kinds,
    names: BTreeSet<String>,
    legal: Vec<String>,
    ignored: Vec<String>,
    overrides: [String; 2],
    modifiers: Kinds,
    abstracts: Option<Pattern>,
}

pub(super) fn illegal_type(options: &mut Options<'_>) -> Check {
    let names = options.words(
        "illegalClassNames",
        "HashMap, HashSet, LinkedHashMap, LinkedHashSet, TreeMap, TreeSet, java.util.HashMap, \
         java.util.HashSet, java.util.LinkedHashMap, java.util.LinkedHashSet, java.util.TreeMap, \
         java.util.TreeSet",
    );
    let format = options.pattern("illegalAbstractClassNameFormat", "^(.*[.])?Abstract.*$");
    let rule = Rule {
        kinds: options.tokens(
            &[
                Kind::AnnotationFieldDef,
                Kind::ClassDef,
                Kind::InterfaceDef,
                Kind::MethodCall,
                Kind::MethodDef,
                Kind::MethodRef,
                Kind::ParameterDef,
                Kind::VariableDef,
                Kind::PatternVariableDef,
                Kind::RecordDef,
                Kind::RecordComponentDef,
                Kind::RecordPatternDef,
            ],
            &[],
        ),
        names: names.into_iter().collect(),
        legal: options.words("legalAbstractClassNames", ""),
        ignored: options.words("ignoredMethodNames", "getEnvironment, getInitialContext"),
        overrides: ["Override".to_owned(), "java.lang.Override".to_owned()],
        modifiers: options.any_kinds("memberModifiers", ""),
        abstracts: options
            .flag("validateAbstractClassNames", false)
            .then_some(format),
    };
    Box::new(move |source, found| {
        let imported: BTreeSet<String> = source
            .all(Kind::Import)
            .filter_map(|import| source.child(import, Kind::Dot))
            .filter(|name| !source.has(*name, Kind::Star))
            .map(|name| source.dotted(name))
            .filter(|name| rule.names.contains(name))
            .filter_map(|name| name.rsplit('.').next().map(str::to_owned))
            .collect();
        let types = Types {
            rule: &rule,
            source,
            imported,
        };
        for at in source.tree.walk() {
            if rule.kinds.has(source.kind(at)) {
                types.visit(at, found);
            }
        }
    })
}

struct Types<'a, 'f, 's> {
    rule: &'a Rule,
    source: &'a Source<'f, 's>,
    imported: BTreeSet<String>,
}

impl Types<'_, '_, '_> {
    fn visit(&self, at: Ref, found: &mut Found<'_>) {
        let source = self.source;
        match source.kind(at) {
            Kind::MethodCall | Kind::MethodRef => self.arguments(at, found),
            Kind::RecordComponentDef | Kind::RecordPatternDef => self.declared(at, found),
            Kind::ParameterDef => {
                let method = source
                    .parent(at)
                    .and_then(|parameters| source.parent(parameters))
                    .filter(|method| source.kind(*method) == Kind::MethodDef);
                if method.is_some_and(|method| self.is_checked(method)) {
                    self.declared(at, found);
                }
            }
            _ if !self.is_checked(at) => {}
            Kind::ClassDef | Kind::InterfaceDef | Kind::RecordDef => {
                self.parameters(at, found);
                for clause in [Kind::ExtendsClause, Kind::ImplementsClause] {
                    if let Some(clause) = source.child(at, clause) {
                        self.supertypes(clause, found);
                    }
                }
            }
            _ => {
                self.parameters(at, found);
                self.declared(at, found);
            }
        }
    }

    fn is_checked(&self, at: Ref) -> bool {
        let source = self.source;
        let is_ignored = source.kind(at) == Kind::MethodDef
            && (source.is_annotated(at, &self.rule.overrides)
                || self.rule.ignored.iter().any(|name| name == source.name(at)));
        let modifiers = source.child(at, Kind::Modifiers);
        let is_member = self.rule.modifiers.is_empty()
            || modifiers.is_some_and(|all| {
                let mut all = source.children(all);
                all.any(|modifier| self.rule.modifiers.has(source.kind(modifier)))
            });
        !is_ignored && is_member
    }

    fn declared(&self, at: Ref, found: &mut Found<'_>) {
        if let Some(ty) = self.source.child(at, Kind::Type) {
            self.type_of(ty, found);
        }
    }

    fn type_of(&self, at: Ref, found: &mut Found<'_>) {
        let source = self.source;
        let is_plain_array =
            source.has(at, Kind::ArrayDeclarator) && !source.has(at, Kind::TypeArguments);
        if let Some(name) = source.first(at).filter(|_| !is_plain_array) {
            self.name(name, found);
        }
        self.arguments(at, found);
    }

    fn arguments(&self, at: Ref, found: &mut Found<'_>) {
        let source = self.source;
        let own = source.child(at, Kind::TypeArguments);
        let dotted = || {
            let name = source.child(at, Kind::Dot)?;
            source.child(name, Kind::TypeArguments)
        };
        if let Some(all) = own.or_else(dotted) {
            self.each_argument(all, found);
        }
    }

    fn each_argument(&self, all: Ref, found: &mut Found<'_>) {
        let source = self.source;
        for argument in source.children(all) {
            if source.kind(argument) != Kind::TypeArgument {
                continue;
            }
            self.type_of(argument, found);
            for bound in [Kind::TypeUpperBounds, Kind::TypeLowerBounds] {
                if let Some(bound) = source.child(argument, bound) {
                    self.type_of(bound, found);
                }
            }
        }
    }

    fn parameters(&self, at: Ref, found: &mut Found<'_>) {
        let source = self.source;
        let all = source.child(at, Kind::TypeParameters);
        for parameter in all.into_iter().flat_map(|all| source.children(all)) {
            if source.kind(parameter) != Kind::TypeParameter {
                continue;
            }
            if let Some(name) = source.first(parameter) {
                self.name(name, found);
            }
            if let Some(bounds) = source.child(parameter, Kind::TypeUpperBounds) {
                self.type_of(bounds, found);
            }
        }
    }

    fn supertypes(&self, clause: Ref, found: &mut Found<'_>) {
        for at in self.source.children(clause) {
            match self.source.kind(at) {
                Kind::Ident => self.name(at, found),
                Kind::TypeArguments => self.each_argument(at, found),
                _ => {}
            }
        }
    }

    fn name(&self, at: Ref, found: &mut Found<'_>) {
        let kind = self.source.kind(at);
        let is_named = matches!(kind, Kind::Ident | Kind::Dot);
        if !is_named && !PRIMITIVES.contains(&kind) {
            return;
        }
        let name = if is_named {
            self.source.dotted(at)
        } else {
            self.source.text(at).to_owned()
        };
        if !name.contains('@') && self.is_illegal(&name) {
            let first = self.source.leftmost(at);
            found.token(first, format!("Use another type than `{name}`"));
        }
    }

    fn is_illegal(&self, name: &str) -> bool {
        let short = name.rsplit('.').next().unwrap_or(name);
        let is_abstract = self
            .rule
            .abstracts
            .as_ref()
            .is_some_and(|format| format.finds(name));
        self.rule.names.contains(name)
            || self.rule.names.contains(short)
            || self.imported.contains(short)
            || (is_abstract && !self.rule.legal.iter().any(|legal| legal == name))
    }
}
