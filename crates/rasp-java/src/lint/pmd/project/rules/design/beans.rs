use std::collections::BTreeMap;

use crate::ast::{Class, ClassKind, Data, Flags, Id, Method};
use crate::lint::checkstyle::project::Options;
use crate::lint::pmd::errorprone::list;
use crate::lint::pmd::project::Check;
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::tree;
use crate::lint::pmd::types::{Ty, dotted};
use crate::lint::pmd::typing::is_annotated;
use crate::lint::pmd::{File, Violation};

const BEAN: Kind = ("InvalidJavaBean", 3);

#[derive(Debug, Default)]
struct Property {
    field: Option<Id>,
    is_readonly: bool,
    getter: Option<Id>,
    indexed_getter: Option<Id>,
    setter: Option<Id>,
    indexed_setter: Option<Id>,
}

type Properties = BTreeMap<String, Property>;

pub(super) fn invalid(options: &mut Options<'_>) -> Check {
    let needs_serial = options.flag("ensureSerialization", false);
    let packages = list(options, "packages", "org.example.beans");
    let has_blank = |text: &str| text.split(',').any(|word| word.trim().is_empty());
    if !packages.is_empty() && has_blank(options.text("packages", "org.example.beans")) {
        options.refuse("packages");
    }
    Box::new(move |file, found| {
        let own = super::packages::own_package(file);
        if !packages.is_empty() && !packages.contains(&own) {
            return;
        }
        for (id, class) in tree::classes(file) {
            let is_plain = matches!(class.kind, ClassKind::Class | ClassKind::Interface);
            if is_plain && !tree::is_anonymous(class) {
                let mut bean = Bean {
                    file,
                    id,
                    name: class.name,
                    found: &mut *found,
                };
                bean.check(class, needs_serial);
            }
        }
    })
}

struct Bean<'f, 's, 'v> {
    file: &'f File<'s>,
    id: Id,
    name: &'s str,
    found: &'v mut Vec<Violation>,
}

impl Bean<'_, '_, '_> {
    fn say(&mut self, at: Id, message: String) {
        let place = if tree::variable(self.file, at).is_some() {
            tree::declared_span(self.file, at)
        } else {
            tree::name_span(self.file, at)
        };
        report(self.file, self.found, BEAN, place, message);
    }

    #[expect(
        clippy::similar_names,
        reason = "the names follow the terms of the grammar"
    )]
    fn check(&mut self, class: &Class<'_>, needs_serial: bool) {
        let file = self.file;
        let name = self.name;
        if needs_serial && !file.types().is_class_a(self.id, "java.io.Serializable") {
            let message = format!("The bean '{name}' does not implement java.io.Serializable.");
            self.say(self.id, message);
        }
        if !has_plain_constructor(file, class) {
            let message = format!("The bean '{name}' is missing a no-arg constructor.");
            self.say(self.id, message);
        }
        if has_lombok(file, self.id, "Data") {
            return;
        }
        let has_getters = has_lombok(file, self.id, "Getter");
        let has_setters = has_lombok(file, self.id, "Setter");
        for (key, property) in properties(file, class) {
            self.check_accessors(&key, &property, has_getters, has_setters);
            self.check_types(&key, &property);
            self.check_indexed(&key, &property);
        }
    }

    #[expect(
        clippy::similar_names,
        reason = "the names follow the terms of the grammar"
    )]
    fn check_accessors(&mut self, key: &str, property: &Property, getters: bool, setters: bool) {
        let file = self.file;
        let Some(field) = property.field else {
            return;
        };
        let lacks_getter =
            !getters && property.getter.is_none() && !has_lombok(file, field, "Getter");
        let lacks_setter = !setters
            && !property.is_readonly
            && property.setter.is_none()
            && !has_lombok(file, field, "Setter");
        let missing = match (lacks_getter, lacks_setter) {
            (true, true) => "a getter and a setter",
            (true, false) => "a getter",
            (false, true) => "a setter",
            (false, false) => return,
        };
        let message = format!(
            "The bean '{}' is missing {missing} for property '{key}'.",
            self.name
        );
        self.say(field, message);
    }

    fn check_types(&mut self, key: &str, property: &Property) {
        let file = self.file;
        let name = self.name;
        let types = file.types();
        let Some(getter) = property.getter else {
            return;
        };
        let result = result_type(file, getter);
        if let Some(field) = property.field {
            let declared = variable_type(file, field);
            if result != Ty::VOID && !types.is_same(declared, result) {
                let wanted = types.print(declared);
                self.say(getter, format!("The bean '{name}' should return a '{wanted}' in getter of property '{key}'."));
            }
            let is_boolean =
                declared == Ty::BOOLEAN || types.is_exactly(declared, "java.lang.Boolean");
            let is_named = tree::method(file, getter).is_some_and(|it| it.name.starts_with("is"));
            if is_boolean && !is_named {
                self.say(getter, format!("The bean '{name}' should use the method name 'is{key}' for the getter of property '{key}'."));
            }
        } else if let Some(setter) = property.setter
            && (result == Ty::VOID || !types.is_same(result, parameter_type(file, setter, 0)))
        {
            self.say(getter, format!("The bean '{name}' has a property '{key}' with getter and setter that don't have the same type."));
        }
    }

    fn check_indexed(&mut self, key: &str, property: &Property) {
        let file = self.file;
        let types = file.types();
        let differs = |whole: Ty, part: Ty| {
            let element = types.component(whole).unwrap_or(whole);
            !types.is_same(element, part)
        };
        let getters = property.getter.zip(property.indexed_getter);
        let setters = property.setter.zip(property.indexed_setter);
        if let Some((getter, indexed)) = getters
            && differs(result_type(file, getter), result_type(file, indexed))
        {
            self.say_indexed(indexed, key, "getter");
        }
        if let Some((setter, indexed)) = setters
            && differs(
                parameter_type(file, setter, 0),
                parameter_type(file, indexed, 1),
            )
        {
            self.say_indexed(indexed, key, "setter");
        }
    }

    fn say_indexed(&mut self, at: Id, key: &str, kind: &str) {
        let message = format!(
            "The bean '{}' has a property '{key}' with an indexed {kind} using the wrong type.",
            self.name
        );
        self.say(at, message);
    }
}

