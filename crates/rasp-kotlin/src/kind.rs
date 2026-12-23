use std::fmt;

#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Kind(u16);

struct Info {
    name: &'static str,
    token: bool,
    keyword: bool,
}

const fn node(name: &'static str) -> Info {
    Info {
        name,
        token: false,
        keyword: false,
    }
}

const fn token(name: &'static str) -> Info {
    Info {
        name,
        token: true,
        keyword: false,
    }
}

const fn keyword(name: &'static str) -> Info {
    Info {
        name,
        token: true,
        keyword: true,
    }
}

pub const WHITE_SPACE: Kind = Kind(0);
pub const BAD_CHARACTER: Kind = Kind(1);
pub const ERROR_ELEMENT: Kind = Kind(2);
pub const EOF: Kind = Kind(3);
pub const RESERVED: Kind = Kind(4);
pub const BLOCK_COMMENT: Kind = Kind(5);
pub const EOL_COMMENT: Kind = Kind(6);
pub const SHEBANG_COMMENT: Kind = Kind(7);
pub const KDOC: Kind = Kind(8);
pub const INTEGER_LITERAL: Kind = Kind(9);
pub const FLOAT_LITERAL: Kind = Kind(10);
pub const CHARACTER_LITERAL: Kind = Kind(11);
pub const INTERPOLATION_PREFIX: Kind = Kind(12);
pub const CLOSING_QUOTE: Kind = Kind(13);
pub const OPEN_QUOTE: Kind = Kind(14);
pub const REGULAR_STRING_PART: Kind = Kind(15);
pub const ESCAPE_SEQUENCE: Kind = Kind(16);
pub const SHORT_TEMPLATE_ENTRY_START: Kind = Kind(17);
pub const LONG_TEMPLATE_ENTRY_START: Kind = Kind(18);
pub const LONG_TEMPLATE_ENTRY_END: Kind = Kind(19);
pub const DANGLING_NEWLINE: Kind = Kind(20);
pub const PACKAGE_KEYWORD: Kind = Kind(21);
pub const AS_KEYWORD: Kind = Kind(22);
pub const TYPEALIAS_KEYWORD: Kind = Kind(23);
pub const CLASS_KEYWORD: Kind = Kind(24);
pub const THIS_KEYWORD: Kind = Kind(25);
pub const SUPER_KEYWORD: Kind = Kind(26);
pub const VAL_KEYWORD: Kind = Kind(27);
pub const VAR_KEYWORD: Kind = Kind(28);
pub const FUN_KEYWORD: Kind = Kind(29);
pub const FOR_KEYWORD: Kind = Kind(30);
pub const NULL_KEYWORD: Kind = Kind(31);
pub const TRUE_KEYWORD: Kind = Kind(32);
pub const FALSE_KEYWORD: Kind = Kind(33);
pub const IS_KEYWORD: Kind = Kind(34);
pub const IN_KEYWORD: Kind = Kind(35);
pub const THROW_KEYWORD: Kind = Kind(36);
pub const RETURN_KEYWORD: Kind = Kind(37);
pub const BREAK_KEYWORD: Kind = Kind(38);
pub const CONTINUE_KEYWORD: Kind = Kind(39);
pub const OBJECT_KEYWORD: Kind = Kind(40);
pub const IF_KEYWORD: Kind = Kind(41);
pub const TRY_KEYWORD: Kind = Kind(42);
pub const ELSE_KEYWORD: Kind = Kind(43);
pub const WHILE_KEYWORD: Kind = Kind(44);
pub const DO_KEYWORD: Kind = Kind(45);
pub const WHEN_KEYWORD: Kind = Kind(46);
pub const INTERFACE_KEYWORD: Kind = Kind(47);
pub const TYPEOF_KEYWORD: Kind = Kind(48);
pub const AS_SAFE: Kind = Kind(49);
pub const IDENTIFIER: Kind = Kind(50);
pub const FIELD_IDENTIFIER: Kind = Kind(51);
pub const LBRACKET: Kind = Kind(52);
pub const RBRACKET: Kind = Kind(53);
pub const LBRACE: Kind = Kind(54);
pub const RBRACE: Kind = Kind(55);
pub const LPAR: Kind = Kind(56);
pub const RPAR: Kind = Kind(57);
pub const DOT: Kind = Kind(58);
pub const PLUSPLUS: Kind = Kind(59);
pub const MINUSMINUS: Kind = Kind(60);
pub const MUL: Kind = Kind(61);
pub const PLUS: Kind = Kind(62);
pub const MINUS: Kind = Kind(63);
pub const EXCL: Kind = Kind(64);
pub const DIV: Kind = Kind(65);
pub const PERC: Kind = Kind(66);
pub const LT: Kind = Kind(67);
pub const GT: Kind = Kind(68);
pub const LTEQ: Kind = Kind(69);
pub const GTEQ: Kind = Kind(70);
pub const EQEQEQ: Kind = Kind(71);
pub const ARROW: Kind = Kind(72);
pub const DOUBLE_ARROW: Kind = Kind(73);
pub const EXCLEQEQEQ: Kind = Kind(74);
pub const EQEQ: Kind = Kind(75);
pub const EXCLEQ: Kind = Kind(76);
pub const EXCLEXCL: Kind = Kind(77);
pub const ANDAND: Kind = Kind(78);
pub const AND: Kind = Kind(79);
pub const OROR: Kind = Kind(80);
pub const OR: Kind = Kind(81);
pub const SAFE_ACCESS: Kind = Kind(82);
pub const ERROR_SAFE_ACCESS: Kind = Kind(83);
pub const ELVIS: Kind = Kind(84);
pub const QUEST: Kind = Kind(85);
pub const COLONCOLON: Kind = Kind(86);
pub const COLON: Kind = Kind(87);
pub const SEMICOLON: Kind = Kind(88);
pub const DOUBLE_SEMICOLON: Kind = Kind(89);
pub const RANGE: Kind = Kind(90);
pub const RANGE_UNTIL: Kind = Kind(91);
pub const EQ: Kind = Kind(92);
pub const MULTEQ: Kind = Kind(93);
pub const DIVEQ: Kind = Kind(94);
pub const PERCEQ: Kind = Kind(95);
pub const PLUSEQ: Kind = Kind(96);
pub const MINUSEQ: Kind = Kind(97);
pub const NOT_IN: Kind = Kind(98);
pub const NOT_IS: Kind = Kind(99);
pub const HASH: Kind = Kind(100);
pub const AT: Kind = Kind(101);
pub const COMMA: Kind = Kind(102);
pub const EOL_OR_SEMICOLON: Kind = Kind(103);
pub const ALL_KEYWORD: Kind = Kind(104);
pub const FILE_KEYWORD: Kind = Kind(105);
pub const FIELD_KEYWORD: Kind = Kind(106);
pub const PROPERTY_KEYWORD: Kind = Kind(107);
pub const RECEIVER_KEYWORD: Kind = Kind(108);
pub const PARAM_KEYWORD: Kind = Kind(109);
pub const SETPARAM_KEYWORD: Kind = Kind(110);
pub const DELEGATE_KEYWORD: Kind = Kind(111);
pub const IMPORT_KEYWORD: Kind = Kind(112);
pub const WHERE_KEYWORD: Kind = Kind(113);
pub const BY_KEYWORD: Kind = Kind(114);
pub const GET_KEYWORD: Kind = Kind(115);
pub const SET_KEYWORD: Kind = Kind(116);
pub const CONSTRUCTOR_KEYWORD: Kind = Kind(117);
pub const INIT_KEYWORD: Kind = Kind(118);
pub const CONTEXT_KEYWORD: Kind = Kind(119);
pub const CATCH_KEYWORD: Kind = Kind(120);
pub const DYNAMIC_KEYWORD: Kind = Kind(121);
pub const FINALLY_KEYWORD: Kind = Kind(122);
pub const ABSTRACT_KEYWORD: Kind = Kind(123);
pub const ENUM_KEYWORD: Kind = Kind(124);
pub const CONTRACT_KEYWORD: Kind = Kind(125);
pub const OPEN_KEYWORD: Kind = Kind(126);
pub const INNER_KEYWORD: Kind = Kind(127);
pub const OVERRIDE_KEYWORD: Kind = Kind(128);
pub const PRIVATE_KEYWORD: Kind = Kind(129);
pub const PUBLIC_KEYWORD: Kind = Kind(130);
pub const INTERNAL_KEYWORD: Kind = Kind(131);
pub const PROTECTED_KEYWORD: Kind = Kind(132);
pub const OUT_KEYWORD: Kind = Kind(133);
pub const VARARG_KEYWORD: Kind = Kind(134);
pub const REIFIED_KEYWORD: Kind = Kind(135);
pub const COMPANION_KEYWORD: Kind = Kind(136);
pub const SEALED_KEYWORD: Kind = Kind(137);
pub const ERROR_KEYWORD: Kind = Kind(138);
pub const FINAL_KEYWORD: Kind = Kind(139);
pub const LATEINIT_KEYWORD: Kind = Kind(140);
pub const DATA_KEYWORD: Kind = Kind(141);
pub const VALUE_KEYWORD: Kind = Kind(142);
pub const INLINE_KEYWORD: Kind = Kind(143);
pub const NOINLINE_KEYWORD: Kind = Kind(144);
pub const TAILREC_KEYWORD: Kind = Kind(145);
pub const EXTERNAL_KEYWORD: Kind = Kind(146);
pub const ANNOTATION_KEYWORD: Kind = Kind(147);
pub const CROSSINLINE_KEYWORD: Kind = Kind(148);
pub const OPERATOR_KEYWORD: Kind = Kind(149);
pub const INFIX_KEYWORD: Kind = Kind(150);
pub const CONST_KEYWORD: Kind = Kind(151);
pub const SUSPEND_KEYWORD: Kind = Kind(152);
pub const EXPECT_KEYWORD: Kind = Kind(153);
pub const ACTUAL_KEYWORD: Kind = Kind(154);
pub const FILE: Kind = Kind(155);
pub const CLASS: Kind = Kind(156);
pub const FUN: Kind = Kind(157);
pub const PROPERTY: Kind = Kind(158);
pub const DESTRUCTURING_DECLARATION: Kind = Kind(159);
pub const DESTRUCTURING_DECLARATION_ENTRY: Kind = Kind(160);
pub const OBJECT_DECLARATION: Kind = Kind(161);
pub const TYPEALIAS: Kind = Kind(162);
pub const COMPANION_BLOCK: Kind = Kind(163);
pub const ENUM_ENTRY: Kind = Kind(164);
pub const CLASS_INITIALIZER: Kind = Kind(165);
pub const SCRIPT_INITIALIZER: Kind = Kind(166);
pub const SECONDARY_CONSTRUCTOR: Kind = Kind(167);
pub const PRIMARY_CONSTRUCTOR: Kind = Kind(168);
pub const CONTEXT_RECEIVER: Kind = Kind(169);
pub const CONTEXT_PARAMETER_LIST: Kind = Kind(170);
pub const TYPE_PARAMETER_LIST: Kind = Kind(171);
pub const TYPE_PARAMETER: Kind = Kind(172);
pub const SUPER_TYPE_LIST: Kind = Kind(173);
pub const DELEGATED_SUPER_TYPE_ENTRY: Kind = Kind(174);
pub const SUPER_TYPE_CALL_ENTRY: Kind = Kind(175);
pub const SUPER_TYPE_ENTRY: Kind = Kind(176);
pub const PROPERTY_DELEGATE: Kind = Kind(177);
pub const CONSTRUCTOR_CALLEE: Kind = Kind(178);
pub const VALUE_PARAMETER_LIST: Kind = Kind(179);
pub const VALUE_PARAMETER: Kind = Kind(180);
pub const CLASS_BODY: Kind = Kind(181);
pub const IMPORT_LIST: Kind = Kind(182);
pub const FILE_ANNOTATION_LIST: Kind = Kind(183);
pub const IMPORT_DIRECTIVE: Kind = Kind(184);
pub const IMPORT_ALIAS: Kind = Kind(185);
pub const MODIFIER_LIST: Kind = Kind(186);
pub const ANNOTATION: Kind = Kind(187);
pub const ANNOTATION_ENTRY: Kind = Kind(188);
pub const ANNOTATION_TARGET: Kind = Kind(189);
pub const TYPE_ARGUMENT_LIST: Kind = Kind(190);
pub const VALUE_ARGUMENT_LIST: Kind = Kind(191);
pub const VALUE_ARGUMENT: Kind = Kind(192);
pub const CONTRACT_EFFECT_LIST: Kind = Kind(193);
pub const CONTRACT_EFFECT: Kind = Kind(194);
pub const LAMBDA_ARGUMENT: Kind = Kind(195);
pub const VALUE_ARGUMENT_NAME: Kind = Kind(196);
pub const TYPE_REFERENCE: Kind = Kind(197);
pub const USER_TYPE: Kind = Kind(198);
pub const DYNAMIC_TYPE: Kind = Kind(199);
pub const FUNCTION_TYPE: Kind = Kind(200);
pub const FUNCTION_TYPE_RECEIVER: Kind = Kind(201);
pub const NULLABLE_TYPE: Kind = Kind(202);
pub const INTERSECTION_TYPE: Kind = Kind(203);
pub const UNION_TYPE: Kind = Kind(204);
pub const TYPE_PROJECTION: Kind = Kind(205);
pub const PROPERTY_ACCESSOR: Kind = Kind(206);
pub const BACKING_FIELD: Kind = Kind(207);
pub const INITIALIZER_LIST: Kind = Kind(208);
pub const TYPE_CONSTRAINT_LIST: Kind = Kind(209);
pub const TYPE_CONSTRAINT: Kind = Kind(210);
pub const CONSTRUCTOR_DELEGATION_CALL: Kind = Kind(211);
pub const CONSTRUCTOR_DELEGATION_REFERENCE: Kind = Kind(212);
pub const NULL: Kind = Kind(213);
pub const BOOLEAN_CONSTANT: Kind = Kind(214);
pub const FLOAT_CONSTANT: Kind = Kind(215);
pub const CHARACTER_CONSTANT: Kind = Kind(216);
pub const INTEGER_CONSTANT: Kind = Kind(217);
pub const STRING_TEMPLATE: Kind = Kind(218);
pub const LONG_STRING_TEMPLATE_ENTRY: Kind = Kind(219);
pub const SHORT_STRING_TEMPLATE_ENTRY: Kind = Kind(220);
pub const LITERAL_STRING_TEMPLATE_ENTRY: Kind = Kind(221);
pub const ESCAPE_STRING_TEMPLATE_ENTRY: Kind = Kind(222);
pub const STRING_INTERPOLATION_PREFIX: Kind = Kind(223);
pub const PARENTHESIZED: Kind = Kind(224);
pub const RETURN: Kind = Kind(225);
pub const THROW: Kind = Kind(226);
pub const CONTINUE: Kind = Kind(227);
pub const BREAK: Kind = Kind(228);
pub const IF: Kind = Kind(229);
pub const CONDITION: Kind = Kind(230);
pub const THEN: Kind = Kind(231);
pub const ELSE: Kind = Kind(232);
pub const TRY: Kind = Kind(233);
pub const CATCH: Kind = Kind(234);
pub const FINALLY: Kind = Kind(235);
pub const FOR: Kind = Kind(236);
pub const WHILE: Kind = Kind(237);
pub const DO_WHILE: Kind = Kind(238);
pub const LOOP_RANGE: Kind = Kind(239);
pub const BODY: Kind = Kind(240);
pub const BLOCK: Kind = Kind(241);
pub const LAMBDA_EXPRESSION: Kind = Kind(242);
pub const FUNCTION_LITERAL: Kind = Kind(243);
pub const ANNOTATED_EXPRESSION: Kind = Kind(244);
pub const REFERENCE_EXPRESSION: Kind = Kind(245);
pub const ENUM_ENTRY_SUPERCLASS_REFERENCE_EXPRESSION: Kind = Kind(246);
pub const OPERATION_REFERENCE: Kind = Kind(247);
pub const LABEL: Kind = Kind(248);
pub const LABEL_QUALIFIER: Kind = Kind(249);
pub const THIS_EXPRESSION: Kind = Kind(250);
pub const SUPER_EXPRESSION: Kind = Kind(251);
pub const BINARY_EXPRESSION: Kind = Kind(252);
pub const BINARY_WITH_TYPE: Kind = Kind(253);
pub const IS_EXPRESSION: Kind = Kind(254);
pub const PREFIX_EXPRESSION: Kind = Kind(255);
pub const POSTFIX_EXPRESSION: Kind = Kind(256);
pub const LABELED_EXPRESSION: Kind = Kind(257);
pub const CALL_EXPRESSION: Kind = Kind(258);
pub const ARRAY_ACCESS_EXPRESSION: Kind = Kind(259);
pub const INDICES: Kind = Kind(260);
pub const DOT_QUALIFIED_EXPRESSION: Kind = Kind(261);
pub const CALLABLE_REFERENCE_EXPRESSION: Kind = Kind(262);
pub const CLASS_LITERAL_EXPRESSION: Kind = Kind(263);
pub const SAFE_ACCESS_EXPRESSION: Kind = Kind(264);
pub const ERROR_SAFE_ACCESS_EXPRESSION: Kind = Kind(265);
pub const OBJECT_LITERAL: Kind = Kind(266);
pub const WHEN: Kind = Kind(267);
pub const WHEN_ENTRY: Kind = Kind(268);
pub const WHEN_ENTRY_GUARD: Kind = Kind(269);
pub const WHEN_CONDITION_IN_RANGE: Kind = Kind(270);
pub const WHEN_CONDITION_IS_PATTERN: Kind = Kind(271);
pub const WHEN_CONDITION_WITH_EXPRESSION: Kind = Kind(272);
pub const COLLECTION_LITERAL_EXPRESSION: Kind = Kind(273);
pub const PACKAGE_DIRECTIVE: Kind = Kind(274);
pub const SCRIPT: Kind = Kind(275);
pub const TYPE_CODE_FRAGMENT: Kind = Kind(276);
pub const EXPRESSION_CODE_FRAGMENT: Kind = Kind(277);
pub const BLOCK_CODE_FRAGMENT: Kind = Kind(278);
pub const KDOC_START: Kind = Kind(279);
pub const KDOC_END: Kind = Kind(280);
pub const KDOC_LEADING_ASTERISK: Kind = Kind(281);
pub const KDOC_TEXT: Kind = Kind(282);
pub const KDOC_CODE_BLOCK_TEXT: Kind = Kind(283);
pub const KDOC_CODE_SPAN_TEXT: Kind = Kind(284);
pub const KDOC_TAG_NAME: Kind = Kind(285);
pub const KDOC_MARKDOWN_LINK: Kind = Kind(286);
pub const KDOC_LPAR: Kind = Kind(287);
pub const KDOC_RPAR: Kind = Kind(288);
pub const KDOC_MARKDOWN_ESCAPED_CHAR: Kind = Kind(289);
pub const KDOC_MARKDOWN_INLINE_LINK: Kind = Kind(290);
pub const KDOC_SECTION: Kind = Kind(291);
pub const KDOC_TAG: Kind = Kind(292);
pub const KDOC_NAME: Kind = Kind(293);

