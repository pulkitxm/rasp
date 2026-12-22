use super::Report;
use crate::hcl::lexer::Kind;
use crate::text::Span;

pub(super) fn comments(report: &mut Report<'_, '_, '_>) {
    for (index, file) in report.module.files.iter().enumerate() {
        for (kind, span) in &file.tree.comments {
            let text = span.text(&file.source.text);
            let wrong = match kind {
                Kind::LineComment => text.starts_with("//"),
                _ => text.contains('\n'),
            };
            if wrong {
                report.add(index, *span, "write this comment with `#`");
            }
        }
    }
}

pub(super) fn json(report: &mut Report<'_, '_, '_>) {
    for (index, file) in report.module.files.iter().enumerate() {
        if let Some(span) = file.tree.array {
            report.add(
                index,
                Span::new(span.start, span.start + 1),
                "use one object at the root of the file, with a key for each kind of block",
            );
        }
    }
}

pub(super) fn standard(report: &mut Report<'_, '_, '_>) {
    let module = report.module;
    let exists = |name: &str| {
        module.files.iter().any(|file| {
            let own = &file.source.name;
            own.strip_suffix(".json").unwrap_or(own) == name
        })
    };
    if !exists("main.tf") {
        report.missing("main.tf", "a module needs a `main.tf` file");
    }
    for (kind, wanted) in [("variable", "variables.tf"), ("output", "outputs.tf")] {
        if module.all(kind).next().is_none() && !exists(wanted) {
            report.missing(wanted, format!("a module needs a `{wanted}` file"));
        }
        for unit in module.all(kind) {
            let Some(file) = module.files.get(unit.file) else {
                continue;
            };
            if !file.source.is_json() && file.source.name != wanted {
                report.add(
                    unit.file,
                    module.span(unit.file, unit.block),
                    format!("move the {kind} `{}` to `{wanted}`", unit.label(0)),
                );
            }
        }
    }
}
