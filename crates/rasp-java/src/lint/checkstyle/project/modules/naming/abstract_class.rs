use super::super::super::Check;
use super::super::super::options::Options;
use crate::lint::checkstyle::tree::Kind;

pub(super) fn build(options: &mut Options<'_>) -> Check {
    super::only(options, &[Kind::ClassDef]);
    let format = options.pattern("format", "^Abstract.+$");
    let ignores_modifier = options.flag("ignoreModifier", false);
    let ignores_name = options.flag("ignoreName", false);
    Box::new(move |source, found| {
        for at in source.tree.walk() {
            if source.kind(at) != Kind::ClassDef {
                continue;
            }
            let name = source.name(at);
            let is_named = format.finds(name);
            if source.has_modifier(at, Kind::Abstract) {
                if !ignores_name && !is_named {
                    let message = format!("The abstract class `{name}` breaks the name pattern");
                    found.node(source, at, message);
                }
            } else if !ignores_modifier && is_named {
                let message = format!("Only an abstract class may have the name `{name}`");
                found.node(source, at, message);
            }
        }
    })
}