fn has_lombok(file: &File<'_>, owner: Id, name: &str) -> bool {
    is_annotated(file, owner, &[&format!("lombok.{name}")])
        || is_annotated(file, owner, &[name]) && imports_lombok(file)
}

fn imports_lombok(file: &File<'_>) -> bool {
    let Data::CompilationUnit { imports, .. } = file.data(file.root) else {
        return false;
    };
    imports.iter().any(|import| {
        matches!(file.data(*import), Data::Import { is_static: false, is_module: false, name }
            if dotted(file, *name) == "lombok.*")
    })
}

fn has_plain_constructor(file: &File<'_>, class: &Class<'_>) -> bool {
    let mut constructors = methods(file, class).filter(|(_, method)| method.constructor);
    let Some((_, first)) = constructors.next() else {
        return true;
    };
    first.params.is_empty() || constructors.any(|(_, method)| method.params.is_empty())
}

fn methods<'f, 's>(
    file: &'f File<'s>,
    class: &'f Class<'_>,
) -> impl Iterator<Item = (Id, &'f Method<'s>)> {
    let members = class.members.iter();
    members.filter_map(|id| Some((*id, tree::method(file, *id)?)))
}

fn properties(file: &File<'_>, class: &Class<'_>) -> Properties {
    let mut properties = Properties::new();
    for id in &class.members {
        let Some(variable) = tree::variable(file, *id) else {
            continue;
        };
        let flags = tree::effective(file, *id);
        if !flags.contains(Flags::STATIC) && !flags.contains(Flags::TRANSIENT) {
            let property = properties.entry(capitalized(variable.name)).or_default();
            property.field = Some(*id);
            property.is_readonly = flags.contains(Flags::FINAL);
        }
    }
    for (id, method) in methods(file, class).filter(|(_, method)| !method.constructor) {
        collect(file, id, method, &mut properties);
    }
    properties
}

fn collect(file: &File<'_>, id: Id, method: &Method<'_>, properties: &mut Properties) {
    let is_indexed = || parameter_type(file, id, 0) == Ty::INT;
    let read = ["get", "is"]
        .iter()
        .find_map(|prefix| method.name.strip_prefix(prefix));
    let written = method.name.strip_prefix("set");
    let count = method.params.len();
    match (read, written) {
        (Some(name), _) if count == 0 => {
            properties.entry(name.to_owned()).or_default().getter = Some(id);
        }
        (Some(name), _) if count == 1 && is_indexed() => {
            properties
                .entry(name.to_owned())
                .or_default()
                .indexed_getter = Some(id);
        }
        (_, Some(name)) if count == 1 => {
            properties.entry(name.to_owned()).or_default().setter = Some(id);
        }
        (_, Some(name)) if count == 2 && is_indexed() => {
            properties
                .entry(name.to_owned())
                .or_default()
                .indexed_setter = Some(id);
        }
        _ => {}
    }
}

fn capitalized(name: &str) -> String {
    let mut rest = name.chars();
    let Some(first) = rest.next() else {
        return String::new();
    };
    let mut upper = first.to_uppercase();
    let title = match (upper.next(), upper.next()) {
        (Some(upper), None) => upper,
        _ => first,
    };
    let mut name = String::from(title);
    name.push_str(rest.as_str());
    name
}

fn variable_type(file: &File<'_>, id: Id) -> Ty {
    let ty = tree::variable(file, id).and_then(|variable| variable.ty);
    ty.map_or(Ty::UNKNOWN, |ty| file.types().type_of(ty))
}

fn parameter_type(file: &File<'_>, method: Id, index: usize) -> Ty {
    let method = tree::method(file, method);
    let param = method.and_then(|method| method.params.get(index));
    param.map_or(Ty::UNKNOWN, |param| variable_type(file, *param))
}

fn result_type(file: &File<'_>, id: Id) -> Ty {
    let ty = tree::method(file, id).and_then(|method| method.return_type);
    ty.map_or(Ty::UNKNOWN, |ty| {
        let written = tree::written_type(file, ty, tree::name_span(file, id).0);
        file.types().type_of(written)
    })
}
