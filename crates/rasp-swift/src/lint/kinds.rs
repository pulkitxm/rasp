use super::file::{Comment, File};
use crate::syntax::{
    AttributeSyntax, ClosureCaptureSpecifierSyntax, DeclModifierSyntax, EnumCaseParameterSyntax,
    ExpressionSegmentSyntax, FunctionParameterSyntax, IdentifierTypeSyntax, KeyPathExprSyntax,
    LabeledExprSyntax, MacroExpansionExprSyntax, MemberTypeSyntax, OperatorDeclSyntax,
    SimpleStringLiteralExprSyntax, StringLiteralExprSyntax, Syntax, SyntaxCollection, SyntaxKind,
    TokenKind, TokenSyntax, TupleTypeElementSyntax, VersionTupleSyntax,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Anchor,
    AttributeBuiltin,
    AttributeId,
    BuildConfigKeyword,
    Comment,
    CommentUrl,
    DocComment,
    DocCommentField,
    Identifier,
    Keyword,
    Number,
    ObjectLiteral,
    Placeholder,
    String,
    Type,
}

impl Kind {
    pub fn is_known_name(name: &str) -> bool {
        Self::from_name(name).is_some()
            || matches!(
                name.to_lowercase().as_str(),
                "argument"
                    | "buildconfig.id"
                    | "comment.mark"
                    | "operator"
                    | "parameter"
                    | "pounddirective.keyword"
            )
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name.to_lowercase().as_str() {
            "attribute.builtin" => Self::AttributeBuiltin,
            "attribute.id" => Self::AttributeId,
            "buildconfig.keyword" => Self::BuildConfigKeyword,
            "comment" => Self::Comment,
            "comment.url" => Self::CommentUrl,
            "doccomment" => Self::DocComment,
            "doccomment.field" => Self::DocCommentField,
            "identifier" => Self::Identifier,
            "keyword" => Self::Keyword,
            "number" => Self::Number,
            "objectliteral" => Self::ObjectLiteral,
            "placeholder" => Self::Placeholder,
            "string" => Self::String,
            "string_interpolation_anchor" => Self::Anchor,
            "typeidentifier" => Self::Type,
            _ => return None,
        })
    }

    pub const fn is_comment(self) -> bool {
        matches!(
            self,
            Self::Comment | Self::CommentUrl | Self::DocComment | Self::DocCommentField
        )
    }
}

#[derive(Clone, Copy, Debug)]
pub struct KindRange {
    pub start: usize,
    pub end: usize,
    pub kind: Kind,
}

impl KindRange {
    fn between(first: Syntax<'_>, last: Syntax<'_>, kind: Kind) -> Self {
        Self {
            start: first.start_position(),
            end: last.end_position_before_trailing_trivia(),
            kind,
        }
    }

    fn of(node: Syntax<'_>, kind: Kind) -> Self {
        Self::between(node, node, kind)
    }
}

pub fn kind_ranges(file: &File<'_>) -> Vec<KindRange> {
    let mut whole: Vec<KindRange> = whole_nodes(file).collect();
    whole.sort_by_key(|range| range.start);
    whole.dedup_by(|inner, outer| inner.start < outer.end);
    let is_inside = |position: usize| {
        let next = whole.partition_point(|range| range.end <= position);
        whole.get(next).is_some_and(|range| range.start <= position)
    };
    let mut ranges: Vec<KindRange> = file
        .tokens
        .iter()
        .flat_map(|token| ranges_of_token(*token))
        .chain(strings(file))
        .filter(|range| !is_inside(range.start))
        .collect();
    ranges.extend(&whole);
    ranges.extend(file.comments.iter().flat_map(ranges_of_comment));
    ranges.sort_by_key(|range| range.start);
    ranges
}

