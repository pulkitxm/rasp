use crate::arena::Arena;
use crate::ast::{Data, Id, LiteralKind};
use crate::lint::{File, Finding};
use crate::text::span;
use crate::token::TokenKind;

const PACKAGES: &[(&str, &[&str])] = &[
    (
        "annotation",
        &["AnnotationLocation", "MissingOverrideOnRecordAccessor"],
    ),
    (
        "blocks",
        &[
            "EmptyBlock",
            "EmptyCatchBlock",
            "GoogleRightCurly",
            "LeftCurly",
            "NeedBraces",
        ],
    ),
    (
        "coding",
        &[
            "FallThrough",
            "IllegalTokenText",
            "MissingSwitchDefault",
            "MultipleVariableDeclarations",
            "NoFinalizer",
            "OneStatementPerLine",
            "OverloadMethodsDeclarationOrder",
            "PackageDeclaration",
            "VariableDeclarationUsageDistance",
        ],
    ),
    ("design", &["OneTopLevelClass"]),
    ("imports", &["AvoidStarImport", "CustomImportOrder"]),
    ("indentation", &["CommentsIndentation", "Indentation"]),
    ("modifier", &["ModifierOrder"]),
    ("regexp", &["RegexpSingleline"]),
    ("sizes", &["LineLength"]),
];

const ALIASES: &[(&str, &str)] = &[
    ("LeftCurlyEol", "LeftCurly"),
    ("LeftCurlyNl", "LeftCurly"),
    ("noTrailingWhitespace", "RegexpSingleline"),
    ("whitespaceCharactersMustBeEscaped", "IllegalTokenText"),
    ("TodoFormat", "TodoComment"),
    ("BoxComments", "TodoComment"),
    ("OperatorWrapNL", "OperatorWrap"),
    ("OperatorWrapEOL", "OperatorWrap"),
    (
        "AnnotationLocationTypeAndPackageAndMembers",
        "AnnotationLocation",
    ),
    ("AnnotationLocationMethodsAndCtors", "AnnotationLocation"),
    ("AnnotationLocationVariables", "AnnotationLocation"),
];

const FILE_RULES: [&str; 3] = ["FileTabCharacter", "LineLength", "noTrailingWhitespace"];

pub(super) fn filter(file: &File<'_>, found: &mut Vec<Finding>) {
    text_blocks(file, found);
    annotations(file, found);
    comments(file, found);
}

