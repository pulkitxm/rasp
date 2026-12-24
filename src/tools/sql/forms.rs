use std::iter::Peekable;
use std::str::SplitWhitespace;

use sqruff_lib_core::dialects::Dialect;
use sqruff_lib_core::dialects::init::DialectKind;
use sqruff_lib_core::dialects::syntax::SyntaxKind;
use sqruff_lib_core::helpers::ToMatchable;
use sqruff_lib_core::parser::grammar::Ref;
use sqruff_lib_core::parser::grammar::anyof::{AnyNumberOf, one_of};
use sqruff_lib_core::parser::grammar::delimited::Delimited;
use sqruff_lib_core::parser::grammar::sequence::{Bracketed, Sequence};
use sqruff_lib_core::parser::lexer::{Cursor, Matcher, Pattern};
use sqruff_lib_core::parser::matchable::{Matchable, MatchableTrait as _, MatchableTraitImpl};
use sqruff_lib_core::parser::parsers::{RegexParser, StringParser};
use sqruff_lib_core::parser::segments::meta::MetaSegment;

type Forms = (&'static str, &'static [&'static str]);

const DELIMITER: &str = "DelimiterGrammar";

const STATEMENT: &str = "StatementSegment";

const POSTGRES: &[Forms] = &[
    (
        STATEMENT,
        &[
            "SAVEPOINT SingleIdentifierGrammar",
            "RELEASE [ SAVEPOINT ] SingleIdentifierGrammar",
            "ROLLBACK [ { WORK | TRANSACTION } ] TO [ SAVEPOINT ] SingleIdentifierGrammar",
            "ALTER TYPE DatatypeSegment SET ( , { STORAGE EqualsSegment { PLAIN | EXTERNAL | EXTENDED | MAIN } | { RECEIVE | SEND | TYPMOD_IN | TYPMOD_OUT | ANALYZE | SUBSCRIPT } EqualsSegment ObjectReferenceSegment } )",
            "CREATE EVENT TRIGGER ObjectReferenceSegment ON SingleIdentifierGrammar [ WHEN TAG IN ( , QuotedLiteralSegment ) * { AND TAG IN ( , QuotedLiteralSegment ) } ] EXECUTE { FUNCTION | PROCEDURE } FunctionSegment",
            "ALTER EVENT TRIGGER ObjectReferenceSegment { DISABLE | ENABLE [ { REPLICA | ALWAYS } ] | OWNER TO ObjectReferenceSegment | RENAME TO ObjectReferenceSegment }",
            "DROP EVENT TRIGGER [ IfExistsGrammar ] ObjectReferenceSegment [ CascadeRestrictGrammar ]",
            "CREATE ACCESS METHOD ObjectReferenceSegment TYPE { INDEX | TABLE } HANDLER ObjectReferenceSegment",
            "DROP ACCESS METHOD [ IfExistsGrammar ] ObjectReferenceSegment [ CascadeRestrictGrammar ]",
            "CREATE OPERATOR FAMILY ObjectReferenceSegment USING IndexAccessMethodSegment",
            "ALTER OPERATOR { CLASS | FAMILY } ObjectReferenceSegment USING IndexAccessMethodSegment { OWNER TO ObjectReferenceSegment | RENAME TO ObjectReferenceSegment | SET SCHEMA ObjectReferenceSegment }",
            "ALTER OPERATOR FAMILY ObjectReferenceSegment USING IndexAccessMethodSegment ADD , { OPERATOR NumericLiteralSegment @ [ ( DatatypeSegment CommaSegment DatatypeSegment ) ] [ FOR { SEARCH | ORDER BY ObjectReferenceSegment } ] | FUNCTION NumericLiteralSegment [ ( , DatatypeSegment ) ] FunctionNameSegment FunctionParameterListGrammar }",
            "CREATE OPERATOR CLASS ObjectReferenceSegment [ DEFAULT ] FOR TYPE DatatypeSegment USING IndexAccessMethodSegment [ FAMILY ObjectReferenceSegment ] AS , { OPERATOR NumericLiteralSegment @ [ ( DatatypeSegment CommaSegment DatatypeSegment ) ] [ FOR { SEARCH | ORDER BY ObjectReferenceSegment } ] | FUNCTION NumericLiteralSegment [ ( , DatatypeSegment ) ] FunctionNameSegment FunctionParameterListGrammar | STORAGE DatatypeSegment }",
            "DROP OPERATOR { CLASS | FAMILY } [ IfExistsGrammar ] ObjectReferenceSegment USING IndexAccessMethodSegment [ CascadeRestrictGrammar ]",
            "DROP OPERATOR [ IfExistsGrammar ] @ ( { NONE | DatatypeSegment } CommaSegment { NONE | DatatypeSegment } ) [ CascadeRestrictGrammar ]",
            "ALTER OPERATOR @ ( { NONE | DatatypeSegment } CommaSegment DatatypeSegment ) { OWNER TO ObjectReferenceSegment | SET SCHEMA ObjectReferenceSegment | SET ( , { { RESTRICT | JOIN } EqualsSegment { NONE | ObjectReferenceSegment } | { COMMUTATOR | NEGATOR } EqualsSegment @ | HASHES | MERGES } ) }",
            "COMMENT ON OPERATOR @ ( { NONE | DatatypeSegment } CommaSegment { NONE | DatatypeSegment } ) IS { NULL | QuotedLiteralSegment }",
            "COMMENT ON OPERATOR { CLASS | FAMILY } ObjectReferenceSegment USING IndexAccessMethodSegment IS { NULL | QuotedLiteralSegment }",
            "CREATE [ OR REPLACE ] RULE ObjectReferenceSegment AS ON { SELECT | INSERT | UPDATE | DELETE } TO TableReferenceSegment [ WhereClauseSegment ] DO [ { ALSO | INSTEAD } ] { NOTHING | { SelectableGrammar | InsertStatementSegment | UpdateStatementSegment | DeleteStatementSegment } | ( { SelectableGrammar | InsertStatementSegment | UpdateStatementSegment | DeleteStatementSegment } * { DelimiterGrammar { SelectableGrammar | InsertStatementSegment | UpdateStatementSegment | DeleteStatementSegment } } [ DelimiterGrammar ] ) }",
            "DROP RULE [ IfExistsGrammar ] ObjectReferenceSegment ON TableReferenceSegment [ CascadeRestrictGrammar ]",
        ],
    ),
    (
        "SetStatementSegment",
        &[
            "SET [ { SESSION | LOCAL } ] QualifiedParameterNameGrammar { TO | EqualsSegment } { DEFAULT | , { LiteralGrammar | NakedIdentifierSegment | QuotedIdentifierSegment | OnKeywordAsIdentifierSegment } }",
        ],
    ),
    (
        "ResetStatementSegment",
        &["RESET QualifiedParameterNameGrammar"],
    ),
    (
        "ShowStatementSegment",
        &["SHOW QualifiedParameterNameGrammar"],
    ),
    (
        "CreateOperatorStatementSegment",
        &[
            "CREATE OPERATOR @ ( , { { LEFTARG | RIGHTARG } EqualsSegment DatatypeSegment | { COMMUTATOR | NEGATOR } EqualsSegment @ | { RESTRICT | JOIN | PROCEDURE | FUNCTION } EqualsSegment FunctionNameSegment | HASHES | MERGES } )",
        ],
    ),
    (
        "TableConstraintSegment",
        &[
            "[ CONSTRAINT ObjectReferenceSegment ] NOT NULL ColumnReferenceSegment [ NO INHERIT ] [ NOT VALID ]",
        ],
    ),
    (
        "AlterTableActionSegment",
        &[
            "ALTER [ COLUMN ] ColumnReferenceSegment SET STATISTICS QualifiedNumericLiteralSegment",
            "ALTER [ COLUMN ] ColumnReferenceSegment ADD GENERATED { ALWAYS | BY DEFAULT } AS IDENTITY",
        ],
    ),
    (
        "OffsetClauseSegment",
        &["OFFSET > ExpressionSegment < [ { ROW | ROWS } ] [ LimitClauseSegment ]"],
    ),
    (
        "TableExpressionSegment",
        &["ONLY { TableReferenceSegment [ StarSegment ] | ( TableReferenceSegment ) }"],
    ),
];

const MYSQL: &[Forms] = &[
    (
        STATEMENT,
        &[
            "LOCK { TABLES | TABLE } , TableReferenceSegment [ [ AS ] SingleIdentifierGrammar ] { READ [ LOCAL ] | [ LOW_PRIORITY ] WRITE }",
            "UNLOCK { TABLES | TABLE }",
            "DECLARE { , SingleIdentifierGrammar } DatatypeSegment [ DEFAULT ExpressionSegment ]",
            "CASE > + { WHEN ExpressionSegment THEN > + { StatementSegment DelimiterGrammar } < } [ ELSE > + { StatementSegment DelimiterGrammar } < ] < END CASE",
            "CASE ExpressionSegment > + { WHEN ExpressionSegment THEN > + { StatementSegment DelimiterGrammar } < } [ ELSE > + { StatementSegment DelimiterGrammar } < ] < END CASE",
            "ALTER USER [ IfExistsGrammar ] , RoleReferenceSegment { IDENTIFIED BY QuotedLiteralSegment | IDENTIFIED WITH ObjectReferenceSegment [ { BY | AS } QuotedLiteralSegment ] | ACCOUNT { LOCK | UNLOCK } | PASSWORD EXPIRE }",
            "SHOW [ FULL ] TABLES [ { FROM | IN } DatabaseReferenceSegment ] [ { LIKE QuotedLiteralSegment | WhereClauseSegment } ]",
            "SHOW { DATABASES | SCHEMAS | TABLE STATUS | TRIGGERS | PROCEDURE STATUS | FUNCTION STATUS } [ { LIKE QuotedLiteralSegment | WhereClauseSegment } ]",
            "SHOW { WARNINGS | ERRORS | ENGINES | [ FULL ] PROCESSLIST | GRANTS [ FOR RoleReferenceSegment ] }",
            "SHOW CREATE { TABLE | VIEW | DATABASE | PROCEDURE | FUNCTION | TRIGGER | EVENT } ObjectReferenceSegment",
            "SHOW [ FULL ] { COLUMNS | FIELDS } { FROM | IN } TableReferenceSegment [ { FROM | IN } DatabaseReferenceSegment ] [ { LIKE QuotedLiteralSegment | WhereClauseSegment } ]",
            "SHOW { INDEX | INDEXES | KEYS } { FROM | IN } TableReferenceSegment [ { FROM | IN } DatabaseReferenceSegment ]",
            "SHOW [ { GLOBAL | SESSION } ] { VARIABLES | STATUS } [ { LIKE QuotedLiteralSegment | WhereClauseSegment } ]",
            "{ DESCRIBE | DESC } TableReferenceSegment",
        ],
    ),
    (
        "CreateFunctionStatementSegment",
        &[
            "CREATE [ OR REPLACE ] [ DefinerSegment ] FUNCTION [ IfNotExistsGrammar ] FunctionNameSegment FunctionParameterListGrammar RETURNS DatatypeSegment [ { CHARSET | CHARACTER SET } SingleIdentifierGrammar ] [ COLLATE SingleIdentifierGrammar ] * { [ NOT ] DETERMINISTIC | { CONTAINS | NO } SQL | { READS | MODIFIES } SQL DATA | LANGUAGE SQL | SQL SECURITY { DEFINER | INVOKER } | COMMENT QuotedLiteralSegment } { FunctionDefinitionGrammar | RETURN ExpressionSegment }",
        ],
    ),
    (
        "AccessObjectSegment",
        &["[ TABLE ] { StarSegment | SingleIdentifierGrammar } DotSegment StarSegment"],
    ),
    ("BaseExpressionElementGrammar", &["ParameterSegment"]),
    (
        "LimitClauseSegment",
        &[
            "LIMIT { ParameterSegment | NumericLiteralSegment } [ { OFFSET | CommaSegment } { ParameterSegment | NumericLiteralSegment } ]",
        ],
    ),
    (
        "Expression_D_Potential_Select_Statement_Without_Brackets",
        &[
            "ParameterSegment",
            "MATCH ( , ColumnReferenceSegment ) AGAINST ( ExpressionSegment [ { IN BOOLEAN MODE | IN NATURAL LANGUAGE MODE [ WITH QUERY EXPANSION ] | WITH QUERY EXPANSION } ] )",
        ],
    ),
];

const SQLITE: &[Forms] = &[
    (
        "CollateGrammar",
        &["COLLATE { ~ | CollationReferenceSegment }"],
    ),
    (
        "PostTableExpressionGrammar",
        &["NOT INDEXED | INDEXED BY SingleIdentifierGrammar"],
    ),
    (
        "UpdateStatementSegment",
        &[
            "UPDATE TableReferenceSegment [ AliasExpressionSegment ] { NOT INDEXED | INDEXED BY SingleIdentifierGrammar } SetClauseListSegment [ FromClauseSegment ] [ WhereClauseSegment ] [ ReturningClauseSegment ]",
        ],
    ),
];

pub(super) fn add_missing_forms(dialect: &mut Dialect) {
    let added = match dialect.name() {
        DialectKind::Postgres => {
            add_distances(dialect);
            POSTGRES
        }
        DialectKind::Mysql | DialectKind::Mariadb => {
            add_delimiters(dialect);
            end_comments_at_their_first_end(dialect);
            MYSQL
        }
        DialectKind::Sqlite => {
            end_comments_at_their_first_end(dialect);
            SQLITE
        }
        DialectKind::Ansi
        | DialectKind::Oracle
        | DialectKind::Snowflake
        | DialectKind::Bigquery => {
            end_comments_at_their_first_end(dialect);
            return;
        }
        _ => return,
    };
    for (name, forms) in added {
        let mut known = dialect.grammar(name);
        while let Some(inner) = known.match_grammar(dialect) {
            known = inner;
        }
        let known = Some(known).filter(|known| !matches!(**known, MatchableTraitImpl::Nothing(_)));
        let forms = forms.iter().map(|form| read(form));
        let forms = known.into_iter().chain(forms).collect();
        dialect.replace_grammar(name, one_of(forms).to_matchable());
    }
}

fn closed_comment(cursor: &mut Cursor<'_>) -> bool {
    ends_a_comment(cursor) == Some(true)
}

fn closed_or_open_comment(cursor: &mut Cursor<'_>) -> bool {
    ends_a_comment(cursor).is_some()
}

fn ends_a_comment(cursor: &mut Cursor<'_>) -> Option<bool> {
    if (cursor.shift(), cursor.shift()) != ('/', '*') {
        return None;
    }
    Some(goes_past_the_end(cursor))
}

fn goes_past_the_end(cursor: &mut Cursor<'_>) -> bool {
    loop {
        match cursor.shift() {
            '\0' => return false,
            '*' if cursor.peek() == '/' => {
                _ = cursor.shift();
                return true;
            }
            _ => {}
        }
    }
}

fn closed_comment_or_code_of_mysql(cursor: &mut Cursor<'_>) -> bool {
    if (cursor.shift(), cursor.shift()) != ('/', '*') {
        return false;
    }
    let is_code = cursor.peek() == '!' || (cursor.peek(), cursor.peek_next()) == ('M', '!');
    if !is_code {
        return goes_past_the_end(cursor);
    }
    loop {
        match (cursor.shift(), cursor.peek()) {
            ('\0', _) => return false,
            ('*', '/') => {
                _ = cursor.shift();
                return true;
            }
            ('/', '*') => {
                _ = cursor.shift();
                if !goes_past_the_end(cursor) {
                    return false;
                }
            }
            _ => {}
        }
    }
}

fn end_comments_at_their_first_end(dialect: &mut Dialect) {
    let flat = |name, ends: fn(&mut Cursor<'_>) -> bool| {
        let line_end = Pattern::legacy("newline", |_| true, r"\r\n|\n", SyntaxKind::Newline);
        let blanks = Pattern::legacy(
            "whitespace",
            |_| true,
            r"[^\S\r\n]+",
            SyntaxKind::Whitespace,
        );
        Matcher::native(name, ends, SyntaxKind::BlockComment)
            .subdivider(line_end)
            .post_subdivide(blanks)
    };
    match dialect.name() {
        DialectKind::Ansi => {
            let comment = flat("comment_that_does_not_nest", closed_comment);
            dialect.insert_lexer_matchers(vec![comment], "single_quote");
        }
        DialectKind::Sqlite => {
            dialect.patch_lexer_matchers(vec![flat("block_comment", closed_or_open_comment)]);
        }
        DialectKind::Mysql | DialectKind::Mariadb => {
            let comment = flat("block_comment", closed_comment_or_code_of_mysql);
            dialect.patch_lexer_matchers(vec![comment]);
        }
        _ => dialect.patch_lexer_matchers(vec![flat("block_comment", closed_comment)]),
    }
    dialect.expand();
}

pub(super) fn add_at_parameters(dialect: &mut Dialect) {
    let kind = SyntaxKind::DollarNumericLiteral;
    let parameter = Matcher::regex("at_parameter", r"@[\p{L}_][\p{L}\p{N}_]*", kind);
    let ends_an_operator = Matcher::legacy(
        "operator_that_ends_in_at",
        |rest| rest.starts_with(|sign| "-+*/<>=~!#%^&|`?".contains(sign)),
        r"(?:(?!--|/\*)[-+*/<>=~!#%^&|`?])+@(?![-+*/<>=~!@#%^&|`?])",
        SyntaxKind::JsonOperator,
    );
    dialect.insert_lexer_matchers(vec![ends_an_operator, parameter], "json_operator");
    dialect.expand();
}

fn add_distances(dialect: &mut Dialect) {
    let kind = SyntaxKind::PgvectorOperator;
    let matcher = Matcher::regex("distance_of_bits", "<~>|<%>", kind);
    dialect.insert_lexer_matchers(vec![matcher], "json_operator");
    dialect.expand();
}

pub(super) fn is_delimiter(rest: &str) -> bool {
    let after = rest.strip_prefix("//").or_else(|| rest.strip_prefix("$$"));
    after.is_some_and(|after| {
        let after = after.trim_start_matches([' ', '\t']);
        after.is_empty()
            || ["\n", "\r", "--", "#"]
                .iter()
                .any(|next| after.starts_with(next))
    })
}

fn add_delimiters(dialect: &mut Dialect) {
    let kind = SyntaxKind::StatementTerminator;
    let matcher = Matcher::legacy("client_delimiter", is_delimiter, r"(//|\$\$)", kind);
    dialect.insert_lexer_matchers(vec![matcher], "dollar_quote");
    dialect.expand();
    let signs = ["//", "$$"].map(|sign| StringParser::new(sign, kind).to_matchable());
    let known = std::iter::once(dialect.grammar(DELIMITER));
    let all = known.chain(signs).collect();
    dialect.replace_grammar(DELIMITER, one_of(all).to_matchable());
}

fn read(form: &str) -> Matchable {
    group(&mut form.split_whitespace().peekable())
}

fn sequence(words: &mut Peekable<SplitWhitespace<'_>>) -> Matchable {
    let mut parts = Vec::new();
    while let Some(word) = words.next_if(|word| !matches!(*word, "|" | "}" | "]" | ")")) {
        parts.push(match word {
            "[" => optional(group(words)),
            "{" => group(words),
            "(" => Bracketed::new(vec![group(words)]).to_matchable(),
            "," => {
                let listed = sequence(words);
                parts.push(Delimited::new(vec![listed]).to_matchable());
                break;
            }
            "@" => named_operator(),
            "~" => collation(),
            ">" => MetaSegment::indent().to_matchable(),
            "<" => MetaSegment::dedent().to_matchable(),
            "*" | "+" => {
                let _brace = words.next_if_eq(&"{");
                let mut repeated = AnyNumberOf::new(vec![group(words)]);
                repeated.min_times(usize::from(word == "+"));
                repeated.to_matchable()
            }
            _ if word.bytes().any(|byte| byte.is_ascii_lowercase()) => {
                Ref::new(word.to_owned()).to_matchable()
            }
            _ => Ref::keyword(word.to_owned()).to_matchable(),
        });
    }
    Sequence::new(parts).to_matchable()
}

fn group(words: &mut Peekable<SplitWhitespace<'_>>) -> Matchable {
    let mut choices = vec![sequence(words)];
    while words.next() == Some("|") {
        choices.push(sequence(words));
    }
    one_of(choices).to_matchable()
}

fn optional(grammar: Matchable) -> Matchable {
    let mut found = AnyNumberOf::new(vec![grammar]);
    found.max_times(1);
    found.optional();
    found.to_matchable()
}

fn collation() -> Matchable {
    let name = RegexParser::new(r"^[\p{L}_][\p{L}\p{N}_]*$", SyntaxKind::CollationReference);
    one_of(vec![name.to_matchable()]).to_matchable()
}

fn named_operator() -> Matchable {
    let schema = || {
        let name = Ref::new("SingleIdentifierGrammar").to_matchable();
        optional(Sequence::new(vec![name, Ref::new("DotSegment").to_matchable()]).to_matchable())
    };
    let plain = Sequence::new(vec![schema(), operator()]).to_matchable();
    let inside = Bracketed::new(vec![schema(), operator()]).to_matchable();
    let written_out = Sequence::new(vec![Ref::keyword("OPERATOR").to_matchable(), inside]);
    one_of(vec![plain, written_out.to_matchable()]).to_matchable()
}

fn operator() -> Matchable {
    let part = RegexParser::new(r"^[+\-*/<>=~!@#%^&|`?]+$", SyntaxKind::Commutator);
    let mut parts = AnyNumberOf::new(vec![part.to_matchable()]);
    parts.min_times(1);
    parts.disallow_gaps();
    parts.to_matchable()
}

#[cfg(test)]
mod tests {
    use sqruff_lib::core::config::FluffConfig;
    use sqruff_lib_core::dialects::init::DialectKind;

    use super::super::config::{Settings, choose_dialect};
    use super::{MYSQL, POSTGRES, SQLITE};

    #[test]
    fn every_added_form_names_grammar_that_the_dialect_has() {
        for (kind, added) in [
            (DialectKind::Postgres, POSTGRES),
            (DialectKind::Mysql, MYSQL),
            (DialectKind::Mariadb, MYSQL),
            (DialectKind::Sqlite, SQLITE),
        ] {
            let config = FluffConfig::new(choose_dialect(Settings::new(), kind), None, None);
            let dialect = config.get_dialect();
            let forms = added.iter().flat_map(|(_, forms)| *forms);
            let words = forms.flat_map(|form| form.split_whitespace());
            for word in words.filter(|word| word.bytes().any(|byte| byte.is_ascii_lowercase())) {
                drop(dialect.grammar(word));
            }
            let forms = added.iter().flat_map(|(_, forms)| *forms);
            for form in forms {
                let words: Vec<_> = form.split_whitespace().collect();
                let count =
                    |signs: &[&str]| words.iter().filter(|word| signs.contains(word)).count();
                assert_eq!(count(&["{", "[", "("]), count(&["}", "]", ")"]), "{form}");
                for pair in words.windows(2) {
                    let repeats = matches!(pair, ["*" | "+", _]);
                    assert!(!repeats || pair.ends_with(&["{"]), "{form}");
                }
            }
        }
    }
}