fn whole_nodes(file: &File<'_>) -> impl Iterator<Item = KindRange> {
    let attributes = file
        .nodes::<AttributeSyntax<'_>>()
        .filter_map(range_of_attribute);
    let modifiers = file
        .nodes::<DeclModifierSyntax<'_>>()
        .filter(|modifier| !matches!(modifier.name().text(), "async" | "class" | "static"))
        .map(|modifier| KindRange::of(*modifier, Kind::AttributeBuiltin));
    let captures = file
        .nodes::<ClosureCaptureSpecifierSyntax<'_>>()
        .map(|specifier| KindRange::of(*specifier, Kind::AttributeBuiltin));
    let versions = file.nodes::<VersionTupleSyntax<'_>>().map(|version| {
        let last = version.components().first();
        let last = last.map_or(*version, |component| *component);
        KindRange::between(*version, last, Kind::Number)
    });
    let macros = file
        .nodes::<MacroExpansionExprSyntax<'_>>()
        .filter_map(|expansion| range_of_macro(file, expansion));
    attributes
        .chain(modifiers)
        .chain(captures)
        .chain(versions)
        .chain(macros)
}

fn range_of_attribute(attribute: AttributeSyntax<'_>) -> Option<KindRange> {
    let name = attribute.attribute_name();
    let identifier = name.as_::<IdentifierTypeSyntax<'_>>()?.name();
    let owner = attribute.parent().and_then(|parent| {
        if parent.kind() == SyntaxKind::AttributeList {
            parent.parent()
        } else {
            Some(parent)
        }
    })?;
    let has_name = |known: &[&str]| known.binary_search(&identifier.text()).is_ok();
    let (is_known, last, kind) = match owner.kind() {
        SyntaxKind::SwitchCase => (true, *name, Kind::AttributeId),
        SyntaxKind::ClosureSignature => (has_name(ATTRIBUTES), *name, Kind::AttributeId),
        SyntaxKind::AttributedType => (has_name(ATTRIBUTES), *name, Kind::AttributeBuiltin),
        _ if identifier.text() == "available" => (true, *name, Kind::AttributeBuiltin),
        _ => (has_name(ATTRIBUTES), *attribute, Kind::AttributeBuiltin),
    };
    is_known.then(|| KindRange::between(*attribute, last, kind))
}

fn is_diagnostic(token: TokenSyntax<'_>) -> bool {
    matches!(token.text(), "error" | "warning")
        && token
            .previous_token()
            .is_some_and(|previous| previous.token_kind() == TokenKind::Pound)
}

fn range_of_macro(file: &File<'_>, expansion: MacroExpansionExprSyntax<'_>) -> Option<KindRange> {
    let name = expansion.macro_name();
    match name.text() {
        "colorLiteral" | "fileLiteral" | "imageLiteral" => {
            let range = KindRange::of(*expansion, Kind::ObjectLiteral);
            let is_on_one_line = !file.part(range.start..range.end).contains('\n');
            Some(if is_on_one_line {
                range
            } else {
                KindRange::between(*expansion, *name, Kind::Keyword)
            })
        }
        "column" | "dsohandle" | "file" | "fileID" | "filePath" | "function" | "keyPath"
        | "line" | "selector" => Some(KindRange::between(*expansion, *name, Kind::Keyword)),
        _ => None,
    }
}

fn strings(file: &File<'_>) -> impl Iterator<Item = KindRange> {
    let plain = file
        .nodes::<SimpleStringLiteralExprSyntax<'_>>()
        .map(|string| KindRange::of(*string, Kind::String));
    let interpolated = file
        .nodes::<StringLiteralExprSyntax<'_>>()
        .flat_map(ranges_of_string);
    plain.chain(interpolated)
}

fn ranges_of_string(string: StringLiteralExprSyntax<'_>) -> Vec<KindRange> {
    let mut ranges = Vec::new();
    let mut start = string.start_position();
    let mut push = |start, end, kind| {
        if start < end {
            ranges.push(KindRange { start, end, kind });
        }
    };
    for segment in string.segments().iter() {
        let Some(expression) = segment.as_::<ExpressionSegmentSyntax<'_>>() else {
            continue;
        };
        push(start, expression.start_position(), Kind::String);
        for parenthesis in [expression.left_paren(), expression.right_paren()] {
            let position = parenthesis.start_position();
            start = parenthesis.end_position_before_trailing_trivia();
            push(position, start, Kind::Anchor);
        }
    }
    let end = string.end_position_before_trailing_trivia();
    push(start, end, Kind::String);
    ranges
}

