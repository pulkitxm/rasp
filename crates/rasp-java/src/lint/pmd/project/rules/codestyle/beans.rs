use crate::ast::Data;
use crate::lint::checkstyle::project::Options;
use crate::lint::pmd::File;
use crate::lint::pmd::project::Check;
use crate::lint::pmd::report::report;
use crate::lint::pmd::tree;

fn named(
    rule: &'static str,
    types: &'static [&'static str],
    is_wrong: fn(&str) -> bool,
    message: &'static str,
) -> Check {
    Box::new(move |file: &File<'_>, found| {
        for (id, node) in file.nodes() {
            if let Data::Class(class) = &node.data
                && super::classes::is_class_or_interface(class)
                && is_wrong(class.name)
                && types.iter().any(|ty| file.types().inherits(id, ty))
            {
                report(file, found, (rule, 4), tree::name_span(file, id), message);
            }
        }
    })
}

pub(super) fn local_home(_: &mut Options<'_>) -> Check {
    named(
        "LocalHomeNamingConvention",
        &["javax.ejb.EJBLocalHome"],
        |name| !name.ends_with("LocalHome"),
        "The Local Home interface of a Session EJB should be suffixed by LocalHome",
    )
}

pub(super) fn local(_: &mut Options<'_>) -> Check {
    named(
        "LocalInterfaceSessionNamingConvention",
        &["javax.ejb.EJBLocalObject"],
        |name| !name.ends_with("Local"),
        "The Local Interface of a Session EJB should be suffixed by Local",
    )
}

pub(super) fn beans(_: &mut Options<'_>) -> Check {
    named(
        "MDBAndSessionBeanNamingConvention",
        &["javax.ejb.SessionBean", "javax.ejb.MessageDrivenBean"],
        |name| !name.ends_with("Bean"),
        "SessionBean or MessageBean should be suffixed by Bean",
    )
}

pub(super) fn remote(_: &mut Options<'_>) -> Check {
    let suffixes = |name: &str| {
        ["Session", "EJB", "Bean"]
            .iter()
            .any(|end| name.ends_with(end))
    };
    named(
        "RemoteInterfaceNamingConvention",
        &["javax.ejb.EJBObject"],
        suffixes,
        "Remote Interface of a Session EJB should NOT be suffixed",
    )
}

pub(super) fn remote_home(_: &mut Options<'_>) -> Check {
    named(
        "RemoteSessionInterfaceNamingConvention",
        &["javax.ejb.EJBHome"],
        |name| !name.ends_with("Home"),
        "Remote Home interface of a Session EJB should be suffixed by Home",
    )
}