pub const COUNT: usize = 294;

const UNKNOWN: Info = node("UNKNOWN");

static INFO: [Info; COUNT] = [
    token("WHITE_SPACE"),
    token("BAD_CHARACTER"),
    node("ERROR_ELEMENT"),
    token("EOF"),
    token("RESERVED"),
    token("BLOCK_COMMENT"),
    token("EOL_COMMENT"),
    token("SHEBANG_COMMENT"),
    node("KDoc"),
    token("INTEGER_LITERAL"),
    token("FLOAT_CONSTANT"),
    token("CHARACTER_LITERAL"),
    token("INTERPOLATION_PREFIX"),
    token("CLOSING_QUOTE"),
    token("OPEN_QUOTE"),
    token("REGULAR_STRING_PART"),
    token("ESCAPE_SEQUENCE"),
    token("SHORT_TEMPLATE_ENTRY_START"),
    token("LONG_TEMPLATE_ENTRY_START"),
    token("LONG_TEMPLATE_ENTRY_END"),
    token("DANGLING_NEWLINE"),
    keyword("package"),
    keyword("as"),
    keyword("typealias"),
    keyword("class"),
    keyword("this"),
    keyword("super"),
    keyword("val"),
    keyword("var"),
    keyword("fun"),
    keyword("for"),
    keyword("null"),
    keyword("true"),
    keyword("false"),
    keyword("is"),
    keyword("in"),
    keyword("throw"),
    keyword("return"),
    keyword("break"),
    keyword("continue"),
    keyword("object"),
    keyword("if"),
    keyword("try"),
    keyword("else"),
    keyword("while"),
    keyword("do"),
    keyword("when"),
    keyword("interface"),
    keyword("typeof"),
    keyword("AS_SAFE"),
    token("IDENTIFIER"),
    token("FIELD_IDENTIFIER"),
    token("LBRACKET"),
    token("RBRACKET"),
    token("LBRACE"),
    token("RBRACE"),
    token("LPAR"),
    token("RPAR"),
    token("DOT"),
    token("PLUSPLUS"),
    token("MINUSMINUS"),
    token("MUL"),
    token("PLUS"),
    token("MINUS"),
    token("EXCL"),
    token("DIV"),
    token("PERC"),
    token("LT"),
    token("GT"),
    token("LTEQ"),
    token("GTEQ"),
    token("EQEQEQ"),
    token("ARROW"),
    token("DOUBLE_ARROW"),
    token("EXCLEQEQEQ"),
    token("EQEQ"),
    token("EXCLEQ"),
    token("EXCLEXCL"),
    token("ANDAND"),
    token("AND"),
    token("OROR"),
    token("OR"),
    token("SAFE_ACCESS"),
    token("ERROR_SAFE_ACCESS"),
    token("ELVIS"),
    token("QUEST"),
    token("COLONCOLON"),
    token("COLON"),
    token("SEMICOLON"),
    token("DOUBLE_SEMICOLON"),
    token("RANGE"),
    token("RANGE_UNTIL"),
    token("EQ"),
    token("MULTEQ"),
    token("DIVEQ"),
    token("PERCEQ"),
    token("PLUSEQ"),
    token("MINUSEQ"),
    keyword("NOT_IN"),
    keyword("NOT_IS"),
    token("HASH"),
    token("AT"),
    token("COMMA"),
    token("EOL_OR_SEMICOLON"),
    keyword("all"),
    keyword("file"),
    keyword("field"),
    keyword("property"),
    keyword("receiver"),
    keyword("param"),
    keyword("setparam"),
    keyword("delegate"),
    keyword("import"),
    keyword("where"),
    keyword("by"),
    keyword("get"),
    keyword("set"),
    keyword("constructor"),
    keyword("init"),
    keyword("context"),
    keyword("catch"),
    keyword("dynamic"),
    keyword("finally"),
    keyword("abstract"),
    keyword("enum"),
    keyword("contract"),
    keyword("open"),
    keyword("inner"),
    keyword("override"),
    keyword("private"),
    keyword("public"),
    keyword("internal"),
    keyword("protected"),
    keyword("out"),
    keyword("vararg"),
    keyword("reified"),
    keyword("companion"),
    keyword("sealed"),
    keyword("error"),
    keyword("final"),
    keyword("lateinit"),
    keyword("data"),
    keyword("value"),
    keyword("inline"),
    keyword("noinline"),
    keyword("tailrec"),
    keyword("external"),
    keyword("annotation"),
    keyword("crossinline"),
    keyword("operator"),
    keyword("infix"),
    keyword("const"),
    keyword("suspend"),
    keyword("expect"),
    keyword("actual"),
    node("kotlin.FILE"),
    node("CLASS"),
    node("FUNCTION"),
    node("PROPERTY"),
    node("DESTRUCTURING_DECLARATION"),
    node("DESTRUCTURING_DECLARATION_ENTRY"),
    node("OBJECT_DECLARATION"),
    node("TYPEALIAS"),
    node("COMPANION_BLOCK"),
    node("ENUM_ENTRY"),
    node("CLASS_INITIALIZER"),
    node("SCRIPT_INITIALIZER"),
    node("SECONDARY_CONSTRUCTOR"),
    node("PRIMARY_CONSTRUCTOR"),
    node("CONTEXT_RECEIVER"),
    node("CONTEXT_PARAMETER_LIST"),
    node("TYPE_PARAMETER_LIST"),
    node("TYPE_PARAMETER"),
    node("SUPER_TYPE_LIST"),
    node("DELEGATED_SUPER_TYPE_ENTRY"),
    node("SUPER_TYPE_CALL_ENTRY"),
    node("SUPER_TYPE_ENTRY"),
    node("PROPERTY_DELEGATE"),
    node("CONSTRUCTOR_CALLEE"),
    node("VALUE_PARAMETER_LIST"),
    node("VALUE_PARAMETER"),
    node("CLASS_BODY"),
    node("IMPORT_LIST"),
    node("FILE_ANNOTATION_LIST"),
    node("IMPORT_DIRECTIVE"),
    node("IMPORT_ALIAS"),
    node("MODIFIER_LIST"),
    node("ANNOTATION"),
    node("ANNOTATION_ENTRY"),
    node("ANNOTATION_TARGET"),
    node("TYPE_ARGUMENT_LIST"),
    node("VALUE_ARGUMENT_LIST"),
    node("VALUE_ARGUMENT"),
    node("CONTRACT_EFFECT_LIST"),
    node("CONTRACT_EFFECT"),
    node("LAMBDA_ARGUMENT"),
    node("VALUE_ARGUMENT_NAME"),
    node("TYPE_REFERENCE"),
    node("USER_TYPE"),
    node("DYNAMIC_TYPE"),
    node("FUNCTION_TYPE"),
    node("FUNCTION_TYPE_RECEIVER"),
    node("NULLABLE_TYPE"),
    node("INTERSECTION_TYPE"),
    node("UNION_TYPE"),
    node("TYPE_PROJECTION"),
    node("PROPERTY_ACCESSOR"),
    node("BACKING_FIELD"),
    node("INITIALIZER_LIST"),
    node("TYPE_CONSTRAINT_LIST"),
    node("TYPE_CONSTRAINT"),
    node("CONSTRUCTOR_DELEGATION_CALL"),
    node("CONSTRUCTOR_DELEGATION_REFERENCE"),
    node("NULL"),
    node("BOOLEAN_CONSTANT"),
    node("FLOAT_CONSTANT"),
    node("CHARACTER_CONSTANT"),
    node("INTEGER_CONSTANT"),
    node("STRING_TEMPLATE"),
    node("LONG_STRING_TEMPLATE_ENTRY"),
    node("SHORT_STRING_TEMPLATE_ENTRY"),
    node("LITERAL_STRING_TEMPLATE_ENTRY"),
    node("ESCAPE_STRING_TEMPLATE_ENTRY"),
    node("STRING_INTERPOLATION_PREFIX"),
    node("PARENTHESIZED"),
    node("RETURN"),
    node("THROW"),
    node("CONTINUE"),
    node("BREAK"),
    node("IF"),
    node("CONDITION"),
    node("THEN"),
    node("ELSE"),
    node("TRY"),
    node("CATCH"),
    node("FINALLY"),
    node("FOR"),
    node("WHILE"),
    node("DO_WHILE"),
    node("LOOP_RANGE"),
    node("BODY"),
    node("BLOCK"),
    node("LAMBDA_EXPRESSION"),
    node("FUNCTION_LITERAL"),
    node("ANNOTATED_EXPRESSION"),
    node("REFERENCE_EXPRESSION"),
    node("ENUM_ENTRY_SUPERCLASS_REFERENCE_EXPRESSION"),
    node("OPERATION_REFERENCE"),
    node("LABEL"),
    node("LABEL_QUALIFIER"),
    node("THIS_EXPRESSION"),
    node("SUPER_EXPRESSION"),
    node("BINARY_EXPRESSION"),
    node("BINARY_WITH_TYPE"),
    node("IS_EXPRESSION"),
    node("PREFIX_EXPRESSION"),
    node("POSTFIX_EXPRESSION"),
    node("LABELED_EXPRESSION"),
    node("CALL_EXPRESSION"),
    node("ARRAY_ACCESS_EXPRESSION"),
    node("INDICES"),
    node("DOT_QUALIFIED_EXPRESSION"),
    node("CALLABLE_REFERENCE_EXPRESSION"),
    node("CLASS_LITERAL_EXPRESSION"),
    node("SAFE_ACCESS_EXPRESSION"),
    node("ERROR_SAFE_ACCESS_EXPRESSION"),
    node("OBJECT_LITERAL"),
    node("WHEN"),
    node("WHEN_ENTRY"),
    node("WHEN_ENTRY_GUARD"),
    node("WHEN_CONDITION_IN_RANGE"),
    node("WHEN_CONDITION_IS_PATTERN"),
    node("WHEN_CONDITION_WITH_EXPRESSION"),
    node("COLLECTION_LITERAL_EXPRESSION"),
    node("PACKAGE_DIRECTIVE"),
    node("SCRIPT"),
    node("kotlin.TYPE_CODE_FRAGMENT"),
    node("kotlin.EXPRESSION_CODE_FRAGMENT"),
    node("kotlin.BLOCK_CODE_FRAGMENT"),
    token("KDOC_START"),
    token("KDOC_END"),
    token("KDOC_LEADING_ASTERISK"),
    token("KDOC_TEXT"),
    token("KDOC_CODE_BLOCK_TEXT"),
    token("KDOC_CODE_SPAN_TEXT"),
    token("KDOC_TAG_NAME"),
    node("KDOC_MARKDOWN_LINK"),
    token("KDOC_LPAR"),
    token("KDOC_RPAR"),
    token("KDOC_MARKDOWN_ESCAPED_CHAR"),
    token("KDOC_MARKDOWN_INLINE_LINK"),
    node("KDOC_SECTION"),
    node("KDOC_TAG"),
    node("KDOC_NAME"),
];