fn ranges_of_token(token: TokenSyntax<'_>) -> Vec<KindRange> {
    if token.token_kind() == TokenKind::RegexLiteralPattern {
        return words_of_regex(token);
    }
    kind_of_token(token)
        .map(|kind| KindRange::of(*token, kind))
        .into_iter()
        .collect()
}

fn words_of_regex(token: TokenSyntax<'_>) -> Vec<KindRange> {
    let is_extended = token
        .parent()
        .and_then(Syntax::first_token)
        .is_some_and(|first| first.token_kind() == TokenKind::RegexPoundDelimiter);
    if is_extended {
        return Vec::new();
    }
    let text = token.text();
    let is_word = |character: char| character.is_alphanumeric() || character == '_';
    text.split(|character| !is_word(character))
        .filter(|word| !word.is_empty())
        .map(|word| {
            let start = token.start_position() + (word.as_ptr().addr() - text.as_ptr().addr());
            KindRange {
                start,
                end: start + word.len(),
                kind: if word.starts_with(|first: char| first.is_ascii_digit()) {
                    Kind::Number
                } else {
                    Kind::Identifier
                },
            }
        })
        .collect()
}

fn kind_of_token(token: TokenSyntax<'_>) -> Option<Kind> {
    let text = token.text();
    if text.starts_with("<#") && text.ends_with("#>") {
        return Some(Kind::Placeholder);
    }
    Some(match token.token_kind() {
        TokenKind::Identifier if is_name_of_type(token) => Kind::Type,
        TokenKind::Identifier if is_diagnostic(token) => return None,
        TokenKind::DollarIdentifier | TokenKind::Identifier => Kind::Identifier,
        TokenKind::FloatLiteral | TokenKind::IntegerLiteral => Kind::Number,
        TokenKind::PrefixOperator if text == "-" && precedes_number(token) => Kind::Number,
        TokenKind::Keyword if is_name(token) => Kind::Identifier,
        TokenKind::Keyword if text == "Self" && is_name_of_type(token) => Kind::Type,
        TokenKind::Keyword if is_fixity(token) => Kind::AttributeBuiltin,
        TokenKind::Keyword if matches!(text, "discard" | "yield") => return None,
        TokenKind::Keyword
        | TokenKind::PoundAvailable
        | TokenKind::PoundUnavailable
        | TokenKind::Wildcard => Kind::Keyword,
        TokenKind::PoundIf
        | TokenKind::PoundElseif
        | TokenKind::PoundElse
        | TokenKind::PoundEndif => Kind::BuildConfigKeyword,
        _ => return None,
    })
}

fn precedes_number(operator: TokenSyntax<'_>) -> bool {
    operator.next_token().is_some_and(|next| {
        matches!(
            next.token_kind(),
            TokenKind::FloatLiteral | TokenKind::IntegerLiteral
        )
    })
}

fn is_fixity(token: TokenSyntax<'_>) -> bool {
    token.index_in_parent() == OperatorDeclSyntax::FIXITY_SPECIFIER
        && token
            .parent()
            .is_some_and(|parent| parent.kind() == SyntaxKind::OperatorDecl)
}

fn is_name(token: TokenSyntax<'_>) -> bool {
    let Some(parent) = token.parent() else {
        return false;
    };
    let index = token.index_in_parent();
    match parent.kind() {
        SyntaxKind::ForStmt => token.text() == "await",
        SyntaxKind::LabeledExpr => index == LabeledExprSyntax::LABEL,
        SyntaxKind::FunctionParameter => matches!(
            index,
            FunctionParameterSyntax::FIRST_NAME | FunctionParameterSyntax::SECOND_NAME
        ),
        SyntaxKind::EnumCaseParameter => matches!(
            index,
            EnumCaseParameterSyntax::FIRST_NAME | EnumCaseParameterSyntax::SECOND_NAME
        ),
        SyntaxKind::TupleTypeElement => matches!(
            index,
            TupleTypeElementSyntax::FIRST_NAME | TupleTypeElementSyntax::SECOND_NAME
        ),
        SyntaxKind::AvailabilityLabeledArgument
        | SyntaxKind::PlatformVersion
        | SyntaxKind::PoundSourceLocationArguments
        | SyntaxKind::AvailabilityArgument => true,
        _ => {
            token.text() != "self"
                && token
                    .previous_token()
                    .is_some_and(|previous| previous.token_kind() == TokenKind::Period)
        }
    }
}

