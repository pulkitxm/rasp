/*! Token kinds, keyword tables and operator precedence, ported from
`clang/include/clang/Basic/TokenKinds.def`, `clang/lib/Basic/IdentifierTable.cpp`,
`clang/lib/Basic/OperatorPrecedence.cpp` and `clang/lib/Format/FormatToken.h` of LLVM 23.1.8.
Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
Translated to Rust and changed for rasp. */

use std::sync::LazyLock;

use rustc_hash::FxHashMap;

use crate::style::{FormatStyle, LanguageKind, LanguageStandard};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub enum Kind {
    #[default]
    Unknown,
    Eof,
    Eod,
    CodeCompletion,
    Comment,
    Identifier,
    RawIdentifier,
    NumericConstant,
    BinaryData,
    CharConstant,
    WideCharConstant,
    Utf8CharConstant,
    Utf16CharConstant,
    Utf32CharConstant,
    StringLiteral,
    WideStringLiteral,
    HeaderName,
    Utf8StringLiteral,
    Utf16StringLiteral,
    Utf32StringLiteral,
    LSquare,
    RSquare,
    LParen,
    RParen,
    LBrace,
    RBrace,
    Period,
    Ellipsis,
    Amp,
    Ampamp,
    Ampequal,
    Star,
    Starequal,
    Plus,
    Plusplus,
    Plusequal,
    Minus,
    Arrow,
    Minusminus,
    Minusequal,
    Tilde,
    Exclaim,
    Exclaimequal,
    Slash,
    Slashequal,
    Percent,
    Percentequal,
    Less,
    Lessless,
    Lessequal,
    Lesslessequal,
    Spaceship,
    Greater,
    Greatergreater,
    Greaterequal,
    Greatergreaterequal,
    Caret,
    Caretcaret,
    Caretequal,
    Pipe,
    Pipepipe,
    Pipeequal,
    Question,
    Colon,
    Semi,
    Equal,
    Equalequal,
    Comma,
    Hash,
    Hashhash,
    Hashat,
    Periodstar,
    Arrowstar,
    Coloncolon,
    At,
    Lesslessless,
    Greatergreatergreater,
    KwAuto,
    KwBreak,
    KwCase,
    KwChar,
    KwConst,
    KwContinue,
    KwDefault,
    KwDo,
    KwDouble,
    KwElse,
    KwEnum,
    KwExtern,
    KwFloat,
    KwFor,
    KwGoto,
    KwIf,
    KwInt,
    KwUExtInt,
    KwUBitInt,
    KwLong,
    KwRegister,
    KwReturn,
    KwShort,
    KwSigned,
    KwSizeof,
    KwUuDatasizeof,
    KwStatic,
    KwStruct,
    KwSwitch,
    KwTypedef,
    KwUnion,
    KwUnsigned,
    KwVoid,
    KwVolatile,
    KwWhile,
    KwUAlignas,
    KwUAlignof,
    KwUAtomic,
    KwUBool,
    KwUComplex,
    KwUGeneric,
    KwUImaginary,
    KwUNoreturn,
    KwUStaticAssert,
    KwUThreadLocal,
    KwUuFunc,
    KwUuObjcYes,
    KwUuObjcNo,
    KwUuPtrauth,
    KwUuObWrap,
    KwUuObTrap,
    KwUCountof,
    KwAsm,
    KwBool,
    KwCatch,
    KwClass,
    KwConstCast,
    KwDelete,
    KwDynamicCast,
    KwExplicit,
    KwExport,
    KwFalse,
    KwFriend,
    KwMutable,
    KwNamespace,
    KwNew,
    KwOperator,
    KwPrivate,
    KwProtected,
    KwPublic,
    KwReinterpretCast,
    KwStaticCast,
    KwTemplate,
    KwThis,
    KwThrow,
    KwTrue,
    KwTry,
    KwTypename,
    KwTypeid,
    KwUsing,
    KwVirtual,
    KwRestrict,
    KwInline,
    KwAlignas,
    KwAlignof,
    KwChar16T,
    KwChar32T,
    KwConstexpr,
    KwDecltype,
    KwNoexcept,
    KwNullptr,
    KwStaticAssert,
    KwThreadLocal,
    KwConsteval,
    KwConstinit,
    KwConcept,
    KwRequires,
    KwChar8T,
    KwUFloat16,
    KwTypeof,
    KwTypeofUnqual,
    KwUDecimal32,
    KwUDecimal64,
    KwUDecimal128,
    KwUuNull,
    KwUuAlignof,
    KwUuAttribute,
    KwUuBuiltinChooseExpr,
    KwUuBuiltinOffsetof,
    KwUuBuiltinFile,
    KwUuBuiltinFileName,
    KwUuBuiltinFunction,
    KwUuBuiltinFuncsig,
    KwUuBuiltinLine,
    KwUuBuiltinColumn,
    KwUuBuiltinSourceLocation,
    KwTypeTrait,
    KwUuBuiltinVaArg,
    KwUuExtension,
    KwUuFloat128,
    KwUuIbm128,
    KwUuImag,
    KwUuInt128,
    KwUuLabel,
    KwUuReal,
    KwUuThread,
    KwUuFunction,
    KwUuPrettyFunction,
    KwUuAutoType,
    KwUuFuncdname,
    KwUuFuncsig,
    KwLFunction,
    KwLFuncsig,
    KwUuPrivateExtern,
    KwUuModulePrivate,
    KwUuBuiltinPtrauthTypeDiscriminator,
    KwUuCdecl,
    KwUuStdcall,
    KwUuFastcall,
    KwUuThiscall,
    KwUuRegcall,
    KwUuVectorcall,
    KwUuForceinline,
    KwUuUnaligned,
    KwUuSuper,
    KwUuBuiltinOmpRequiredSimdAlign,
    KwUuPascal,
    KwUuBf16,
    KwUuBridge,
    KwUuBridgeTransfer,
    KwUuBridgeRetained,
    KwUuBridgeRetain,
    KwUuCovariant,
    KwUuContravariant,
    KwUuKindof,
    KwUNonnull,
    KwUNullable,
    KwUNullableResult,
    KwUNullUnspecified,
    KwUuFuncref,
    KwUuPtr64,
    KwUuPtr32,
    KwUuSptr,
    KwUuUptr,
    KwUuW64,
    KwUuUuidof,
    KwUuTry,
    KwUuFinally,
    KwUuLeave,
    KwUuInt64,
    KwUuIfExists,
    KwUuIfNotExists,
    KwUuSingleInheritance,
    KwUuMultipleInheritance,
    KwUuVirtualInheritance,
    KwUuInterface,
    KwUuBuiltinConvertvector,
    KwUuBuiltinVectorelements,
    KwUuBuiltinBitCast,
    KwUuBuiltinAvailable,
    KwTransformTypeTrait,
    KwArmAttribute,
    KwUuDeclspec,
    KwHalf,
    KwWcharT,
    KwCoAwait,
    KwCoReturn,
    KwCoYield,
    KwImport,
    KwModule,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum TT {
    #[default]
    Unknown,
    AfterPPDirective,
    ArrayInitializerLSquare,
    ArraySubscriptLSquare,
    AttributeColon,
    AttributeLParen,
    AttributeLSquare,
    AttributeMacro,
    AttributeRParen,
    AttributeRSquare,
    BinaryOperator,
    BitFieldColon,
    BlockComment,
    BlockLBrace,
    BracedListLBrace,
    CaseLabelArrow,
    CaseLabelColon,
    CastRParen,
    ClassLBrace,
    ClassHeadName,
    ClassRBrace,
    CompoundRequirementLBrace,
    ConditionalExpr,
    ConditionLParen,
    ConflictAlternative,
    ConflictEnd,
    ConflictStart,
    ControlStatementLBrace,
    ControlStatementRBrace,
    CppCastLParen,
    CtorInitializerColon,
    CtorInitializerComma,
    CtorDtorDeclName,
    DesignatedInitializerLSquare,
    DesignatedInitializerPeriod,
    DictLiteral,
    DoWhile,
    ElseLBrace,
    ElseRBrace,
    EnumEqual,
    EnumLBrace,
    EnumRBrace,
    EnumUnderlyingTypeColon,
    FatArrow,
    ForEachMacro,
    FunctionAnnotationRParen,
    FunctionDeclarationName,
    FunctionDeclarationLParen,
    FunctionLBrace,
    FunctionLikeMacro,
    FunctionLikeOrFreestandingMacro,
    FunctionTypeLParen,
    GenericSelectionColon,
    GotoLabelColon,
    IfMacro,
    ImplicitStringLiteral,
    InheritanceColon,
    InheritanceComma,
    InlineASMBrace,
    InlineASMColon,
    InlineASMParen,
    InlineASMSymbolicNameLSquare,
    LambdaArrow,
    LambdaDefinitionLParen,
    LambdaLBrace,
    LambdaLSquare,
    LineComment,
    MacroBlockBegin,
    MacroBlockEnd,
    ModulePartitionColon,
    NamespaceLBrace,
    NamespaceMacro,
    NamespaceRBrace,
    NonNullAssertion,
    NullCoalescingEqual,
    NullCoalescingOperator,
    NullPropagatingOperator,
    ObjCBlockLBrace,
    ObjCBlockLParen,
    ObjCDecl,
    ObjCForIn,
    ObjCMethodExpr,
    ObjCMethodSpecifier,
    ObjCProperty,
    ObjCSelector,
    ObjCStringLiteral,
    OverloadedOperator,
    OverloadedOperatorLParen,
    PointerOrReference,
    ProtoExtensionLSquare,
    PureVirtualSpecifier,
    QtProperty,
    RangeBasedForLoopColon,
    RecordLBrace,
    RecordRBrace,
    RegexLiteral,
    RequiresClause,
    RequiresClauseInARequiresExpression,
    RequiresExpression,
    RequiresExpressionLBrace,
    RequiresExpressionLParen,
    SelectorName,
    StartOfName,
    StatementAttributeLikeMacro,
    StatementMacro,
    StringInConcatenation,
    StructLBrace,
    StructRBrace,
    StructuredBindingLSquare,
    SwitchExpressionLabel,
    SwitchExpressionLBrace,
    TemplateCloser,
    TemplateOpener,
    TemplateString,
    TrailingAnnotation,
    TrailingReturnArrow,
    TrailingUnaryOperator,
    TypeDeclarationParen,
    TemplateName,
    TypeName,
    TypenameMacro,
    UnaryOperator,
    UnionLBrace,
    UnionRBrace,
    UntouchableMacroFunc,
    VariableTemplate,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Pp {
    #[default]
    None,
    If,
    Ifdef,
    Ifndef,
    Elif,
    Elifdef,
    Elifndef,
    Else,
    Endif,
    Defined,
    Include,
    UuIncludeMacros,
    Define,
    Undef,
    Line,
    Error,
    Pragma,
    Embed,
    Module,
    UuPreprocessedModule,
    UuPreprocessedImport,
    Import,
    IncludeNext,
    Warning,
    Ident,
    Sccs,
    Assert,
    Unassert,
    UuPublicMacro,
    UuPrivateMacro,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ObjC {
    #[default]
    None,
    Class,
    CompatibilityAlias,
    Defs,
    Encode,
    End,
    Implementation,
    Interface,
    Private,
    Protected,
    Protocol,
    Public,
    Selector,
    Throw,
    Try,
    Catch,
    Finally,
    Synchronized,
    Autoreleasepool,
    Property,
    Package,
    Required,
    Optional,
    Synthesize,
    Dynamic,
    Import,
    Available,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Kw {
    #[default]
    None,
    Final,
    Override,
    In,
    Of,
    CfClosedEnum,
    CfEnum,
    CfOptions,
    NsClosedEnum,
    NsEnum,
    NsErrorEnum,
    NsOptions,
    As,
    Async,
    Await,
    Declare,
    Finally,
    From,
    Function,
    Get,
    Import,
    Infer,
    Is,
    Let,
    Module,
    Readonly,
    Set,
    Type,
    Typeof,
    Var,
    Yield,
    Abstract,
    Assert,
    Extends,
    Implements,
    Instanceof,
    Interface,
    Native,
    Package,
    Record,
    Synchronized,
    Throws,
    UuExcept,
    UuHasInclude,
    UuHasIncludeNext,
    Mark,
    Region,
    Extend,
    Option,
    Optional,
    Repeated,
    Required,
    Returns,
    Signals,
    Qsignals,
    Slots,
    Qslots,
    InternalIdentAfterDefine,
    Dollar,
    Base,
    Byte,
    Checked,
    Decimal,
    Delegate,
    Event,
    Fixed,
    Foreach,
    Init,
    Implicit,
    Internal,
    Lock,
    Null,
    Object,
    Out,
    Params,
    Ref,
    String,
    Stackalloc,
    Sbyte,
    Sealed,
    Uint,
    Ulong,
    Unchecked,
    Unsafe,
    Ushort,
    When,
    Where,
    Include,
}

impl Kind {
    #[must_use]
    pub const fn punctuator(self) -> Option<&'static str> {
        Some(match self {
            Self::LSquare => "[",
            Self::RSquare => "]",
            Self::LParen => "(",
            Self::RParen => ")",
            Self::LBrace => "{",
            Self::RBrace => "}",
            Self::Period => ".",
            Self::Ellipsis => "...",
            Self::Amp => "&",
            Self::Ampamp => "&&",
            Self::Ampequal => "&=",
            Self::Star => "*",
            Self::Starequal => "*=",
            Self::Plus => "+",
            Self::Plusplus => "++",
            Self::Plusequal => "+=",
            Self::Minus => "-",
            Self::Arrow => "->",
            Self::Minusminus => "--",
            Self::Minusequal => "-=",
            Self::Tilde => "~",
            Self::Exclaim => "!",
            Self::Exclaimequal => "!=",
            Self::Slash => "/",
            Self::Slashequal => "/=",
            Self::Percent => "%",
            Self::Percentequal => "%=",
            Self::Less => "<",
            Self::Lessless => "<<",
            Self::Lessequal => "<=",
            Self::Lesslessequal => "<<=",
            Self::Spaceship => "<=>",
            Self::Greater => ">",
            Self::Greatergreater => ">>",
            Self::Greaterequal => ">=",
            Self::Greatergreaterequal => ">>=",
            Self::Caret => "^",
            Self::Caretcaret => "^^",
            Self::Caretequal => "^=",
            Self::Pipe => "|",
            Self::Pipepipe => "||",
            Self::Pipeequal => "|=",
            Self::Question => "?",
            Self::Colon => ":",
            Self::Semi => ";",
            Self::Equal => "=",
            Self::Equalequal => "==",
            Self::Comma => ",",
            Self::Hash => "#",
            Self::Hashhash => "##",
            Self::Hashat => "#@",
            Self::Periodstar => ".*",
            Self::Arrowstar => "->*",
            Self::Coloncolon => "::",
            Self::At => "@",
            Self::Lesslessless => "<<<",
            Self::Greatergreatergreater => ">>>",
            _ => return None,
        })
    }
}

const CXX: u8 = 1;
const CXX11: u8 = 2;
const CXX20: u8 = 4;
const C23: u8 = 8;
const NO_CXX: u8 = 16;
const CHAR8: u8 = 32;
const OPERATOR_NAMES: u8 = 64;
const ALL: u8 = 128;

struct Word {
    kind: Option<(Kind, u8)>,
    pp: Pp,
    objc: ObjC,
    kw: Kw,
}

const fn word(kind: Option<(Kind, u8)>, pp: Pp, objc: ObjC, kw: Kw) -> Word {
    Word { kind, pp, objc, kw }
}

static WORDS: LazyLock<FxHashMap<&str, Word>> = LazyLock::new(|| {
    FxHashMap::from_iter([
        (
            "CF_CLOSED_ENUM",
            word(None, Pp::None, ObjC::None, Kw::CfClosedEnum),
        ),
        ("CF_ENUM", word(None, Pp::None, ObjC::None, Kw::CfEnum)),
        (
            "CF_OPTIONS",
            word(None, Pp::None, ObjC::None, Kw::CfOptions),
        ),
        (
            "L__FUNCSIG__",
            word(
                Some((Kind::KwLFuncsig, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "L__FUNCTION__",
            word(
                Some((Kind::KwLFunction, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "NS_CLOSED_ENUM",
            word(None, Pp::None, ObjC::None, Kw::NsClosedEnum),
        ),
        ("NS_ENUM", word(None, Pp::None, ObjC::None, Kw::NsEnum)),
        (
            "NS_ERROR_ENUM",
            word(None, Pp::None, ObjC::None, Kw::NsErrorEnum),
        ),
        (
            "NS_OPTIONS",
            word(None, Pp::None, ObjC::None, Kw::NsOptions),
        ),
        ("Q_SIGNALS", word(None, Pp::None, ObjC::None, Kw::Qsignals)),
        ("Q_SLOTS", word(None, Pp::None, ObjC::None, Kw::Qslots)),
        (
            "_Alignas",
            word(
                Some((Kind::KwUAlignas, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "_Alignof",
            word(
                Some((Kind::KwUAlignof, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "_Atomic",
            word(Some((Kind::KwUAtomic, ALL)), Pp::None, ObjC::None, Kw::None),
        ),
        (
            "_BitInt",
            word(Some((Kind::KwUBitInt, ALL)), Pp::None, ObjC::None, Kw::None),
        ),
        (
            "_Bool",
            word(
                Some((Kind::KwUBool, NO_CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "_Complex",
            word(
                Some((Kind::KwUComplex, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "_Countof",
            word(
                Some((Kind::KwUCountof, NO_CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "_Decimal128",
            word(
                Some((Kind::KwUDecimal128, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "_Decimal32",
            word(
                Some((Kind::KwUDecimal32, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "_Decimal64",
            word(
                Some((Kind::KwUDecimal64, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "_ExtInt",
            word(Some((Kind::KwUExtInt, ALL)), Pp::None, ObjC::None, Kw::None),
        ),
        (
            "_Float16",
            word(
                Some((Kind::KwUFloat16, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "_Generic",
            word(
                Some((Kind::KwUGeneric, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "_Imaginary",
            word(
                Some((Kind::KwUImaginary, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "_Nonnull",
            word(
                Some((Kind::KwUNonnull, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "_Noreturn",
            word(
                Some((Kind::KwUNoreturn, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "_Null_unspecified",
            word(
                Some((Kind::KwUNullUnspecified, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "_Nullable",
            word(
                Some((Kind::KwUNullable, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "_Nullable_result",
            word(
                Some((Kind::KwUNullableResult, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "_Static_assert",
            word(
                Some((Kind::KwUStaticAssert, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "_Thread_local",
            word(
                Some((Kind::KwUThreadLocal, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__CLANG_FORMAT_INTERNAL_IDENT_AFTER_DEFINE__",
            word(None, Pp::None, ObjC::None, Kw::InternalIdentAfterDefine),
        ),
        (
            "__FUNCDNAME__",
            word(
                Some((Kind::KwUuFuncdname, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__FUNCSIG__",
            word(
                Some((Kind::KwUuFuncsig, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__FUNCTION__",
            word(
                Some((Kind::KwUuFunction, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__PRETTY_FUNCTION__",
            word(
                Some((Kind::KwUuPrettyFunction, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__add_lvalue_reference",
            word(
                Some((Kind::KwTransformTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__add_pointer",
            word(
                Some((Kind::KwTransformTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__add_rvalue_reference",
            word(
                Some((Kind::KwTransformTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__alignof",
            word(
                Some((Kind::KwUuAlignof, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__alignof__",
            word(
                Some((Kind::KwUuAlignof, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__arm_agnostic",
            word(
                Some((Kind::KwArmAttribute, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__arm_in",
            word(
                Some((Kind::KwArmAttribute, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__arm_inout",
            word(
                Some((Kind::KwArmAttribute, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__arm_locally_streaming",
            word(
                Some((Kind::KwArmAttribute, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__arm_new",
            word(
                Some((Kind::KwArmAttribute, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__arm_out",
            word(
                Some((Kind::KwArmAttribute, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__arm_preserves",
            word(
                Some((Kind::KwArmAttribute, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__arm_streaming",
            word(
                Some((Kind::KwArmAttribute, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__arm_streaming_compatible",
            word(
                Some((Kind::KwArmAttribute, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__array_extent",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__array_rank",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__asm",
            word(Some((Kind::KwAsm, ALL)), Pp::None, ObjC::None, Kw::None),
        ),
        (
            "__asm__",
            word(Some((Kind::KwAsm, ALL)), Pp::None, ObjC::None, Kw::None),
        ),
        (
            "__attribute",
            word(
                Some((Kind::KwUuAttribute, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__attribute__",
            word(
                Some((Kind::KwUuAttribute, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__auto_type",
            word(
                Some((Kind::KwUuAutoType, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__bf16",
            word(Some((Kind::KwUuBf16, ALL)), Pp::None, ObjC::None, Kw::None),
        ),
        (
            "__bridge",
            word(
                Some((Kind::KwUuBridge, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__bridge_retain",
            word(
                Some((Kind::KwUuBridgeRetain, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__bridge_retained",
            word(
                Some((Kind::KwUuBridgeRetained, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__bridge_transfer",
            word(
                Some((Kind::KwUuBridgeTransfer, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__builtin_COLUMN",
            word(
                Some((Kind::KwUuBuiltinColumn, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__builtin_FILE",
            word(
                Some((Kind::KwUuBuiltinFile, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__builtin_FILE_NAME",
            word(
                Some((Kind::KwUuBuiltinFileName, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__builtin_FUNCSIG",
            word(
                Some((Kind::KwUuBuiltinFuncsig, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__builtin_FUNCTION",
            word(
                Some((Kind::KwUuBuiltinFunction, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__builtin_LINE",
            word(
                Some((Kind::KwUuBuiltinLine, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__builtin_alignof",
            word(
                Some((Kind::KwUuAlignof, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__builtin_available",
            word(
                Some((Kind::KwUuBuiltinAvailable, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__builtin_bit_cast",
            word(
                Some((Kind::KwUuBuiltinBitCast, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__builtin_choose_expr",
            word(
                Some((Kind::KwUuBuiltinChooseExpr, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__builtin_convertvector",
            word(
                Some((Kind::KwUuBuiltinConvertvector, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__builtin_ge_synthesizes_from_spaceship",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__builtin_gt_synthesizes_from_spaceship",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__builtin_is_cpp_trivially_relocatable",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__builtin_is_implicit_lifetime",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__builtin_is_virtual_base_of",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__builtin_le_synthesizes_from_spaceship",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__builtin_lt_synthesizes_from_spaceship",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__builtin_offsetof",
            word(
                Some((Kind::KwUuBuiltinOffsetof, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__builtin_omp_required_simd_align",
            word(
                Some((Kind::KwUuBuiltinOmpRequiredSimdAlign, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__builtin_ptrauth_type_discriminator",
            word(
                Some((Kind::KwUuBuiltinPtrauthTypeDiscriminator, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__builtin_source_location",
            word(
                Some((Kind::KwUuBuiltinSourceLocation, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__builtin_structured_binding_size",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__builtin_types_compatible_p",
            word(
                Some((Kind::KwTypeTrait, NO_CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__builtin_va_arg",
            word(
                Some((Kind::KwUuBuiltinVaArg, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__builtin_vectorelements",
            word(
                Some((Kind::KwUuBuiltinVectorelements, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__can_pass_in_regs",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__cdecl",
            word(Some((Kind::KwUuCdecl, ALL)), Pp::None, ObjC::None, Kw::None),
        ),
        (
            "__char16_t",
            word(Some((Kind::KwChar16T, CXX)), Pp::None, ObjC::None, Kw::None),
        ),
        (
            "__char32_t",
            word(Some((Kind::KwChar32T, CXX)), Pp::None, ObjC::None, Kw::None),
        ),
        (
            "__complex",
            word(
                Some((Kind::KwUComplex, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__complex__",
            word(
                Some((Kind::KwUComplex, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__const",
            word(Some((Kind::KwConst, ALL)), Pp::None, ObjC::None, Kw::None),
        ),
        (
            "__const__",
            word(Some((Kind::KwConst, ALL)), Pp::None, ObjC::None, Kw::None),
        ),
        (
            "__contravariant",
            word(
                Some((Kind::KwUuContravariant, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__covariant",
            word(
                Some((Kind::KwUuCovariant, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__datasizeof",
            word(
                Some((Kind::KwUuDatasizeof, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__decay",
            word(
                Some((Kind::KwTransformTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__declspec",
            word(
                Some((Kind::KwUuDeclspec, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__decltype",
            word(
                Some((Kind::KwDecltype, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        ("__except", word(None, Pp::None, ObjC::None, Kw::UuExcept)),
        (
            "__extension__",
            word(
                Some((Kind::KwUuExtension, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__fastcall",
            word(
                Some((Kind::KwUuFastcall, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__finally",
            word(
                Some((Kind::KwUuFinally, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__float128",
            word(
                Some((Kind::KwUuFloat128, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__forceinline",
            word(
                Some((Kind::KwUuForceinline, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__fp16",
            word(Some((Kind::KwHalf, ALL)), Pp::None, ObjC::None, Kw::None),
        ),
        (
            "__func__",
            word(Some((Kind::KwUuFunc, ALL)), Pp::None, ObjC::None, Kw::None),
        ),
        (
            "__funcref",
            word(
                Some((Kind::KwUuFuncref, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__has_include",
            word(None, Pp::None, ObjC::None, Kw::UuHasInclude),
        ),
        (
            "__has_include_next",
            word(None, Pp::None, ObjC::None, Kw::UuHasIncludeNext),
        ),
        (
            "__has_nothrow_assign",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__has_nothrow_constructor",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__has_nothrow_copy",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__has_nothrow_move_assign",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__has_trivial_assign",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__has_trivial_constructor",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__has_trivial_copy",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__has_trivial_destructor",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__has_trivial_move_assign",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__has_trivial_move_constructor",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__has_unique_object_representations",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__has_virtual_destructor",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__ibm128",
            word(
                Some((Kind::KwUuIbm128, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__if_exists",
            word(
                Some((Kind::KwUuIfExists, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__if_not_exists",
            word(
                Some((Kind::KwUuIfNotExists, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__imag",
            word(Some((Kind::KwUuImag, ALL)), Pp::None, ObjC::None, Kw::None),
        ),
        (
            "__imag__",
            word(Some((Kind::KwUuImag, ALL)), Pp::None, ObjC::None, Kw::None),
        ),
        (
            "__include_macros",
            word(None, Pp::UuIncludeMacros, ObjC::None, Kw::None),
        ),
        (
            "__inline",
            word(Some((Kind::KwInline, ALL)), Pp::None, ObjC::None, Kw::None),
        ),
        (
            "__inline__",
            word(Some((Kind::KwInline, ALL)), Pp::None, ObjC::None, Kw::None),
        ),
        (
            "__int128",
            word(
                Some((Kind::KwUuInt128, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__int16",
            word(Some((Kind::KwShort, ALL)), Pp::None, ObjC::None, Kw::None),
        ),
        (
            "__int32",
            word(Some((Kind::KwInt, ALL)), Pp::None, ObjC::None, Kw::None),
        ),
        (
            "__int64",
            word(Some((Kind::KwUuInt64, ALL)), Pp::None, ObjC::None, Kw::None),
        ),
        (
            "__int8",
            word(Some((Kind::KwChar, ALL)), Pp::None, ObjC::None, Kw::None),
        ),
        (
            "__interface",
            word(
                Some((Kind::KwUuInterface, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__is_abstract",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__is_aggregate",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__is_arithmetic",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__is_array",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__is_assignable",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__is_base_of",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__is_bitwise_cloneable",
            word(
                Some((Kind::KwTypeTrait, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__is_bounded_array",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__is_class",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__is_complete_type",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__is_compound",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__is_const",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__is_constructible",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__is_convertible",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__is_convertible_to",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__is_destructible",
            word(
                Some((Kind::KwTypeTrait, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__is_empty",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__is_enum",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__is_final",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__is_floating_point",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__is_function",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__is_fundamental",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__is_integral",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__is_interface_class",
            word(
                Some((Kind::KwTypeTrait, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__is_layout_compatible",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__is_literal",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__is_literal_type",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__is_lvalue_expr",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__is_lvalue_reference",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__is_member_function_pointer",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__is_member_object_pointer",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__is_member_pointer",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__is_nothrow_assignable",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__is_nothrow_constructible",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__is_nothrow_convertible",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__is_nothrow_destructible",
            word(
                Some((Kind::KwTypeTrait, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__is_object",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__is_pod",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__is_pointer",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__is_pointer_interconvertible_base_of",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__is_polymorphic",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__is_reference",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__is_rvalue_expr",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__is_rvalue_reference",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__is_same",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__is_same_as",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__is_scalar",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__is_scoped_enum",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__is_sealed",
            word(
                Some((Kind::KwTypeTrait, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__is_signed",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__is_standard_layout",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__is_trivial",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__is_trivially_assignable",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__is_trivially_constructible",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__is_trivially_copyable",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__is_trivially_destructible",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__is_trivially_equality_comparable",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__is_trivially_relocatable",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__is_unbounded_array",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__is_union",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__is_unsigned",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__is_void",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__is_volatile",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__kindof",
            word(
                Some((Kind::KwUuKindof, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__label__",
            word(Some((Kind::KwUuLabel, ALL)), Pp::None, ObjC::None, Kw::None),
        ),
        (
            "__leave",
            word(Some((Kind::KwUuLeave, ALL)), Pp::None, ObjC::None, Kw::None),
        ),
        (
            "__make_signed",
            word(
                Some((Kind::KwTransformTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__make_unsigned",
            word(
                Some((Kind::KwTransformTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__module_private__",
            word(
                Some((Kind::KwUuModulePrivate, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__multiple_inheritance",
            word(
                Some((Kind::KwUuMultipleInheritance, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__null",
            word(Some((Kind::KwUuNull, CXX)), Pp::None, ObjC::None, Kw::None),
        ),
        (
            "__nullptr",
            word(Some((Kind::KwNullptr, ALL)), Pp::None, ObjC::None, Kw::None),
        ),
        (
            "__ob_trap",
            word(
                Some((Kind::KwUuObTrap, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__ob_wrap",
            word(
                Some((Kind::KwUuObWrap, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__objc_no",
            word(
                Some((Kind::KwUuObjcNo, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__objc_yes",
            word(
                Some((Kind::KwUuObjcYes, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__pascal",
            word(
                Some((Kind::KwUuPascal, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__preprocessed_import",
            word(None, Pp::UuPreprocessedImport, ObjC::None, Kw::None),
        ),
        (
            "__preprocessed_module",
            word(None, Pp::UuPreprocessedModule, ObjC::None, Kw::None),
        ),
        (
            "__private_extern__",
            word(
                Some((Kind::KwUuPrivateExtern, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__private_macro",
            word(None, Pp::UuPrivateMacro, ObjC::None, Kw::None),
        ),
        (
            "__ptr32",
            word(Some((Kind::KwUuPtr32, ALL)), Pp::None, ObjC::None, Kw::None),
        ),
        (
            "__ptr64",
            word(Some((Kind::KwUuPtr64, ALL)), Pp::None, ObjC::None, Kw::None),
        ),
        (
            "__ptrauth",
            word(
                Some((Kind::KwUuPtrauth, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__public_macro",
            word(None, Pp::UuPublicMacro, ObjC::None, Kw::None),
        ),
        (
            "__real",
            word(Some((Kind::KwUuReal, ALL)), Pp::None, ObjC::None, Kw::None),
        ),
        (
            "__real__",
            word(Some((Kind::KwUuReal, ALL)), Pp::None, ObjC::None, Kw::None),
        ),
        (
            "__reference_binds_to_temporary",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__reference_constructs_from_temporary",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__reference_converts_from_temporary",
            word(
                Some((Kind::KwTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__regcall",
            word(
                Some((Kind::KwUuRegcall, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__remove_all_extents",
            word(
                Some((Kind::KwTransformTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__remove_const",
            word(
                Some((Kind::KwTransformTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__remove_cv",
            word(
                Some((Kind::KwTransformTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__remove_cvref",
            word(
                Some((Kind::KwTransformTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__remove_extent",
            word(
                Some((Kind::KwTransformTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__remove_pointer",
            word(
                Some((Kind::KwTransformTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__remove_reference_t",
            word(
                Some((Kind::KwTransformTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__remove_restrict",
            word(
                Some((Kind::KwTransformTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__remove_volatile",
            word(
                Some((Kind::KwTransformTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__restrict",
            word(
                Some((Kind::KwRestrict, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__restrict__",
            word(
                Some((Kind::KwRestrict, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__signed",
            word(Some((Kind::KwSigned, ALL)), Pp::None, ObjC::None, Kw::None),
        ),
        (
            "__signed__",
            word(Some((Kind::KwSigned, ALL)), Pp::None, ObjC::None, Kw::None),
        ),
        (
            "__single_inheritance",
            word(
                Some((Kind::KwUuSingleInheritance, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__sptr",
            word(Some((Kind::KwUuSptr, ALL)), Pp::None, ObjC::None, Kw::None),
        ),
        (
            "__stdcall",
            word(
                Some((Kind::KwUuStdcall, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__super",
            word(Some((Kind::KwUuSuper, ALL)), Pp::None, ObjC::None, Kw::None),
        ),
        (
            "__thiscall",
            word(
                Some((Kind::KwUuThiscall, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__thread",
            word(
                Some((Kind::KwUuThread, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__try",
            word(Some((Kind::KwUuTry, ALL)), Pp::None, ObjC::None, Kw::None),
        ),
        (
            "__typeof",
            word(Some((Kind::KwTypeof, ALL)), Pp::None, ObjC::None, Kw::None),
        ),
        (
            "__typeof__",
            word(Some((Kind::KwTypeof, ALL)), Pp::None, ObjC::None, Kw::None),
        ),
        (
            "__typeof_unqual",
            word(
                Some((Kind::KwTypeofUnqual, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__typeof_unqual__",
            word(
                Some((Kind::KwTypeofUnqual, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__unaligned",
            word(
                Some((Kind::KwUuUnaligned, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__underlying_type",
            word(
                Some((Kind::KwTransformTypeTrait, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__uptr",
            word(Some((Kind::KwUuUptr, ALL)), Pp::None, ObjC::None, Kw::None),
        ),
        (
            "__uuidof",
            word(
                Some((Kind::KwUuUuidof, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__vectorcall",
            word(
                Some((Kind::KwUuVectorcall, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__virtual_inheritance",
            word(
                Some((Kind::KwUuVirtualInheritance, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__volatile",
            word(
                Some((Kind::KwVolatile, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__volatile__",
            word(
                Some((Kind::KwVolatile, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "__w64",
            word(Some((Kind::KwUuW64, ALL)), Pp::None, ObjC::None, Kw::None),
        ),
        (
            "__wchar_t",
            word(Some((Kind::KwWcharT, ALL)), Pp::None, ObjC::None, Kw::None),
        ),
        (
            "_alignof",
            word(
                Some((Kind::KwUuAlignof, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "_asm",
            word(Some((Kind::KwAsm, ALL)), Pp::None, ObjC::None, Kw::None),
        ),
        (
            "_cdecl",
            word(Some((Kind::KwUuCdecl, ALL)), Pp::None, ObjC::None, Kw::None),
        ),
        (
            "_declspec",
            word(
                Some((Kind::KwUuDeclspec, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "_fastcall",
            word(
                Some((Kind::KwUuFastcall, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "_inline",
            word(Some((Kind::KwInline, ALL)), Pp::None, ObjC::None, Kw::None),
        ),
        (
            "_int16",
            word(Some((Kind::KwShort, ALL)), Pp::None, ObjC::None, Kw::None),
        ),
        (
            "_int32",
            word(Some((Kind::KwInt, ALL)), Pp::None, ObjC::None, Kw::None),
        ),
        (
            "_int64",
            word(Some((Kind::KwUuInt64, ALL)), Pp::None, ObjC::None, Kw::None),
        ),
        (
            "_int8",
            word(Some((Kind::KwChar, ALL)), Pp::None, ObjC::None, Kw::None),
        ),
        (
            "_stdcall",
            word(
                Some((Kind::KwUuStdcall, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "_thiscall",
            word(
                Some((Kind::KwUuThiscall, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "_uuidof",
            word(
                Some((Kind::KwUuUuidof, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "_vectorcall",
            word(
                Some((Kind::KwUuVectorcall, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        ("abstract", word(None, Pp::None, ObjC::None, Kw::Abstract)),
        (
            "alignas",
            word(
                Some((Kind::KwAlignas, C23 | CXX11)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "alignof",
            word(
                Some((Kind::KwAlignof, C23 | CXX11)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "and",
            word(
                Some((Kind::Ampamp, OPERATOR_NAMES)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "and_eq",
            word(
                Some((Kind::Ampequal, OPERATOR_NAMES)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        ("as", word(None, Pp::None, ObjC::None, Kw::As)),
        (
            "asm",
            word(Some((Kind::KwAsm, ALL)), Pp::None, ObjC::None, Kw::None),
        ),
        ("assert", word(None, Pp::Assert, ObjC::None, Kw::Assert)),
        ("async", word(None, Pp::None, ObjC::None, Kw::Async)),
        (
            "auto",
            word(Some((Kind::KwAuto, ALL)), Pp::None, ObjC::None, Kw::None),
        ),
        (
            "autoreleasepool",
            word(None, Pp::None, ObjC::Autoreleasepool, Kw::None),
        ),
        ("available", word(None, Pp::None, ObjC::Available, Kw::None)),
        ("await", word(None, Pp::None, ObjC::None, Kw::Await)),
        ("base", word(None, Pp::None, ObjC::None, Kw::Base)),
        (
            "bitand",
            word(
                Some((Kind::Amp, OPERATOR_NAMES)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "bitor",
            word(
                Some((Kind::Pipe, OPERATOR_NAMES)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "bool",
            word(Some((Kind::KwBool, ALL)), Pp::None, ObjC::None, Kw::None),
        ),
        (
            "break",
            word(Some((Kind::KwBreak, ALL)), Pp::None, ObjC::None, Kw::None),
        ),
        ("byte", word(None, Pp::None, ObjC::None, Kw::Byte)),
        (
            "case",
            word(Some((Kind::KwCase, ALL)), Pp::None, ObjC::None, Kw::None),
        ),
        (
            "catch",
            word(Some((Kind::KwCatch, CXX)), Pp::None, ObjC::Catch, Kw::None),
        ),
        (
            "char",
            word(Some((Kind::KwChar, ALL)), Pp::None, ObjC::None, Kw::None),
        ),
        (
            "char16_t",
            word(
                Some((Kind::KwChar16T, CXX11)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "char32_t",
            word(
                Some((Kind::KwChar32T, CXX11)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "char8_t",
            word(
                Some((Kind::KwChar8T, CHAR8)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        ("checked", word(None, Pp::None, ObjC::None, Kw::Checked)),
        (
            "class",
            word(Some((Kind::KwClass, CXX)), Pp::None, ObjC::Class, Kw::None),
        ),
        (
            "co_await",
            word(
                Some((Kind::KwCoAwait, CXX20)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "co_return",
            word(
                Some((Kind::KwCoReturn, CXX20)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "co_yield",
            word(
                Some((Kind::KwCoYield, CXX20)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "compatibility_alias",
            word(None, Pp::None, ObjC::CompatibilityAlias, Kw::None),
        ),
        (
            "compl",
            word(
                Some((Kind::Tilde, OPERATOR_NAMES)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "concept",
            word(
                Some((Kind::KwConcept, CXX20)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "const",
            word(Some((Kind::KwConst, ALL)), Pp::None, ObjC::None, Kw::None),
        ),
        (
            "const_cast",
            word(
                Some((Kind::KwConstCast, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "consteval",
            word(
                Some((Kind::KwConsteval, CXX20)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "constexpr",
            word(
                Some((Kind::KwConstexpr, C23 | CXX11)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "constinit",
            word(
                Some((Kind::KwConstinit, CXX20)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "continue",
            word(
                Some((Kind::KwContinue, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        ("decimal", word(None, Pp::None, ObjC::None, Kw::Decimal)),
        ("declare", word(None, Pp::None, ObjC::None, Kw::Declare)),
        (
            "decltype",
            word(
                Some((Kind::KwDecltype, CXX11)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "default",
            word(Some((Kind::KwDefault, ALL)), Pp::None, ObjC::None, Kw::None),
        ),
        ("define", word(None, Pp::Define, ObjC::None, Kw::None)),
        ("defined", word(None, Pp::Defined, ObjC::None, Kw::None)),
        ("defs", word(None, Pp::None, ObjC::Defs, Kw::None)),
        ("delegate", word(None, Pp::None, ObjC::None, Kw::Delegate)),
        (
            "delete",
            word(Some((Kind::KwDelete, CXX)), Pp::None, ObjC::None, Kw::None),
        ),
        (
            "do",
            word(Some((Kind::KwDo, ALL)), Pp::None, ObjC::None, Kw::None),
        ),
        ("dollar", word(None, Pp::None, ObjC::None, Kw::Dollar)),
        (
            "double",
            word(Some((Kind::KwDouble, ALL)), Pp::None, ObjC::None, Kw::None),
        ),
        ("dynamic", word(None, Pp::None, ObjC::Dynamic, Kw::None)),
        (
            "dynamic_cast",
            word(
                Some((Kind::KwDynamicCast, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        ("elif", word(None, Pp::Elif, ObjC::None, Kw::None)),
        ("elifdef", word(None, Pp::Elifdef, ObjC::None, Kw::None)),
        ("elifndef", word(None, Pp::Elifndef, ObjC::None, Kw::None)),
        (
            "else",
            word(Some((Kind::KwElse, ALL)), Pp::Else, ObjC::None, Kw::None),
        ),
        ("embed", word(None, Pp::Embed, ObjC::None, Kw::None)),
        ("encode", word(None, Pp::None, ObjC::Encode, Kw::None)),
        ("end", word(None, Pp::None, ObjC::End, Kw::None)),
        ("endif", word(None, Pp::Endif, ObjC::None, Kw::None)),
        (
            "enum",
            word(Some((Kind::KwEnum, ALL)), Pp::None, ObjC::None, Kw::None),
        ),
        ("error", word(None, Pp::Error, ObjC::None, Kw::None)),
        ("event", word(None, Pp::None, ObjC::None, Kw::Event)),
        (
            "explicit",
            word(
                Some((Kind::KwExplicit, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "export",
            word(Some((Kind::KwExport, CXX)), Pp::None, ObjC::None, Kw::None),
        ),
        ("extend", word(None, Pp::None, ObjC::None, Kw::Extend)),
        ("extends", word(None, Pp::None, ObjC::None, Kw::Extends)),
        (
            "extern",
            word(Some((Kind::KwExtern, ALL)), Pp::None, ObjC::None, Kw::None),
        ),
        (
            "false",
            word(Some((Kind::KwFalse, ALL)), Pp::None, ObjC::None, Kw::None),
        ),
        ("final", word(None, Pp::None, ObjC::None, Kw::Final)),
        ("finally", word(None, Pp::None, ObjC::Finally, Kw::Finally)),
        ("fixed", word(None, Pp::None, ObjC::None, Kw::Fixed)),
        (
            "float",
            word(Some((Kind::KwFloat, ALL)), Pp::None, ObjC::None, Kw::None),
        ),
        (
            "for",
            word(Some((Kind::KwFor, ALL)), Pp::None, ObjC::None, Kw::None),
        ),
        ("foreach", word(None, Pp::None, ObjC::None, Kw::Foreach)),
        (
            "friend",
            word(Some((Kind::KwFriend, CXX)), Pp::None, ObjC::None, Kw::None),
        ),
        ("from", word(None, Pp::None, ObjC::None, Kw::From)),
        ("function", word(None, Pp::None, ObjC::None, Kw::Function)),
        ("get", word(None, Pp::None, ObjC::None, Kw::Get)),
        (
            "goto",
            word(Some((Kind::KwGoto, ALL)), Pp::None, ObjC::None, Kw::None),
        ),
        ("ident", word(None, Pp::Ident, ObjC::None, Kw::None)),
        (
            "if",
            word(Some((Kind::KwIf, ALL)), Pp::If, ObjC::None, Kw::None),
        ),
        ("ifdef", word(None, Pp::Ifdef, ObjC::None, Kw::None)),
        ("ifndef", word(None, Pp::Ifndef, ObjC::None, Kw::None)),
        (
            "implementation",
            word(None, Pp::None, ObjC::Implementation, Kw::None),
        ),
        (
            "implements",
            word(None, Pp::None, ObjC::None, Kw::Implements),
        ),
        ("implicit", word(None, Pp::None, ObjC::None, Kw::Implicit)),
        ("import", word(None, Pp::Import, ObjC::Import, Kw::Import)),
        ("in", word(None, Pp::None, ObjC::None, Kw::In)),
        ("include", word(None, Pp::Include, ObjC::None, Kw::Include)),
        (
            "include_next",
            word(None, Pp::IncludeNext, ObjC::None, Kw::None),
        ),
        ("infer", word(None, Pp::None, ObjC::None, Kw::Infer)),
        ("init", word(None, Pp::None, ObjC::None, Kw::Init)),
        (
            "inline",
            word(Some((Kind::KwInline, ALL)), Pp::None, ObjC::None, Kw::None),
        ),
        (
            "instanceof",
            word(None, Pp::None, ObjC::None, Kw::Instanceof),
        ),
        (
            "int",
            word(Some((Kind::KwInt, ALL)), Pp::None, ObjC::None, Kw::None),
        ),
        (
            "interface",
            word(None, Pp::None, ObjC::Interface, Kw::Interface),
        ),
        ("internal", word(None, Pp::None, ObjC::None, Kw::Internal)),
        ("is", word(None, Pp::None, ObjC::None, Kw::Is)),
        ("let", word(None, Pp::None, ObjC::None, Kw::Let)),
        ("line", word(None, Pp::Line, ObjC::None, Kw::None)),
        ("lock", word(None, Pp::None, ObjC::None, Kw::Lock)),
        (
            "long",
            word(Some((Kind::KwLong, ALL)), Pp::None, ObjC::None, Kw::None),
        ),
        ("mark", word(None, Pp::None, ObjC::None, Kw::Mark)),
        ("module", word(None, Pp::Module, ObjC::None, Kw::Module)),
        (
            "mutable",
            word(Some((Kind::KwMutable, CXX)), Pp::None, ObjC::None, Kw::None),
        ),
        (
            "namespace",
            word(
                Some((Kind::KwNamespace, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        ("native", word(None, Pp::None, ObjC::None, Kw::Native)),
        (
            "new",
            word(Some((Kind::KwNew, CXX)), Pp::None, ObjC::None, Kw::None),
        ),
        (
            "noexcept",
            word(
                Some((Kind::KwNoexcept, CXX11)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "not",
            word(
                Some((Kind::Exclaim, OPERATOR_NAMES)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "not_eq",
            word(
                Some((Kind::Exclaimequal, OPERATOR_NAMES)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        ("null", word(None, Pp::None, ObjC::None, Kw::Null)),
        (
            "nullptr",
            word(
                Some((Kind::KwNullptr, C23 | CXX11)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        ("object", word(None, Pp::None, ObjC::None, Kw::Object)),
        ("of", word(None, Pp::None, ObjC::None, Kw::Of)),
        (
            "operator",
            word(
                Some((Kind::KwOperator, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        ("option", word(None, Pp::None, ObjC::None, Kw::Option)),
        (
            "optional",
            word(None, Pp::None, ObjC::Optional, Kw::Optional),
        ),
        (
            "or",
            word(
                Some((Kind::Pipepipe, OPERATOR_NAMES)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "or_eq",
            word(
                Some((Kind::Pipeequal, OPERATOR_NAMES)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        ("out", word(None, Pp::None, ObjC::None, Kw::Out)),
        ("override", word(None, Pp::None, ObjC::None, Kw::Override)),
        ("package", word(None, Pp::None, ObjC::Package, Kw::Package)),
        ("params", word(None, Pp::None, ObjC::None, Kw::Params)),
        ("pragma", word(None, Pp::Pragma, ObjC::None, Kw::None)),
        (
            "private",
            word(
                Some((Kind::KwPrivate, CXX)),
                Pp::None,
                ObjC::Private,
                Kw::None,
            ),
        ),
        ("property", word(None, Pp::None, ObjC::Property, Kw::None)),
        (
            "protected",
            word(
                Some((Kind::KwProtected, CXX)),
                Pp::None,
                ObjC::Protected,
                Kw::None,
            ),
        ),
        ("protocol", word(None, Pp::None, ObjC::Protocol, Kw::None)),
        (
            "public",
            word(
                Some((Kind::KwPublic, CXX)),
                Pp::None,
                ObjC::Public,
                Kw::None,
            ),
        ),
        ("readonly", word(None, Pp::None, ObjC::None, Kw::Readonly)),
        ("record", word(None, Pp::None, ObjC::None, Kw::Record)),
        ("ref", word(None, Pp::None, ObjC::None, Kw::Ref)),
        ("region", word(None, Pp::None, ObjC::None, Kw::Region)),
        (
            "register",
            word(
                Some((Kind::KwRegister, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "reinterpret_cast",
            word(
                Some((Kind::KwReinterpretCast, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        ("repeated", word(None, Pp::None, ObjC::None, Kw::Repeated)),
        (
            "required",
            word(None, Pp::None, ObjC::Required, Kw::Required),
        ),
        (
            "requires",
            word(
                Some((Kind::KwRequires, CXX20)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "restrict",
            word(
                Some((Kind::KwRestrict, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "return",
            word(Some((Kind::KwReturn, ALL)), Pp::None, ObjC::None, Kw::None),
        ),
        ("returns", word(None, Pp::None, ObjC::None, Kw::Returns)),
        ("sbyte", word(None, Pp::None, ObjC::None, Kw::Sbyte)),
        ("sccs", word(None, Pp::Sccs, ObjC::None, Kw::None)),
        ("sealed", word(None, Pp::None, ObjC::None, Kw::Sealed)),
        ("selector", word(None, Pp::None, ObjC::Selector, Kw::None)),
        ("set", word(None, Pp::None, ObjC::None, Kw::Set)),
        (
            "short",
            word(Some((Kind::KwShort, ALL)), Pp::None, ObjC::None, Kw::None),
        ),
        ("signals", word(None, Pp::None, ObjC::None, Kw::Signals)),
        (
            "signed",
            word(Some((Kind::KwSigned, ALL)), Pp::None, ObjC::None, Kw::None),
        ),
        (
            "sizeof",
            word(Some((Kind::KwSizeof, ALL)), Pp::None, ObjC::None, Kw::None),
        ),
        ("slots", word(None, Pp::None, ObjC::None, Kw::Slots)),
        (
            "stackalloc",
            word(None, Pp::None, ObjC::None, Kw::Stackalloc),
        ),
        (
            "static",
            word(Some((Kind::KwStatic, ALL)), Pp::None, ObjC::None, Kw::None),
        ),
        (
            "static_assert",
            word(
                Some((Kind::KwStaticAssert, C23 | CXX11)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "static_cast",
            word(
                Some((Kind::KwStaticCast, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        ("string", word(None, Pp::None, ObjC::None, Kw::String)),
        (
            "struct",
            word(Some((Kind::KwStruct, ALL)), Pp::None, ObjC::None, Kw::None),
        ),
        (
            "switch",
            word(Some((Kind::KwSwitch, ALL)), Pp::None, ObjC::None, Kw::None),
        ),
        (
            "synchronized",
            word(None, Pp::None, ObjC::Synchronized, Kw::Synchronized),
        ),
        (
            "synthesize",
            word(None, Pp::None, ObjC::Synthesize, Kw::None),
        ),
        (
            "template",
            word(
                Some((Kind::KwTemplate, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "this",
            word(Some((Kind::KwThis, CXX)), Pp::None, ObjC::None, Kw::None),
        ),
        (
            "thread_local",
            word(
                Some((Kind::KwThreadLocal, C23 | CXX11)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "throw",
            word(Some((Kind::KwThrow, CXX)), Pp::None, ObjC::Throw, Kw::None),
        ),
        ("throws", word(None, Pp::None, ObjC::None, Kw::Throws)),
        (
            "true",
            word(Some((Kind::KwTrue, ALL)), Pp::None, ObjC::None, Kw::None),
        ),
        (
            "try",
            word(Some((Kind::KwTry, CXX)), Pp::None, ObjC::Try, Kw::None),
        ),
        ("type", word(None, Pp::None, ObjC::None, Kw::Type)),
        (
            "typedef",
            word(Some((Kind::KwTypedef, ALL)), Pp::None, ObjC::None, Kw::None),
        ),
        (
            "typeid",
            word(Some((Kind::KwTypeid, CXX)), Pp::None, ObjC::None, Kw::None),
        ),
        (
            "typename",
            word(
                Some((Kind::KwTypename, CXX)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "typeof",
            word(
                Some((Kind::KwTypeof, ALL)),
                Pp::None,
                ObjC::None,
                Kw::Typeof,
            ),
        ),
        (
            "typeof_unqual",
            word(
                Some((Kind::KwTypeofUnqual, C23)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        ("uint", word(None, Pp::None, ObjC::None, Kw::Uint)),
        ("ulong", word(None, Pp::None, ObjC::None, Kw::Ulong)),
        ("unassert", word(None, Pp::Unassert, ObjC::None, Kw::None)),
        ("unchecked", word(None, Pp::None, ObjC::None, Kw::Unchecked)),
        ("undef", word(None, Pp::Undef, ObjC::None, Kw::None)),
        (
            "union",
            word(Some((Kind::KwUnion, ALL)), Pp::None, ObjC::None, Kw::None),
        ),
        ("unsafe", word(None, Pp::None, ObjC::None, Kw::Unsafe)),
        (
            "unsigned",
            word(
                Some((Kind::KwUnsigned, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        ("ushort", word(None, Pp::None, ObjC::None, Kw::Ushort)),
        (
            "using",
            word(Some((Kind::KwUsing, CXX)), Pp::None, ObjC::None, Kw::None),
        ),
        ("var", word(None, Pp::None, ObjC::None, Kw::Var)),
        (
            "virtual",
            word(Some((Kind::KwVirtual, CXX)), Pp::None, ObjC::None, Kw::None),
        ),
        (
            "void",
            word(Some((Kind::KwVoid, ALL)), Pp::None, ObjC::None, Kw::None),
        ),
        (
            "volatile",
            word(
                Some((Kind::KwVolatile, ALL)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        ("warning", word(None, Pp::Warning, ObjC::None, Kw::None)),
        ("when", word(None, Pp::None, ObjC::None, Kw::When)),
        ("where", word(None, Pp::None, ObjC::None, Kw::Where)),
        (
            "while",
            word(Some((Kind::KwWhile, ALL)), Pp::None, ObjC::None, Kw::None),
        ),
        (
            "xor",
            word(
                Some((Kind::Caret, OPERATOR_NAMES)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        (
            "xor_eq",
            word(
                Some((Kind::Caretequal, OPERATOR_NAMES)),
                Pp::None,
                ObjC::None,
                Kw::None,
            ),
        ),
        ("yield", word(None, Pp::None, ObjC::None, Kw::Yield)),
    ])
});
#[derive(Debug, Clone, Copy, Default)]
pub struct WordInfo {
    pub kind: Kind,
    pub pp: Pp,
    pub objc: ObjC,
    pub kw: Kw,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LangOpts {
    pub cplusplus: bool,
    pub cplusplus11: bool,
    pub cplusplus14: bool,
    pub cplusplus17: bool,
    pub cplusplus20: bool,
    pub cplusplus23: bool,
    pub cplusplus26: bool,
    pub cxx_operator_names: bool,
    pub c11: bool,
    pub c23: bool,
    pub char8: bool,
    pub allow_literal_digit_separator: bool,
    pub reads_new_literals: bool,
    pub digraphs: bool,
}

impl LangOpts {
    #[must_use]
    pub fn new(style: &FormatStyle) -> Self {
        let standard = match style.standard {
            LanguageStandard::Auto | LanguageStandard::Latest => LanguageStandard::Cpp20,
            other => other,
        };
        let mut opts = Self::default();
        match style.language {
            LanguageKind::C => {
                opts.c11 = true;
                opts.c23 = true;
            }
            LanguageKind::Cpp | LanguageKind::ObjC => {
                opts.cxx_operator_names = true;
                opts.cplusplus = true;
                opts.cplusplus11 = standard >= LanguageStandard::Cpp11;
                opts.cplusplus14 = standard >= LanguageStandard::Cpp14;
                opts.cplusplus17 = standard >= LanguageStandard::Cpp17;
                opts.cplusplus20 = standard >= LanguageStandard::Cpp20;
                opts.cplusplus23 = standard >= LanguageStandard::Cpp23;
                opts.cplusplus26 = standard >= LanguageStandard::Cpp26;
            }
            _ => opts.cplusplus = true,
        }
        opts.char8 = standard >= LanguageStandard::Cpp20;
        opts.allow_literal_digit_separator = opts.cplusplus14 || opts.c23;
        opts.reads_new_literals = opts.cplusplus || opts.c11;
        opts.digraphs = standard >= LanguageStandard::Cpp11;
        opts
    }

    const fn keyword_flags(&self) -> u8 {
        let mut flags = ALL;
        if self.cplusplus {
            flags |= CXX;
        } else {
            flags |= NO_CXX;
        }
        if self.cplusplus11 {
            flags |= CXX11;
        }
        if self.cplusplus20 {
            flags |= CXX20;
        }
        if self.c23 {
            flags |= C23;
        }
        if self.char8 {
            flags |= CHAR8;
        }
        if self.cxx_operator_names {
            flags |= OPERATOR_NAMES;
        }
        flags
    }

    #[must_use]
    pub fn word(&self, text: &str) -> WordInfo {
        let Some(word) = WORDS.get(text) else {
            return WordInfo {
                kind: Kind::Identifier,
                ..WordInfo::default()
            };
        };
        WordInfo {
            kind: match word.kind {
                Some((kind, flags)) if flags & self.keyword_flags() != 0 => kind,
                _ => Kind::Identifier,
            },
            pp: word.pp,
            objc: word.objc,
            kw: word.kw,
        }
    }
}

impl Kind {
    #[must_use]
    pub const fn is_string_literal(self) -> bool {
        matches!(
            self,
            Self::StringLiteral
                | Self::WideStringLiteral
                | Self::Utf8StringLiteral
                | Self::Utf16StringLiteral
                | Self::Utf32StringLiteral
        )
    }

    #[must_use]
    pub const fn is_literal(self) -> bool {
        self.is_string_literal()
            || matches!(
                self,
                Self::NumericConstant
                    | Self::BinaryData
                    | Self::CharConstant
                    | Self::WideCharConstant
                    | Self::Utf8CharConstant
                    | Self::Utf16CharConstant
                    | Self::Utf32CharConstant
                    | Self::HeaderName
            )
    }

    #[must_use]
    pub const fn is_any_identifier(self) -> bool {
        matches!(self, Self::Identifier | Self::RawIdentifier)
    }

    #[must_use]
    pub const fn is_simple_type_specifier(self, lang: &LangOpts) -> bool {
        match self {
            Self::KwShort
            | Self::KwLong
            | Self::KwUuInt64
            | Self::KwUuInt128
            | Self::KwSigned
            | Self::KwUnsigned
            | Self::KwVoid
            | Self::KwChar
            | Self::KwInt
            | Self::KwFloat
            | Self::KwDouble
            | Self::KwUuBf16
            | Self::KwUFloat16
            | Self::KwUuFloat128
            | Self::KwUuIbm128
            | Self::KwBool
            | Self::KwUBool
            | Self::KwTransformTypeTrait
            | Self::KwUuAutoType
            | Self::KwTypeof
            | Self::KwChar8T => true,
            Self::KwDecltype | Self::KwChar16T | Self::KwChar32T => lang.cplusplus11,
            _ => false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum Prec {
    #[default]
    Unknown = 0,
    Comma = 1,
    Assignment = 2,
    Conditional = 3,
    LogicalOr = 4,
    LogicalAnd = 5,
    InclusiveOr = 6,
    ExclusiveOr = 7,
    And = 8,
    Equality = 9,
    Relational = 10,
    Spaceship = 11,
    Shift = 12,
    Additive = 13,
    Multiplicative = 14,
    PointerToMember = 15,
}

impl Prec {
    #[must_use]
    pub const fn from_level(level: i32) -> Self {
        match level {
            1 => Self::Comma,
            2 => Self::Assignment,
            3 => Self::Conditional,
            4 => Self::LogicalOr,
            5 => Self::LogicalAnd,
            6 => Self::InclusiveOr,
            7 => Self::ExclusiveOr,
            8 => Self::And,
            9 => Self::Equality,
            10 => Self::Relational,
            11 => Self::Spaceship,
            12 => Self::Shift,
            13 => Self::Additive,
            14 => Self::Multiplicative,
            15 => Self::PointerToMember,
            _ => Self::Unknown,
        }
    }
}

#[must_use]
pub const fn bin_op_precedence(kind: Kind) -> Prec {
    match kind {
        Kind::Greater | Kind::Lessequal | Kind::Less | Kind::Greaterequal => Prec::Relational,
        Kind::Greatergreater | Kind::Lessless => Prec::Shift,
        Kind::Comma => Prec::Comma,
        Kind::Equal
        | Kind::Starequal
        | Kind::Slashequal
        | Kind::Percentequal
        | Kind::Plusequal
        | Kind::Minusequal
        | Kind::Lesslessequal
        | Kind::Greatergreaterequal
        | Kind::Ampequal
        | Kind::Caretequal
        | Kind::Pipeequal => Prec::Assignment,
        Kind::Question => Prec::Conditional,
        Kind::Pipepipe => Prec::LogicalOr,
        Kind::Ampamp => Prec::LogicalAnd,
        Kind::Pipe => Prec::InclusiveOr,
        Kind::Caretcaret | Kind::Caret => Prec::ExclusiveOr,
        Kind::Amp => Prec::And,
        Kind::Exclaimequal | Kind::Equalequal => Prec::Equality,
        Kind::Spaceship => Prec::Spaceship,
        Kind::Plus | Kind::Minus => Prec::Additive,
        Kind::Percent | Kind::Slash | Kind::Star => Prec::Multiplicative,
        Kind::Periodstar | Kind::Arrowstar => Prec::PointerToMember,
        _ => Prec::Unknown,
    }
}