impl Kind {
    fn info(self) -> &'static Info {
        INFO.get(usize::from(self.0)).unwrap_or(&UNKNOWN)
    }

    #[must_use]
    pub fn name(self) -> &'static str {
        self.info().name
    }

    #[must_use]
    pub fn is_token(self) -> bool {
        self.info().token
    }

    pub const COUNT: usize = COUNT;

    #[must_use]
    pub const fn index(self) -> usize {
        self.0 as usize
    }

    #[must_use]
    pub fn is_keyword(self) -> bool {
        self.info().keyword
    }
}

impl fmt::Debug for Kind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

#[derive(Clone, Copy, Debug)]
pub struct KindSet([u64; 5]);

const _: () = assert!(COUNT <= 5 * 64, "a kind has no bit in a set");

impl KindSet {
    pub const ALL: Self = Self([u64::MAX; 5]);

    #[must_use]
    pub const fn new(kinds: &[Kind]) -> Self {
        let mut bits = [0_u64; 5];
        let mut rest = kinds;
        while let [kind, others @ ..] = rest {
            let id = kind.0 as usize;
            if let Some((_, [word, ..])) = bits.split_at_mut_checked(id >> 6) {
                *word |= 1 << (id & 63);
            }
            rest = others;
        }
        Self(bits)
    }