fn is_name_of_type(token: TokenSyntax<'_>) -> bool {
    let index = token.index_in_parent();
    let Some(mut node) = token.parent().filter(|parent| match parent.kind() {
        SyntaxKind::IdentifierType => index == IdentifierTypeSyntax::NAME,
        SyntaxKind::MemberType => index == MemberTypeSyntax::NAME,
        _ => false,
    }) else {
        return false;
    };
    while let Some(parent) = node.parent().filter(|parent| {
        parent.kind() == SyntaxKind::MemberType
            && node.index_in_parent() == MemberTypeSyntax::BASE_TYPE
    }) {
        node = parent;
    }
    let is_root = node.index_in_parent() == KeyPathExprSyntax::ROOT
        && node
            .parent()
            .is_some_and(|parent| parent.kind() == SyntaxKind::KeyPathExpr);
    !is_root && !is_attribute_of_closure(node) && !is_thrown_by_type(node)
}

fn is_attribute_of_closure(name: Syntax<'_>) -> bool {
    name.parent()
        .filter(|attribute| attribute.kind() == SyntaxKind::Attribute)
        .and_then(Syntax::parent)
        .and_then(Syntax::parent)
        .is_some_and(|owner| owner.kind() == SyntaxKind::ClosureSignature)
}

fn is_thrown_by_type(name: Syntax<'_>) -> bool {
    name.parent()
        .filter(|clause| clause.kind() == SyntaxKind::ThrowsClause)
        .and_then(Syntax::parent)
        .filter(|effects| effects.kind() == SyntaxKind::TypeEffectSpecifiers)
        .and_then(Syntax::parent)
        .is_some_and(|owner| owner.kind() != SyntaxKind::ClosureSignature)
}

fn ranges_of_comment(comment: &Comment<'_>) -> Vec<KindRange> {
    let text = comment.text;
    let mut parts = Vec::new();
    let kind = if let Some(line) = text.strip_prefix("///") {
        doc_parts(3, line, &mut parts);
        Kind::DocComment
    } else if let Some(body) = text.strip_prefix("/**") {
        let body = body.strip_suffix("*/").unwrap_or_default();
        let indentation = body
            .split_inclusive('\n')
            .find(|line| !line.trim().is_empty())
            .map_or(0, |line| line.len() - line.trim_start().len());
        let mut start = 3;
        for line in body.split_inclusive('\n') {
            if let Some(content) = line.trim_end().get(indentation..) {
                doc_parts(start + indentation, content, &mut parts);
            }
            start += line.len();
        }
        Kind::DocComment
    } else {
        find_urls(text, 0, &mut parts);
        Kind::Comment
    };
    let mut ranges = Vec::with_capacity(parts.len() * 2 + 1);
    let mut start = 0;
    let mut push = |start: usize, end: usize, kind| {
        if start < end {
            ranges.push(KindRange {
                start: comment.start + start,
                end: comment.start + end,
                kind,
            });
        }
    };
    for part in parts {
        push(start, part.start, kind);
        push(part.start, part.end, part.kind);
        start = part.end;
    }
    push(start, text.len(), kind);
    ranges
}

fn doc_parts(start: usize, line: &str, parts: &mut Vec<KindRange>) {
    if let Some((offset, length)) = field_name(line) {
        parts.push(KindRange {
            start: start + offset,
            end: start + offset + length,
            kind: Kind::DocCommentField,
        });
    } else {
        find_urls(line, start, parts);
    }
}

fn field_name(line: &str) -> Option<(usize, usize)> {
    let text = line.trim_start_matches(' ');
    let spaces = line.len() - text.len();
    let text = text.strip_prefix("- ")?;
    let length = text
        .find(|character: char| !character.is_ascii_alphanumeric() && character != '_')
        .unwrap_or(text.len());
    let (name, rest) = text.split_at(length);
    let name = name.to_ascii_lowercase();
    let is_field = match name.as_str() {
        "parameter" => spaces <= 1 && rest.starts_with(' ') && rest.contains(':'),
        "parameters" => spaces <= 1 && rest.starts_with(':'),
        name => rest.starts_with(':') && FIELDS.binary_search(&name).is_ok(),
    };
    is_field.then_some((spaces + 2, length))
}

