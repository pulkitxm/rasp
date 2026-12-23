/*!
Portions of this module are ported from PMD 7.30.0.
Copyright (c) 2003-2009, InfoEther, LLC. All rights reserved.
This product includes software developed in part by support from the Defense Advanced Research
Project Agency (DARPA). See LICENSE-pmd.
*/

mod accessors;
mod bestpractices;
mod codestyle;
mod comments;
mod conditionals;
pub mod dataflow;
mod design;
mod documentation;
mod errorprone;
mod escapes;
mod expressions;
mod literal;
mod multithreading;
mod paths;
mod performance;
mod printing;
pub mod project;
mod report;
mod singletons;
mod suppress;
mod testing;
mod tree;
pub mod types;
mod typing;
mod utility;

use super::File;
use crate::token::SyntaxError;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Violation {
    pub start: (u32, u32),
    pub end: (u32, u32),
    pub rule: &'static str,
    pub priority: u8,
    pub message: String,
}

type Rule = fn(&File<'_>, &mut Vec<Violation>);

const BYTE_ORDER_MARK: char = '\u{feff}';

const GROUPS: &[&[Rule]] = &[
    bestpractices::RULES,
    codestyle::RULES,
    design::RULES,
    dataflow::RULES,
    documentation::RULES,
    errorprone::RULES,
    multithreading::RULES,
    performance::RULES,
];

pub const RULES: [&str; 122] = [
    "AbstractClassWithoutAnyMethod",
    "AssignmentInOperand",
    "AssignmentToNonFinalStatic",
    "AvoidAccessibilityAlteration",
    "AvoidBranchingStatementAsLastInLoop",
    "AvoidCatchingGenericException",
    "AvoidDecimalLiteralsInBigDecimalConstructor",
    "AvoidDollarSigns",
    "AvoidInstanceofChecksInCatchClause",
    "AvoidMessageDigestField",
    "AvoidMultipleUnaryOperators",
    "AvoidStringBufferField",
    "AvoidThreadGroup",
    "AvoidUsingHardCodedIP",
    "AvoidUsingOctalValues",
    "AvoidUsingVolatile",
    "BigIntegerInstantiation",
    "BrokenNullCheck",
    "CheckResultSet",
    "ClassCastExceptionWithToArray",
    "ClassNamingConventions",
    "ClassWithOnlyPrivateConstructorsShouldBeFinal",
    "CloneMethodMustBePublic",
    "CloneMethodMustImplementCloneable",
    "CloneMethodReturnTypeMustMatchClassName",
    "CloseResource",
    "CollectionTypeMismatch",
    "CompareObjectsWithEquals",
    "ComparisonWithNaN",
    "ConstantsInInterface",
    "ControlStatementBraces",
    "DanglingJavadoc",
    "DefaultLabelNotLastInSwitch",
    "DoNotCallGarbageCollectionExplicitly",
    "DoNotExtendJavaLangError",
    "DoNotExtendJavaLangThrowable",
    "DontCallThreadRun",
    "DontUseFloatTypeForLoopIndices",
    "DoubleBraceInitialization",
    "DoubleCheckedLocking",
    "EmptyCatchBlock",
    "EmptyControlStatement",
    "EmptyFinalizer",
    "EqualsNull",
    "ExtendsObject",
    "FinalFieldCouldBeStatic",
    "FinalParameterInAbstractMethod",
    "ForLoopCanBeForeach",
    "ForLoopShouldBeWhileLoop",
    "FormalParameterNamingConventions",
    "GuardLogStatement",
    "IdempotentOperations",
    "IdenticalCatchBranches",
    "ImplicitSwitchFallThrough",
    "InstantiableUtilityClass",
    "InstantiationToGetClass",
    "JumbledIncrementer",
    "LambdaCanBeMethodReference",
    "LiteralsFirstInComparisons",
    "LocalVariableNamingConventions",
    "LogicInversion",
    "LooseCoupling",
    "MethodNamingConventions",
    "MisplacedNullCheck",
    "MissingOverride",
    "MissingStaticMethodInNonInstantiatableClass",
    "NoPackage",
    "NonCaseLabelInSwitch",
    "NonExhaustiveSwitch",
    "NonStaticInitializer",
    "NonThreadSafeSingleton",
    "OneDeclarationPerLine",
    "OptimizableToArrayCall",
    "OverrideBothEqualsAndHashCodeOnComparable",
    "OverrideBothEqualsAndHashcode",
    "PackageCase",
    "PreserveStackTrace",
    "PrimitiveWrapperInstantiation",
    "ProperCloneImplementation",
    "ProperLogger",
    "ProtectedMemberInFinalClass",
    "ReturnEmptyCollectionRatherThanNull",
    "ReturnFromFinallyBlock",
    "SimplifiableTestAssertion",
    "SimplifiedTernary",
    "SimplifyBooleanReturns",
    "SimplifyConditional",
    "SingleMethodSingleton",
    "SingletonClassReturningNewInstance",
    "SingularField",
    "SuspiciousEqualsMethodName",
    "SuspiciousHashcodeMethodName",
    "SuspiciousOctalEscape",
    "TypeParameterNamingConventions",
    "UncommentedEmptyConstructor",
    "UncommentedEmptyMethodBody",
    "UnconditionalIfStatement",
    "UnnecessaryAnnotationValueElement",
    "UnnecessaryConstructor",
    "UnnecessaryConversionTemporary",
    "UnnecessaryFullyQualifiedName",
    "UnnecessaryImport",
    "UnnecessaryModifier",
    "UnnecessaryReturn",
    "UnnecessarySemicolon",
    "UnsynchronizedStaticFormatter",
    "UnusedFormalParameter",
    "UnusedLabel",
    "UnusedLocalVariable",
    "UnusedNullCheckInEquals",
    "UnusedPrivateField",
    "UnusedPrivateMethod",
    "UnusedReturnValue",
    "UseCollectionIsEmpty",
    "UseEqualsToCompareStrings",
    "UseLocaleWithCaseConversions",
    "UseNotifyAllInsteadOfNotify",
    "UseStandardCharsets",
    "UselessOverridingMethod",
    "UselessParentheses",
    "UselessQualifiedThis",
    "VariableCanBeInlined",
];

pub fn check(path: &str, source: &str) -> Result<Vec<Violation>, SyntaxError> {
    let source = source.strip_prefix(BYTE_ORDER_MARK).unwrap_or(source);
    escapes::lint(source, |source| run(path, source))
}

fn run(path: &str, source: &str) -> Result<Vec<Violation>, SyntaxError> {
    let file = File::new(path, source)?;
    let mut found = Vec::new();
    for rule in GROUPS.iter().copied().flatten() {
        rule(&file, &mut found);
    }
    suppress::filter(&file, &mut found);
    found.sort();
    found.dedup();
    Ok(found)
}
