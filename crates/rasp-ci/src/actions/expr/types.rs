use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::actions::budget::Budget;

#[derive(Debug, Clone)]
pub(crate) enum Ty {
    Any,
    Null,
    Number,
    Bool,
    String,
    Object(Arc<ObjectTy>),
    Array(Arc<ArrayTy>),
}

#[derive(Debug, Clone, Default)]
pub(crate) struct ObjectTy {
    pub(crate) props: BTreeMap<String, Ty>,
    pub(crate) mapped: Option<Ty>,
}

#[derive(Debug)]
pub(crate) struct ArrayTy {
    pub(crate) elem: Ty,
    pub(crate) deref: AtomicBool,
}

impl ArrayTy {
    pub(crate) fn is_deref(&self) -> bool {
        self.deref.load(Ordering::Relaxed)
    }

    pub(crate) fn set_deref(&self) {
        self.deref.store(true, Ordering::Relaxed);
    }
}

impl ObjectTy {
    pub(crate) fn strict<K: Into<String>>(props: impl IntoIterator<Item = (K, Ty)>) -> Self {
        Self {
            props: props.into_iter().map(|(k, v)| (k.into(), v)).collect(),
            mapped: None,
        }
    }

    pub(crate) const fn map(value: Ty) -> Self {
        Self {
            props: BTreeMap::new(),
            mapped: Some(value),
        }
    }

    pub(crate) const fn loose() -> Self {
        Self::map(Ty::Any)
    }

    pub(crate) const fn is_strict(&self) -> bool {
        self.mapped.is_none()
    }

    pub(crate) const fn is_loose(&self) -> bool {
        matches!(self.mapped, Some(Ty::Any))
    }

    fn assignable(&self, other: &Self) -> bool {
        match (&self.mapped, &other.mapped) {
            (Some(left), Some(right)) => left.assignable(right),
            (Some(left), None) => other.props.values().all(|ty| left.assignable(ty)),
            (None, Some(right)) => self.props.values().all(|ty| ty.assignable(right)),
            (None, None) => other
                .props
                .iter()
                .all(|(name, ty)| self.props.get(name).is_some_and(|own| own.assignable(ty))),
        }
    }

    pub(crate) fn merge(left: &Arc<Self>, right: &Arc<Self>) -> Arc<Self> {
        let mut merged = Arc::clone(left);
        Self::absorb(&mut merged, right);
        merged
    }

    pub(crate) fn absorb(own: &mut Arc<Self>, other: &Arc<Self>) {
        if own.props.is_empty() && other.is_loose() {
            *own = Arc::clone(other);
            return;
        }
        if other.props.is_empty() && own.is_loose() {
            return;
        }
        let Self { props, mapped } = Arc::make_mut(own);
        match (mapped.as_mut(), &other.mapped) {
            (Some(own), Some(other)) => own.absorb(other),
            (None, Some(other)) => *mapped = Some(other.clone()),
            (_, None) => {}
        }
        for (name, ty) in &other.props {
            if let Some(own) = props.get_mut(name) {
                own.absorb(ty);
                continue;
            }
            if let Some(mapped) = mapped.as_mut() {
                mapped.absorb(ty);
            }
            _ = props.insert(name.clone(), ty.clone());
        }
    }
}

impl Ty {
    pub(crate) fn object(object: ObjectTy) -> Self {
        Self::Object(Arc::new(object))
    }

    pub(crate) fn array(elem: Self, deref: bool) -> Self {
        Self::Array(Arc::new(ArrayTy {
            elem,
            deref: AtomicBool::new(deref),
        }))
    }

    pub(crate) fn assignable(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Any | Self::Bool, _)
            | (_, Self::Any)
            | (Self::Null, Self::Null)
            | (Self::Number | Self::String, Self::Number)
            | (Self::String, Self::String) => true,
            (Self::Object(left), Self::Object(right)) => left.assignable(right),
            (Self::Array(left), Self::Array(right)) => left.elem.assignable(&right.elem),
            _ => false,
        }
    }

    pub(crate) fn absorb(&mut self, other: &Self) {
        if let (Self::Object(own), Self::Object(other)) = (&mut *self, other) {
            ObjectTy::absorb(own, other);
        } else {
            *self = self.merge(other);
        }
    }

    pub(crate) fn fresh(&self, budget: &Budget) -> Self {
        if !budget.spend(1) {
            return Self::Any;
        }
        match self {
            Self::Object(object) => Self::object(ObjectTy {
                props: object
                    .props
                    .iter()
                    .map(|(name, ty)| (name.clone(), ty.fresh(budget)))
                    .collect(),
                mapped: object.mapped.as_ref().map(|ty| ty.fresh(budget)),
            }),
            Self::Array(array) => Self::array(array.elem.fresh(budget), array.is_deref()),
            simple => simple.clone(),
        }
    }

    pub(crate) fn merge(&self, other: &Self) -> Self {
        match (self, other) {
            (Self::Null, Self::Null) => Self::Null,
            (Self::Number, Self::Number) => Self::Number,
            (Self::Bool, Self::Bool) => Self::Bool,
            (Self::Number | Self::Bool, Self::String)
            | (Self::String, Self::String | Self::Number | Self::Bool) => Self::String,
            (Self::Object(left), Self::Object(right)) => Self::Object(ObjectTy::merge(left, right)),
            (Self::Array(left), Self::Array(right)) => {
                if matches!(left.elem, Self::Any) {
                    self.clone()
                } else if matches!(right.elem, Self::Any) {
                    other.clone()
                } else {
                    Self::array(left.elem.merge(&right.elem), false)
                }
            }
            _ => Self::Any,
        }
    }
}

impl std::fmt::Display for Ty {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Any => f.write_str("any"),
            Self::Null => f.write_str("null"),
            Self::Number => f.write_str("number"),
            Self::Bool => f.write_str("bool"),
            Self::String => f.write_str("string"),
            Self::Object(object) => object.fmt(f),
            Self::Array(array) => write!(f, "array<{}>", array.elem),
        }
    }
}

impl std::fmt::Display for ObjectTy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.mapped {
            Some(Ty::Any) => f.write_str("object"),
            Some(mapped) => write!(f, "{{string => {mapped}}}"),
            None => {
                f.write_str("{")?;
                for (index, (name, ty)) in self.props.iter().enumerate() {
                    if index > 0 {
                        f.write_str("; ")?;
                    }
                    write!(f, "{name}: {ty}")?;
                }
                f.write_str("}")
            }
        }
    }
}