fn find_urls(text: &str, offset: usize, parts: &mut Vec<KindRange>) {
    let mut position = offset;
    let mut rest = text;
    while let Some((before, after)) = rest.find(':').map(|colon| rest.split_at(colon)) {
        let url = scheme_length(before, after).and_then(|scheme| {
            let start = before.len() - scheme;
            let text = rest.get(start..)?;
            let url = text.get(..url_length(text))?;
            (!url.is_empty()).then_some((start, url))
        });
        let end = if let Some((start, url)) = url {
            parts.push(KindRange {
                start: position + start,
                end: position + start + without_unpaired_parentheses(url).len(),
                kind: Kind::CommentUrl,
            });
            start + url.len()
        } else {
            before.len() + 1
        };
        position += end;
        rest = rest.get(end..).unwrap_or_default();
    }
}

fn scheme_length(before: &str, rest: &str) -> Option<usize> {
    let schemes: &[&str] = if rest.starts_with("://") {
        SCHEMES
    } else {
        &["mailto", "im", "radar"]
    };
    schemes
        .iter()
        .find(|scheme| before.ends_with(**scheme))
        .map(|scheme| scheme.len())
}

fn url_length(url: &str) -> usize {
    let run = |text: &str, allowed: &str| {
        text.find(|character: char| {
            !character.is_ascii_alphanumeric() && !allowed.contains(character)
        })
        .unwrap_or(text.len())
    };
    let Some((scheme, rest)) = url.split_once(':') else {
        return 0;
    };
    let start = scheme.len() + 1;
    if matches!(scheme, "im" | "mailto") {
        let user = run(rest, "-_");
        let host = rest
            .get(user..)
            .and_then(|rest| rest.strip_prefix('@'))
            .map_or(0, |host| run(host, "-_.!%"));
        return if user == 0 || host == 0 {
            0
        } else {
            start + user + 1 + host
        };
    }
    let slashes = if scheme == "radar" { 0 } else { 2 };
    let path = rest.get(slashes..).unwrap_or_default();
    match run(path, ";/?:@&=+$,-_.!~*'()%#") {
        0 => 0,
        path => start + slashes + path,
    }
}

fn without_unpaired_parentheses(url: &str) -> &str {
    let (mut open, mut unpaired) = (0_usize, 0);
    for character in url.chars() {
        match character {
            '(' => open += 1,
            ')' if open == 0 => unpaired += 1,
            ')' => open -= 1,
            _ => unpaired = 0,
        }
    }
    if url.ends_with(')') {
        url.get(..url.len() - unpaired).unwrap_or(url)
    } else {
        url
    }
}

