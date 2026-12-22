use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Gvasgn, Kind::Gvar],
    make: |cx| {
        Box::new(GlobalVars {
            allowed: cx.config.strings("AllowedVariables"),
        })
    },
    ..CopDef::new("Style/GlobalVars")
};

struct GlobalVars {
    allowed: Vec<String>,
}

const BUILT_IN_VARS: &str = r#"
    $: $LOAD_PATH $" $LOADED_FEATURES $0 $PROGRAM_NAME $! $ERROR_INFO $@ $ERROR_POSITION
    $; $FS $FIELD_SEPARATOR $, $OFS $OUTPUT_FIELD_SEPARATOR $/ $RS $INPUT_RECORD_SEPARATOR
    $\ $ORS $OUTPUT_RECORD_SEPARATOR $. $NR $INPUT_LINE_NUMBER $_ $LAST_READ_LINE
    $> $DEFAULT_OUTPUT $< $DEFAULT_INPUT $$ $PID $PROCESS_ID $? $CHILD_STATUS
    $~ $LAST_MATCH_INFO $= $IGNORECASE $* $ARGV $& $MATCH $` $PREMATCH $' $POSTMATCH
    $+ $LAST_PAREN_MATCH $stdin $stdout $stderr $DEBUG $FILENAME $VERBOSE $SAFE
    $-0 $-a $-d $-F $-i $-I $-l $-p $-v $-w
    $CLASSPATH $JRUBY_VERSION $JRUBY_REVISION $ENV_JAVA
"#;

impl<'a> Cop<'a> for GlobalVars {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let name = node.sym(0).unwrap_or_default();
        let is_allowed = BUILT_IN_VARS.split_whitespace().any(|v| v == name)
            || self.allowed.iter().any(|v| v == name);
        if !is_allowed && let Some(range) = node.loc_name() {
            cx.offense(range, "Do not introduce global variables.");
        }
    }
}
