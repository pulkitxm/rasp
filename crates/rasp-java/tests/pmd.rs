use std::collections::BTreeSet;
use std::path::Path;

use rasp_java::lint::pmd;

const DONE: [&str; 122] = [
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

#[test]
fn findings_are_those_of_the_official_tool() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/pmd");
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    let mut wrong = Vec::new();
    for entry in std::fs::read_dir(folder).expect("the folder of the cases") {
        let path = entry.expect("a case").path();
        if path.extension().is_none_or(|extension| extension != "java") {
            continue;
        }
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .expect("a name");
        let source = std::fs::read_to_string(&path).expect("the source of the case");
        let expected = std::fs::read_to_string(path.with_extension("txt")).expect("the findings");
        let mut is_done = |line: &String| {
            let rule = line.split(' ').nth(4).unwrap_or_default();
            seen.extend(DONE.iter().copied().find(|done| *done == rule));
            DONE.contains(&rule)
        };
        let expected: BTreeSet<String> = expected
            .lines()
            .map(str::to_owned)
            .filter(&mut is_done)
            .collect();
        let found: BTreeSet<String> = pmd::check(name, &source)
            .expect("the case parses")
            .iter()
            .map(|found| {
                let ((line, column), (end_line, end_column)) = (found.start, found.end);
                let message = found.message.replace('\n', "\\n").replace('\t', "\\t");
                format!(
                    "{line} {column} {end_line} {end_column} {} {} {message}",
                    found.rule, found.priority
                )
            })
            .filter(is_done)
            .collect();
        wrong.extend(
            expected
                .difference(&found)
                .map(|line| format!("{name}: missing {line}")),
        );
        wrong.extend(
            found
                .difference(&expected)
                .map(|line| format!("{name}: extra {line}")),
        );
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    let unseen: Vec<&str> = DONE
        .iter()
        .copied()
        .filter(|rule| !seen.contains(rule))
        .collect();
    assert!(unseen.is_empty(), "rules without a case: {unseen:?}");
}