const ATTRIBUTES: &[&str] = &[
    "GKInspectable",
    "IBAction",
    "IBDesignable",
    "IBInspectable",
    "IBOutlet",
    "IBSegueAction",
    "LLDBDebuggerFunction",
    "NSApplicationMain",
    "NSCopying",
    "NSManaged",
    "Sendable",
    "UIApplicationMain",
    "_addressable",
    "_addressableForDependencies",
    "_addressableSelf",
    "_alignment",
    "_allowFeatureSuppression",
    "_alwaysEmitConformanceMetadata",
    "_alwaysEmitIntoClient",
    "_assemblyVision",
    "_backDeploy",
    "_borrowed",
    "_cdecl",
    "_clangImporterSynthesizedType",
    "_custom",
    "_disallowFeatureSuppression",
    "_disfavoredOverload",
    "_documentation",
    "_dynamicReplacement",
    "_eagerMove",
    "_effects",
    "_exported",
    "_expose",
    "_extern",
    "_fixed_layout",
    "_forbidSerializingReference",
    "_frozen",
    "_hasInitialValue",
    "_hasMissingDesignatedInitializers",
    "_hasStorage",
    "_implementationOnly",
    "_implements",
    "_implicitSelfCapture",
    "_inheritActorContext",
    "_inheritsConvenienceInitializers",
    "_lexicalLifetimes",
    "_lifetime",
    "_local",
    "_marker",
    "_moveOnly",
    "_neverEmitIntoClient",
    "_noAllocation",
    "_noEagerMove",
    "_noExistentials",
    "_noImplicitCopy",
    "_noLocks",
    "_noManualOwnership",
    "_noMetadata",
    "_noObjCBridging",
    "_noRuntime",
    "_nonEphemeral",
    "_nonSendable",
    "_nonescapable",
    "_nonoverride",
    "_objcImplementation",
    "_objcRuntimeName",
    "_objc_non_lazy_realization",
    "_opaqueReturnTypeOf",
    "_optimize",
    "_originallyDefinedIn",
    "_owned",
    "_preInverseGenerics",
    "_preInverseGenericsExceptCopyable",
    "_private",
    "_projectedValueProperty",
    "_rawLayout",
    "_restatedObjCConformance",
    "_semantics",
    "_show_in_interface",
    "_silgen_name",
    "_specialize",
    "_specializeExtension",
    "_spi",
    "_spiOnly",
    "_staticExclusiveOnly",
    "_staticInitializeObjCMetadata",
    "_swift_native_objc_runtime_base",
    "_transparent",
    "_typeEraser",
    "_unavailableFromAsync",
    "_unsafeInheritExecutor",
    "_unsafeNonescapableResult",
    "_unsafeSelfDependentResult",
    "_weakLinked",
    "abi",
    "attached",
    "autoclosure",
    "available",
    "backDeployed",
    "c",
    "concurrent",
    "const",
    "constInitialized",
    "convention",
    "derivative",
    "diagnose",
    "differentiable",
    "discardableResult",
    "dynamicCallable",
    "dynamicMemberLookup",
    "escaping",
    "exclusivity",
    "export",
    "extractConstantsFromMembers",
    "freestanding",
    "frozen",
    "globalActor",
    "implementation",
    "inlinable",
    "inline",
    "isolated",
    "lifetime",
    "main",
    "noDerivative",
    "nonexhaustive",
    "nonisolated",
    "nonobjc",
    "objc",
    "objcMembers",
    "preconcurrency",
    "propertyWrapper",
    "reasync",
    "reparentable",
    "reparented",
    "requires_stored_property_inits",
    "resultBuilder",
    "rethrows",
    "retroactive",
    "safe",
    "section",
    "sensitive",
    "specialized",
    "storageRestrictions",
    "testable",
    "transpose",
    "unchecked",
    "unsafe",
    "unsafe_no_objc_tagged_pointer",
    "usableFromInline",
    "used",
    "warn_unqualified_access",
];

const FIELDS: &[&str] = &[
    "attention",
    "author",
    "authors",
    "bug",
    "complexity",
    "copyright",
    "date",
    "experiment",
    "important",
    "invariant",
    "keyword",
    "localizationkey",
    "mutatingvariant",
    "nonmutatingvariant",
    "note",
    "parameters",
    "postcondition",
    "precondition",
    "recommended",
    "recommendedover",
    "remark",
    "remarks",
    "requires",
    "returns",
    "seealso",
    "since",
    "tag",
    "throws",
    "todo",
    "version",
    "warning",
];

