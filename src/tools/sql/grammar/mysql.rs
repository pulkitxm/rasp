pub(super) const RULES: super::Rules = &[
    "CharacteristicStatement = { COMMENT QuotedLiteralSegment | LANGUAGE SQL | [ NOT ] DETERMINISTIC | CONTAINS SQL | NO SQL \
     | { READS | MODIFIES } SQL DATA | SQL SECURITY { DEFINER | INVOKER } } ...",
    "UserName = { NakedIdentifierSegment | QuotedIdentifierSegment | SingleQuotedIdentifierSegment \
     | DoubleQuotedLiteralSegment }",
    "UserHost = { '@' UserName | AtSignLiteralSegment - '@' }",
    "RoleReferenceSegment = { UserName [ UserHost ] | CURRENT_USER [ ( ) ] }",
    "Privilege = { ALTER [ ROUTINE ] | CREATE [ ROLE | ROUTINE | TABLESPACE | TEMPORARY TABLES | USER | VIEW ] | DELETE \
     | DROP [ ROLE ] | EVENT | EXECUTE | FILE | GRANT OPTION | INDEX | INSERT | LOCK TABLES | PROCESS | REFERENCES \
     | RELOAD | REPLICATION { CLIENT | SLAVE } | SELECT | SHOW { DATABASES | VIEW } | SHUTDOWN | SUPER | TRIGGER \
     | UPDATE | USAGE }",
    "DynamicPrivilege = { ALLOW_NONEXISTENT_DEFINER | APPLICATION_PASSWORD_ADMIN | AUDIT_ABORT_EXEMPT | AUDIT_ADMIN \
     | AUTHENTICATION_POLICY_ADMIN | BACKUP_ADMIN | BINLOG_ADMIN | BINLOG_ENCRYPTION_ADMIN | CLONE_ADMIN \
     | CONNECTION_ADMIN | ENCRYPTION_KEY_ADMIN | FIREWALL_ADMIN | FIREWALL_EXEMPT | FIREWALL_USER \
     | FLUSH_OPTIMIZER_COSTS | FLUSH_PRIVILEGES | FLUSH_STATUS | FLUSH_TABLES | FLUSH_USER_RESOURCES \
     | GROUP_REPLICATION_ADMIN | GROUP_REPLICATION_STREAM | INNODB_REDO_LOG_ARCHIVE | INNODB_REDO_LOG_ENABLE \
     | MASKING_DICTIONARIES_ADMIN | NDB_STORED_USER | OPTIMIZE_LOCAL_TABLE | PASSWORDLESS_USER_ADMIN \
     | PERSIST_RO_VARIABLES_ADMIN | REPLICATION_APPLIER | REPLICATION_SLAVE_ADMIN | RESOURCE_GROUP_ADMIN \
     | RESOURCE_GROUP_USER | ROLE_ADMIN | SENSITIVE_VARIABLES_OBSERVER | SERVICE_CONNECTION_ADMIN \
     | SESSION_VARIABLES_ADMIN | SET_ANY_DEFINER | SET_USER_ID | SHOW_ROUTINE | SKIP_QUERY_REWRITE | SYSTEM_USER \
     | SYSTEM_VARIABLES_ADMIN | TABLE_ENCRYPTION_ADMIN | TELEMETRY_LOG_ADMIN | TP_CONNECTION_ADMIN \
     | TRANSACTION_GTID_TAG | VERSION_TOKEN_ADMIN | XA_RECOVER_ADMIN }",
    "AccessPermissionSegment = { ALL [ PRIVILEGES ] | Privilege [ BracketedColumnReferenceListGrammar ] | DynamicPrivilege }",
    "AccessObjectSegment = [ TABLE | FUNCTION | PROCEDURE ] \
     { ObjectReferenceSegment | StarSegment [ DotSegment StarSegment ] | SingleIdentifierGrammar DotSegment StarSegment }",
    "PasswordValue = { RANDOM PASSWORD | [ PASSWORD ] QuotedLiteralSegment }",
    "PasswordChange = [ REPLACE QuotedLiteralSegment ] [ RETAIN CURRENT PASSWORD ]",
    "AuthOption = { IDENTIFIED BY PasswordValue [ PasswordChange ] | IDENTIFIED WITH ObjectReferenceSegment \
     [ BY PasswordValue [ PasswordChange ] | AS QuotedLiteralSegment ] | DISCARD OLD PASSWORD }",
    "TlsOption = { SSL | X509 | { CIPHER | ISSUER | SUBJECT } QuotedLiteralSegment }",
    "RequireOption = REQUIRE { NONE | TlsOption [ { [ AND ] TlsOption } ... ] }",
    "ResourceOption = { MAX_QUERIES_PER_HOUR | MAX_UPDATES_PER_HOUR | MAX_CONNECTIONS_PER_HOUR | MAX_USER_CONNECTIONS } \
     NumericLiteralSegment",
    "AccountOption = { PASSWORD EXPIRE [ DEFAULT | NEVER | INTERVAL NumericLiteralSegment DAY ] \
     | PASSWORD HISTORY { DEFAULT | NumericLiteralSegment } \
     | PASSWORD REUSE INTERVAL { DEFAULT | NumericLiteralSegment DAY } \
     | PASSWORD REQUIRE CURRENT [ DEFAULT | OPTIONAL ] | FAILED_LOGIN_ATTEMPTS NumericLiteralSegment \
     | PASSWORD_LOCK_TIME { NumericLiteralSegment | UNBOUNDED } | ACCOUNT { LOCK | UNLOCK } }",
    "UserAuth = RoleReferenceSegment [ AuthOption ]",
    "GrantStatementSegment = GRANT { AccessPermissionsSegment ON AccessObjectSegment TO UserAuth , ... \
     [ RequireOption ] [ WITH { GRANT OPTION | ResourceOption } ... ] \
     | PROXY ON RoleReferenceSegment TO RoleReferenceSegment , ... [ WITH GRANT OPTION ] \
     | RoleReferenceSegment , ... TO RoleReferenceSegment , ... [ WITH { ADMIN | GRANT } OPTION ] }",
    "RevokeStatementSegment = REVOKE [ IfExistsGrammar ] { AccessPermissionsSegment ON AccessObjectSegment \
     | ALL [ PRIVILEGES ] ',' GRANT OPTION | PROXY ON RoleReferenceSegment | RoleReferenceSegment , ... } \
     FROM AccessTargetSegment [ IGNORE UNKNOWN USER ]",
    "AlterUserStatementSegment : alter_user_statement = ALTER USER [ IfExistsGrammar ] \
     { USER ( ) AuthOption | RoleReferenceSegment DEFAULT ROLE { NONE | ALL | RoleReferenceSegment , ... } \
     | UserAuth , ... [ RequireOption ] [ WITH ResourceOption ... ] [ AccountOption ... ] \
     [ { COMMENT | ATTRIBUTE } QuotedLiteralSegment ] }",
    "CreateUserStatementSegment |= CREATE USER [ IfNotExistsGrammar ] UserAuth , ... \
     [ DEFAULT ROLE RoleReferenceSegment , ... ] [ RequireOption ] [ WITH ResourceOption ... ] \
     [ AccountOption ... ] [ { COMMENT | ATTRIBUTE } QuotedLiteralSegment ]",
    "DropUserStatementSegment |= DROP USER [ IfExistsGrammar ] RoleReferenceSegment , ...",
    "RenameUserStatementSegment : rename_statement = RENAME USER \
     { RoleReferenceSegment TO RoleReferenceSegment } , ...",
    "SetPasswordStatementSegment : set_statement = SET PASSWORD [ FOR RoleReferenceSegment ] \
     { EqualsSegment { QuotedLiteralSegment | FunctionSegment } | TO RANDOM } [ PasswordChange ]",
    "SetRoleStatementSegment : set_statement = SET ROLE \
     { DEFAULT | NONE | ALL [ EXCEPT RoleReferenceSegment , ... ] | RoleReferenceSegment , ... }",
    "CreateRoleStatementSegment |= CREATE ROLE [ IfNotExistsGrammar ] RoleReferenceSegment , ...",
    "DropRoleStatementSegment |= DROP ROLE [ IfExistsGrammar ] RoleReferenceSegment , ...",
    "CompletionType = [ AND [ NO ] CHAIN ] [ [ NO ] RELEASE ]",
    "TransactionStatementSegment |= { BEGIN [ WORK ] \
     | START TRANSACTION { WITH CONSISTENT SNAPSHOT | READ { WRITE | ONLY } } , ... \
     | { COMMIT | ROLLBACK } [ WORK ] [ CompletionType ] | ROLLBACK [ WORK ] TO [ SAVEPOINT ] SingleIdentifierGrammar \
     | SAVEPOINT SingleIdentifierGrammar | RELEASE SAVEPOINT SingleIdentifierGrammar }",
    "ShowFilter = { LIKE QuotedLiteralSegment | WhereClauseSegment }",
    "ShowSource = { FROM | IN } SingleIdentifierGrammar",
    "ShowTable = { FROM | IN } TableReferenceSegment [ ShowSource ]",
    "ShowObject = { CREATE { DATABASE | SCHEMA } [ IfNotExistsGrammar ] DatabaseReferenceSegment \
     | CREATE { TABLE | VIEW } TableReferenceSegment \
     | CREATE { EVENT | FUNCTION | PROCEDURE | TRIGGER } ObjectReferenceSegment | CREATE USER RoleReferenceSegment \
     | GRANTS [ FOR RoleReferenceSegment [ USING RoleReferenceSegment , ... ] ] }",
    "ShowLog = { BINLOG EVENTS [ IN QuotedLiteralSegment ] [ FROM NumericLiteralSegment ] [ LimitClauseSegment ] \
     | { BINARY | MASTER } LOGS | MASTER STATUS | BINARY LOG STATUS | { SLAVE HOSTS | REPLICAS } \
     | { SLAVE | REPLICA } STATUS [ FOR CHANNEL QuotedLiteralSegment ] }",
    "ShowMessages = { { ERRORS | WARNINGS } [ LimitClauseSegment ] | COUNT ( StarSegment ) { ERRORS | WARNINGS } }",
    "ShowServer = { ENGINE SingleIdentifierGrammar { STATUS | MUTEX | LOGS } | [ STORAGE ] ENGINES | PLUGINS \
     | PRIVILEGES | [ FULL ] PROCESSLIST | PROFILES | { FUNCTION | PROCEDURE } CODE ObjectReferenceSegment }",
    "ShowList = { { CHARACTER SET | CHARSET | COLLATION | DATABASES | SCHEMAS | { FUNCTION | PROCEDURE } STATUS \
     | [ GLOBAL | SESSION | LOCAL ] { STATUS | VARIABLES } } [ ShowFilter ] \
     | { EVENTS | OPEN TABLES | TABLE STATUS | TRIGGERS | [ EXTENDED ] [ FULL ] TABLES } [ ShowSource ] [ ShowFilter ] \
     | [ EXTENDED ] [ FULL ] { COLUMNS | FIELDS } ShowTable [ ShowFilter ] \
     | [ EXTENDED ] { INDEX | INDEXES | KEYS } ShowTable [ WhereClauseSegment ] }",
    "ShowStatementSegment : show_statement = SHOW { ShowObject | ShowLog | ShowMessages | ShowServer | ShowList }",
    "LockItem = TableReferenceSegment [ [ AS ] SingleIdentifierGrammar ] { READ [ LOCAL ] | [ LOW_PRIORITY ] WRITE }",
    "LockTablesStatementSegment : lock_table_statement = { LOCK { TABLES | TABLE } LockItem , ... \
     | UNLOCK { TABLES | TABLE } }",
    "DescribeStatementSegment |= { DESCRIBE | DESC | EXPLAIN } TableReferenceSegment \
     [ ColumnReferenceSegment | QuotedLiteralSegment ]",
    "ExplainStatementSegment |= { DESCRIBE | DESC | EXPLAIN } \
     [ ANALYZE | FORMAT EqualsSegment SingleIdentifierGrammar | ANALYZE FORMAT EqualsSegment SingleIdentifierGrammar ] \
     { SelectableGrammar | InsertStatementSegment | ReplaceSegment | UpdateStatementSegment | DeleteStatementSegment }",
    "KillStatementSegment : kill_statement = KILL [ CONNECTION | QUERY ] ExpressionSegment",
    "DoStatementSegment : do_statement = DO ExpressionSegment , ...",
    "ColumnConstraintSegment |= ON UPDATE { CurrentTimestampLikeFunctionSegment | BareFunctionSegment }",
    "EmptyRow = ( )",
    "EmptyValuesSegment : values_clause = { VALUES | VALUE } EmptyRow , ...",
    "InsertStatementSegment |= INSERT [ LOW_PRIORITY | DELAYED | HIGH_PRIORITY ] [ IGNORE ] [ INTO ] \
     TableReferenceSegment [ EmptyRow ] EmptyValuesSegment",
    "StatementSegment |= { AlterUserStatementSegment | RenameUserStatementSegment | SetPasswordStatementSegment \
     | SetRoleStatementSegment | ShowStatementSegment | LockTablesStatementSegment | KillStatementSegment \
     | DoStatementSegment }",
];
