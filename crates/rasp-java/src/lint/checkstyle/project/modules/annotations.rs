use super::super::super::tree::Kind;
use super::super::options::Options;
use super::super::{Build, Check};

pub(in super::super) const CHECKS: &[(&str, Build)] = &[("PackageAnnotation", package_annotation)];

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
