use super::super::super::super::javadoc::{Doc, content, summary as summaries};
use super::super::super::super::tree::{Kind, Ref};
use super::super::super::Check;
use super::super::super::options::Options;
use super::super::super::source::{Found, Source};
use super::docs::Comment;
use super::{UNREADABLE, only_tight};
use crate::lint::{File, Finding};
use std::sync::Arc;

const LONGEST: usize = 100_000;

pub fn each(
    options: &mut Options<'_>,
    check: impl Fn(&File<'_>, &Doc<'_>, &mut Vec<Finding>) + Send + Sync + 'static,
) -> Check {
    every(options, move |_, comment, doc, found| {
        if !comment.is_repeated {
            found.add(|file, found| check(file, doc, found));
        }
    })
}

pub fn every(
    options: &mut Options<'_>,
    check: impl Fn(&Source<'_, '_>, &Comment<'_>, &Doc<'_>, &mut Found<'_>) + Send + Sync + 'static,
) -> Check {
    only_tight(options);
    options.reads(Arc::new(|_, _| true));
    Box::new(move |source, found| {
        for comment in &source.comments().all {
            match &*comment.parsed {
                Ok(doc) => check(source, comment, doc, found),
                Err(wrong) => found.line(source.file.line(*wrong), UNREADABLE),
            }
        }
    })
}

fn words(options: &mut Options<'_>, name: &'static str, default: &'static str) -> Vec<String> {
    let words = options.words(name, default).into_iter();
    words
        .map(|word| word.strip_prefix('@').unwrap_or(&word).to_owned())
        .collect()
}

pub fn order(options: &mut Options<'_>) -> Check {
    let tags = words(
        options,
        "tagOrder",
        "@author,@version,@param,@return,@throws,@exception,@see,@since,@serial,@serialField,@serialData,@deprecated",
    );
    let default = [
        Kind::ClassDef,
        Kind::CompactCtorDef,
        Kind::CtorDef,
        Kind::EnumDef,
        Kind::InterfaceDef,
        Kind::MethodDef,
        Kind::RecordDef,
        Kind::VariableDef,
    ];
    let more = [
        Kind::AnnotationDef,
        Kind::AnnotationFieldDef,
        Kind::EnumConstantDef,
    ];
    let targets = options.kinds("target", &default, &more);
    every(options, move |source, comment, doc, found| {
        if targets.has(source.kind(comment.owner)) && is_direct(source, comment.owner) {
            let tags: Vec<&str> = tags.iter().map(String::as_str).collect();
            found.add(|file, found| content::order(file, doc, &tags, found));
        }
    })
}

fn is_direct(source: &Source<'_, '_>, owner: Ref) -> bool {
    if source.kind(owner) == Kind::EnumConstantDef {
        return source.annotations(owner).next().is_none();
    }
    let modifiers = source.child(owner, Kind::Modifiers);
    if modifiers.is_some_and(|modifiers| source.has_children(modifiers)) {
        return true;
    }
    let is_type = matches!(
        source.kind(owner),
        Kind::MethodDef | Kind::CtorDef | Kind::VariableDef | Kind::AnnotationFieldDef
    );
    let class = source.child(owner, Kind::Type);
    let class = class.and_then(|class| source.first(class));
    !is_type || !source.has(owner, Kind::TypeParameters) && !source.is(class, Kind::Dot)
}

pub fn alignment(options: &mut Options<'_>) -> Check {
    let indentation = options.number("indentation", 1);
    every(options, move |source, comment, doc, found| {
        let indentation = u32::try_from(indentation).unwrap_or(1);
        if comment.is_repeated {
            let own = Doc::parse(source.file, comment.start + 3, comment.end - 2);
            if let Ok(own) = own {
                found.add(|file, found| content::alignment(file, &own, &[], indentation, found));
            }
        } else {
            found.add(|file, found| content::alignment(file, doc, &doc.nodes, indentation, found));
        }
    })
}

pub fn asterisks(options: &mut Options<'_>) -> Check {
    each(options, content::asterisks)
}

pub fn paragraphs(options: &mut Options<'_>) -> Check {
    let style = content::Paragraphs {
        allows_line: options.flag("allowNewlineParagraph", true),
        reports_all: true,
    };
    each(options, move |file, doc, found| {
        content::paragraphs(file, doc, style, found);
    })
}

pub fn continuation(options: &mut Options<'_>) -> Check {
    let offset = options.number("offset", 4);
    each(options, move |file, doc, found| {
        content::continuations(file, doc, offset, found);
    })
}

pub fn descriptions(options: &mut Options<'_>) -> Check {
    let tokens = [
        ("PARAM_BLOCK_TAG", "param"),
        ("RETURN_BLOCK_TAG", "return"),
        ("THROWS_BLOCK_TAG", "throws"),
        ("EXCEPTION_BLOCK_TAG", "exception"),
        ("DEPRECATED_BLOCK_TAG", "deprecated"),
        ("SINCE_BLOCK_TAG", "since"),
    ];
    let mut tags = Vec::new();
    for word in options.words("javadocTokens", "") {
        let old = word.strip_suffix("_LITERAL");
        let is_named = |token: &str| {
            token == word || old.is_some_and(|old| token.strip_suffix("_BLOCK_TAG") == Some(old))
        };
        match tokens.iter().find(|(token, _)| is_named(token)) {
            Some((_, tag)) => tags.push(*tag),
            None => options.refuse("javadocTokens"),
        }
    }
    if tags.is_empty() {
        tags.extend(content::DESCRIBED);
    }
    each(options, move |file, doc, found| {
        content::descriptions(file, doc, &tags, found);
    })
}

pub fn spacing(options: &mut Options<'_>) -> Check {
    each(options, |file, doc, found| {
        content::spacing(file, doc, true, found);
    })
}

pub fn single(options: &mut Options<'_>) -> Check {
    let ignored = words(options, "ignoredTags", "");
    let ignores_inline = options.flag("ignoreInlineTags", true);
    each(options, move |file, doc, found| {
        let ignored: Vec<&str> = ignored.iter().map(String::as_str).collect();
        content::single(file, doc, &ignored, !ignores_inline, found);
    })
}

pub fn summary(options: &mut Options<'_>) -> Check {
    let period = options.text("period", ".");
    let ends_with_period = !period.is_empty();
    if ends_with_period && period != "." {
        options.refuse("period");
    }
    let pattern = options.pattern("forbiddenSummaryFragments", "^$");
    each(options, move |file, doc, found| {
        let forbidden = summaries::Forbidden {
            is_forbidden: &|text| pattern.finds(text),
            longest: LONGEST,
            reads_sentence: true,
            ends_with_period,
        };
        summaries::check(file, doc, &forbidden, found);
    })
}
