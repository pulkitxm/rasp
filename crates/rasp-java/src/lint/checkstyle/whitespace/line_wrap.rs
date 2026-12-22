use super::sheet::Sheet;
use crate::ast::Data;
use crate::lint::Finding;
use crate::token::TokenKind;

pub(super) fn check(sheet: &Sheet<'_, '_>, found: &mut Vec<Finding>) {
    let file = sheet.file;
    let Data::CompilationUnit {
        package, imports, ..
    } = file.data(file.root)
    else {
        return;
    };
    let imports = imports
        .iter()
        .filter(|id| {
            !matches!(
                file.data(**id),
                Data::Import {
                    is_module: true,
                    ..
                }
            )
        })
        .map(|id| (file.ast[*id].start, file.ast[*id].start, file.ast[*id].end));
    let package = package.and_then(|id| {
        let Data::Package {
            annotations, name, ..
        } = file.data(id)
        else {
            return None;
        };
        let end = file.ast[id].end;
        if annotations.is_empty() {
            return Some((file.ast[id].start, file.ast[id].start, end));
        }
        let name = &file.ast[*name];
        let keyword = file.previous(name.start)?.start;
        let last = file.token_index(name.end).saturating_sub(2);
        let anchor = match sheet.token(last) {
            Some(token) if token.kind == TokenKind::Dot => token.start,
            _ => name.start,
        };
        Some((keyword, anchor, end))
    });
    for (keyword, anchor, end) in package.into_iter().chain(imports) {
        if file.line_index(anchor) != file.line_index(end.saturating_sub(1)) {
            let message = "Keep this statement on one line";
            sheet.report(found, "NoLineWrap", keyword, message);
        }
    }
}