    #[must_use]
    pub const fn or(self, other: Self) -> Self {
        let [left0, left1, left2, left3, left4] = self.0;
        let [right0, right1, right2, right3, right4] = other.0;
        Self([
            left0 | right0,
            left1 | right1,
            left2 | right2,
            left3 | right3,
            left4 | right4,
        ])
    }

    #[must_use]
    pub fn is_all(self) -> bool {
        self.0 == Self::ALL.0
    }

    pub fn indexes(self) -> impl Iterator<Item = usize> {
        self.0.into_iter().enumerate().flat_map(|(word, bits)| {
            std::iter::successors(Some(bits), |bits| Some(bits & bits.wrapping_sub(1)))
                .take_while(|bits| *bits != 0)
                .map(move |bits| word * 64 + bits.trailing_zeros() as usize)
        })
    }

    #[must_use]
    pub fn contains(&self, kind: Kind) -> bool {
        let id = usize::from(kind.0);
        self.0
            .get(id >> 6)
            .is_some_and(|word| word & (1 << (id & 63)) != 0)
    }
}

pub const COMMENTS: KindSet = KindSet::new(&[EOL_COMMENT, BLOCK_COMMENT, KDOC, SHEBANG_COMMENT]);

pub const KDOC_PARTS: KindSet =
    KindSet::new(&[KDOC, KDOC_SECTION, KDOC_TAG, KDOC_NAME, KDOC_MARKDOWN_LINK]);

