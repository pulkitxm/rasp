use crate::ast::Data;
use crate::lint::checkstyle::project::Options;
use crate::lint::pmd::errorprone::list;
use crate::lint::pmd::project::Check;
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::types::dotted;
use crate::lint::pmd::{File, tree};

const LOOSE: Kind = ("LoosePackageCoupling", 3);

pub(super) fn loose(options: &mut Options<'_>) -> Check {
    let mut packages = list(options, "packages", "");
    packages.sort_by(|left, right| right.cmp(left));
    let classes = list(options, "classes", "");
    Box::new(move |file, found| {
        if packages.is_empty() {
            return;
        }
        let Data::CompilationUnit { imports, .. } = file.data(file.root) else {
            return;
        };
        let own = own_package(file);
        for id in imports {
            let Data::Import {
                name,
                is_module: false,
                ..
            } = file.data(*id)
            else {
                continue;
            };
            let imported = dotted(file, *name);
            let (above, last) = imported.rsplit_once('.').unwrap_or(("", &imported));
            let is_open = last == "*";
            let imported = if is_open { above } else { imported.as_str() };
            for package in packages.iter().filter(|package| holds(package, above)) {
                if holds(package, &own) {
                    break;
                }
                if is_open || !classes.iter().any(|class| class == imported) {
                    let message = format!(
                        "Use of '{imported}' outside of package hierarchy '{package}' is not recommended; use recommended classes instead"
                    );
                    report(file, found, LOOSE, tree::span(file, *id), message);
                    break;
                }
            }
        }
    })
}

pub(super) fn own_package(file: &File<'_>) -> String {
    let mut own = String::new();
    file.data(file.root).children(&mut |child| {
        if let Data::Package { name, .. } = file.data(child) {
            own = dotted(file, *name);
        }
    });
    own
}

fn holds(package: &str, name: &str) -> bool {
    let rest = name.strip_prefix(package);
    rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
}
