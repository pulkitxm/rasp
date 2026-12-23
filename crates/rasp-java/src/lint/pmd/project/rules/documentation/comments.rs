use crate::ast::Data;
use crate::lint::checkstyle::project::Options;
use crate::lint::pmd::comments::{self, Javadoc};
use crate::lint::pmd::project::Check;
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::suppress::Anchors;
use crate::lint::pmd::{File, Violation};

const CONTENT: Kind = ("CommentContent", 3);
const SIZE: Kind = ("CommentSize", 3);

const fn is_blank(c: char) -> bool {
    c <= ' '
}

fn without_markup(line: &str) -> &str {
    let line = line.trim_matches(is_blank);
    let line = line.strip_suffix("*/").unwrap_or(line);
    let marks = ["/**", "///", "//", "/*", "*"];
    let rest = marks.iter().find_map(|mark| line.strip_prefix(mark));
    rest.unwrap_or(line).trim_matches(is_blank)
}

fn lines<'s>(file: &File<'s>, comment: Javadoc) -> impl Iterator<Item = (u32, &'s str)> {
    let text = file.text(comment.start, comment.end);
    let lines = text.split_inclusive('\n').flat_map(|line| {
        let line = line.strip_suffix('\n').unwrap_or(line);
        line.strip_suffix('\r').unwrap_or(line).split('\r')
    });
    (file.line(comment.start)..).zip(lines.map(without_markup))
}

fn report_line(found: &mut Vec<Violation>, (rule, priority): Kind, line: u32, message: String) {
    found.push(Violation {
        start: (line, 1),
        end: (line, 1),
        rule,
        priority,
        message,
    });
}

pub(super) fn content(options: &mut Options<'_>) -> Check {
    let text = options.text("forbiddenRegex", "idiot|jerk").to_owned();
    let pattern = options.compile("forbiddenRegex", &text);
    Box::new(move |file, found| {
        let mut anchors = None;
        for (comment, _) in comments::all(file) {
            for (line, text_of_line) in lines(file, comment) {
                let hides = |anchors: &mut Option<Anchors>| {
                    let anchors = anchors.get_or_insert_with(|| Anchors::new(file));
                    anchors.hides(CONTENT.0, comment.start)
                };
                if pattern.finds(text_of_line) && !hides(&mut anchors) {
                    let message = format!("Line matches forbidden content regex ({text})");
                    report_line(found, CONTENT, line, message);
                }
            }
        }
    })
}

pub(super) fn size(options: &mut Options<'_>) -> Check {
    let limit = options.number("maxLines", 6);
    let width = options.number("maxLineLength", 80);
    for (name, value) in [("maxLines", limit), ("maxLineLength", width)] {
        if value == 0 {
            options.refuse(name);
        }
    }
    Box::new(move |file, found| {
        let anchors = Anchors::new(file);
        let first = first_code(file);
        for (comment, _) in comments::all(file) {
            if first.is_some_and(|first| comment.end <= first) {
                continue;
            }
            let is_tall = height(file, comment) > limit;
            let mut wide = lines(file, comment)
                .filter(|(_, text)| text.chars().map(char::len_utf16).sum::<usize>() > width)
                .peekable();
            if !is_tall && wide.peek().is_none() || anchors.hides(SIZE.0, comment.start) {
                continue;
            }
            if is_tall {
                let message = "Comment is too large: Too many lines";
                report(file, found, SIZE, (comment.start, comment.end), message);
            }
            for (line, _) in wide {
                let message = "Comment is too large: Line too long".to_owned();
                report_line(found, SIZE, line, message);
            }
        }
    })
}

fn first_code(file: &File<'_>) -> Option<u32> {
    let Data::CompilationUnit { .. } = file.data(file.root) else {
        return None;
    };
    let mut first: Option<u32> = None;
    let mut is_owner = false;
    file.data(file.root).children(&mut |child| {
        let start = file.ast[child].start;
        if first.is_none_or(|first| start < first) {
            first = Some(start);
            is_owner = matches!(
                file.data(child),
                Data::Package { .. } | Data::Module { .. } | Data::Class(_)
            );
        }
    });
    let first = first?;
    let docs = comments::javadocs(file);
    let doc = comments::owned_index(file, &docs, first).and_then(|index| docs.get(index));
    Some(doc.filter(|_| is_owner).map_or(first, |doc| doc.start))
}

fn height(file: &File<'_>, comment: Javadoc) -> usize {
    let mut filled = lines(file, comment).filter(|(_, text)| !text.is_empty());
    let Some((first, _)) = filled.next() else {
        return 0;
    };
    let last = filled.last().map_or(first, |(last, _)| last);
    (last - first + 1) as usize
}
