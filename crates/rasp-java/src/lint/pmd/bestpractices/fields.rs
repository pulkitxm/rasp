use crate::ast::Data;
use crate::lint::pmd::expressions::declared_type;
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::tree::{self, Role};
use crate::lint::pmd::{File, Violation};

const BUFFER: Kind = ("AvoidStringBufferField", 3);
const DIGEST: Kind = ("AvoidMessageDigestField", 3);

pub(super) fn mutable_types(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, _) in tree::first_declarators(file, Role::Field) {
        let Some(mut ty) = declared_type(file, id) else {
            continue;
        };
        if let Data::AnnotatedType { ty: inner, .. } = file.data(ty) {
            ty = *inner;
        }
        if matches!(
            file.data(ty),
            Data::ArrayType { .. } | Data::PrimitiveType { .. }
        ) {
            continue;
        }
        let is_a = |name: &str| file.types().is_a(ty, name);
        let span = tree::span(file, ty);
        if is_a("java.lang.StringBuffer") || is_a("java.lang.StringBuilder") {
            let message = "StringBuffers can grow quite a lot, and so may become a source of memory leak (if the owning class has a long life time).";
            report(file, found, BUFFER, span, message);
        } else if is_a("java.security.MessageDigest") {
            let message = "You shouldnt declare field of MessageDigest type, because unsynchronized access could cause problems";
            report(file, found, DIGEST, span, message);
        }
    }
}
