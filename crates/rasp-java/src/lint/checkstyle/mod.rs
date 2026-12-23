mod blocks;
mod comments;
mod indentation;
mod javadoc;
mod lines;
mod naming;
pub mod project;
mod siblings;
mod suppress;
mod text;
pub mod tree;
mod whitespace;

use super::{File, Finding};
use crate::token::SyntaxError;

type Rule = fn(&File<'_>, &mut Vec<Finding>);

const GROUPS: &[&[Rule]] = &[
    lines::RULES,
    text::RULES,
    blocks::RULES,
    comments::RULES,
    whitespace::RULES,
    indentation::RULES,
    naming::RULES,
    javadoc::RULES,
];

pub const RULES: [&str; 90] = [
    "AbbreviationAsWordInName",
    "AnnotationLocation",
    "ArrayBracketNoWhitespace",
    "ArrayTypeStyle",
    "AtclauseOrder",
    "AvoidEscapedUnicodeCharacters",
    "AvoidModuleImport",
    "AvoidStarImport",
    "CatchParameterName",
    "Checker",
    "ClassTypeParameterName",
    "CommentsIndentation",
    "ConstructorsDeclarationGrouping",
    "CustomImportOrder",
    "EmptyCatchBlock",
    "EmptyLineSeparator",
    "FallThrough",
    "FileTabCharacter",
    "GenericWhitespace",
    "GoogleMethodName",
    "GoogleNonConstantFieldName",
    "GoogleRightCurly",
    "IllegalTokenText",
    "Indentation",
    "InterfaceTypeParameterName",
    "InvalidJavadocPosition",
    "JavadocContentLocation",
    "JavadocLeadingAsteriskAlign",
    "JavadocMethod",
    "JavadocMissingLeadingAsterisk",
    "JavadocParagraph",
    "JavadocTagContinuationIndentation",
    "LambdaParameterName",
    "LeftCurly",
    "LineLength",
    "LocalFinalVariableName",
    "LocalVariableName",
    "MatchXpath",
    "MethodParamPad",
    "MethodTypeParameterName",
    "MissingJavadocMethod",
    "MissingJavadocType",
    "MissingOverrideOnRecordAccessor",
    "MissingSwitchDefault",
    "ModifierOrder",
    "ModuleDirectiveOrder",
    "MultilineCommentLeadingAsteriskPresence",
    "MultipleVariableDeclarations",
    "NeedBraces",
    "NoFinalizer",
    "NoLineWrap",
    "NoWhitespaceBefore",
    "NoWhitespaceBeforeCaseDefaultColon",
    "NonEmptyAtclauseDescription",
    "OneStatementPerLine",
    "OneTopLevelClass",
    "OperatorWrap",
    "OuterTypeFilename",
    "OverloadMethodsDeclarationOrder",
    "PackageDeclaration",
    "PackageName",
    "ParameterName",
    "ParenPad",
    "PatternVariableName",
    "RecordComponentName",
    "RecordTypeParameterName",
    "RegexpSingleline",
    "RequireEmptyLineBeforeBlockTagGroup",
    "SeparatorWrap",
    "SingleLineJavadoc",
    "SingleSpaceSeparator",
    "SummaryJavadoc",
    "SuppressWarningsFilter",
    "SuppressWarningsHolder",
    "SuppressWithNearbyCommentFilter",
    "SuppressWithNearbyTextFilter",
    "SuppressWithPlainTextCommentFilter",
    "SuppressionCommentFilter",
    "SuppressionFilter",
    "SuppressionXpathFilter",
    "SuppressionXpathSingleFilter",
    "TextBlockGoogleStyleFormatting",
    "TodoComment",
    "TreeWalker",
    "TypeName",
    "UpperEll",
    "VariableDeclarationUsageDistance",
    "WhitespaceAfter",
    "WhitespaceAround",
    "WhitespaceBeforeEmptyBody",
];

#[expect(clippy::missing_errors_doc, reason = "the error type says what failed")]
pub fn check(path: &str, source: &str) -> Result<Vec<Finding>, SyntaxError> {
    let file = File::new(path, source)?;
    let mut found = Vec::new();
    let is_blank = file.next(0).is_none();
    let groups = if is_blank { &[lines::RULES] } else { GROUPS };
    for rule in groups.iter().copied().flatten() {
        rule(&file, &mut found);
    }
    suppress::filter(&file, &mut found);
    found.sort();
    found.dedup();
    Ok(found)
}