fn module(rule: &'static str) -> &'static str {
    ALIASES
        .iter()
        .find(|(id, _)| *id == rule)
        .map_or(rule, |(_, module)| module)
}

fn class_name(rule: &'static str) -> String {
    let module = module(rule);
    let package = PACKAGES
        .iter()
        .find(|(_, modules)| modules.contains(&module))
        .map(|(package, _)| *package)
        .or_else(|| {
            let has = |part: &str| module.contains(part);
            if has("Javadoc") || has("Atclause") || has("BlockTag") {
                Some("javadoc")
            } else if has("Whitespace") || has("Wrap") || has("Separator") || has("Pad") {
                Some("whitespace")
            } else if has("Name") && module != "OuterTypeFilename" || has("Abbreviation") {
                Some("naming")
            } else {
                None
            }
        });
    let package = package.map_or_else(String::new, |package| format!("{package}."));
    format!("com.puppycrawl.tools.checkstyle.checks.{package}{module}Check")
}

struct Range {
    names: Vec<String>,
    start: u32,
    end: Option<u32>,
}

fn annotations(file: &File<'_>, found: &mut Vec<Finding>) {
    let mut ranges = Vec::new();
    for (id, node) in file.nodes() {
        let modifiers = match &node.data {
            Data::Class(class) => class.modifiers,
            Data::Method(method) => method.modifiers,
            Data::Variable(variable) => variable.modifiers,
            _ => continue,
        };
        let Data::Modifiers { annotations, .. } = file.data(modifiers) else {
            continue;
        };
        let names: Vec<String> = annotations
            .iter()
            .filter_map(|annotation| suppressed_names(file, *annotation))
            .flatten()
            .collect();
        if !names.is_empty() {
            ranges.push(Range {
                names,
                start: node.start,
                end: target_end(file, id),
            });
        }
    }
    if ranges.is_empty() {
        return;
    }
    found.retain(|finding| {
        !ranges
            .iter()
            .any(|range| covers(file, range, finding) && names_rule(&range.names, finding.rule))
    });
}

fn covers(file: &File<'_>, range: &Range, finding: &Finding) -> bool {
    let at = |offset: u32| {
        let index = file.line_index(offset);
        let before = span(file.source, file.line_start(index), offset as usize);
        let column = u32::try_from(before.chars().count() + 1).unwrap_or(u32::MAX);
        (file.line(offset), column)
    };
    let (start, end) = (at(range.start), range.end.map(at));
    finding.column.map_or_else(
        || finding.line >= start.0 && end.is_none_or(|end| finding.line <= end.0),
        |column| {
            let place = (finding.line, column);
            place >= start && end.is_none_or(|end| place < end)
        },
    )
}

fn names_rule(names: &[String], rule: &'static str) -> bool {
    let module = module(rule);
    names.iter().any(|name| {
        let name = name.strip_prefix("checkstyle:").unwrap_or(name);
        if name == "all" || (name == rule && module != rule) {
            return true;
        }
        let last = name.rsplit('.').next().unwrap_or(name).to_ascii_lowercase();
        last.strip_suffix("check").unwrap_or(&last) == module.to_ascii_lowercase()
    })
}

fn suppressed_names(file: &File<'_>, annotation: Id) -> Option<Vec<String>> {
    let Data::Annotation { ty, args, .. } = file.data(annotation) else {
        return None;
    };
    let name = file.text(file.ast[*ty].start, file.ast[*ty].end);
    if name != "SuppressWarnings" && name != "java.lang.SuppressWarnings" {
        return None;
    }
    let first = *args.first()?;
    let value = match file.data(first) {
        Data::Assignment { value, .. } => *value,
        _ => first,
    };
    Some(match file.data(value) {
        Data::NewArray {
            initializers: Some(values),
            ..
        } => values
            .iter()
            .filter_map(|value| constant(file, *value))
            .collect(),
        _ => constant(file, value).into_iter().collect(),
    })
}

fn constant(file: &File<'_>, id: Id) -> Option<String> {
    let node = &file.ast[id];
    let text = file.text(node.start, node.end);
    match &node.data {
        Data::Literal {
            kind: LiteralKind::String,
        } => Some(text.strip_prefix('"')?.strip_suffix('"')?.to_owned()),
        Data::Literal {
            kind: LiteralKind::TextBlock,
        } => {
            let content = text.strip_prefix("\"\"\"")?.strip_suffix("\"\"\"")?;
            Some(content.trim().to_owned())
        }
        Data::Identifier { name } | Data::MemberSelect { name, .. } => Some((*name).to_owned()),
        _ => None,
    }
}

fn target_end(file: &File<'_>, id: Id) -> Option<u32> {
    let is_last = |list: &[Id]| list.last() == Some(&id);
    let after = || file.next(file.ast[id].end).map(|token| token.start);
    let Some(parent) = file.parent(id) else {
        return after();
    };
    match file.data(parent) {
        Data::Method(method) if is_last(&method.params) => None,
        Data::Class(class) if is_last(&class.record_components) => None,
        Data::Lambda { params, .. } if is_last(params) => None,
        Data::For { .. } => None,
        Data::Try { resources, .. } if is_last(resources) => None,
        Data::BindingPattern { .. } => pattern_end(file, parent),
        Data::Block { .. } | Data::Case { .. } if matches!(file.data(id), Data::Variable(_)) => {
            [file.previous(file.ast[id].end), file.next(file.ast[id].end)]
                .into_iter()
                .flatten()
                .find(|token| token.kind == TokenKind::Semicolon)
                .map(|token| token.start)
        }
        _ => after(),
    }
}

fn pattern_end(file: &File<'_>, pattern: Id) -> Option<u32> {
    let after = file.next(file.ast[pattern].end).map(|token| token.start);
    match file.data(file.parent(pattern)?) {
        Data::DeconstructionPattern { patterns, .. } if patterns.last() != Some(&pattern) => after,
        Data::PatternCaseLabel { .. } => after.filter(|at| {
            file.next(*at)
                .is_none_or(|token| token.kind != TokenKind::Arrow)
        }),
        _ => None,
    }
}

struct Tag {
    line: u32,
    column: u32,
    names: String,
    is_off: bool,
}

fn tagged<'t>(line: &'t str, mark: &str) -> Option<(&'t str, &'t str)> {
    let mut from = 0;
    while let Some(at) = span(line, from, line.len()).find("CHECKSTYLE") {
        from += at + "CHECKSTYLE".len();
        let mut rest = span(line, from, line.len()).chars();
        _ = rest.next()?;
        if let Some(names) = rest
            .as_str()
            .strip_prefix(mark)
            .and_then(|rest| rest.strip_prefix(": "))
        {
            let end = names
                .find(|c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '|')
                .unwrap_or(names.len());
            if end > 0 {
                return Some(names.split_at(end));
            }
        }
    }
    None
}

