use super::super::super::tree::Kind;
use super::super::options::Options;
use super::super::{Build, Check};

mod location;
mod overriding;
mod same_line;
mod style;
mod warnings;

pub(in super::super) const CHECKS: &[(&str, Build)] = &[
    ("AnnotationLocation", location::annotation_location),
    ("AnnotationOnSameLine", same_line::annotation_on_same_line),
    ("AnnotationUseStyle", style::annotation_use_style),
    ("MissingOverride", overriding::missing_override),
    ("PackageAnnotation", package_annotation),
    ("SuppressWarnings", warnings::suppress_warnings),
];

fn package_annotation(_: &mut Options<'_>) -> Check {
    Box::new(|source, found| {
        let is_info = source.file.path.rsplit('/').next() == Some("package-info.java");
        for package in source.all(Kind::PackageDef) {
            if !is_info && source.annotations(package).next().is_some() {
                found.node(
                    source,
                    package,
                    "Move these annotations to package-info.java",
                );
            }
        }
    })
}