pub const KT_ANNOTATED: KindSet = KindSet::new(&[
    FILE,
    CLASS,
    FUN,
    PROPERTY,
    DESTRUCTURING_DECLARATION,
    DESTRUCTURING_DECLARATION_ENTRY,
    OBJECT_DECLARATION,
    TYPEALIAS,
    ENUM_ENTRY,
    CLASS_INITIALIZER,
    SCRIPT_INITIALIZER,
    SECONDARY_CONSTRUCTOR,
    PRIMARY_CONSTRUCTOR,
    TYPE_PARAMETER,
    VALUE_PARAMETER,
    TYPE_REFERENCE,
    NULLABLE_TYPE,
    TYPE_PROJECTION,
    PROPERTY_ACCESSOR,
    BACKING_FIELD,
    TYPE_CONSTRAINT,
    FUNCTION_LITERAL,
    ANNOTATED_EXPRESSION,
    PACKAGE_DIRECTIVE,
    SCRIPT,
]);

pub const KT_DECLARATION: KindSet = KindSet::new(&[
    CLASS,
    FUN,
    PROPERTY,
    DESTRUCTURING_DECLARATION,
    DESTRUCTURING_DECLARATION_ENTRY,
    OBJECT_DECLARATION,
    TYPEALIAS,
    ENUM_ENTRY,
    CLASS_INITIALIZER,
    SCRIPT_INITIALIZER,
    SECONDARY_CONSTRUCTOR,
    PRIMARY_CONSTRUCTOR,
    TYPE_PARAMETER,
    VALUE_PARAMETER,
    PROPERTY_ACCESSOR,
    BACKING_FIELD,
    FUNCTION_LITERAL,
    SCRIPT,
]);

