use crate::ast::{Class, ClassKind, Data, Flags, Id};
use crate::lint::checkstyle::project::Options;
use crate::lint::pmd::accessors::Fields;
use crate::lint::pmd::project::Check;
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::tree::{self, Visibility};
use crate::lint::pmd::types::Ty;
use crate::lint::pmd::{File, comments};

const REQUIRED: Kind = ("CommentRequired", 3);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Need {
    Required,
    Ignored,
    Unwanted,
}

const NEEDS: [(&str, Need); 3] = [
    ("required", Need::Required),
    ("ignored", Need::Ignored),
    ("unwanted", Need::Unwanted),
];

type Wish = (Need, &'static str);

struct Wishes {
    accessor: Wish,
    overriding: Wish,
    class: Wish,
    field: Wish,
    public: Wish,
    protected: Wish,
    package: Wish,
    enumeration: Wish,
    version: Wish,
    persistent: Wish,
}

pub(super) fn required(options: &mut Options<'_>) -> Check {
    let mut wish = |property, default, name| (options.choice(property, default, &NEEDS), name);
    let wishes = Wishes {
        accessor: wish(
            "accessorCommentRequirement",
            Need::Ignored,
            "Comments on getters and setters\"",
        ),
        overriding: wish(
            "methodWithOverrideCommentRequirement",
            Need::Ignored,
            "Comments on @Override methods",
        ),
        class: wish("classCommentRequirement", Need::Required, "Class comments"),
        field: wish("fieldCommentRequirement", Need::Required, "Field comments"),
        public: wish(
            "publicMethodCommentRequirement",
            Need::Required,
            "Public method and constructor comments",
        ),
        protected: wish(
            "protectedMethodCommentRequirement",
            Need::Required,
            "Protected method constructor comments",
        ),
        package: wish(
            "packageMethodCommentRequirement",
            Need::Ignored,
            "Package-private method and constructor comments",
        ),
        enumeration: wish("enumCommentRequirement", Need::Required, "Enum comments"),
        version: wish(
            "serialVersionUIDCommentRequired",
            Need::Ignored,
            "Serial version UID comments",
        ),
        persistent: wish(
            "serialPersistentFieldsCommentRequired",
            Need::Ignored,
            "Serial persistent fields comments",
        ),
    };
    Box::new(move |file, found| {
        let mut check = |id: Id, wish: Option<Wish>| {
            if let Some((need, name)) = wish
                && need != Need::Ignored
                && comments::has_javadoc(file, file.ast[id].start) == (need == Need::Unwanted)
            {
                let word = if need == Need::Required {
                    "required"
                } else {
                    "unwanted"
                };
                let message = format!("{name} are {word}");
                report(file, found, REQUIRED, tree::name_span(file, id), message);
            }
        };
        for (id, class) in tree::classes(file) {
            check(id, wishes.of_class(class));
            let mut fields = None;
            for run in tree::runs(file, &class.members) {
                let Some(&first) = run.first() else {
                    continue;
                };
                let wish = match file.data(first) {
                    Data::Method(_) => {
                        let fields = fields.get_or_insert_with(|| Fields::new(file, class));
                        wishes.of_method(file, first, fields)
                    }
                    Data::Variable(variable) if !variable.enum_constant => {
                        Some(wishes.of_field(file, run))
                    }
                    _ => None,
                };
                check(first, wish);
            }
        }
    })
}

impl Wishes {
    const fn of_class(&self, class: &Class<'_>) -> Option<Wish> {
        if tree::is_anonymous(class) {
            return None;
        }
        match class.kind {
            ClassKind::Class | ClassKind::Interface => Some(self.class),
            ClassKind::Enum => Some(self.enumeration),
            _ => None,
        }
    }

    fn of_method(&self, file: &File<'_>, id: Id, fields: &Fields) -> Option<Wish> {
        let method = tree::method(file, id)?;
        if method.compact {
            return None;
        }
        if !method.constructor {
            if file.types().overridden(id).is_some() {
                return Some(self.overriding);
            }
            if fields.is_accessor(file, method) {
                return Some(self.accessor);
            }
        }
        match tree::visibility(file, id) {
            Visibility::Public => Some(self.public),
            Visibility::Protected => Some(self.protected),
            Visibility::Package => Some(self.package),
            _ => None,
        }
    }

    fn of_field(&self, file: &File<'_>, run: &[Id]) -> Wish {
        let types = file.types();
        let flags = run
            .first()
            .map_or_else(Flags::default, |first| tree::effective(file, *first));
        let is_constant = flags.contains(Flags::STATIC) && flags.contains(Flags::FINAL);
        let has = |name: &str, is_typed: &dyn Fn(Ty) -> bool| {
            run.iter()
                .filter_map(|id| tree::variable(file, *id))
                .any(|field| {
                    field.name == name && field.ty.is_some_and(|ty| is_typed(types.type_of(ty)))
                })
        };
        let is_stream_fields = |ty: Ty| {
            types
                .component(ty)
                .is_some_and(|ty| types.is_exactly(ty, "java.io.ObjectStreamField"))
        };
        if is_constant && has("serialVersionUID", &|ty| ty == Ty::LONG) {
            self.version
        } else if is_constant
            && flags.contains(Flags::PRIVATE)
            && has("serialPersistentFields", &is_stream_fields)
        {
            self.persistent
        } else {
            self.field
        }
    }
}