fn matches_class(names: &str, class: &str) -> bool {
    names.split('|').any(|name| class.contains(name))
}

fn comments(file: &File<'_>, found: &mut Vec<Finding>) {
    if !file.source.contains("CHECKSTYLE") {
        return;
    }
    let mut tags = Vec::new();
    let mut next_line = Vec::new();
    for comment in &file.lexed.comments {
        let text = file.text(comment.start, comment.end);
        let first = file.line(comment.start);
        for (line, text) in (first..).zip(text.split('\n')) {
            let column = if line == first {
                file.column(comment.start)
            } else {
                1
            };
            for (mark, is_off) in [("OFF", true), ("ON", false)] {
                if let Some((names, _)) = tagged(text, mark) {
                    tags.push(Tag {
                        line,
                        column,
                        names: names.to_owned(),
                        is_off,
                    });
                    break;
                }
            }
            if let Some((names, _)) = tagged(text, "SUPPRESS") {
                next_line.push((line, names));
            }
        }
    }
    let mut near = Vec::new();
    for index in 0..file.line_count() {
        near.extend(nearby(file.line_text(index), index + 1));
    }
    found.retain(|finding| {
        let class = class_name(finding.rule);
        let line = finding.line;
        let in_reach = near
            .iter()
            .any(|(first, last, name)| (*first..=*last).contains(&line) && class.contains(name));
        if FILE_RULES.contains(&finding.rule) {
            return !in_reach;
        }
        let place = (line, finding.column.unwrap_or(0));
        let is_off = tags
            .iter()
            .rfind(|tag| (tag.line, tag.column) <= place && matches_class(&tag.names, &class))
            .is_some_and(|tag| tag.is_off);
        let is_next = next_line
            .iter()
            .any(|(at, names)| (*at..=at + 1).contains(&line) && matches_class(names, &class));
        !in_reach && !is_off && !is_next
    });
}

fn nearby(text: &str, line: usize) -> Option<(u32, u32, &str)> {
    let mut from = 0;
    while let Some(at) = span(text, from, text.len()).find("CHECKSTYLE") {
        let start = from + at;
        from = start + "CHECKSTYLE".len();
        let Some((names, rest)) = tagged(span(text, start, text.len()), "SUPPRESS") else {
            continue;
        };
        let Some(count) = rest.strip_prefix(" for ") else {
            continue;
        };
        let Some((count, after)) = count.split_once(' ') else {
            continue;
        };
        let signed = count
            .strip_prefix(['+', '-'])
            .is_some_and(|digits| digits.bytes().all(|b| b.is_ascii_digit()));
        if signed && after.starts_with("lines") && !names.contains('|') {
            let line = i64::try_from(line).ok()?;
            let other = line + count.parse::<i64>().ok()?;
            let clamp = |line: i64| u32::try_from(line.max(0)).unwrap_or(u32::MAX);
            return Some((clamp(line.min(other)), clamp(line.max(other)), names));
        }
    }
    None
}

fn text_blocks(file: &File<'_>, found: &mut Vec<Finding>) {
    let mut line_length: Arena<bool> = vec![false; file.line_count()].into();
    let mut indentation: Arena<bool> = vec![false; file.line_count()].into();
    let (mut in_text, mut at_margin) = (false, false);
    for index in 0..file.line_count() {
        let text = file.line_text(index);
        let closes = text
            .trim_start()
            .strip_prefix("\"\"\"")
            .is_some_and(|rest| !rest.is_empty());
        if text.trim_end().ends_with("\"\"\"") {
            in_text = true;
        } else if closes {
            in_text = false;
        }
        if text.starts_with("\"\"\"") {
            at_margin = true;
        } else if !text.is_empty() {
            at_margin = false;
        }
        line_length[index] = in_text;
        indentation[index] = at_margin;
    }
    found.retain(|finding| {
        let index = finding.line as usize - 1;
        match finding.rule {
            "LineLength" => !line_length[index],
            "Indentation" => !indentation[index],
            _ => true,
        }
    });
}