pub const KT_EXPRESSION: KindSet = KindSet::new(&[
    BLOCK,
    LAMBDA_EXPRESSION,
    CLASS,
    FUN,
    PROPERTY,
    DESTRUCTURING_DECLARATION,
    DESTRUCTURING_DECLARATION_ENTRY,
    OBJECT_DECLARATION,
    TYPEALIAS,
    ENUM_ENTRY,
    CLASS_INITIALIZER,
    SCRIPT_INITIALIZER,
    SECONDARY_CONSTRUCTOR,
    PRIMARY_CONSTRUCTOR,
    TYPE_PARAMETER,
    CONSTRUCTOR_CALLEE,
    VALUE_PARAMETER,
    PROPERTY_ACCESSOR,
    BACKING_FIELD,
    CONSTRUCTOR_DELEGATION_REFERENCE,
    NULL,
    BOOLEAN_CONSTANT,
    FLOAT_CONSTANT,
    CHARACTER_CONSTANT,
    INTEGER_CONSTANT,
    STRING_TEMPLATE,
    PARENTHESIZED,
    RETURN,
    THROW,
    CONTINUE,
    BREAK,
    IF,
    TRY,
    FOR,
    WHILE,
    DO_WHILE,
    FUNCTION_LITERAL,
    ANNOTATED_EXPRESSION,
    REFERENCE_EXPRESSION,
    ENUM_ENTRY_SUPERCLASS_REFERENCE_EXPRESSION,
    OPERATION_REFERENCE,
    LABEL,
    THIS_EXPRESSION,
    SUPER_EXPRESSION,
    BINARY_EXPRESSION,
    BINARY_WITH_TYPE,
    IS_EXPRESSION,
    PREFIX_EXPRESSION,
    POSTFIX_EXPRESSION,
    LABELED_EXPRESSION,
    CALL_EXPRESSION,
    ARRAY_ACCESS_EXPRESSION,
    DOT_QUALIFIED_EXPRESSION,
    CALLABLE_REFERENCE_EXPRESSION,
    CLASS_LITERAL_EXPRESSION,
    SAFE_ACCESS_EXPRESSION,
    ERROR_SAFE_ACCESS_EXPRESSION,
    OBJECT_LITERAL,
    WHEN,
    COLLECTION_LITERAL_EXPRESSION,
    SCRIPT,
]);
