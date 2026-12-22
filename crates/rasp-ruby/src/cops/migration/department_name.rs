use crate::config::{full_cop_name, is_department};
use crate::cop::{Cop, CopDef, Cx};
use crate::source::RubyStr;

pub static COP: CopDef = CopDef {
    autocorrect: true,
    make: |_| Box::new(DepartmentName),
    ..CopDef::new("Migration/DepartmentName")
};

crate::regexes! {
    DISABLE_COMMENT = r"\A(# *rubocop *: *((dis|en)able|todo) +)(.*)";
    NAME = r"[^,]+|\W+";
    VALID_TOKEN = r"\W+|[A-Za-z]+/[A-Za-z]+|all";
    UNEXPECTED_CHARACTER = r"[^A-Za-z/, ]";
}

struct DepartmentName;

fn check_name(cx: &Cx<'_>, begin: usize, name: &str) {
    let range = cx.range(begin, begin + name.char_len());
    cx.add(
        range,
        "Department name is missing.",
        |fix| match full_cop_name(range.source()) {
            Ok(Some(full_name)) => fix.replace(range, full_name),
            Ok(None) => {}
            Err(_) => cx.abort(),
        },
    );
}

impl<'a> Cop<'a> for DepartmentName {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        for comment in &cx.comments {
            let Some(found) = DISABLE_COMMENT.captures(comment.text()) else {
                continue;
            };
            let part = |index: usize| found.get(index).map_or("", |part| part.as_str());
            let mut begin = comment.range.begin_pos() + part(1).char_len();
            for name in NAME.find_iter(part(4)) {
                let trimmed = name.as_str().strip_ws();
                if !VALID_TOKEN.is_match(trimmed) && !is_department(trimmed) {
                    check_name(cx, begin, trimmed);
                }
                if UNEXPECTED_CHARACTER.is_match(name.as_str()) {
                    break;
                }
                begin += name.as_str().char_len();
            }
        }
    }
}