const SCHEMES: &[&str] = &[
    "acap",
    "afp",
    "afs",
    "cid",
    "data",
    "fax",
    "feed",
    "file",
    "ftp",
    "go",
    "gopher",
    "http",
    "https",
    "imap",
    "ldap",
    "mailserver",
    "mid",
    "modem",
    "news",
    "nntp",
    "opaquelocktoken",
    "pop",
    "prospero",
    "rdar",
    "rtsp",
    "service",
    "sip",
    "soap.beep",
    "soap.beeps",
    "tel",
    "telnet",
    "tip",
    "tn3270",
    "urn",
    "vemmi",
    "wais",
    "xcdoc",
    "z39.50r",
    "z39.50s",
    "radar",
];

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{ATTRIBUTES, FIELDS, Kind, kind_ranges};
    use crate::lint::with_file;
    use crate::lint::written::{Formatter, default_settings};

    fn kinds(source: &str) -> Vec<(String, Kind)> {
        let formatter = Formatter::new(&default_settings);
        with_file(Path::new("a.swift"), source, &formatter, |file| {
            kind_ranges(file)
                .into_iter()
                .map(|range| (file.part(range.start..range.end).to_owned(), range.kind))
                .collect()
        })
        .expect("the source is valid")
    }

    fn assert_kinds(source: &str, expected: &[(&str, Kind)]) {
        let expected: Vec<_> = expected
            .iter()
            .map(|(text, kind)| ((*text).to_owned(), *kind))
            .collect();
        assert_eq!(kinds(source), expected, "{source}");
    }

    #[test]
    fn the_lists_are_sorted() {
        assert!(ATTRIBUTES.is_sorted());
        assert!(FIELDS.is_sorted());
    }

    #[test]
    fn known_attributes_and_modifiers_are_one_range() {
        assert_kinds(
            "@objc(a:) private(set) static var b = 1",
            &[
                ("@objc(a:)", Kind::AttributeBuiltin),
                ("private(set)", Kind::AttributeBuiltin),
                ("static", Kind::Keyword),
                ("var", Kind::Keyword),
                ("b", Kind::Identifier),
                ("1", Kind::Number),
            ],
        );
        assert_kinds(
            "@Wrapped(a: -1) @available(iOS 15.0, *) var b: C",
            &[
                ("Wrapped", Kind::Type),
                ("a", Kind::Identifier),
                ("-", Kind::Number),
                ("1", Kind::Number),
                ("@available", Kind::AttributeBuiltin),
                ("iOS", Kind::Identifier),
                ("15.0", Kind::Number),
                ("var", Kind::Keyword),
                ("b", Kind::Identifier),
                ("C", Kind::Type),
            ],
        );
        assert_kinds(
            "a { @Sendable in b }",
            &[
                ("a", Kind::Identifier),
                ("@Sendable", Kind::AttributeId),
                ("in", Kind::Keyword),
                ("b", Kind::Identifier),
            ],
        );
    }

    #[test]
    fn names_and_types_are_told_apart() {
        assert_kinds(
            "a.init(for: \\B.c, d as? E.F, _ + #line)",
            &[
                ("a", Kind::Identifier),
                ("init", Kind::Identifier),
                ("for", Kind::Identifier),
                ("B", Kind::Identifier),
                ("c", Kind::Identifier),
                ("d", Kind::Identifier),
                ("as", Kind::Keyword),
                ("E", Kind::Type),
                ("F", Kind::Type),
                ("_", Kind::Keyword),
                ("#line", Kind::Keyword),
            ],
        );
    }

    #[test]
    fn a_string_ends_at_an_interpolation() {
        assert_kinds(
            "\"\"\"\n  a\n    \\(b)\n  \"\"\"",
            &[
                ("\"\"\"\n  a\n    ", Kind::String),
                ("(", Kind::Anchor),
                ("b", Kind::Identifier),
                (")", Kind::Anchor),
                ("\n  \"\"\"", Kind::String),
            ],
        );
        assert_kinds(
            "/a1 2/\n#/b/#",
            &[("a1", Kind::Identifier), ("2", Kind::Number)],
        );
    }

    #[test]
    fn comments_hold_addresses_and_fields() {
        assert_kinds(
            "// (http://a.b/c) d: e\n/// - Returns: f\n/// mailto:g@h.i\nj",
            &[
                ("// (", Kind::Comment),
                ("http://a.b/c", Kind::CommentUrl),
                (") d: e", Kind::Comment),
                ("/// - ", Kind::DocComment),
                ("Returns", Kind::DocCommentField),
                (": f", Kind::DocComment),
                ("/// ", Kind::DocComment),
                ("mailto:g@h.i", Kind::CommentUrl),
                ("j", Kind::Identifier),
            ],
        );
        assert_kinds(
            "/**\n  - Note: \u{e9}\n    - Parameters: a\n */",
            &[
                ("/**\n  - ", Kind::DocComment),
                ("Note", Kind::DocCommentField),
                (": \u{e9}\n    - Parameters: a\n */", Kind::DocComment),
            ],
        );
    }
}
