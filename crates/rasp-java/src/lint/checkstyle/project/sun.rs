use super::Module;

const TREE: [&str; 58] = [
    "InvalidJavadocPosition",
    "JavadocMethod",
    "JavadocType",
    "JavadocVariable",
    "MissingJavadocMethod",
    "ConstantName",
    "LocalFinalVariableName",
    "LocalVariableName",
    "MemberName",
    "MethodName",
    "PackageName",
    "ParameterName",
    "StaticVariableName",
    "TypeName",
    "AvoidStarImport",
    "IllegalImport",
    "RedundantImport",
    "MethodLength",
    "ParameterNumber",
    "EmptyForIteratorPad",
    "GenericWhitespace",
    "MethodParamPad",
    "NoWhitespaceAfter",
    "NoWhitespaceBefore",
    "OperatorWrap",
    "ParenPad",
    "TypecastParenPad",
    "WhitespaceAround",
    "ModifierOrder",
    "RedundantModifier",
    "AvoidNestedBlocks",
    "EmptyBlock",
    "LeftCurly",
    "NeedBraces",
    "RightCurly",
    "EmptyStatement",
    "EqualsHashCode",
    "FallThrough",
    "HiddenField",
    "IllegalInstantiation",
    "InnerAssignment",
    "MagicNumber",
    "MissingSwitchDefault",
    "MultipleVariableDeclarations",
    "OneStatementPerLine",
    "SimplifyBooleanExpression",
    "SimplifyBooleanReturn",
    "DesignForExtension",
    "DeclarationOrder",
    "FinalClass",
    "HideUtilityClassConstructor",
    "InterfaceIsType",
    "VisibilityModifier",
    "ArrayTypeStyle",
    "FinalParameters",
    "Indentation",
    "TodoComment",
    "UpperEll",
];

fn module(name: &str, properties: &[(&str, &str)]) -> Module {
    let own = |(name, value): &(&str, &str)| ((*name).to_owned(), (*value).to_owned());
    Module {
        name: name.to_owned(),
        properties: properties.iter().map(own).collect(),
        ..Module::default()
    }
}

impl Module {
    #[must_use]
    pub fn sun() -> Self {
        let mut tree = module("TreeWalker", &[]);
        tree.children = TREE.iter().map(|name| module(name, &[])).collect();
        tree.children.extend([
            module("UnusedImports", &[("processJavadoc", "false")]),
            module("SeparatorWrap", &[("tokens", "COMMA"), ("option", "EOL")]),
            module(
                "WhitespaceAfter",
                &[(
                    "tokens",
                    "COMMA, SEMI, TYPECAST, LITERAL_YIELD, ELLIPSIS, LITERAL_CASE",
                )],
            ),
            module(
                "DescendantToken",
                &[
                    ("id", "ForClauseMaxVariables"),
                    ("tokens", "FOR_INIT, FOR_ITERATOR"),
                    ("limitedTokens", "COMMA"),
                    ("maximumDepth", "2"),
                    ("maximumNumber", "2"),
                    (
                        "maximumMessage",
                        "Use at most three variables in a for loop",
                    ),
                ],
            ),
        ]);
        tree.children.push(module(
            "SuppressionXpathFilter",
            &[
                ("file", "checkstyle-xpath-suppressions.xml"),
                ("optional", "true"),
            ],
        ));
        let mut root = module(
            "Checker",
            &[
                ("severity", "error"),
                ("fileExtensions", "java, properties, xml"),
            ],
        );
        root.children = vec![
            module(
                "BeforeExecutionExclusionFileFilter",
                &[("fileNamePattern", r"module\-info\.java$")],
            ),
            module(
                "SuppressionFilter",
                &[
                    ("file", "checkstyle-suppressions.xml"),
                    ("optional", "true"),
                ],
            ),
            module("JavadocPackage", &[]),
            module("NewlineAtEndOfFile", &[]),
            module("Translation", &[]),
            module("FileLength", &[]),
            module("LineLength", &[("fileExtensions", "java")]),
            module("FileTabCharacter", &[]),
            module(
                "RegexpSingleline",
                &[
                    ("format", r"\s+$"),
                    ("minimum", "0"),
                    ("maximum", "0"),
                    ("message", "Remove the spaces at the end of the line"),
                ],
            ),
            tree,
        ];
        root
    }
}
