use std::cell::OnceCell;
use std::collections::HashMap;
use std::rc::Rc;

use super::super::super::tree::Kind;
use super::super::pattern::Pattern;
use super::super::source::Source;
use super::super::xpath::{Match, Query};
use super::{Place, Subject};
use crate::token::SyntaxError;

const ON_TOKEN: [&str; 59] = [
    "AbbreviationAsWordInName",
    "ArrayBracketNoWhitespace",
    "ArrayTypeStyle",
    "AvoidEscapedUnicodeCharacters",
    "AvoidNestedBlocks",
    "AvoidStarImport",
    "CatchParameterName",
    "ClassTypeParameterName",
    "CommentsIndentation",
    "ConstantName",
    "CustomImportOrder",
    "EmptyBlock",
    "EmptyCatchBlock",
    "EqualsAvoidNull",
    "ExplicitInitialization",
    "FinalLocalVariable",
    "GoogleMethodName",
    "GoogleNonConstantFieldName",
    "GoogleRightCurly",
    "HiddenField",
    "IllegalImport",
    "IllegalInstantiation",
    "IllegalToken",
    "ImportOrder",
    "InnerAssignment",
    "InterfaceTypeParameterName",
    "LocalFinalVariableName",
    "LocalVariableName",
    "MagicNumber",
    "MemberName",
    "MethodName",
    "MethodTypeParameterName",
    "MissingSwitchDefault",
    "ModifierOrder",
    "MultilineCommentLeadingAsteriskPresence",
    "NeedBraces",
    "NoWhitespaceAfter",
    "NoWhitespaceBefore",
    "NoWhitespaceBeforeCaseDefaultColon",
    "OneStatementPerLine",
    "OperatorWrap",
    "PackageName",
    "ParameterAssignment",
    "ParameterName",
    "ParameterNumber",
    "ParenPad",
    "RecordComponentName",
    "RedundantModifier",
    "RightCurly",
    "SeparatorWrap",
    "SimplifyBooleanExpression",
    "StaticVariableName",
    "SuperClone",
    "TodoComment",
    "TypeName",
    "VisibilityModifier",
    "WhitespaceAfter",
    "WhitespaceAround",
    "WhitespaceBeforeEmptyBody",
];

const ON_NODE: [&str; 20] = [
    "ConstructorsDeclarationGrouping",
    "DesignForExtension",
    "EmptyLineSeparator",
    "EqualsHashCode",
    "FallThrough",
    "FinalClass",
    "HideUtilityClassConstructor",
    "InnerTypeLast",
    "InterfaceIsType",
    "JavadocVariable",
    "LeftCurly",
    "MethodLength",
    "MissingJavadocMethod",
    "MissingJavadocType",
    "MissingOverride",
    "MultipleVariableDeclarations",
    "NoClone",
    "OverloadMethodsDeclarationOrder",
    "SingleSpaceSeparator",
    "VariableDeclarationUsageDistance",
];

const ON_ANY: [&str; 6] = [
    "AnnotationLocation",
    "DeclarationOrder",
    "FinalParameters",
    "Indentation",
    "UnnecessaryParentheses",
    "UnusedLocalVariable",
];

const QUOTING: [&str; 3] = ["GoogleMethodName", "MethodName", "MemberName"];

type Matches = HashMap<Place, Vec<Match>>;
pub(super) type Cached = Rc<OnceCell<Matches>>;

pub(super) struct Queried<'c> {
    query: &'c Query,
    quoted: Option<&'c Pattern>,
    matches: Cached,
}

impl<'c> Queried<'c> {
    pub(super) const fn new(
        query: &'c Query,
        quoted: Option<&'c Pattern>,
        matches: Cached,
    ) -> Self {
        Self {
            query,
            quoted,
            matches,
        }
    }

    fn matches(&self, source: &Source<'_, '_>) -> Result<&Matches, SyntaxError> {
        if let Some(matches) = self.matches.get() {
            return Ok(matches);
        }
        let mut matches = Matches::new();
        for one in self.query.select(source)? {
            let place = source.file.token_finding("", one.start, String::new());
            let place = (place.line, place.column.unwrap_or(0));
            matches.entry(place).or_default().push(one);
        }
        Ok(self.matches.get_or_init(|| matches))
    }

    pub(super) fn has(
        &self,
        place: Place,
        subject: &Subject<'_>,
        source: &Source<'_, '_>,
    ) -> Result<bool, SyntaxError> {
        let Some(matches) = self.matches(source)?.get(&place) else {
            return Ok(false);
        };
        let start = matches.first().map_or(0, |one| one.start);
        let is_match = |kind: Kind| matches.iter().any(|one| one.kind == kind);
        let is_hidden = match reported(short(subject.class), start, source) {
            Reported::At(kind) => Some(is_match(kind)),
            Reported::Among(kinds) => kinds.into_iter().all(is_match).then_some(true),
            Reported::Unknown => None,
        };
        let is_hidden = is_hidden.ok_or_else(|| SyntaxError {
            offset: start,
            message: "The path query of a filter may cover this finding or not".to_owned(),
        })?;
        Ok(is_hidden
            && self
                .quoted
                .is_none_or(|quoted| is_quoted(quoted, start, source)))
    }
}

enum Reported {
    At(Kind),
    Among(Vec<Kind>),
    Unknown,
}

fn reported(module: &str, start: u32, source: &Source<'_, '_>) -> Reported {
    let items = source.document().into_iter();
    let mut items = items.flat_map(|document| document.starting(start));
    let kind = if ON_TOKEN.contains(&module) {
        items.find(|item| item.start < item.end)
    } else if ON_NODE.contains(&module) {
        items.find(|item| item.kind != Some(Kind::CompilationUnit))
    } else if ON_ANY.contains(&module) {
        return Reported::Among(items.filter_map(|item| item.kind).collect());
    } else {
        None
    };
    kind.and_then(|item| item.kind)
        .map_or(Reported::Unknown, Reported::At)
}

fn is_quoted(quoted: &Pattern, start: u32, source: &Source<'_, '_>) -> bool {
    let name = source.file.next(start);
    name.is_some_and(|name| quoted.is_match(source.file.token_text(name)))
}

fn short(class: &str) -> &str {
    let class = class.rsplit('.').next().unwrap_or(class);
    class.strip_suffix("Check").unwrap_or(class)
}

pub(super) fn quoted(message: &str) -> Option<Pattern> {
    let name = message.strip_prefix('\'')?.strip_suffix('\'')?;
    let is_plain = |c: char| c.is_ascii_alphanumeric() || "_-?:*+|()[]".contains(c);
    let mut depth = 0_i32;
    let is_whole = name.chars().all(|c| {
        depth += i32::from(c == '(') - i32::from(c == ')');
        is_plain(c) && (c != '|' || depth > 0)
    });
    if is_whole { Pattern::new(name) } else { None }
}

pub(in super::super) fn quotes_name(
    module: &str,
    format: Option<&str>,
    messages: &[String],
) -> Option<String> {
    let is_known = |message: &String| {
        let mut parts = message.split("''");
        let has_name = message.contains("''{0}''");
        let inner = parts.nth(1).is_some() && parts.all(is_known_part);
        has_name && inner && !message.replace("''", "").contains('\'')
    };
    let is_known = QUOTING.contains(&module) && messages.iter().all(is_known);
    is_known.then(|| format.unwrap_or_default().to_owned())
}

fn is_known_part(part: &str) -> bool {
    matches!(part, "" | "." | "{1}") || part.contains(' ')
}
