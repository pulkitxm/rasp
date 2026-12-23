use crate::ast::Data;
use crate::lint::checkstyle::project::Options;
use crate::lint::pmd::project::Check;
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::tree;

use super::nodes::dotted;

const RULE: Kind = ("OnDemandImport", 3);
const FRAMEWORKS: &str = "org.junit.jupiter.api,org.junit,org.testng";

pub(super) fn on_demand(options: &mut Options<'_>) -> Check {
    let statics = options.words("allowStaticImportsFrom", FRAMEWORKS);
    let types = options.words("allowTypeImportsFrom", "");
    Box::new(move |file, found| {
        for (id, node) in file.nodes() {
            let Data::Import {
                is_static,
                is_module: false,
                name,
            } = node.data
            else {
                continue;
            };
            let Data::MemberSelect { expr, name: "*" } = file.data(name) else {
                continue;
            };
            let name = dotted(file, *expr);
            let covers = |word: &String| {
                let rest = name.strip_prefix(word.as_str());
                word == "*"
                    || rest
                        .is_some_and(|rest| rest.is_empty() || is_static && rest.starts_with('.'))
            };
            let allowed = if is_static { &statics } else { &types };
            if !allowed.iter().any(covers) {
                let span = tree::span(file, id);
                report(file, found, RULE, span, "Avoid on-demand imports");
            }
        }
    })
}
