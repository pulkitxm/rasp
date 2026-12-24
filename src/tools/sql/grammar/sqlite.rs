use sqruff_lib_core::dialects::syntax::SyntaxKind;

pub(super) const TOKENS: super::Tokens = &[
    (
        "plain_single_quote",
        "'([^']|'')*'",
        SyntaxKind::SingleQuote,
    ),
    (
        "plain_double_quote",
        r#""([^"]|"")*""#,
        SyntaxKind::DoubleQuote,
    ),
    ("bracket_quote", r"\[[^\]]*\]", SyntaxKind::BackQuote),
    ("double_equals", "==", SyntaxKind::DoubleEquals),
];

pub(super) const RULES: super::Rules = &[
    "EqualsSegment |= token(double_equals)",
    "FromClauseTerminatorGrammar = { WHERE | LIMIT | GROUP BY | ORDER BY | WINDOW | SetOperatorSegment }",
    "FallbackName = name(ABORT AFTER ALWAYS ANALYZE ASC ATTACH BEFORE BEGIN BY CASCADE CAST COLUMN CONFLICT CROSS \
     CURRENT CURRENT_DATE CURRENT_TIME CURRENT_TIMESTAMP DATABASE DEFERRED DESC DETACH DO EACH END EXCLUDE EXCLUSIVE \
     EXPLAIN FAIL FILTER FIRST FOLLOWING FOR FULL GENERATED GLOB GROUPS IF IGNORE IMMEDIATE INDEXED INITIALLY INNER \
     INSTEAD LAST LEFT LIKE MATCH MATERIALIZED NATURAL NO NULLS OF OFFSET OTHERS OUTER OVER PARTITION PLAN PRAGMA \
     PRECEDING QUERY RAISE RANGE RECURSIVE REGEXP REINDEX RELEASE RENAME REPLACE RESTRICT RIGHT ROLLBACK ROW ROWS \
     SAVEPOINT TEMP TEMPORARY TRIGGER UNBOUNDED VACUUM VIEW VIRTUAL WINDOW WITH WITHOUT)",
    "NameInExpression = FallbackName - { ABORT | CAST | CURRENT_DATE | CURRENT_TIME | CURRENT_TIMESTAMP | FAIL \
     | IGNORE | RAISE | ROLLBACK }",
    "NameOfTable = FallbackName - { CROSS | FULL | INDEXED | INNER | LEFT | NATURAL | OUTER | RIGHT }",
    "NamePart = { SingleIdentifierGrammar | FallbackName }",
    "NewName = { SingleIdentifierGrammar | FallbackName | SingleQuotedIdentifierSegment }",
    "ColumnReferenceSegment |= { NameInExpression | NamePart DotSegment [ NamePart DotSegment ] NamePart }",
    "ListedColumn : column_reference = FallbackName",
    "BracketedColumnReferenceListGrammar = ( { ColumnReferenceSegment | ListedColumn } , ... )",
    "TableReferenceSegment |= { SingleQuotedIdentifierSegment | NameOfTable | NamePart DotSegment NewName }",
    "IndexReferenceSegment |= { SingleQuotedIdentifierSegment | NamePart DotSegment NewName }",
    "WildcardIdentifierSegment |= NameOfTable DotSegment StarSegment",
    "AliasExpressionSegment |= indent AsAliasOperatorSegment FallbackName dedent",
    "SetClauseSegment |= NewName EqualsSegment ExpressionSegment",
    "NotInType = { ADD | ALL | ALTER | AND | AS | AUTOINCREMENT | BETWEEN | CASE | CHECK | COLLATE | COMMIT | CONSTRAINT \
     | CREATE | CROSS | DEFAULT | DEFERRABLE | DELETE | DISTINCT | DROP | ELSE | ESCAPE | EXCEPT | EXISTS | FOREIGN \
     | FROM | FULL | GENERATED | GROUP | HAVING | IN | INDEX | INDEXED | INNER | INSERT | INTERSECT | INTO | IS \
     | ISNULL | JOIN | LEFT | LIMIT | NATURAL | NOT | NOTHING | NOTNULL | NULL | ON | OR | ORDER | OUTER | PRIMARY \
     | REFERENCES | RETURNING | RIGHT | SELECT | SET | TABLE | THEN | TO | TRANSACTION | UNION | UNIQUE | UPDATE \
     | USING | VALUES | WHEN | WHERE }",
    "TypeWord = DatatypeIdentifierSegment - NotInType",
    "ColumnTypeSegment : data_type = TypeWord ... [ BracketedArguments ]",
    "ColumnType = { DatatypeSegment - NotInType | ColumnTypeSegment }",
    "ColumnDefinitionSegment = NewName [ ColumnType ] [ ColumnConstraintSegment ... ]",
    "DefaultValue : expression = { [ SignedSegmentGrammar ] LiteralGrammar | BareFunctionSegment | FunctionSegment \
     | ( ExpressionSegment ) | SingleIdentifierGrammar | NameInExpression }",
    "ColumnConstraintDefaultGrammar = DefaultValue",
    "IsNullGrammar = ISNULL",
    "NotNullGrammar = { NOTNULL | NOT NULL }",
    "CollateGrammar = COLLATE CollationReferenceSegment",
    "TableConstraintSegment |= [ CONSTRAINT NewName ] { { PRIMARY KEY | UNIQUE } \
     ( IndexColumnDefinitionSegment , ... [ AUTOINCREMENT ] ) [ ConflictClauseSegment ] \
     | CHECK ( ExpressionSegment ) ConflictClauseSegment }",
    "ReferenceMatchGrammar = MATCH { FULL | PARTIAL | SIMPLE | SingleIdentifierGrammar }",
    "ReferenceDefinitionGrammar |= REFERENCES TableReferenceSegment [ ReferencedColumnListGrammar ] \
     { ReferenceMatchGrammar | ON { DELETE | UPDATE } ReferentialActionGrammar } ...",
    "ConflictTargetSegment = ( IndexColumnDefinitionSegment , ... ) [ WHERE ExpressionSegment ]",
    "UpsertAssignment = { NewName | BracketedColumnReferenceListGrammar } EqualsSegment ExpressionSegment",
    "UpsertClauseSegment = { ON CONFLICT [ ConflictTargetSegment ] DO { NOTHING \
     | UPDATE SET indent UpsertAssignment , ... dedent [ WHERE ExpressionSegment ] } } ...",
    "InsertStatementSegment |= { INSERT [ OR { ABORT | FAIL | IGNORE | REPLACE | ROLLBACK } ] | REPLACE } INTO \
     TableReferenceSegment AsAliasExpressionSegment [ BracketedColumnReferenceListGrammar ] \
     { { ValuesClauseSegment | SelectableGrammar } [ UpsertClauseSegment ] | DefaultValuesGrammar } \
     [ ReturningClauseSegment ]",
    "DeleteStatementSegment += [ [ OrderByClauseSegment ] LimitClauseSegment ]",
    "UpdateStatementSegment += [ [ OrderByClauseSegment ] LimitClauseSegment ]",
    "PostTableExpressionGrammar = { INDEXED BY IndexReferenceSegment | NOT INDEXED }",
    "TransactionStatementSegment |= { BEGIN [ DEFERRED | IMMEDIATE | EXCLUSIVE ] [ TRANSACTION ] \
     | ROLLBACK [ TRANSACTION ] TO [ SAVEPOINT ] NewName | SAVEPOINT NewName | RELEASE [ SAVEPOINT ] NewName }",
    "PragmaStatementSegment |= PRAGMA PragmaReferenceSegment { EqualsSegment NewName | ( NewName ) }",
    "AlterTableStatementSegment |= ALTER TABLE TableReferenceSegment RENAME \
     { TO | [ COLUMN ] ColumnReferenceSegment TO } NewName",
    "ExplainStatementSegment |= EXPLAIN QUERY PLAN \
     { SelectableGrammar | InsertStatementSegment | UpdateStatementSegment | DeleteStatementSegment }",
    "ArraySizeSegment : array_type_suffix = token(back_quote)",
    "ModuleTypeSegment : data_type = DatatypeIdentifierSegment - NotInType ArraySizeSegment",
    "ModuleColumnType = { ModuleTypeSegment | ColumnType }",
    "ModuleColumnSegment : column_definition = [ PositiveSegment ] NewName \
     [ UNINDEXED | ModuleColumnType [ ColumnConstraintSegment ... ] | ColumnConstraintSegment ... ]",
    "ModuleOption = SingleIdentifierGrammar EqualsSegment \
     { QuotedLiteralSegment | NumericLiteralSegment | ObjectReferenceSegment }",
    "ModuleTextSegment : pattern_expression = anything",
    "ModuleArgument = { ModuleColumnSegment | ModuleOption | ModuleTextSegment }",
    "CreateVirtualTableStatementSegment |= CREATE VIRTUAL TABLE [ IfNotExistsGrammar ] TableReferenceSegment USING \
     NewName ( [ ModuleArgument , ... ] )",
];
