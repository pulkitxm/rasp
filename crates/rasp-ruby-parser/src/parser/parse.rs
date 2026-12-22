/* A Bison parser, made by GNU Bison 3.8.2.  */

/* Skeleton implementation for Bison LALR(1) parsers in Rust

Copyright (C) 2007-2015, 2018-2020 Free Software Foundation, Inc.

This program is free software: you can redistribute it and/or modify
it under the terms of the GNU General Public License as published by
the Free Software Foundation, either version 3 of the License, or
(at your option) any later version.

This program is distributed in the hope that it will be useful,
but WITHOUT ANY WARRANTY; without even the implied warranty of
MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
GNU General Public License for more details.

You should have received a copy of the GNU General Public License
along with this program.  If not, see <https://www.gnu.org/licenses/>.  */

/* As a special exception, you may create a larger work that contains
part or all of the Bison parser skeleton and distribute that work
under terms of your choice, so long as that work isn't itself a
parser generator using the skeleton or a modified version thereof
as a parser skeleton.  Alternatively, if you modify or redistribute
the parser skeleton itself, you may (at your option) remove this
special exception, which will cause the skeleton and the resulting
Bison output files to be licensed under the GNU General Public
License without this special exception.

This special exception was added by the Free Software Foundation in
version 2.2 of Bison.  */

/* DO NOT RELY ON FEATURES THAT ARE NOT DOCUMENTED in the manual,
especially those whose name start with YY_ or yy_.  They are
private implementation details that can be changed or removed.  */

use std::convert::TryInto;

/* "%code use" blocks.  */
/* "src/parser/parse.y":59  */

use super::snapshot::{restorer, Snapshot};

use crate::builder::clone_value;
use crate::builder::{KeywordCmd, LogicalOp, LoopType, PKwLabel};
use crate::error::Diagnostics;
use crate::lex_states::*;
use crate::nodes;
use crate::parse_value::ParseValue as Value;
use crate::parse_value::*;
use crate::Loc;
use crate::Node;
use crate::Token;
use crate::{context::Context, SharedContext as ParserContext};
use crate::{Builder, CurrentArgStack, Lexer, MaxNumparamStack, StaticEnvironment, VariablesStack};
use crate::{CheckRegexp, ParserOptions, ParserResult};
use crate::{Diagnostic, DiagnosticMessage, ErrorLevel};

/* "src/parser/parse.rs":66  */

/// A Bison parser, automatically generated from src/parser/parse.y.
#[derive(Debug)]
pub struct Parser {
    /// Lexer that is used to get tokens
    pub yylexer: Lexer,
    // true if verbose error messages are enabled.
    #[allow(dead_code)]
    yy_error_verbose: bool,
    // number of errors so far
    yynerrs: i32,

    yyerrstatus_: i32,

    /* "%code parser_fields" blocks.  */
    /* "src/parser/parse.y":10  */
    result: Option<Box<Node>>,
    builder: Builder,
    current_arg_stack: CurrentArgStack,
    /// Stack of sets of variables in current scopes.
    /// Each stack item represents locals in the scope.
    ///
    /// You can use it to pre-define some locals and parse
    /// your input as if these locals exist.
    ///
    /// For example, you can parse the following code
    ///
    /// ```text
    /// a = b + c
    /// ```
    ///
    /// as
    ///
    /// ```text
    /// Send(LocalVar(a), "+", LocalVar(b))
    /// ```
    ///
    /// by declaring `a` and `b` as locals using
    ///
    /// ```text
    /// parser.static_env.declare("a")
    /// parser.static_env.declare("b")
    /// parser.parse()
    /// ```
    pub static_env: StaticEnvironment,
    context: ParserContext,
    last_token_type: i32,
    body_clause: Option<Loc>,
    rejected: Vec<usize>,
    read_end: usize,
    next_rejected: usize,
    last_shifted: i32,
    open_string: Option<i32>,
    is_too_deep: bool,
    check_regexp: Option<CheckRegexp>,
    max_numparam_stack: MaxNumparamStack,
    pattern_variables: VariablesStack,
    pattern_hash_keys: VariablesStack,
    tokens: Vec<Token>,
    diagnostics: Diagnostics,
    record_tokens: bool,
    version: u16,
    /* "src/parser/parse.rs":132  */
}

#[inline]
fn i32_to_usize(v: i32) -> usize {
    v as usize
}

/// Maps token ID into human-readable name
pub fn token_name(id: i32) -> &'static str {
    /* ' */
    let first_token = Lexer::YYerror;
    if id > first_token + 1 {
        let pos: usize = (id - first_token + 1)
            .try_into()
            .expect("failed to cast token id into usize, is it negative?");
        Lexer::TOKEN_NAMES[pos]
    } else if id == 0 {
        "EOF"
    } else {
        panic!("token_name fails, {} (first token = {})", id, first_token)
    }
}

/// Local alias
type YYLoc = Loc;

impl Parser {
    // Version number for the Bison executable that generated this parser.
    #[allow(dead_code)]
    const BISON_VERSION: &'static str = "30802";
}

fn make_yylloc(rhs: &YYStack, n: usize) -> YYLoc {
    if 0 < n {
        YYLoc {
            begin: rhs.location_at(n - 1).begin,
            end: rhs.location_at(0).end,
        }
    } else {
        YYLoc {
            begin: rhs.location_at(0).end,
            end: rhs.location_at(0).end,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SymbolKind {
    value: i32,
}

impl SymbolKind {
    #[allow(non_upper_case_globals)]
    const S_YYEOF: i32 = 0; /* "end-of-input"  */

    #[allow(non_upper_case_globals)]
    const S_YYerror: i32 = 1; /* error  */

    #[allow(non_upper_case_globals)]
    const S_YYUNDEF: i32 = 2; /* "invalid token"  */

    #[allow(non_upper_case_globals)]
    const S_kCLASS: i32 = 3; /* "`class'"  */

    #[allow(non_upper_case_globals)]
    const S_kMODULE: i32 = 4; /* "`module'"  */

    #[allow(non_upper_case_globals)]
    const S_kDEF: i32 = 5; /* "`def'"  */

    #[allow(non_upper_case_globals)]
    const S_kUNDEF: i32 = 6; /* "`undef'"  */

    #[allow(non_upper_case_globals)]
    const S_kBEGIN: i32 = 7; /* "`begin'"  */

    #[allow(non_upper_case_globals)]
    const S_kRESCUE: i32 = 8; /* "`rescue'"  */

    #[allow(non_upper_case_globals)]
    const S_kENSURE: i32 = 9; /* "`ensure'"  */

    #[allow(non_upper_case_globals)]
    const S_kEND: i32 = 10; /* "`end'"  */

    #[allow(non_upper_case_globals)]
    const S_kIF: i32 = 11; /* "`if'"  */

    #[allow(non_upper_case_globals)]
    const S_kUNLESS: i32 = 12; /* "`unless'"  */

    #[allow(non_upper_case_globals)]
    const S_kTHEN: i32 = 13; /* "`then'"  */

    #[allow(non_upper_case_globals)]
    const S_kELSIF: i32 = 14; /* "`elsif'"  */

    #[allow(non_upper_case_globals)]
    const S_kELSE: i32 = 15; /* "`else'"  */

    #[allow(non_upper_case_globals)]
    const S_kCASE: i32 = 16; /* "`case'"  */

    #[allow(non_upper_case_globals)]
    const S_kWHEN: i32 = 17; /* "`when'"  */

    #[allow(non_upper_case_globals)]
    const S_kWHILE: i32 = 18; /* "`while'"  */

    #[allow(non_upper_case_globals)]
    const S_kUNTIL: i32 = 19; /* "`until'"  */

    #[allow(non_upper_case_globals)]
    const S_kFOR: i32 = 20; /* "`for'"  */

    #[allow(non_upper_case_globals)]
    const S_kBREAK: i32 = 21; /* "`break'"  */

    #[allow(non_upper_case_globals)]
    const S_kNEXT: i32 = 22; /* "`next'"  */

    #[allow(non_upper_case_globals)]
    const S_kREDO: i32 = 23; /* "`redo'"  */

    #[allow(non_upper_case_globals)]
    const S_kRETRY: i32 = 24; /* "`retry'"  */

    #[allow(non_upper_case_globals)]
    const S_kIN: i32 = 25; /* "`in'"  */

    #[allow(non_upper_case_globals)]
    const S_kDO: i32 = 26; /* "`do'"  */

    #[allow(non_upper_case_globals)]
    const S_kDO_COND: i32 = 27; /* "`do' for condition"  */

    #[allow(non_upper_case_globals)]
    const S_kDO_BLOCK: i32 = 28; /* "`do' for block"  */

    #[allow(non_upper_case_globals)]
    const S_kDO_LAMBDA: i32 = 29; /* "`do' for lambda"  */

    #[allow(non_upper_case_globals)]
    const S_kRETURN: i32 = 30; /* "`return'"  */

    #[allow(non_upper_case_globals)]
    const S_kYIELD: i32 = 31; /* "`yield'"  */

    #[allow(non_upper_case_globals)]
    const S_kSUPER: i32 = 32; /* "`super'"  */

    #[allow(non_upper_case_globals)]
    const S_kSELF: i32 = 33; /* "`self'"  */

    #[allow(non_upper_case_globals)]
    const S_kNIL: i32 = 34; /* "`nil'"  */

    #[allow(non_upper_case_globals)]
    const S_kTRUE: i32 = 35; /* "`true'"  */

    #[allow(non_upper_case_globals)]
    const S_kFALSE: i32 = 36; /* "`false'"  */

    #[allow(non_upper_case_globals)]
    const S_kAND: i32 = 37; /* "`and'"  */

    #[allow(non_upper_case_globals)]
    const S_kOR: i32 = 38; /* "`or'"  */

    #[allow(non_upper_case_globals)]
    const S_kNOT: i32 = 39; /* "`not'"  */

    #[allow(non_upper_case_globals)]
    const S_kIF_MOD: i32 = 40; /* "`if' modifier"  */

    #[allow(non_upper_case_globals)]
    const S_kUNLESS_MOD: i32 = 41; /* "`unless' modifier"  */

    #[allow(non_upper_case_globals)]
    const S_kWHILE_MOD: i32 = 42; /* "`while' modifier"  */

    #[allow(non_upper_case_globals)]
    const S_kUNTIL_MOD: i32 = 43; /* "`until' modifier"  */

    #[allow(non_upper_case_globals)]
    const S_kRESCUE_MOD: i32 = 44; /* "`rescue' modifier"  */

    #[allow(non_upper_case_globals)]
    const S_kALIAS: i32 = 45; /* "`alias'"  */

    #[allow(non_upper_case_globals)]
    const S_kDEFINED: i32 = 46; /* "`defined?'"  */

    #[allow(non_upper_case_globals)]
    const S_klBEGIN: i32 = 47; /* "`BEGIN'"  */

    #[allow(non_upper_case_globals)]
    const S_klEND: i32 = 48; /* "`END'"  */

    #[allow(non_upper_case_globals)]
    const S_k__LINE__: i32 = 49; /* "`__LINE__'"  */

    #[allow(non_upper_case_globals)]
    const S_k__FILE__: i32 = 50; /* "`__FILE__'"  */

    #[allow(non_upper_case_globals)]
    const S_k__ENCODING__: i32 = 51; /* "`__ENCODING__'"  */

    #[allow(non_upper_case_globals)]
    const S_tIDENTIFIER: i32 = 52; /* "local variable or method"  */

    #[allow(non_upper_case_globals)]
    const S_tFID: i32 = 53; /* "method"  */

    #[allow(non_upper_case_globals)]
    const S_tGVAR: i32 = 54; /* "global variable"  */

    #[allow(non_upper_case_globals)]
    const S_tIVAR: i32 = 55; /* "instance variable"  */

    #[allow(non_upper_case_globals)]
    const S_tCONSTANT: i32 = 56; /* "constant"  */

    #[allow(non_upper_case_globals)]
    const S_tCVAR: i32 = 57; /* "class variable"  */

    #[allow(non_upper_case_globals)]
    const S_tLABEL: i32 = 58; /* "label"  */

    #[allow(non_upper_case_globals)]
    const S_tINTEGER: i32 = 59; /* "integer literal"  */

    #[allow(non_upper_case_globals)]
    const S_tFLOAT: i32 = 60; /* "float literal"  */

    #[allow(non_upper_case_globals)]
    const S_tRATIONAL: i32 = 61; /* "rational literal"  */

    #[allow(non_upper_case_globals)]
    const S_tIMAGINARY: i32 = 62; /* "imaginary literal"  */

    #[allow(non_upper_case_globals)]
    const S_tCHAR: i32 = 63; /* "char literal"  */

    #[allow(non_upper_case_globals)]
    const S_tNTH_REF: i32 = 64; /* "numbered reference"  */

    #[allow(non_upper_case_globals)]
    const S_tBACK_REF: i32 = 65; /* "back reference"  */

    #[allow(non_upper_case_globals)]
    const S_tSTRING_CONTENT: i32 = 66; /* "literal content"  */

    #[allow(non_upper_case_globals)]
    const S_tREGEXP_END: i32 = 67; /* tREGEXP_END  */

    #[allow(non_upper_case_globals)]
    const S_tDOT: i32 = 68; /* tDOT  */

    #[allow(non_upper_case_globals)]
    const S_tBACKSLASH: i32 = 69; /* "backslash"  */

    #[allow(non_upper_case_globals)]
    const S_tSP: i32 = 70; /* "escaped space"  */

    #[allow(non_upper_case_globals)]
    const S_tSLASH_T: i32 = 71; /* "escaped horizontal tab"  */

    #[allow(non_upper_case_globals)]
    const S_tSLASH_F: i32 = 72; /* "escaped form feed"  */

    #[allow(non_upper_case_globals)]
    const S_tSLASH_R: i32 = 73; /* "escaped carriage return"  */

    #[allow(non_upper_case_globals)]
    const S_tVTAB: i32 = 74; /* "escaped vertical tab"  */

    #[allow(non_upper_case_globals)]
    const S_tUPLUS: i32 = 75; /* "unary+"  */

    #[allow(non_upper_case_globals)]
    const S_tUMINUS: i32 = 76; /* "unary-"  */

    #[allow(non_upper_case_globals)]
    const S_tPOW: i32 = 77; /* "**"  */

    #[allow(non_upper_case_globals)]
    const S_tCMP: i32 = 78; /* "<=>"  */

    #[allow(non_upper_case_globals)]
    const S_tEQ: i32 = 79; /* "=="  */

    #[allow(non_upper_case_globals)]
    const S_tEQQ: i32 = 80; /* "==="  */

    #[allow(non_upper_case_globals)]
    const S_tNEQ: i32 = 81; /* "!="  */

    #[allow(non_upper_case_globals)]
    const S_tGEQ: i32 = 82; /* ">="  */

    #[allow(non_upper_case_globals)]
    const S_tLEQ: i32 = 83; /* "<="  */

    #[allow(non_upper_case_globals)]
    const S_tANDOP: i32 = 84; /* "&&"  */

    #[allow(non_upper_case_globals)]
    const S_tOROP: i32 = 85; /* "||"  */

    #[allow(non_upper_case_globals)]
    const S_tMATCH: i32 = 86; /* "=~"  */

    #[allow(non_upper_case_globals)]
    const S_tNMATCH: i32 = 87; /* "!~"  */

    #[allow(non_upper_case_globals)]
    const S_tDOT2: i32 = 88; /* ".."  */

    #[allow(non_upper_case_globals)]
    const S_tDOT3: i32 = 89; /* "..."  */

    #[allow(non_upper_case_globals)]
    const S_tBDOT2: i32 = 90; /* "(.."  */

    #[allow(non_upper_case_globals)]
    const S_tBDOT3: i32 = 91; /* "(..."  */

    #[allow(non_upper_case_globals)]
    const S_tAREF: i32 = 92; /* "[]"  */

    #[allow(non_upper_case_globals)]
    const S_tASET: i32 = 93; /* "[]="  */

    #[allow(non_upper_case_globals)]
    const S_tLSHFT: i32 = 94; /* "<<"  */

    #[allow(non_upper_case_globals)]
    const S_tRSHFT: i32 = 95; /* ">>"  */

    #[allow(non_upper_case_globals)]
    const S_tANDDOT: i32 = 96; /* "&."  */

    #[allow(non_upper_case_globals)]
    const S_tCOLON2: i32 = 97; /* "::"  */

    #[allow(non_upper_case_globals)]
    const S_tCOLON3: i32 = 98; /* ":: at EXPR_BEG"  */

    #[allow(non_upper_case_globals)]
    const S_tOP_ASGN: i32 = 99; /* "operator-assignment"  */

    #[allow(non_upper_case_globals)]
    const S_tASSOC: i32 = 100; /* "=>"  */

    #[allow(non_upper_case_globals)]
    const S_tLPAREN: i32 = 101; /* "("  */

    #[allow(non_upper_case_globals)]
    const S_tLPAREN_ARG: i32 = 102; /* "( arg"  */

    #[allow(non_upper_case_globals)]
    const S_tRPAREN: i32 = 103; /* ")"  */

    #[allow(non_upper_case_globals)]
    const S_tLBRACK: i32 = 104; /* "["  */

    #[allow(non_upper_case_globals)]
    const S_tLBRACE: i32 = 105; /* "{"  */

    #[allow(non_upper_case_globals)]
    const S_tLBRACE_ARG: i32 = 106; /* "{ arg"  */

    #[allow(non_upper_case_globals)]
    const S_tSTAR: i32 = 107; /* "*"  */

    #[allow(non_upper_case_globals)]
    const S_tDSTAR: i32 = 108; /* "**arg"  */

    #[allow(non_upper_case_globals)]
    const S_tAMPER: i32 = 109; /* "&"  */

    #[allow(non_upper_case_globals)]
    const S_tLAMBDA: i32 = 110; /* "->"  */

    #[allow(non_upper_case_globals)]
    const S_tSYMBEG: i32 = 111; /* "symbol literal"  */

    #[allow(non_upper_case_globals)]
    const S_tSTRING_BEG: i32 = 112; /* "string begin"  */

    #[allow(non_upper_case_globals)]
    const S_tXSTRING_BEG: i32 = 113; /* "backtick literal"  */

    #[allow(non_upper_case_globals)]
    const S_tREGEXP_BEG: i32 = 114; /* "regexp literal"  */

    #[allow(non_upper_case_globals)]
    const S_tWORDS_BEG: i32 = 115; /* "word list"  */

    #[allow(non_upper_case_globals)]
    const S_tQWORDS_BEG: i32 = 116; /* "verbatim word list"  */

    #[allow(non_upper_case_globals)]
    const S_tSYMBOLS_BEG: i32 = 117; /* "symbol list"  */

    #[allow(non_upper_case_globals)]
    const S_tQSYMBOLS_BEG: i32 = 118; /* "verbatim symbol list"  */

    #[allow(non_upper_case_globals)]
    const S_tSTRING_END: i32 = 119; /* "string end"  */

    #[allow(non_upper_case_globals)]
    const S_tSTRING_DEND: i32 = 120; /* "tRCURLY"  */

    #[allow(non_upper_case_globals)]
    const S_tSTRING_DBEG: i32 = 121; /* tSTRING_DBEG  */

    #[allow(non_upper_case_globals)]
    const S_tSTRING_DVAR: i32 = 122; /* tSTRING_DVAR  */

    #[allow(non_upper_case_globals)]
    const S_tLAMBEG: i32 = 123; /* tLAMBEG  */

    #[allow(non_upper_case_globals)]
    const S_tLABEL_END: i32 = 124; /* tLABEL_END  */

    #[allow(non_upper_case_globals)]
    const S_tCOMMA: i32 = 125; /* ","  */

    #[allow(non_upper_case_globals)]
    const S_tLCURLY: i32 = 126; /* "{ (tLCURLY)"  */

    #[allow(non_upper_case_globals)]
    const S_tRCURLY: i32 = 127; /* "}"  */

    #[allow(non_upper_case_globals)]
    const S_tLBRACK2: i32 = 128; /* "[ (tLBRACK2)"  */

    #[allow(non_upper_case_globals)]
    const S_tEQL: i32 = 129; /* "="  */

    #[allow(non_upper_case_globals)]
    const S_tPIPE: i32 = 130; /* "|"  */

    #[allow(non_upper_case_globals)]
    const S_tAMPER2: i32 = 131; /* "& (tAMPER2)"  */

    #[allow(non_upper_case_globals)]
    const S_tGT: i32 = 132; /* ">"  */

    #[allow(non_upper_case_globals)]
    const S_tLT: i32 = 133; /* "<"  */

    #[allow(non_upper_case_globals)]
    const S_tBACK_REF2: i32 = 134; /* "`"  */

    #[allow(non_upper_case_globals)]
    const S_tCARET: i32 = 135; /* "^"  */

    #[allow(non_upper_case_globals)]
    const S_tLPAREN2: i32 = 136; /* "( (tLPAREN2)"  */

    #[allow(non_upper_case_globals)]
    const S_tRBRACK: i32 = 137; /* "]"  */

    #[allow(non_upper_case_globals)]
    const S_tSEMI: i32 = 138; /* ";"  */

    #[allow(non_upper_case_globals)]
    const S_tSPACE: i32 = 139; /* " "  */

    #[allow(non_upper_case_globals)]
    const S_tNL: i32 = 140; /* "\n"  */

    #[allow(non_upper_case_globals)]
    const S_tPLUS: i32 = 141; /* "+"  */

    #[allow(non_upper_case_globals)]
    const S_tMINUS: i32 = 142; /* "-"  */

    #[allow(non_upper_case_globals)]
    const S_tSTAR2: i32 = 143; /* "* (tSTAR2)"  */

    #[allow(non_upper_case_globals)]
    const S_tDIVIDE: i32 = 144; /* "/"  */

    #[allow(non_upper_case_globals)]
    const S_tPERCENT: i32 = 145; /* "%"  */

    #[allow(non_upper_case_globals)]
    const S_tTILDE: i32 = 146; /* "~"  */

    #[allow(non_upper_case_globals)]
    const S_tBANG: i32 = 147; /* "!"  */

    #[allow(non_upper_case_globals)]
    const S_tLOWEST: i32 = 148; /* tLOWEST  */

    #[allow(non_upper_case_globals)]
    const S_tEH: i32 = 149; /* tEH  */

    #[allow(non_upper_case_globals)]
    const S_tCOLON: i32 = 150; /* tCOLON  */

    #[allow(non_upper_case_globals)]
    const S_tUMINUS_NUM: i32 = 151; /* tUMINUS_NUM  */

    #[allow(non_upper_case_globals)]
    const S_tLAST_TOKEN: i32 = 152; /* tLAST_TOKEN  */

    #[allow(non_upper_case_globals)]
    const S_YYACCEPT: i32 = 153; /* $accept  */

    #[allow(non_upper_case_globals)]
    const S_program: i32 = 154; /* program  */

    #[allow(non_upper_case_globals)]
    const S_155_1: i32 = 155; /* @1  */

    #[allow(non_upper_case_globals)]
    const S_top_compstmt: i32 = 156; /* top_compstmt  */

    #[allow(non_upper_case_globals)]
    const S_top_stmts: i32 = 157; /* top_stmts  */

    #[allow(non_upper_case_globals)]
    const S_top_stmt: i32 = 158; /* top_stmt  */

    #[allow(non_upper_case_globals)]
    const S_begin_block: i32 = 159; /* begin_block  */

    #[allow(non_upper_case_globals)]
    const S_bodystmt: i32 = 160; /* bodystmt  */

    #[allow(non_upper_case_globals)]
    const S_compstmt: i32 = 161; /* compstmt  */

    #[allow(non_upper_case_globals)]
    const S_stmts: i32 = 162; /* stmts  */

    #[allow(non_upper_case_globals)]
    const S_stmt_or_begin: i32 = 163; /* stmt_or_begin  */

    #[allow(non_upper_case_globals)]
    const S_164_2: i32 = 164; /* $@2  */

    #[allow(non_upper_case_globals)]
    const S_stmt: i32 = 165; /* stmt  */

    #[allow(non_upper_case_globals)]
    const S_166_3: i32 = 166; /* @3  */

    #[allow(non_upper_case_globals)]
    const S_command_asgn: i32 = 167; /* command_asgn  */

    #[allow(non_upper_case_globals)]
    const S_endless_not: i32 = 168; /* endless_not  */

    #[allow(non_upper_case_globals)]
    const S_endless_command_def: i32 = 169; /* endless_command_def  */

    #[allow(non_upper_case_globals)]
    const S_command_rhs: i32 = 170; /* command_rhs  */

    #[allow(non_upper_case_globals)]
    const S_expr: i32 = 171; /* expr  */

    #[allow(non_upper_case_globals)]
    const S_172_4: i32 = 172; /* @4  */

    #[allow(non_upper_case_globals)]
    const S_173_5: i32 = 173; /* @5  */

    #[allow(non_upper_case_globals)]
    const S_def_name: i32 = 174; /* def_name  */

    #[allow(non_upper_case_globals)]
    const S_defn_head: i32 = 175; /* defn_head  */

    #[allow(non_upper_case_globals)]
    const S_defs_head: i32 = 176; /* defs_head  */

    #[allow(non_upper_case_globals)]
    const S_177_6: i32 = 177; /* @6  */

    #[allow(non_upper_case_globals)]
    const S_expr_value: i32 = 178; /* expr_value  */

    #[allow(non_upper_case_globals)]
    const S_expr_value_do: i32 = 179; /* expr_value_do  */

    #[allow(non_upper_case_globals)]
    const S_180_7: i32 = 180; /* @7  */

    #[allow(non_upper_case_globals)]
    const S_command_call: i32 = 181; /* command_call  */

    #[allow(non_upper_case_globals)]
    const S_block_command: i32 = 182; /* block_command  */

    #[allow(non_upper_case_globals)]
    const S_cmd_brace_block: i32 = 183; /* cmd_brace_block  */

    #[allow(non_upper_case_globals)]
    const S_184_8: i32 = 184; /* @8  */

    #[allow(non_upper_case_globals)]
    const S_fcall: i32 = 185; /* fcall  */

    #[allow(non_upper_case_globals)]
    const S_command: i32 = 186; /* command  */

    #[allow(non_upper_case_globals)]
    const S_mlhs: i32 = 187; /* mlhs  */

    #[allow(non_upper_case_globals)]
    const S_mlhs_inner: i32 = 188; /* mlhs_inner  */

    #[allow(non_upper_case_globals)]
    const S_mlhs_basic: i32 = 189; /* mlhs_basic  */

    #[allow(non_upper_case_globals)]
    const S_mlhs_item: i32 = 190; /* mlhs_item  */

    #[allow(non_upper_case_globals)]
    const S_mlhs_head: i32 = 191; /* mlhs_head  */

    #[allow(non_upper_case_globals)]
    const S_mlhs_post: i32 = 192; /* mlhs_post  */

    #[allow(non_upper_case_globals)]
    const S_mlhs_node: i32 = 193; /* mlhs_node  */

    #[allow(non_upper_case_globals)]
    const S_lhs: i32 = 194; /* lhs  */

    #[allow(non_upper_case_globals)]
    const S_cname: i32 = 195; /* cname  */

    #[allow(non_upper_case_globals)]
    const S_cpath: i32 = 196; /* cpath  */

    #[allow(non_upper_case_globals)]
    const S_fname: i32 = 197; /* fname  */

    #[allow(non_upper_case_globals)]
    const S_fitem: i32 = 198; /* fitem  */

    #[allow(non_upper_case_globals)]
    const S_undef_list: i32 = 199; /* undef_list  */

    #[allow(non_upper_case_globals)]
    const S_200_9: i32 = 200; /* @9  */

    #[allow(non_upper_case_globals)]
    const S_op: i32 = 201; /* op  */

    #[allow(non_upper_case_globals)]
    const S_reswords: i32 = 202; /* reswords  */

    #[allow(non_upper_case_globals)]
    const S_arg: i32 = 203; /* arg  */

    #[allow(non_upper_case_globals)]
    const S_204_10: i32 = 204; /* @10  */

    #[allow(non_upper_case_globals)]
    const S_relop: i32 = 205; /* relop  */

    #[allow(non_upper_case_globals)]
    const S_rel_expr: i32 = 206; /* rel_expr  */

    #[allow(non_upper_case_globals)]
    const S_arg_value: i32 = 207; /* arg_value  */

    #[allow(non_upper_case_globals)]
    const S_aref_args: i32 = 208; /* aref_args  */

    #[allow(non_upper_case_globals)]
    const S_arg_rhs: i32 = 209; /* arg_rhs  */

    #[allow(non_upper_case_globals)]
    const S_paren_args: i32 = 210; /* paren_args  */

    #[allow(non_upper_case_globals)]
    const S_opt_paren_args: i32 = 211; /* opt_paren_args  */

    #[allow(non_upper_case_globals)]
    const S_opt_call_args: i32 = 212; /* opt_call_args  */

    #[allow(non_upper_case_globals)]
    const S_call_args: i32 = 213; /* call_args  */

    #[allow(non_upper_case_globals)]
    const S_command_args: i32 = 214; /* command_args  */

    #[allow(non_upper_case_globals)]
    const S_215_11: i32 = 215; /* @11  */

    #[allow(non_upper_case_globals)]
    const S_block_arg: i32 = 216; /* block_arg  */

    #[allow(non_upper_case_globals)]
    const S_opt_block_arg: i32 = 217; /* opt_block_arg  */

    #[allow(non_upper_case_globals)]
    const S_args: i32 = 218; /* args  */

    #[allow(non_upper_case_globals)]
    const S_mrhs_arg: i32 = 219; /* mrhs_arg  */

    #[allow(non_upper_case_globals)]
    const S_mrhs: i32 = 220; /* mrhs  */

    #[allow(non_upper_case_globals)]
    const S_primary: i32 = 221; /* primary  */

    #[allow(non_upper_case_globals)]
    const S_222_12: i32 = 222; /* @12  */

    #[allow(non_upper_case_globals)]
    const S_223_13: i32 = 223; /* @13  */

    #[allow(non_upper_case_globals)]
    const S_224_14: i32 = 224; /* @14  */

    #[allow(non_upper_case_globals)]
    const S_225_15: i32 = 225; /* @15  */

    #[allow(non_upper_case_globals)]
    const S_226_16: i32 = 226; /* @16  */

    #[allow(non_upper_case_globals)]
    const S_227_17: i32 = 227; /* @17  */

    #[allow(non_upper_case_globals)]
    const S_228_18: i32 = 228; /* @18  */

    #[allow(non_upper_case_globals)]
    const S_229_19: i32 = 229; /* @19  */

    #[allow(non_upper_case_globals)]
    const S_primary_value: i32 = 230; /* primary_value  */

    #[allow(non_upper_case_globals)]
    const S_k_begin: i32 = 231; /* k_begin  */

    #[allow(non_upper_case_globals)]
    const S_k_if: i32 = 232; /* k_if  */

    #[allow(non_upper_case_globals)]
    const S_k_unless: i32 = 233; /* k_unless  */

    #[allow(non_upper_case_globals)]
    const S_k_while: i32 = 234; /* k_while  */

    #[allow(non_upper_case_globals)]
    const S_k_until: i32 = 235; /* k_until  */

    #[allow(non_upper_case_globals)]
    const S_k_case: i32 = 236; /* k_case  */

    #[allow(non_upper_case_globals)]
    const S_k_for: i32 = 237; /* k_for  */

    #[allow(non_upper_case_globals)]
    const S_k_class: i32 = 238; /* k_class  */

    #[allow(non_upper_case_globals)]
    const S_k_module: i32 = 239; /* k_module  */

    #[allow(non_upper_case_globals)]
    const S_k_def: i32 = 240; /* k_def  */

    #[allow(non_upper_case_globals)]
    const S_k_do: i32 = 241; /* k_do  */

    #[allow(non_upper_case_globals)]
    const S_k_do_block: i32 = 242; /* k_do_block  */

    #[allow(non_upper_case_globals)]
    const S_k_rescue: i32 = 243; /* k_rescue  */

    #[allow(non_upper_case_globals)]
    const S_k_ensure: i32 = 244; /* k_ensure  */

    #[allow(non_upper_case_globals)]
    const S_k_when: i32 = 245; /* k_when  */

    #[allow(non_upper_case_globals)]
    const S_k_else: i32 = 246; /* k_else  */

    #[allow(non_upper_case_globals)]
    const S_k_elsif: i32 = 247; /* k_elsif  */

    #[allow(non_upper_case_globals)]
    const S_k_end: i32 = 248; /* k_end  */

    #[allow(non_upper_case_globals)]
    const S_k_return: i32 = 249; /* k_return  */

    #[allow(non_upper_case_globals)]
    const S_then: i32 = 250; /* then  */

    #[allow(non_upper_case_globals)]
    const S_do: i32 = 251; /* do  */

    #[allow(non_upper_case_globals)]
    const S_if_tail: i32 = 252; /* if_tail  */

    #[allow(non_upper_case_globals)]
    const S_opt_else: i32 = 253; /* opt_else  */

    #[allow(non_upper_case_globals)]
    const S_for_var: i32 = 254; /* for_var  */

    #[allow(non_upper_case_globals)]
    const S_f_marg: i32 = 255; /* f_marg  */

    #[allow(non_upper_case_globals)]
    const S_f_marg_list: i32 = 256; /* f_marg_list  */

    #[allow(non_upper_case_globals)]
    const S_f_margs: i32 = 257; /* f_margs  */

    #[allow(non_upper_case_globals)]
    const S_f_rest_marg: i32 = 258; /* f_rest_marg  */

    #[allow(non_upper_case_globals)]
    const S_f_any_kwrest: i32 = 259; /* f_any_kwrest  */

    #[allow(non_upper_case_globals)]
    const S_f_eq: i32 = 260; /* f_eq  */

    #[allow(non_upper_case_globals)]
    const S_261_20: i32 = 261; /* @20  */

    #[allow(non_upper_case_globals)]
    const S_block_args_tail: i32 = 262; /* block_args_tail  */

    #[allow(non_upper_case_globals)]
    const S_opt_block_args_tail: i32 = 263; /* opt_block_args_tail  */

    #[allow(non_upper_case_globals)]
    const S_excessed_comma: i32 = 264; /* excessed_comma  */

    #[allow(non_upper_case_globals)]
    const S_block_param: i32 = 265; /* block_param  */

    #[allow(non_upper_case_globals)]
    const S_opt_block_param: i32 = 266; /* opt_block_param  */

    #[allow(non_upper_case_globals)]
    const S_block_param_def: i32 = 267; /* block_param_def  */

    #[allow(non_upper_case_globals)]
    const S_opt_bv_decl: i32 = 268; /* opt_bv_decl  */

    #[allow(non_upper_case_globals)]
    const S_bv_decls: i32 = 269; /* bv_decls  */

    #[allow(non_upper_case_globals)]
    const S_bvar: i32 = 270; /* bvar  */

    #[allow(non_upper_case_globals)]
    const S_paren_arg_start: i32 = 271; /* paren_arg_start  */

    #[allow(non_upper_case_globals)]
    const S_lambda: i32 = 272; /* lambda  */

    #[allow(non_upper_case_globals)]
    const S_273_21: i32 = 273; /* @21  */

    #[allow(non_upper_case_globals)]
    const S_274_22: i32 = 274; /* @22  */

    #[allow(non_upper_case_globals)]
    const S_275_23: i32 = 275; /* @23  */

    #[allow(non_upper_case_globals)]
    const S_f_larglist: i32 = 276; /* f_larglist  */

    #[allow(non_upper_case_globals)]
    const S_lambda_body: i32 = 277; /* lambda_body  */

    #[allow(non_upper_case_globals)]
    const S_278_24: i32 = 278; /* @24  */

    #[allow(non_upper_case_globals)]
    const S_279_25: i32 = 279; /* @25  */

    #[allow(non_upper_case_globals)]
    const S_do_block: i32 = 280; /* do_block  */

    #[allow(non_upper_case_globals)]
    const S_281_26: i32 = 281; /* @26  */

    #[allow(non_upper_case_globals)]
    const S_block_call: i32 = 282; /* block_call  */

    #[allow(non_upper_case_globals)]
    const S_method_call: i32 = 283; /* method_call  */

    #[allow(non_upper_case_globals)]
    const S_brace_block: i32 = 284; /* brace_block  */

    #[allow(non_upper_case_globals)]
    const S_285_27: i32 = 285; /* @27  */

    #[allow(non_upper_case_globals)]
    const S_286_28: i32 = 286; /* @28  */

    #[allow(non_upper_case_globals)]
    const S_brace_body: i32 = 287; /* brace_body  */

    #[allow(non_upper_case_globals)]
    const S_288_29: i32 = 288; /* @29  */

    #[allow(non_upper_case_globals)]
    const S_do_body: i32 = 289; /* do_body  */

    #[allow(non_upper_case_globals)]
    const S_290_30: i32 = 290; /* @30  */

    #[allow(non_upper_case_globals)]
    const S_case_args: i32 = 291; /* case_args  */

    #[allow(non_upper_case_globals)]
    const S_case_body: i32 = 292; /* case_body  */

    #[allow(non_upper_case_globals)]
    const S_cases: i32 = 293; /* cases  */

    #[allow(non_upper_case_globals)]
    const S_p_case_body: i32 = 294; /* p_case_body  */

    #[allow(non_upper_case_globals)]
    const S_295_31: i32 = 295; /* @31  */

    #[allow(non_upper_case_globals)]
    const S_296_32: i32 = 296; /* @32  */

    #[allow(non_upper_case_globals)]
    const S_p_cases: i32 = 297; /* p_cases  */

    #[allow(non_upper_case_globals)]
    const S_p_top_expr: i32 = 298; /* p_top_expr  */

    #[allow(non_upper_case_globals)]
    const S_p_top_expr_body: i32 = 299; /* p_top_expr_body  */

    #[allow(non_upper_case_globals)]
    const S_p_expr: i32 = 300; /* p_expr  */

    #[allow(non_upper_case_globals)]
    const S_p_as: i32 = 301; /* p_as  */

    #[allow(non_upper_case_globals)]
    const S_p_alt: i32 = 302; /* p_alt  */

    #[allow(non_upper_case_globals)]
    const S_p_lparen: i32 = 303; /* p_lparen  */

    #[allow(non_upper_case_globals)]
    const S_p_lbracket: i32 = 304; /* p_lbracket  */

    #[allow(non_upper_case_globals)]
    const S_p_expr_basic: i32 = 305; /* p_expr_basic  */

    #[allow(non_upper_case_globals)]
    const S_306_33: i32 = 306; /* @33  */

    #[allow(non_upper_case_globals)]
    const S_307_34: i32 = 307; /* @34  */

    #[allow(non_upper_case_globals)]
    const S_p_args: i32 = 308; /* p_args  */

    #[allow(non_upper_case_globals)]
    const S_p_args_head: i32 = 309; /* p_args_head  */

    #[allow(non_upper_case_globals)]
    const S_p_args_tail: i32 = 310; /* p_args_tail  */

    #[allow(non_upper_case_globals)]
    const S_p_find: i32 = 311; /* p_find  */

    #[allow(non_upper_case_globals)]
    const S_p_rest: i32 = 312; /* p_rest  */

    #[allow(non_upper_case_globals)]
    const S_p_args_post: i32 = 313; /* p_args_post  */

    #[allow(non_upper_case_globals)]
    const S_p_arg: i32 = 314; /* p_arg  */

    #[allow(non_upper_case_globals)]
    const S_p_kwargs: i32 = 315; /* p_kwargs  */

    #[allow(non_upper_case_globals)]
    const S_p_kwarg: i32 = 316; /* p_kwarg  */

    #[allow(non_upper_case_globals)]
    const S_p_kw: i32 = 317; /* p_kw  */

    #[allow(non_upper_case_globals)]
    const S_p_kw_label: i32 = 318; /* p_kw_label  */

    #[allow(non_upper_case_globals)]
    const S_p_kwrest: i32 = 319; /* p_kwrest  */

    #[allow(non_upper_case_globals)]
    const S_p_kwnorest: i32 = 320; /* p_kwnorest  */

    #[allow(non_upper_case_globals)]
    const S_p_any_kwrest: i32 = 321; /* p_any_kwrest  */

    #[allow(non_upper_case_globals)]
    const S_p_value: i32 = 322; /* p_value  */

    #[allow(non_upper_case_globals)]
    const S_p_primitive: i32 = 323; /* p_primitive  */

    #[allow(non_upper_case_globals)]
    const S_p_variable: i32 = 324; /* p_variable  */

    #[allow(non_upper_case_globals)]
    const S_p_var_ref: i32 = 325; /* p_var_ref  */

    #[allow(non_upper_case_globals)]
    const S_p_expr_ref: i32 = 326; /* p_expr_ref  */

    #[allow(non_upper_case_globals)]
    const S_p_const: i32 = 327; /* p_const  */

    #[allow(non_upper_case_globals)]
    const S_opt_rescue: i32 = 328; /* opt_rescue  */

    #[allow(non_upper_case_globals)]
    const S_exc_list: i32 = 329; /* exc_list  */

    #[allow(non_upper_case_globals)]
    const S_exc_var: i32 = 330; /* exc_var  */

    #[allow(non_upper_case_globals)]
    const S_opt_ensure: i32 = 331; /* opt_ensure  */

    #[allow(non_upper_case_globals)]
    const S_literal: i32 = 332; /* literal  */

    #[allow(non_upper_case_globals)]
    const S_strings: i32 = 333; /* strings  */

    #[allow(non_upper_case_globals)]
    const S_string: i32 = 334; /* string  */

    #[allow(non_upper_case_globals)]
    const S_string1: i32 = 335; /* string1  */

    #[allow(non_upper_case_globals)]
    const S_xstring: i32 = 336; /* xstring  */

    #[allow(non_upper_case_globals)]
    const S_regexp: i32 = 337; /* regexp  */

    #[allow(non_upper_case_globals)]
    const S_words: i32 = 338; /* words  */

    #[allow(non_upper_case_globals)]
    const S_word_list: i32 = 339; /* word_list  */

    #[allow(non_upper_case_globals)]
    const S_word: i32 = 340; /* word  */

    #[allow(non_upper_case_globals)]
    const S_symbols: i32 = 341; /* symbols  */

    #[allow(non_upper_case_globals)]
    const S_symbol_list: i32 = 342; /* symbol_list  */

    #[allow(non_upper_case_globals)]
    const S_qwords: i32 = 343; /* qwords  */

    #[allow(non_upper_case_globals)]
    const S_qsymbols: i32 = 344; /* qsymbols  */

    #[allow(non_upper_case_globals)]
    const S_qword_list: i32 = 345; /* qword_list  */

    #[allow(non_upper_case_globals)]
    const S_qsym_list: i32 = 346; /* qsym_list  */

    #[allow(non_upper_case_globals)]
    const S_string_contents: i32 = 347; /* string_contents  */

    #[allow(non_upper_case_globals)]
    const S_xstring_contents: i32 = 348; /* xstring_contents  */

    #[allow(non_upper_case_globals)]
    const S_regexp_contents: i32 = 349; /* regexp_contents  */

    #[allow(non_upper_case_globals)]
    const S_string_content: i32 = 350; /* string_content  */

    #[allow(non_upper_case_globals)]
    const S_351_35: i32 = 351; /* @35  */

    #[allow(non_upper_case_globals)]
    const S_352_36: i32 = 352; /* @36  */

    #[allow(non_upper_case_globals)]
    const S_353_37: i32 = 353; /* @37  */

    #[allow(non_upper_case_globals)]
    const S_354_38: i32 = 354; /* @38  */

    #[allow(non_upper_case_globals)]
    const S_355_39: i32 = 355; /* @39  */

    #[allow(non_upper_case_globals)]
    const S_356_40: i32 = 356; /* @40  */

    #[allow(non_upper_case_globals)]
    const S_string_dvar: i32 = 357; /* string_dvar  */

    #[allow(non_upper_case_globals)]
    const S_symbol: i32 = 358; /* symbol  */

    #[allow(non_upper_case_globals)]
    const S_ssym: i32 = 359; /* ssym  */

    #[allow(non_upper_case_globals)]
    const S_sym: i32 = 360; /* sym  */

    #[allow(non_upper_case_globals)]
    const S_dsym: i32 = 361; /* dsym  */

    #[allow(non_upper_case_globals)]
    const S_numeric: i32 = 362; /* numeric  */

    #[allow(non_upper_case_globals)]
    const S_simple_numeric: i32 = 363; /* simple_numeric  */

    #[allow(non_upper_case_globals)]
    const S_nonlocal_var: i32 = 364; /* nonlocal_var  */

    #[allow(non_upper_case_globals)]
    const S_user_variable: i32 = 365; /* user_variable  */

    #[allow(non_upper_case_globals)]
    const S_keyword_variable: i32 = 366; /* keyword_variable  */

    #[allow(non_upper_case_globals)]
    const S_var_ref: i32 = 367; /* var_ref  */

    #[allow(non_upper_case_globals)]
    const S_var_lhs: i32 = 368; /* var_lhs  */

    #[allow(non_upper_case_globals)]
    const S_backref: i32 = 369; /* backref  */

    #[allow(non_upper_case_globals)]
    const S_superclass: i32 = 370; /* superclass  */

    #[allow(non_upper_case_globals)]
    const S_371_41: i32 = 371; /* @41  */

    #[allow(non_upper_case_globals)]
    const S_f_opt_paren_args: i32 = 372; /* f_opt_paren_args  */

    #[allow(non_upper_case_globals)]
    const S_f_paren_args: i32 = 373; /* f_paren_args  */

    #[allow(non_upper_case_globals)]
    const S_f_arglist: i32 = 374; /* f_arglist  */

    #[allow(non_upper_case_globals)]
    const S_375_42: i32 = 375; /* @42  */

    #[allow(non_upper_case_globals)]
    const S_args_tail: i32 = 376; /* args_tail  */

    #[allow(non_upper_case_globals)]
    const S_opt_args_tail: i32 = 377; /* opt_args_tail  */

    #[allow(non_upper_case_globals)]
    const S_f_args: i32 = 378; /* f_args  */

    #[allow(non_upper_case_globals)]
    const S_args_forward: i32 = 379; /* args_forward  */

    #[allow(non_upper_case_globals)]
    const S_f_bad_arg: i32 = 380; /* f_bad_arg  */

    #[allow(non_upper_case_globals)]
    const S_f_norm_arg: i32 = 381; /* f_norm_arg  */

    #[allow(non_upper_case_globals)]
    const S_f_arg_asgn: i32 = 382; /* f_arg_asgn  */

    #[allow(non_upper_case_globals)]
    const S_f_arg_item: i32 = 383; /* f_arg_item  */

    #[allow(non_upper_case_globals)]
    const S_f_arg: i32 = 384; /* f_arg  */

    #[allow(non_upper_case_globals)]
    const S_f_label: i32 = 385; /* f_label  */

    #[allow(non_upper_case_globals)]
    const S_f_kw: i32 = 386; /* f_kw  */

    #[allow(non_upper_case_globals)]
    const S_f_block_kw: i32 = 387; /* f_block_kw  */

    #[allow(non_upper_case_globals)]
    const S_f_block_kwarg: i32 = 388; /* f_block_kwarg  */

    #[allow(non_upper_case_globals)]
    const S_f_kwarg: i32 = 389; /* f_kwarg  */

    #[allow(non_upper_case_globals)]
    const S_kwrest_mark: i32 = 390; /* kwrest_mark  */

    #[allow(non_upper_case_globals)]
    const S_f_no_kwarg: i32 = 391; /* f_no_kwarg  */

    #[allow(non_upper_case_globals)]
    const S_f_kwrest: i32 = 392; /* f_kwrest  */

    #[allow(non_upper_case_globals)]
    const S_f_opt: i32 = 393; /* f_opt  */

    #[allow(non_upper_case_globals)]
    const S_f_block_opt: i32 = 394; /* f_block_opt  */

    #[allow(non_upper_case_globals)]
    const S_f_block_optarg: i32 = 395; /* f_block_optarg  */

    #[allow(non_upper_case_globals)]
    const S_f_optarg: i32 = 396; /* f_optarg  */

    #[allow(non_upper_case_globals)]
    const S_restarg_mark: i32 = 397; /* restarg_mark  */

    #[allow(non_upper_case_globals)]
    const S_f_rest_arg: i32 = 398; /* f_rest_arg  */

    #[allow(non_upper_case_globals)]
    const S_blkarg_mark: i32 = 399; /* blkarg_mark  */

    #[allow(non_upper_case_globals)]
    const S_f_block_arg: i32 = 400; /* f_block_arg  */

    #[allow(non_upper_case_globals)]
    const S_opt_f_block_arg: i32 = 401; /* opt_f_block_arg  */

    #[allow(non_upper_case_globals)]
    const S_singleton: i32 = 402; /* singleton  */

    #[allow(non_upper_case_globals)]
    const S_403_43: i32 = 403; /* @43  */

    #[allow(non_upper_case_globals)]
    const S_assoc_list: i32 = 404; /* assoc_list  */

    #[allow(non_upper_case_globals)]
    const S_assocs: i32 = 405; /* assocs  */

    #[allow(non_upper_case_globals)]
    const S_assoc: i32 = 406; /* assoc  */

    #[allow(non_upper_case_globals)]
    const S_operation: i32 = 407; /* operation  */

    #[allow(non_upper_case_globals)]
    const S_operation2: i32 = 408; /* operation2  */

    #[allow(non_upper_case_globals)]
    const S_operation3: i32 = 409; /* operation3  */

    #[allow(non_upper_case_globals)]
    const S_dot_or_colon: i32 = 410; /* dot_or_colon  */

    #[allow(non_upper_case_globals)]
    const S_call_op: i32 = 411; /* call_op  */

    #[allow(non_upper_case_globals)]
    const S_call_op2: i32 = 412; /* call_op2  */

    #[allow(non_upper_case_globals)]
    const S_opt_terms: i32 = 413; /* opt_terms  */

    #[allow(non_upper_case_globals)]
    const S_opt_nl: i32 = 414; /* opt_nl  */

    #[allow(non_upper_case_globals)]
    const S_rparen: i32 = 415; /* rparen  */

    #[allow(non_upper_case_globals)]
    const S_rbracket: i32 = 416; /* rbracket  */

    #[allow(non_upper_case_globals)]
    const S_rbrace: i32 = 417; /* rbrace  */

    #[allow(non_upper_case_globals)]
    const S_trailer: i32 = 418; /* trailer  */

    #[allow(non_upper_case_globals)]
    const S_term: i32 = 419; /* term  */

    #[allow(non_upper_case_globals)]
    const S_terms: i32 = 420; /* terms  */

    #[allow(non_upper_case_globals)]
    const S_none: i32 = 421; /* none  */

    const VALUES_: &'static [SymbolKind] = &[
        SymbolKind {
            value: SymbolKind::S_YYEOF,
        },
        SymbolKind {
            value: SymbolKind::S_YYerror,
        },
        SymbolKind {
            value: SymbolKind::S_YYUNDEF,
        },
        SymbolKind {
            value: SymbolKind::S_kCLASS,
        },
        SymbolKind {
            value: SymbolKind::S_kMODULE,
        },
        SymbolKind {
            value: SymbolKind::S_kDEF,
        },
        SymbolKind {
            value: SymbolKind::S_kUNDEF,
        },
        SymbolKind {
            value: SymbolKind::S_kBEGIN,
        },
        SymbolKind {
            value: SymbolKind::S_kRESCUE,
        },
        SymbolKind {
            value: SymbolKind::S_kENSURE,
        },
        SymbolKind {
            value: SymbolKind::S_kEND,
        },
        SymbolKind {
            value: SymbolKind::S_kIF,
        },
        SymbolKind {
            value: SymbolKind::S_kUNLESS,
        },
        SymbolKind {
            value: SymbolKind::S_kTHEN,
        },
        SymbolKind {
            value: SymbolKind::S_kELSIF,
        },
        SymbolKind {
            value: SymbolKind::S_kELSE,
        },
        SymbolKind {
            value: SymbolKind::S_kCASE,
        },
        SymbolKind {
            value: SymbolKind::S_kWHEN,
        },
        SymbolKind {
            value: SymbolKind::S_kWHILE,
        },
        SymbolKind {
            value: SymbolKind::S_kUNTIL,
        },
        SymbolKind {
            value: SymbolKind::S_kFOR,
        },
        SymbolKind {
            value: SymbolKind::S_kBREAK,
        },
        SymbolKind {
            value: SymbolKind::S_kNEXT,
        },
        SymbolKind {
            value: SymbolKind::S_kREDO,
        },
        SymbolKind {
            value: SymbolKind::S_kRETRY,
        },
        SymbolKind {
            value: SymbolKind::S_kIN,
        },
        SymbolKind {
            value: SymbolKind::S_kDO,
        },
        SymbolKind {
            value: SymbolKind::S_kDO_COND,
        },
        SymbolKind {
            value: SymbolKind::S_kDO_BLOCK,
        },
        SymbolKind {
            value: SymbolKind::S_kDO_LAMBDA,
        },
        SymbolKind {
            value: SymbolKind::S_kRETURN,
        },
        SymbolKind {
            value: SymbolKind::S_kYIELD,
        },
        SymbolKind {
            value: SymbolKind::S_kSUPER,
        },
        SymbolKind {
            value: SymbolKind::S_kSELF,
        },
        SymbolKind {
            value: SymbolKind::S_kNIL,
        },
        SymbolKind {
            value: SymbolKind::S_kTRUE,
        },
        SymbolKind {
            value: SymbolKind::S_kFALSE,
        },
        SymbolKind {
            value: SymbolKind::S_kAND,
        },
        SymbolKind {
            value: SymbolKind::S_kOR,
        },
        SymbolKind {
            value: SymbolKind::S_kNOT,
        },
        SymbolKind {
            value: SymbolKind::S_kIF_MOD,
        },
        SymbolKind {
            value: SymbolKind::S_kUNLESS_MOD,
        },
        SymbolKind {
            value: SymbolKind::S_kWHILE_MOD,
        },
        SymbolKind {
            value: SymbolKind::S_kUNTIL_MOD,
        },
        SymbolKind {
            value: SymbolKind::S_kRESCUE_MOD,
        },
        SymbolKind {
            value: SymbolKind::S_kALIAS,
        },
        SymbolKind {
            value: SymbolKind::S_kDEFINED,
        },
        SymbolKind {
            value: SymbolKind::S_klBEGIN,
        },
        SymbolKind {
            value: SymbolKind::S_klEND,
        },
        SymbolKind {
            value: SymbolKind::S_k__LINE__,
        },
        SymbolKind {
            value: SymbolKind::S_k__FILE__,
        },
        SymbolKind {
            value: SymbolKind::S_k__ENCODING__,
        },
        SymbolKind {
            value: SymbolKind::S_tIDENTIFIER,
        },
        SymbolKind {
            value: SymbolKind::S_tFID,
        },
        SymbolKind {
            value: SymbolKind::S_tGVAR,
        },
        SymbolKind {
            value: SymbolKind::S_tIVAR,
        },
        SymbolKind {
            value: SymbolKind::S_tCONSTANT,
        },
        SymbolKind {
            value: SymbolKind::S_tCVAR,
        },
        SymbolKind {
            value: SymbolKind::S_tLABEL,
        },
        SymbolKind {
            value: SymbolKind::S_tINTEGER,
        },
        SymbolKind {
            value: SymbolKind::S_tFLOAT,
        },
        SymbolKind {
            value: SymbolKind::S_tRATIONAL,
        },
        SymbolKind {
            value: SymbolKind::S_tIMAGINARY,
        },
        SymbolKind {
            value: SymbolKind::S_tCHAR,
        },
        SymbolKind {
            value: SymbolKind::S_tNTH_REF,
        },
        SymbolKind {
            value: SymbolKind::S_tBACK_REF,
        },
        SymbolKind {
            value: SymbolKind::S_tSTRING_CONTENT,
        },
        SymbolKind {
            value: SymbolKind::S_tREGEXP_END,
        },
        SymbolKind {
            value: SymbolKind::S_tDOT,
        },
        SymbolKind {
            value: SymbolKind::S_tBACKSLASH,
        },
        SymbolKind {
            value: SymbolKind::S_tSP,
        },
        SymbolKind {
            value: SymbolKind::S_tSLASH_T,
        },
        SymbolKind {
            value: SymbolKind::S_tSLASH_F,
        },
        SymbolKind {
            value: SymbolKind::S_tSLASH_R,
        },
        SymbolKind {
            value: SymbolKind::S_tVTAB,
        },
        SymbolKind {
            value: SymbolKind::S_tUPLUS,
        },
        SymbolKind {
            value: SymbolKind::S_tUMINUS,
        },
        SymbolKind {
            value: SymbolKind::S_tPOW,
        },
        SymbolKind {
            value: SymbolKind::S_tCMP,
        },
        SymbolKind {
            value: SymbolKind::S_tEQ,
        },
        SymbolKind {
            value: SymbolKind::S_tEQQ,
        },
        SymbolKind {
            value: SymbolKind::S_tNEQ,
        },
        SymbolKind {
            value: SymbolKind::S_tGEQ,
        },
        SymbolKind {
            value: SymbolKind::S_tLEQ,
        },
        SymbolKind {
            value: SymbolKind::S_tANDOP,
        },
        SymbolKind {
            value: SymbolKind::S_tOROP,
        },
        SymbolKind {
            value: SymbolKind::S_tMATCH,
        },
        SymbolKind {
            value: SymbolKind::S_tNMATCH,
        },
        SymbolKind {
            value: SymbolKind::S_tDOT2,
        },
        SymbolKind {
            value: SymbolKind::S_tDOT3,
        },
        SymbolKind {
            value: SymbolKind::S_tBDOT2,
        },
        SymbolKind {
            value: SymbolKind::S_tBDOT3,
        },
        SymbolKind {
            value: SymbolKind::S_tAREF,
        },
        SymbolKind {
            value: SymbolKind::S_tASET,
        },
        SymbolKind {
            value: SymbolKind::S_tLSHFT,
        },
        SymbolKind {
            value: SymbolKind::S_tRSHFT,
        },
        SymbolKind {
            value: SymbolKind::S_tANDDOT,
        },
        SymbolKind {
            value: SymbolKind::S_tCOLON2,
        },
        SymbolKind {
            value: SymbolKind::S_tCOLON3,
        },
        SymbolKind {
            value: SymbolKind::S_tOP_ASGN,
        },
        SymbolKind {
            value: SymbolKind::S_tASSOC,
        },
        SymbolKind {
            value: SymbolKind::S_tLPAREN,
        },
        SymbolKind {
            value: SymbolKind::S_tLPAREN_ARG,
        },
        SymbolKind {
            value: SymbolKind::S_tRPAREN,
        },
        SymbolKind {
            value: SymbolKind::S_tLBRACK,
        },
        SymbolKind {
            value: SymbolKind::S_tLBRACE,
        },
        SymbolKind {
            value: SymbolKind::S_tLBRACE_ARG,
        },
        SymbolKind {
            value: SymbolKind::S_tSTAR,
        },
        SymbolKind {
            value: SymbolKind::S_tDSTAR,
        },
        SymbolKind {
            value: SymbolKind::S_tAMPER,
        },
        SymbolKind {
            value: SymbolKind::S_tLAMBDA,
        },
        SymbolKind {
            value: SymbolKind::S_tSYMBEG,
        },
        SymbolKind {
            value: SymbolKind::S_tSTRING_BEG,
        },
        SymbolKind {
            value: SymbolKind::S_tXSTRING_BEG,
        },
        SymbolKind {
            value: SymbolKind::S_tREGEXP_BEG,
        },
        SymbolKind {
            value: SymbolKind::S_tWORDS_BEG,
        },
        SymbolKind {
            value: SymbolKind::S_tQWORDS_BEG,
        },
        SymbolKind {
            value: SymbolKind::S_tSYMBOLS_BEG,
        },
        SymbolKind {
            value: SymbolKind::S_tQSYMBOLS_BEG,
        },
        SymbolKind {
            value: SymbolKind::S_tSTRING_END,
        },
        SymbolKind {
            value: SymbolKind::S_tSTRING_DEND,
        },
        SymbolKind {
            value: SymbolKind::S_tSTRING_DBEG,
        },
        SymbolKind {
            value: SymbolKind::S_tSTRING_DVAR,
        },
        SymbolKind {
            value: SymbolKind::S_tLAMBEG,
        },
        SymbolKind {
            value: SymbolKind::S_tLABEL_END,
        },
        SymbolKind {
            value: SymbolKind::S_tCOMMA,
        },
        SymbolKind {
            value: SymbolKind::S_tLCURLY,
        },
        SymbolKind {
            value: SymbolKind::S_tRCURLY,
        },
        SymbolKind {
            value: SymbolKind::S_tLBRACK2,
        },
        SymbolKind {
            value: SymbolKind::S_tEQL,
        },
        SymbolKind {
            value: SymbolKind::S_tPIPE,
        },
        SymbolKind {
            value: SymbolKind::S_tAMPER2,
        },
        SymbolKind {
            value: SymbolKind::S_tGT,
        },
        SymbolKind {
            value: SymbolKind::S_tLT,
        },
        SymbolKind {
            value: SymbolKind::S_tBACK_REF2,
        },
        SymbolKind {
            value: SymbolKind::S_tCARET,
        },
        SymbolKind {
            value: SymbolKind::S_tLPAREN2,
        },
        SymbolKind {
            value: SymbolKind::S_tRBRACK,
        },
        SymbolKind {
            value: SymbolKind::S_tSEMI,
        },
        SymbolKind {
            value: SymbolKind::S_tSPACE,
        },
        SymbolKind {
            value: SymbolKind::S_tNL,
        },
        SymbolKind {
            value: SymbolKind::S_tPLUS,
        },
        SymbolKind {
            value: SymbolKind::S_tMINUS,
        },
        SymbolKind {
            value: SymbolKind::S_tSTAR2,
        },
        SymbolKind {
            value: SymbolKind::S_tDIVIDE,
        },
        SymbolKind {
            value: SymbolKind::S_tPERCENT,
        },
        SymbolKind {
            value: SymbolKind::S_tTILDE,
        },
        SymbolKind {
            value: SymbolKind::S_tBANG,
        },
        SymbolKind {
            value: SymbolKind::S_tLOWEST,
        },
        SymbolKind {
            value: SymbolKind::S_tEH,
        },
        SymbolKind {
            value: SymbolKind::S_tCOLON,
        },
        SymbolKind {
            value: SymbolKind::S_tUMINUS_NUM,
        },
        SymbolKind {
            value: SymbolKind::S_tLAST_TOKEN,
        },
        SymbolKind {
            value: SymbolKind::S_YYACCEPT,
        },
        SymbolKind {
            value: SymbolKind::S_program,
        },
        SymbolKind {
            value: SymbolKind::S_155_1,
        },
        SymbolKind {
            value: SymbolKind::S_top_compstmt,
        },
        SymbolKind {
            value: SymbolKind::S_top_stmts,
        },
        SymbolKind {
            value: SymbolKind::S_top_stmt,
        },
        SymbolKind {
            value: SymbolKind::S_begin_block,
        },
        SymbolKind {
            value: SymbolKind::S_bodystmt,
        },
        SymbolKind {
            value: SymbolKind::S_compstmt,
        },
        SymbolKind {
            value: SymbolKind::S_stmts,
        },
        SymbolKind {
            value: SymbolKind::S_stmt_or_begin,
        },
        SymbolKind {
            value: SymbolKind::S_164_2,
        },
        SymbolKind {
            value: SymbolKind::S_stmt,
        },
        SymbolKind {
            value: SymbolKind::S_166_3,
        },
        SymbolKind {
            value: SymbolKind::S_command_asgn,
        },
        SymbolKind {
            value: SymbolKind::S_endless_not,
        },
        SymbolKind {
            value: SymbolKind::S_endless_command_def,
        },
        SymbolKind {
            value: SymbolKind::S_command_rhs,
        },
        SymbolKind {
            value: SymbolKind::S_expr,
        },
        SymbolKind {
            value: SymbolKind::S_172_4,
        },
        SymbolKind {
            value: SymbolKind::S_173_5,
        },
        SymbolKind {
            value: SymbolKind::S_def_name,
        },
        SymbolKind {
            value: SymbolKind::S_defn_head,
        },
        SymbolKind {
            value: SymbolKind::S_defs_head,
        },
        SymbolKind {
            value: SymbolKind::S_177_6,
        },
        SymbolKind {
            value: SymbolKind::S_expr_value,
        },
        SymbolKind {
            value: SymbolKind::S_expr_value_do,
        },
        SymbolKind {
            value: SymbolKind::S_180_7,
        },
        SymbolKind {
            value: SymbolKind::S_command_call,
        },
        SymbolKind {
            value: SymbolKind::S_block_command,
        },
        SymbolKind {
            value: SymbolKind::S_cmd_brace_block,
        },
        SymbolKind {
            value: SymbolKind::S_184_8,
        },
        SymbolKind {
            value: SymbolKind::S_fcall,
        },
        SymbolKind {
            value: SymbolKind::S_command,
        },
        SymbolKind {
            value: SymbolKind::S_mlhs,
        },
        SymbolKind {
            value: SymbolKind::S_mlhs_inner,
        },
        SymbolKind {
            value: SymbolKind::S_mlhs_basic,
        },
        SymbolKind {
            value: SymbolKind::S_mlhs_item,
        },
        SymbolKind {
            value: SymbolKind::S_mlhs_head,
        },
        SymbolKind {
            value: SymbolKind::S_mlhs_post,
        },
        SymbolKind {
            value: SymbolKind::S_mlhs_node,
        },
        SymbolKind {
            value: SymbolKind::S_lhs,
        },
        SymbolKind {
            value: SymbolKind::S_cname,
        },
        SymbolKind {
            value: SymbolKind::S_cpath,
        },
        SymbolKind {
            value: SymbolKind::S_fname,
        },
        SymbolKind {
            value: SymbolKind::S_fitem,
        },
        SymbolKind {
            value: SymbolKind::S_undef_list,
        },
        SymbolKind {
            value: SymbolKind::S_200_9,
        },
        SymbolKind {
            value: SymbolKind::S_op,
        },
        SymbolKind {
            value: SymbolKind::S_reswords,
        },
        SymbolKind {
            value: SymbolKind::S_arg,
        },
        SymbolKind {
            value: SymbolKind::S_204_10,
        },
        SymbolKind {
            value: SymbolKind::S_relop,
        },
        SymbolKind {
            value: SymbolKind::S_rel_expr,
        },
        SymbolKind {
            value: SymbolKind::S_arg_value,
        },
        SymbolKind {
            value: SymbolKind::S_aref_args,
        },
        SymbolKind {
            value: SymbolKind::S_arg_rhs,
        },
        SymbolKind {
            value: SymbolKind::S_paren_args,
        },
        SymbolKind {
            value: SymbolKind::S_opt_paren_args,
        },
        SymbolKind {
            value: SymbolKind::S_opt_call_args,
        },
        SymbolKind {
            value: SymbolKind::S_call_args,
        },
        SymbolKind {
            value: SymbolKind::S_command_args,
        },
        SymbolKind {
            value: SymbolKind::S_215_11,
        },
        SymbolKind {
            value: SymbolKind::S_block_arg,
        },
        SymbolKind {
            value: SymbolKind::S_opt_block_arg,
        },
        SymbolKind {
            value: SymbolKind::S_args,
        },
        SymbolKind {
            value: SymbolKind::S_mrhs_arg,
        },
        SymbolKind {
            value: SymbolKind::S_mrhs,
        },
        SymbolKind {
            value: SymbolKind::S_primary,
        },
        SymbolKind {
            value: SymbolKind::S_222_12,
        },
        SymbolKind {
            value: SymbolKind::S_223_13,
        },
        SymbolKind {
            value: SymbolKind::S_224_14,
        },
        SymbolKind {
            value: SymbolKind::S_225_15,
        },
        SymbolKind {
            value: SymbolKind::S_226_16,
        },
        SymbolKind {
            value: SymbolKind::S_227_17,
        },
        SymbolKind {
            value: SymbolKind::S_228_18,
        },
        SymbolKind {
            value: SymbolKind::S_229_19,
        },
        SymbolKind {
            value: SymbolKind::S_primary_value,
        },
        SymbolKind {
            value: SymbolKind::S_k_begin,
        },
        SymbolKind {
            value: SymbolKind::S_k_if,
        },
        SymbolKind {
            value: SymbolKind::S_k_unless,
        },
        SymbolKind {
            value: SymbolKind::S_k_while,
        },
        SymbolKind {
            value: SymbolKind::S_k_until,
        },
        SymbolKind {
            value: SymbolKind::S_k_case,
        },
        SymbolKind {
            value: SymbolKind::S_k_for,
        },
        SymbolKind {
            value: SymbolKind::S_k_class,
        },
        SymbolKind {
            value: SymbolKind::S_k_module,
        },
        SymbolKind {
            value: SymbolKind::S_k_def,
        },
        SymbolKind {
            value: SymbolKind::S_k_do,
        },
        SymbolKind {
            value: SymbolKind::S_k_do_block,
        },
        SymbolKind {
            value: SymbolKind::S_k_rescue,
        },
        SymbolKind {
            value: SymbolKind::S_k_ensure,
        },
        SymbolKind {
            value: SymbolKind::S_k_when,
        },
        SymbolKind {
            value: SymbolKind::S_k_else,
        },
        SymbolKind {
            value: SymbolKind::S_k_elsif,
        },
        SymbolKind {
            value: SymbolKind::S_k_end,
        },
        SymbolKind {
            value: SymbolKind::S_k_return,
        },
        SymbolKind {
            value: SymbolKind::S_then,
        },
        SymbolKind {
            value: SymbolKind::S_do,
        },
        SymbolKind {
            value: SymbolKind::S_if_tail,
        },
        SymbolKind {
            value: SymbolKind::S_opt_else,
        },
        SymbolKind {
            value: SymbolKind::S_for_var,
        },
        SymbolKind {
            value: SymbolKind::S_f_marg,
        },
        SymbolKind {
            value: SymbolKind::S_f_marg_list,
        },
        SymbolKind {
            value: SymbolKind::S_f_margs,
        },
        SymbolKind {
            value: SymbolKind::S_f_rest_marg,
        },
        SymbolKind {
            value: SymbolKind::S_f_any_kwrest,
        },
        SymbolKind {
            value: SymbolKind::S_f_eq,
        },
        SymbolKind {
            value: SymbolKind::S_261_20,
        },
        SymbolKind {
            value: SymbolKind::S_block_args_tail,
        },
        SymbolKind {
            value: SymbolKind::S_opt_block_args_tail,
        },
        SymbolKind {
            value: SymbolKind::S_excessed_comma,
        },
        SymbolKind {
            value: SymbolKind::S_block_param,
        },
        SymbolKind {
            value: SymbolKind::S_opt_block_param,
        },
        SymbolKind {
            value: SymbolKind::S_block_param_def,
        },
        SymbolKind {
            value: SymbolKind::S_opt_bv_decl,
        },
        SymbolKind {
            value: SymbolKind::S_bv_decls,
        },
        SymbolKind {
            value: SymbolKind::S_bvar,
        },
        SymbolKind {
            value: SymbolKind::S_paren_arg_start,
        },
        SymbolKind {
            value: SymbolKind::S_lambda,
        },
        SymbolKind {
            value: SymbolKind::S_273_21,
        },
        SymbolKind {
            value: SymbolKind::S_274_22,
        },
        SymbolKind {
            value: SymbolKind::S_275_23,
        },
        SymbolKind {
            value: SymbolKind::S_f_larglist,
        },
        SymbolKind {
            value: SymbolKind::S_lambda_body,
        },
        SymbolKind {
            value: SymbolKind::S_278_24,
        },
        SymbolKind {
            value: SymbolKind::S_279_25,
        },
        SymbolKind {
            value: SymbolKind::S_do_block,
        },
        SymbolKind {
            value: SymbolKind::S_281_26,
        },
        SymbolKind {
            value: SymbolKind::S_block_call,
        },
        SymbolKind {
            value: SymbolKind::S_method_call,
        },
        SymbolKind {
            value: SymbolKind::S_brace_block,
        },
        SymbolKind {
            value: SymbolKind::S_285_27,
        },
        SymbolKind {
            value: SymbolKind::S_286_28,
        },
        SymbolKind {
            value: SymbolKind::S_brace_body,
        },
        SymbolKind {
            value: SymbolKind::S_288_29,
        },
        SymbolKind {
            value: SymbolKind::S_do_body,
        },
        SymbolKind {
            value: SymbolKind::S_290_30,
        },
        SymbolKind {
            value: SymbolKind::S_case_args,
        },
        SymbolKind {
            value: SymbolKind::S_case_body,
        },
        SymbolKind {
            value: SymbolKind::S_cases,
        },
        SymbolKind {
            value: SymbolKind::S_p_case_body,
        },
        SymbolKind {
            value: SymbolKind::S_295_31,
        },
        SymbolKind {
            value: SymbolKind::S_296_32,
        },
        SymbolKind {
            value: SymbolKind::S_p_cases,
        },
        SymbolKind {
            value: SymbolKind::S_p_top_expr,
        },
        SymbolKind {
            value: SymbolKind::S_p_top_expr_body,
        },
        SymbolKind {
            value: SymbolKind::S_p_expr,
        },
        SymbolKind {
            value: SymbolKind::S_p_as,
        },
        SymbolKind {
            value: SymbolKind::S_p_alt,
        },
        SymbolKind {
            value: SymbolKind::S_p_lparen,
        },
        SymbolKind {
            value: SymbolKind::S_p_lbracket,
        },
        SymbolKind {
            value: SymbolKind::S_p_expr_basic,
        },
        SymbolKind {
            value: SymbolKind::S_306_33,
        },
        SymbolKind {
            value: SymbolKind::S_307_34,
        },
        SymbolKind {
            value: SymbolKind::S_p_args,
        },
        SymbolKind {
            value: SymbolKind::S_p_args_head,
        },
        SymbolKind {
            value: SymbolKind::S_p_args_tail,
        },
        SymbolKind {
            value: SymbolKind::S_p_find,
        },
        SymbolKind {
            value: SymbolKind::S_p_rest,
        },
        SymbolKind {
            value: SymbolKind::S_p_args_post,
        },
        SymbolKind {
            value: SymbolKind::S_p_arg,
        },
        SymbolKind {
            value: SymbolKind::S_p_kwargs,
        },
        SymbolKind {
            value: SymbolKind::S_p_kwarg,
        },
        SymbolKind {
            value: SymbolKind::S_p_kw,
        },
        SymbolKind {
            value: SymbolKind::S_p_kw_label,
        },
        SymbolKind {
            value: SymbolKind::S_p_kwrest,
        },
        SymbolKind {
            value: SymbolKind::S_p_kwnorest,
        },
        SymbolKind {
            value: SymbolKind::S_p_any_kwrest,
        },
        SymbolKind {
            value: SymbolKind::S_p_value,
        },
        SymbolKind {
            value: SymbolKind::S_p_primitive,
        },
        SymbolKind {
            value: SymbolKind::S_p_variable,
        },
        SymbolKind {
            value: SymbolKind::S_p_var_ref,
        },
        SymbolKind {
            value: SymbolKind::S_p_expr_ref,
        },
        SymbolKind {
            value: SymbolKind::S_p_const,
        },
        SymbolKind {
            value: SymbolKind::S_opt_rescue,
        },
        SymbolKind {
            value: SymbolKind::S_exc_list,
        },
        SymbolKind {
            value: SymbolKind::S_exc_var,
        },
        SymbolKind {
            value: SymbolKind::S_opt_ensure,
        },
        SymbolKind {
            value: SymbolKind::S_literal,
        },
        SymbolKind {
            value: SymbolKind::S_strings,
        },
        SymbolKind {
            value: SymbolKind::S_string,
        },
        SymbolKind {
            value: SymbolKind::S_string1,
        },
        SymbolKind {
            value: SymbolKind::S_xstring,
        },
        SymbolKind {
            value: SymbolKind::S_regexp,
        },
        SymbolKind {
            value: SymbolKind::S_words,
        },
        SymbolKind {
            value: SymbolKind::S_word_list,
        },
        SymbolKind {
            value: SymbolKind::S_word,
        },
        SymbolKind {
            value: SymbolKind::S_symbols,
        },
        SymbolKind {
            value: SymbolKind::S_symbol_list,
        },
        SymbolKind {
            value: SymbolKind::S_qwords,
        },
        SymbolKind {
            value: SymbolKind::S_qsymbols,
        },
        SymbolKind {
            value: SymbolKind::S_qword_list,
        },
        SymbolKind {
            value: SymbolKind::S_qsym_list,
        },
        SymbolKind {
            value: SymbolKind::S_string_contents,
        },
        SymbolKind {
            value: SymbolKind::S_xstring_contents,
        },
        SymbolKind {
            value: SymbolKind::S_regexp_contents,
        },
        SymbolKind {
            value: SymbolKind::S_string_content,
        },
        SymbolKind {
            value: SymbolKind::S_351_35,
        },
        SymbolKind {
            value: SymbolKind::S_352_36,
        },
        SymbolKind {
            value: SymbolKind::S_353_37,
        },
        SymbolKind {
            value: SymbolKind::S_354_38,
        },
        SymbolKind {
            value: SymbolKind::S_355_39,
        },
        SymbolKind {
            value: SymbolKind::S_356_40,
        },
        SymbolKind {
            value: SymbolKind::S_string_dvar,
        },
        SymbolKind {
            value: SymbolKind::S_symbol,
        },
        SymbolKind {
            value: SymbolKind::S_ssym,
        },
        SymbolKind {
            value: SymbolKind::S_sym,
        },
        SymbolKind {
            value: SymbolKind::S_dsym,
        },
        SymbolKind {
            value: SymbolKind::S_numeric,
        },
        SymbolKind {
            value: SymbolKind::S_simple_numeric,
        },
        SymbolKind {
            value: SymbolKind::S_nonlocal_var,
        },
        SymbolKind {
            value: SymbolKind::S_user_variable,
        },
        SymbolKind {
            value: SymbolKind::S_keyword_variable,
        },
        SymbolKind {
            value: SymbolKind::S_var_ref,
        },
        SymbolKind {
            value: SymbolKind::S_var_lhs,
        },
        SymbolKind {
            value: SymbolKind::S_backref,
        },
        SymbolKind {
            value: SymbolKind::S_superclass,
        },
        SymbolKind {
            value: SymbolKind::S_371_41,
        },
        SymbolKind {
            value: SymbolKind::S_f_opt_paren_args,
        },
        SymbolKind {
            value: SymbolKind::S_f_paren_args,
        },
        SymbolKind {
            value: SymbolKind::S_f_arglist,
        },
        SymbolKind {
            value: SymbolKind::S_375_42,
        },
        SymbolKind {
            value: SymbolKind::S_args_tail,
        },
        SymbolKind {
            value: SymbolKind::S_opt_args_tail,
        },
        SymbolKind {
            value: SymbolKind::S_f_args,
        },
        SymbolKind {
            value: SymbolKind::S_args_forward,
        },
        SymbolKind {
            value: SymbolKind::S_f_bad_arg,
        },
        SymbolKind {
            value: SymbolKind::S_f_norm_arg,
        },
        SymbolKind {
            value: SymbolKind::S_f_arg_asgn,
        },
        SymbolKind {
            value: SymbolKind::S_f_arg_item,
        },
        SymbolKind {
            value: SymbolKind::S_f_arg,
        },
        SymbolKind {
            value: SymbolKind::S_f_label,
        },
        SymbolKind {
            value: SymbolKind::S_f_kw,
        },
        SymbolKind {
            value: SymbolKind::S_f_block_kw,
        },
        SymbolKind {
            value: SymbolKind::S_f_block_kwarg,
        },
        SymbolKind {
            value: SymbolKind::S_f_kwarg,
        },
        SymbolKind {
            value: SymbolKind::S_kwrest_mark,
        },
        SymbolKind {
            value: SymbolKind::S_f_no_kwarg,
        },
        SymbolKind {
            value: SymbolKind::S_f_kwrest,
        },
        SymbolKind {
            value: SymbolKind::S_f_opt,
        },
        SymbolKind {
            value: SymbolKind::S_f_block_opt,
        },
        SymbolKind {
            value: SymbolKind::S_f_block_optarg,
        },
        SymbolKind {
            value: SymbolKind::S_f_optarg,
        },
        SymbolKind {
            value: SymbolKind::S_restarg_mark,
        },
        SymbolKind {
            value: SymbolKind::S_f_rest_arg,
        },
        SymbolKind {
            value: SymbolKind::S_blkarg_mark,
        },
        SymbolKind {
            value: SymbolKind::S_f_block_arg,
        },
        SymbolKind {
            value: SymbolKind::S_opt_f_block_arg,
        },
        SymbolKind {
            value: SymbolKind::S_singleton,
        },
        SymbolKind {
            value: SymbolKind::S_403_43,
        },
        SymbolKind {
            value: SymbolKind::S_assoc_list,
        },
        SymbolKind {
            value: SymbolKind::S_assocs,
        },
        SymbolKind {
            value: SymbolKind::S_assoc,
        },
        SymbolKind {
            value: SymbolKind::S_operation,
        },
        SymbolKind {
            value: SymbolKind::S_operation2,
        },
        SymbolKind {
            value: SymbolKind::S_operation3,
        },
        SymbolKind {
            value: SymbolKind::S_dot_or_colon,
        },
        SymbolKind {
            value: SymbolKind::S_call_op,
        },
        SymbolKind {
            value: SymbolKind::S_call_op2,
        },
        SymbolKind {
            value: SymbolKind::S_opt_terms,
        },
        SymbolKind {
            value: SymbolKind::S_opt_nl,
        },
        SymbolKind {
            value: SymbolKind::S_rparen,
        },
        SymbolKind {
            value: SymbolKind::S_rbracket,
        },
        SymbolKind {
            value: SymbolKind::S_rbrace,
        },
        SymbolKind {
            value: SymbolKind::S_trailer,
        },
        SymbolKind {
            value: SymbolKind::S_term,
        },
        SymbolKind {
            value: SymbolKind::S_terms,
        },
        SymbolKind {
            value: SymbolKind::S_none,
        },
    ];

    pub(crate) fn get(n: i32) -> &'static SymbolKind {
        &Self::VALUES_[i32_to_usize(n)]
    }

    pub(crate) fn code(&self) -> i32 {
        self.value
    }

    /* YYNAMES_[SYMBOL-NUM] -- String name of the symbol SYMBOL-NUM.
    First, the terminals, then, starting at \a YYNTOKENS_, nonterminals.  */
    #[allow(non_upper_case_globals)]
    const yynames_: &'static [&'static str] = &[
        "end-of-input",
        "error",
        "invalid token",
        "`class'",
        "`module'",
        "`def'",
        "`undef'",
        "`begin'",
        "`rescue'",
        "`ensure'",
        "`end'",
        "`if'",
        "`unless'",
        "`then'",
        "`elsif'",
        "`else'",
        "`case'",
        "`when'",
        "`while'",
        "`until'",
        "`for'",
        "`break'",
        "`next'",
        "`redo'",
        "`retry'",
        "`in'",
        "`do'",
        "`do' for condition",
        "`do' for block",
        "`do' for lambda",
        "`return'",
        "`yield'",
        "`super'",
        "`self'",
        "`nil'",
        "`true'",
        "`false'",
        "`and'",
        "`or'",
        "`not'",
        "`if' modifier",
        "`unless' modifier",
        "`while' modifier",
        "`until' modifier",
        "`rescue' modifier",
        "`alias'",
        "`defined?'",
        "`BEGIN'",
        "`END'",
        "`__LINE__'",
        "`__FILE__'",
        "`__ENCODING__'",
        "local variable or method",
        "method",
        "global variable",
        "instance variable",
        "constant",
        "class variable",
        "label",
        "integer literal",
        "float literal",
        "rational literal",
        "imaginary literal",
        "char literal",
        "numbered reference",
        "back reference",
        "literal content",
        "tREGEXP_END",
        "tDOT",
        "backslash",
        "escaped space",
        "escaped horizontal tab",
        "escaped form feed",
        "escaped carriage return",
        "escaped vertical tab",
        "unary+",
        "unary-",
        "**",
        "<=>",
        "==",
        "===",
        "!=",
        ">=",
        "<=",
        "&&",
        "||",
        "=~",
        "!~",
        "..",
        "...",
        "(..",
        "(...",
        "[]",
        "[]=",
        "<<",
        ">>",
        "&.",
        "::",
        ":: at EXPR_BEG",
        "operator-assignment",
        "=>",
        "(",
        "( arg",
        ")",
        "[",
        "{",
        "{ arg",
        "*",
        "**arg",
        "&",
        "->",
        "symbol literal",
        "string begin",
        "backtick literal",
        "regexp literal",
        "word list",
        "verbatim word list",
        "symbol list",
        "verbatim symbol list",
        "string end",
        "tRCURLY",
        "tSTRING_DBEG",
        "tSTRING_DVAR",
        "tLAMBEG",
        "tLABEL_END",
        ",",
        "{ (tLCURLY)",
        "}",
        "[ (tLBRACK2)",
        "=",
        "|",
        "& (tAMPER2)",
        ">",
        "<",
        "`",
        "^",
        "( (tLPAREN2)",
        "]",
        ";",
        " ",
        "\n",
        "+",
        "-",
        "* (tSTAR2)",
        "/",
        "%",
        "~",
        "!",
        "tLOWEST",
        "tEH",
        "tCOLON",
        "tUMINUS_NUM",
        "tLAST_TOKEN",
        "$accept",
        "program",
        "@1",
        "top_compstmt",
        "top_stmts",
        "top_stmt",
        "begin_block",
        "bodystmt",
        "compstmt",
        "stmts",
        "stmt_or_begin",
        "$@2",
        "stmt",
        "@3",
        "command_asgn",
        "endless_not",
        "endless_command_def",
        "command_rhs",
        "expr",
        "@4",
        "@5",
        "def_name",
        "defn_head",
        "defs_head",
        "@6",
        "expr_value",
        "expr_value_do",
        "@7",
        "command_call",
        "block_command",
        "cmd_brace_block",
        "@8",
        "fcall",
        "command",
        "mlhs",
        "mlhs_inner",
        "mlhs_basic",
        "mlhs_item",
        "mlhs_head",
        "mlhs_post",
        "mlhs_node",
        "lhs",
        "cname",
        "cpath",
        "fname",
        "fitem",
        "undef_list",
        "@9",
        "op",
        "reswords",
        "arg",
        "@10",
        "relop",
        "rel_expr",
        "arg_value",
        "aref_args",
        "arg_rhs",
        "paren_args",
        "opt_paren_args",
        "opt_call_args",
        "call_args",
        "command_args",
        "@11",
        "block_arg",
        "opt_block_arg",
        "args",
        "mrhs_arg",
        "mrhs",
        "primary",
        "@12",
        "@13",
        "@14",
        "@15",
        "@16",
        "@17",
        "@18",
        "@19",
        "primary_value",
        "k_begin",
        "k_if",
        "k_unless",
        "k_while",
        "k_until",
        "k_case",
        "k_for",
        "k_class",
        "k_module",
        "k_def",
        "k_do",
        "k_do_block",
        "k_rescue",
        "k_ensure",
        "k_when",
        "k_else",
        "k_elsif",
        "k_end",
        "k_return",
        "then",
        "do",
        "if_tail",
        "opt_else",
        "for_var",
        "f_marg",
        "f_marg_list",
        "f_margs",
        "f_rest_marg",
        "f_any_kwrest",
        "f_eq",
        "@20",
        "block_args_tail",
        "opt_block_args_tail",
        "excessed_comma",
        "block_param",
        "opt_block_param",
        "block_param_def",
        "opt_bv_decl",
        "bv_decls",
        "bvar",
        "paren_arg_start",
        "lambda",
        "@21",
        "@22",
        "@23",
        "f_larglist",
        "lambda_body",
        "@24",
        "@25",
        "do_block",
        "@26",
        "block_call",
        "method_call",
        "brace_block",
        "@27",
        "@28",
        "brace_body",
        "@29",
        "do_body",
        "@30",
        "case_args",
        "case_body",
        "cases",
        "p_case_body",
        "@31",
        "@32",
        "p_cases",
        "p_top_expr",
        "p_top_expr_body",
        "p_expr",
        "p_as",
        "p_alt",
        "p_lparen",
        "p_lbracket",
        "p_expr_basic",
        "@33",
        "@34",
        "p_args",
        "p_args_head",
        "p_args_tail",
        "p_find",
        "p_rest",
        "p_args_post",
        "p_arg",
        "p_kwargs",
        "p_kwarg",
        "p_kw",
        "p_kw_label",
        "p_kwrest",
        "p_kwnorest",
        "p_any_kwrest",
        "p_value",
        "p_primitive",
        "p_variable",
        "p_var_ref",
        "p_expr_ref",
        "p_const",
        "opt_rescue",
        "exc_list",
        "exc_var",
        "opt_ensure",
        "literal",
        "strings",
        "string",
        "string1",
        "xstring",
        "regexp",
        "words",
        "word_list",
        "word",
        "symbols",
        "symbol_list",
        "qwords",
        "qsymbols",
        "qword_list",
        "qsym_list",
        "string_contents",
        "xstring_contents",
        "regexp_contents",
        "string_content",
        "@35",
        "@36",
        "@37",
        "@38",
        "@39",
        "@40",
        "string_dvar",
        "symbol",
        "ssym",
        "sym",
        "dsym",
        "numeric",
        "simple_numeric",
        "nonlocal_var",
        "user_variable",
        "keyword_variable",
        "var_ref",
        "var_lhs",
        "backref",
        "superclass",
        "@41",
        "f_opt_paren_args",
        "f_paren_args",
        "f_arglist",
        "@42",
        "args_tail",
        "opt_args_tail",
        "f_args",
        "args_forward",
        "f_bad_arg",
        "f_norm_arg",
        "f_arg_asgn",
        "f_arg_item",
        "f_arg",
        "f_label",
        "f_kw",
        "f_block_kw",
        "f_block_kwarg",
        "f_kwarg",
        "kwrest_mark",
        "f_no_kwarg",
        "f_kwrest",
        "f_opt",
        "f_block_opt",
        "f_block_optarg",
        "f_optarg",
        "restarg_mark",
        "f_rest_arg",
        "blkarg_mark",
        "f_block_arg",
        "opt_f_block_arg",
        "singleton",
        "@43",
        "assoc_list",
        "assocs",
        "assoc",
        "operation",
        "operation2",
        "operation3",
        "dot_or_colon",
        "call_op",
        "call_op2",
        "opt_terms",
        "opt_nl",
        "rparen",
        "rbracket",
        "rbrace",
        "trailer",
        "term",
        "terms",
        "none",
        "<<NULL>>",
    ];

    /* The user-facing name of this symbol.  */
    pub(crate) fn name(&self) -> String {
        let code: usize = self.code().try_into().unwrap();
        Self::yynames_[code].to_owned()
    }
}

const DYMMY_SYMBOL_KIND: SymbolKind = SymbolKind { value: 0 };

impl Lexer {
    /* Token kinds.  */
    /// Token `` "end-of-input" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const END_OF_INPUT: i32 = 0;
    /// Token `` error ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const YYerror: i32 = 256;
    /// Token `` "invalid token" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const YYUNDEF: i32 = 257;
    /// Token `` "`class'" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const kCLASS: i32 = 258;
    /// Token `` "`module'" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const kMODULE: i32 = 259;
    /// Token `` "`def'" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const kDEF: i32 = 260;
    /// Token `` "`undef'" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const kUNDEF: i32 = 261;
    /// Token `` "`begin'" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const kBEGIN: i32 = 262;
    /// Token `` "`rescue'" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const kRESCUE: i32 = 263;
    /// Token `` "`ensure'" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const kENSURE: i32 = 264;
    /// Token `` "`end'" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const kEND: i32 = 265;
    /// Token `` "`if'" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const kIF: i32 = 266;
    /// Token `` "`unless'" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const kUNLESS: i32 = 267;
    /// Token `` "`then'" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const kTHEN: i32 = 268;
    /// Token `` "`elsif'" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const kELSIF: i32 = 269;
    /// Token `` "`else'" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const kELSE: i32 = 270;
    /// Token `` "`case'" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const kCASE: i32 = 271;
    /// Token `` "`when'" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const kWHEN: i32 = 272;
    /// Token `` "`while'" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const kWHILE: i32 = 273;
    /// Token `` "`until'" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const kUNTIL: i32 = 274;
    /// Token `` "`for'" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const kFOR: i32 = 275;
    /// Token `` "`break'" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const kBREAK: i32 = 276;
    /// Token `` "`next'" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const kNEXT: i32 = 277;
    /// Token `` "`redo'" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const kREDO: i32 = 278;
    /// Token `` "`retry'" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const kRETRY: i32 = 279;
    /// Token `` "`in'" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const kIN: i32 = 280;
    /// Token `` "`do'" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const kDO: i32 = 281;
    /// Token `` "`do' for condition" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const kDO_COND: i32 = 282;
    /// Token `` "`do' for block" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const kDO_BLOCK: i32 = 283;
    /// Token `` "`do' for lambda" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const kDO_LAMBDA: i32 = 284;
    /// Token `` "`return'" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const kRETURN: i32 = 285;
    /// Token `` "`yield'" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const kYIELD: i32 = 286;
    /// Token `` "`super'" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const kSUPER: i32 = 287;
    /// Token `` "`self'" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const kSELF: i32 = 288;
    /// Token `` "`nil'" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const kNIL: i32 = 289;
    /// Token `` "`true'" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const kTRUE: i32 = 290;
    /// Token `` "`false'" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const kFALSE: i32 = 291;
    /// Token `` "`and'" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const kAND: i32 = 292;
    /// Token `` "`or'" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const kOR: i32 = 293;
    /// Token `` "`not'" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const kNOT: i32 = 294;
    /// Token `` "`if' modifier" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const kIF_MOD: i32 = 295;
    /// Token `` "`unless' modifier" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const kUNLESS_MOD: i32 = 296;
    /// Token `` "`while' modifier" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const kWHILE_MOD: i32 = 297;
    /// Token `` "`until' modifier" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const kUNTIL_MOD: i32 = 298;
    /// Token `` "`rescue' modifier" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const kRESCUE_MOD: i32 = 299;
    /// Token `` "`alias'" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const kALIAS: i32 = 300;
    /// Token `` "`defined?'" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const kDEFINED: i32 = 301;
    /// Token `` "`BEGIN'" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const klBEGIN: i32 = 302;
    /// Token `` "`END'" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const klEND: i32 = 303;
    /// Token `` "`__LINE__'" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const k__LINE__: i32 = 304;
    /// Token `` "`__FILE__'" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const k__FILE__: i32 = 305;
    /// Token `` "`__ENCODING__'" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const k__ENCODING__: i32 = 306;
    /// Token `` "local variable or method" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tIDENTIFIER: i32 = 307;
    /// Token `` "method" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tFID: i32 = 308;
    /// Token `` "global variable" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tGVAR: i32 = 309;
    /// Token `` "instance variable" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tIVAR: i32 = 310;
    /// Token `` "constant" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tCONSTANT: i32 = 311;
    /// Token `` "class variable" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tCVAR: i32 = 312;
    /// Token `` "label" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tLABEL: i32 = 313;
    /// Token `` "integer literal" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tINTEGER: i32 = 314;
    /// Token `` "float literal" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tFLOAT: i32 = 315;
    /// Token `` "rational literal" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tRATIONAL: i32 = 316;
    /// Token `` "imaginary literal" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tIMAGINARY: i32 = 317;
    /// Token `` "char literal" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tCHAR: i32 = 318;
    /// Token `` "numbered reference" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tNTH_REF: i32 = 319;
    /// Token `` "back reference" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tBACK_REF: i32 = 320;
    /// Token `` "literal content" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tSTRING_CONTENT: i32 = 321;
    /// Token `` tREGEXP_END ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tREGEXP_END: i32 = 322;
    /// Token `` tDOT ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tDOT: i32 = 323;
    /// Token `` "backslash" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tBACKSLASH: i32 = 324;
    /// Token `` "escaped space" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tSP: i32 = 325;
    /// Token `` "escaped horizontal tab" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tSLASH_T: i32 = 326;
    /// Token `` "escaped form feed" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tSLASH_F: i32 = 327;
    /// Token `` "escaped carriage return" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tSLASH_R: i32 = 328;
    /// Token `` "escaped vertical tab" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tVTAB: i32 = 329;
    /// Token `` "unary+" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tUPLUS: i32 = 330;
    /// Token `` "unary-" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tUMINUS: i32 = 331;
    /// Token `` "**" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tPOW: i32 = 332;
    /// Token `` "<=>" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tCMP: i32 = 333;
    /// Token `` "==" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tEQ: i32 = 334;
    /// Token `` "===" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tEQQ: i32 = 335;
    /// Token `` "!=" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tNEQ: i32 = 336;
    /// Token `` ">=" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tGEQ: i32 = 337;
    /// Token `` "<=" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tLEQ: i32 = 338;
    /// Token `` "&&" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tANDOP: i32 = 339;
    /// Token `` "||" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tOROP: i32 = 340;
    /// Token `` "=~" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tMATCH: i32 = 341;
    /// Token `` "!~" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tNMATCH: i32 = 342;
    /// Token `` ".." ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tDOT2: i32 = 343;
    /// Token `` "..." ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tDOT3: i32 = 344;
    /// Token `` "(.." ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tBDOT2: i32 = 345;
    /// Token `` "(..." ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tBDOT3: i32 = 346;
    /// Token `` "[]" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tAREF: i32 = 347;
    /// Token `` "[]=" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tASET: i32 = 348;
    /// Token `` "<<" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tLSHFT: i32 = 349;
    /// Token `` ">>" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tRSHFT: i32 = 350;
    /// Token `` "&." ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tANDDOT: i32 = 351;
    /// Token `` "::" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tCOLON2: i32 = 352;
    /// Token `` ":: at EXPR_BEG" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tCOLON3: i32 = 353;
    /// Token `` "operator-assignment" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tOP_ASGN: i32 = 354;
    /// Token `` "=>" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tASSOC: i32 = 355;
    /// Token `` "(" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tLPAREN: i32 = 356;
    /// Token `` "( arg" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tLPAREN_ARG: i32 = 357;
    /// Token `` ")" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tRPAREN: i32 = 358;
    /// Token `` "[" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tLBRACK: i32 = 359;
    /// Token `` "{" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tLBRACE: i32 = 360;
    /// Token `` "{ arg" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tLBRACE_ARG: i32 = 361;
    /// Token `` "*" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tSTAR: i32 = 362;
    /// Token `` "**arg" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tDSTAR: i32 = 363;
    /// Token `` "&" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tAMPER: i32 = 364;
    /// Token `` "->" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tLAMBDA: i32 = 365;
    /// Token `` "symbol literal" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tSYMBEG: i32 = 366;
    /// Token `` "string begin" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tSTRING_BEG: i32 = 367;
    /// Token `` "backtick literal" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tXSTRING_BEG: i32 = 368;
    /// Token `` "regexp literal" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tREGEXP_BEG: i32 = 369;
    /// Token `` "word list" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tWORDS_BEG: i32 = 370;
    /// Token `` "verbatim word list" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tQWORDS_BEG: i32 = 371;
    /// Token `` "symbol list" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tSYMBOLS_BEG: i32 = 372;
    /// Token `` "verbatim symbol list" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tQSYMBOLS_BEG: i32 = 373;
    /// Token `` "string end" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tSTRING_END: i32 = 374;
    /// Token `` "tRCURLY" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tSTRING_DEND: i32 = 375;
    /// Token `` tSTRING_DBEG ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tSTRING_DBEG: i32 = 376;
    /// Token `` tSTRING_DVAR ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tSTRING_DVAR: i32 = 377;
    /// Token `` tLAMBEG ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tLAMBEG: i32 = 378;
    /// Token `` tLABEL_END ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tLABEL_END: i32 = 379;
    /// Token `` "," ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tCOMMA: i32 = 380;
    /// Token `` "{ (tLCURLY)" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tLCURLY: i32 = 381;
    /// Token `` "}" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tRCURLY: i32 = 382;
    /// Token `` "[ (tLBRACK2)" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tLBRACK2: i32 = 383;
    /// Token `` "=" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tEQL: i32 = 384;
    /// Token `` "|" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tPIPE: i32 = 385;
    /// Token `` "& (tAMPER2)" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tAMPER2: i32 = 386;
    /// Token `` ">" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tGT: i32 = 387;
    /// Token `` "<" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tLT: i32 = 388;
    /// Token `` "`" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tBACK_REF2: i32 = 389;
    /// Token `` "^" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tCARET: i32 = 390;
    /// Token `` "( (tLPAREN2)" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tLPAREN2: i32 = 391;
    /// Token `` "]" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tRBRACK: i32 = 392;
    /// Token `` ";" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tSEMI: i32 = 393;
    /// Token `` " " ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tSPACE: i32 = 394;
    /// Token `` "\n" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tNL: i32 = 395;
    /// Token `` "+" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tPLUS: i32 = 396;
    /// Token `` "-" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tMINUS: i32 = 397;
    /// Token `` "* (tSTAR2)" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tSTAR2: i32 = 398;
    /// Token `` "/" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tDIVIDE: i32 = 399;
    /// Token `` "%" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tPERCENT: i32 = 400;
    /// Token `` "~" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tTILDE: i32 = 401;
    /// Token `` "!" ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tBANG: i32 = 402;
    /// Token `` tLOWEST ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tLOWEST: i32 = 403;
    /// Token `` tEH ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tEH: i32 = 404;
    /// Token `` tCOLON ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tCOLON: i32 = 405;
    /// Token `` tUMINUS_NUM ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tUMINUS_NUM: i32 = 406;
    /// Token `` tLAST_TOKEN ``, to be returned by the scanner.
    #[allow(non_upper_case_globals, dead_code)]
    pub const tLAST_TOKEN: i32 = 407;

    // Deprecated, use END_OF_INPUT instead.
    #[allow(dead_code)]
    const EOF: i32 = Self::END_OF_INPUT;

    // Token values
    #[allow(dead_code)]
    pub(crate) const TOKEN_NAMES: &'static [&'static str] = &[
        "END_OF_INPUT",
        "YYerror",
        "YYUNDEF",
        "kCLASS",
        "kMODULE",
        "kDEF",
        "kUNDEF",
        "kBEGIN",
        "kRESCUE",
        "kENSURE",
        "kEND",
        "kIF",
        "kUNLESS",
        "kTHEN",
        "kELSIF",
        "kELSE",
        "kCASE",
        "kWHEN",
        "kWHILE",
        "kUNTIL",
        "kFOR",
        "kBREAK",
        "kNEXT",
        "kREDO",
        "kRETRY",
        "kIN",
        "kDO",
        "kDO_COND",
        "kDO_BLOCK",
        "kDO_LAMBDA",
        "kRETURN",
        "kYIELD",
        "kSUPER",
        "kSELF",
        "kNIL",
        "kTRUE",
        "kFALSE",
        "kAND",
        "kOR",
        "kNOT",
        "kIF_MOD",
        "kUNLESS_MOD",
        "kWHILE_MOD",
        "kUNTIL_MOD",
        "kRESCUE_MOD",
        "kALIAS",
        "kDEFINED",
        "klBEGIN",
        "klEND",
        "k__LINE__",
        "k__FILE__",
        "k__ENCODING__",
        "tIDENTIFIER",
        "tFID",
        "tGVAR",
        "tIVAR",
        "tCONSTANT",
        "tCVAR",
        "tLABEL",
        "tINTEGER",
        "tFLOAT",
        "tRATIONAL",
        "tIMAGINARY",
        "tCHAR",
        "tNTH_REF",
        "tBACK_REF",
        "tSTRING_CONTENT",
        "tREGEXP_END",
        "tDOT",
        "tBACKSLASH",
        "tSP",
        "tSLASH_T",
        "tSLASH_F",
        "tSLASH_R",
        "tVTAB",
        "tUPLUS",
        "tUMINUS",
        "tPOW",
        "tCMP",
        "tEQ",
        "tEQQ",
        "tNEQ",
        "tGEQ",
        "tLEQ",
        "tANDOP",
        "tOROP",
        "tMATCH",
        "tNMATCH",
        "tDOT2",
        "tDOT3",
        "tBDOT2",
        "tBDOT3",
        "tAREF",
        "tASET",
        "tLSHFT",
        "tRSHFT",
        "tANDDOT",
        "tCOLON2",
        "tCOLON3",
        "tOP_ASGN",
        "tASSOC",
        "tLPAREN",
        "tLPAREN_ARG",
        "tRPAREN",
        "tLBRACK",
        "tLBRACE",
        "tLBRACE_ARG",
        "tSTAR",
        "tDSTAR",
        "tAMPER",
        "tLAMBDA",
        "tSYMBEG",
        "tSTRING_BEG",
        "tXSTRING_BEG",
        "tREGEXP_BEG",
        "tWORDS_BEG",
        "tQWORDS_BEG",
        "tSYMBOLS_BEG",
        "tQSYMBOLS_BEG",
        "tSTRING_END",
        "tSTRING_DEND",
        "tSTRING_DBEG",
        "tSTRING_DVAR",
        "tLAMBEG",
        "tLABEL_END",
        "tCOMMA",
        "tLCURLY",
        "tRCURLY",
        "tLBRACK2",
        "tEQL",
        "tPIPE",
        "tAMPER2",
        "tGT",
        "tLT",
        "tBACK_REF2",
        "tCARET",
        "tLPAREN2",
        "tRBRACK",
        "tSEMI",
        "tSPACE",
        "tNL",
        "tPLUS",
        "tMINUS",
        "tSTAR2",
        "tDIVIDE",
        "tPERCENT",
        "tTILDE",
        "tBANG",
        "tLOWEST",
        "tEH",
        "tCOLON",
        "tUMINUS_NUM",
        "tLAST_TOKEN",
    ];
}

impl Parser {
    fn yycdebug(&self, s: &str) {
        if false {
            eprintln!("{}", s);
        }
    }
}

/// Local alias
type YYValue = Value;

#[derive(Debug, Clone)]
struct YYStackItem {
    state: i32,
    value: YYValue,
    loc: YYLoc,
    depth: usize,
}

#[derive(Debug, Clone)]
pub struct YYStack {
    stack: Vec<YYStackItem>,
}

impl YYStack {
    pub(crate) fn new() -> Self {
        Self {
            stack: Vec::with_capacity(20),
        }
    }

    pub(crate) fn push(&mut self, state: i32, value: YYValue, loc: YYLoc) {
        self.push_nested(state, value, loc, 0);
    }

    fn push_nested(&mut self, state: i32, value: YYValue, loc: YYLoc, depth: usize) {
        self.stack.push(YYStackItem {
            state,
            value,
            loc,
            depth,
        });
    }

    fn depth(&self, num: usize) -> usize {
        let items = &self.stack[self.stack.len() - num..];
        items.iter().map(|item| item.depth).max().unwrap_or(0)
    }

    pub(crate) fn pop(&mut self) {
        self.stack.pop();
    }

    pub(crate) fn pop_n(&mut self, num: usize) {
        let len = self.stack.len() - num;
        self.stack.truncate(len);
    }

    pub(crate) fn state_at(&self, i: usize) -> i32 {
        self.stack[self.len() - 1 - i].state
    }

    pub(crate) fn location_at(&self, i: usize) -> &YYLoc {
        &self.stack[self.len() - 1 - i].loc
    }

    pub(crate) fn borrow_value_at(&self, i: usize) -> &YYValue {
        &self.stack[self.len() - 1 - i].value
    }

    pub(crate) fn owned_value_at(&mut self, i: usize) -> YYValue {
        let len = self.len();
        std::mem::take(&mut self.stack[len - 1 - i].value)
    }

    pub(crate) fn len(&self) -> usize {
        self.stack.len()
    }
}

impl std::fmt::Display for YYStack {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let states = self
            .stack
            .iter()
            .map(|e| e.state.to_string())
            .collect::<Vec<String>>()
            .join(" ");
        let values = self
            .stack
            .iter()
            .map(|e| format!("{:?}", e.value))
            .collect::<Vec<String>>()
            .join(" ");
        f.write_fmt(format_args!(
            "Stack now states = {} / values = {:?} ",
            states, values
        ))
    }
}

impl Parser {
    /// Returned by a Bison action in order to stop the parsing process and
    /// return success (true).
    pub(crate) const YYACCEPT: i32 = 0;

    /// Returned by a Bison action in order to stop the parsing process and
    /// return failure (false).
    pub(crate) const YYABORT: i32 = 1;

    /// Returned by a Bison action in order to start error recovery without
    /// printing an error message.
    pub(crate) const YYERROR: i32 = 2;

    /// Internal return codes that are not supported for user semantic
    /// actions.
    pub(crate) const YYERRLAB: i32 = 3;
    pub(crate) const YYNEWSTATE: i32 = 4;
    pub(crate) const YYDEFAULT: i32 = 5;
    pub(crate) const YYREDUCE: i32 = 6;
    pub(crate) const YYERRLAB1: i32 = 7;
    #[allow(dead_code)]
    pub(crate) const YYRETURN: i32 = 8;

    /// Whether error recovery is being done.  In this state, the parser
    /// reads token until it reaches a known state, and then restarts normal
    /// operation.
    #[allow(dead_code)]
    pub(crate) fn recovering(&self) -> bool {
        self.yyerrstatus_ == 0
    }

    // Compute post-reduction state.
    // yystate:   the current state
    // yysym:     the nonterminal to push on the stack
    fn yy_lr_goto_state(&self, yystate: i32, yysym: i32) -> i32 {
        let idx = i32_to_usize(yysym - Self::YYNTOKENS_);
        let yyr = Self::yypgoto_[idx] + yystate;
        if (0..=Self::YYLAST_).contains(&yyr) {
            let yyr = i32_to_usize(yyr);
            if Self::yycheck_[yyr] == yystate {
                return Self::yytable_[yyr];
            }
        }
        Self::yydefgoto_[idx]
    }

    fn yyaction(&mut self, yyn: i32, yystack: &mut YYStack, yylen: &mut usize) -> Result<i32, ()> {
        // If YYLEN is nonzero, implement the default value of the action:
        // '$$ = $1'.  Otherwise, use the top of the stack.
        //
        // Otherwise, the following line sets YYVAL to garbage.
        // This behavior is undocumented and Bison
        // users should not rely upon it.
        #[allow(unused_assignments)]
        let mut yyval: YYValue = YYValue::new_uninitialized();
        let yyloc: YYLoc = make_yylloc(yystack, *yylen);

        self.yy_reduce_print(yyn, yystack);

        match yyn {
              2 =>  /* @1: %empty  */
  /* "src/parser/parse.y":355  */
                    {
                        self.yylexer.lex_state.set(EXPR_BEG);
                        self.current_arg_stack.push(None);
                        self.max_numparam_stack.push(true);

                        yyval = Value::None;
                    },


  3 =>  /* program: @1 top_compstmt  */
  /* "src/parser/parse.y":363  */
                    {
                        let top_compstmt =  MaybeNode::from(yystack.owned_value_at(0));
                        self.result = top_compstmt.map(Box::new);
                        yyval = Value::None;

                        if self.version >= 27 {
                            self.current_arg_stack.pop();
                            self.max_numparam_stack.pop();
                        }
                    },


  4 =>  /* top_compstmt: top_stmts opt_terms  */
  /* "src/parser/parse.y":376  */
                    {
                        // TODO: run void_stmts
                        yyval = Value::MaybeNode(
                            self.builder.compstmt( NodeList::from(yystack.owned_value_at(1)))
                        );
                    },


  5 =>  /* top_stmts: none  */
  /* "src/parser/parse.y":385  */
                    {
                      yyval = Value::NodeList( Box::default() );
                    },


  6 =>  /* top_stmts: top_stmt  */
  /* "src/parser/parse.y":389  */
                    {
                      yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  7 =>  /* top_stmts: top_stmts terms top_stmt  */
  /* "src/parser/parse.y":393  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(2));
                        self.add_statement(&mut nodes,  Node::from(yystack.owned_value_at(0)));
                        yyval = Value::NodeList(nodes);
                    },


  8 =>  /* top_stmts: error top_stmt  */
  /* "src/parser/parse.y":399  */
                    {
                      yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  9 =>  /* top_stmt: stmt  */
  /* "src/parser/parse.y":405  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  10 =>  /* top_stmt: "`BEGIN'" begin_block  */
  /* "src/parser/parse.y":409  */
                    {
                        let BeginBlock { begin_t, body, end_t } =  BeginBlock::from(yystack.owned_value_at(0));
                        yyval = Value::Node(
                            self.builder.preexe( Token::from(yystack.owned_value_at(1)), begin_t, body, end_t)
                        );
                    },


  11 =>  /* begin_block: "{ (tLCURLY)" top_compstmt "}"  */
  /* "src/parser/parse.y":418  */
                    {
                        yyval = Value::new_begin_block(
                            BeginBlock {
                                begin_t:  Token::from(yystack.owned_value_at(2)),
                                body:  MaybeBoxedNode::from(yystack.owned_value_at(1)),
                                end_t:  Token::from(yystack.owned_value_at(0))
                            }
                        );
                    },


  12 =>  /* bodystmt: compstmt opt_rescue k_else compstmt opt_ensure  */
  /* "src/parser/parse.y":433  */
                    {
                        let compound_stmt =  MaybeBoxedNode::from(yystack.owned_value_at(4));
                        let rescue_bodies =  NodeList::from(yystack.owned_value_at(3));
                        self.body_clause = Some(if rescue_bodies.is_empty() { yystack.location_at (2) } else { yystack.location_at (3) }.to_owned());
                        if rescue_bodies.is_empty() && self.version >= 26 {
                            return self.yyerror(yystack.location_at (2), DiagnosticMessage::ElseWithoutRescue {});
                        }

                        let else_ = Some((  Token::from(yystack.owned_value_at(2)),  MaybeBoxedNode::from(yystack.owned_value_at(1)) ));
                        let ensure =  OptEnsure::from(yystack.owned_value_at(0)).map(|ensure| (ensure.ensure_t, ensure.body));

                        yyval = Value::MaybeNode(
                            self.builder.begin_body(
                                compound_stmt,
                                rescue_bodies,
                                else_,
                                ensure
                            )
                        );
                    },


  13 =>  /* bodystmt: compstmt opt_rescue opt_ensure  */
  /* "src/parser/parse.y":456  */
                    {
                        let compound_stmt =  MaybeBoxedNode::from(yystack.owned_value_at(2));
                        let rescue_bodies =  NodeList::from(yystack.owned_value_at(1));
                        let ensure =  OptEnsure::from(yystack.owned_value_at(0)).map(|ensure| (ensure.ensure_t, ensure.body));
                        self.body_clause = if !rescue_bodies.is_empty() {
                            Some(yystack.location_at (1).to_owned())
                        } else {
                            ensure.as_ref().map(|(ensure_t, _)| ensure_t.loc)
                        };

                        yyval = Value::MaybeNode(
                            self.builder.begin_body(
                                compound_stmt,
                                rescue_bodies,
                                None,
                                ensure
                            )
                        );
                    },


  14 =>  /* compstmt: stmts opt_terms  */
  /* "src/parser/parse.y":478  */
                    {
                        // TODO: run void_stmts
                        yyval = Value::MaybeNode(
                            self.builder.compstmt( NodeList::from(yystack.owned_value_at(1)))
                        );
                    },


  15 =>  /* stmts: none  */
  /* "src/parser/parse.y":487  */
                    {
                        yyval = Value::NodeList( Box::default() );
                    },


  16 =>  /* stmts: stmt_or_begin  */
  /* "src/parser/parse.y":491  */
                    {
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  17 =>  /* stmts: stmts terms stmt_or_begin  */
  /* "src/parser/parse.y":495  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(2));
                        self.add_statement(&mut nodes,  Node::from(yystack.owned_value_at(0)));
                        yyval = Value::NodeList(nodes);
                    },


  18 =>  /* stmts: error stmt  */
  /* "src/parser/parse.y":501  */
                    {
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  19 =>  /* stmt_or_begin: stmt  */
  /* "src/parser/parse.y":507  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  20 =>  /* $@2: %empty  */
  /* "src/parser/parse.y":511  */
                    {
                        return self.yyerror(yystack.location_at (0), DiagnosticMessage::BeginNotAtTopLevel {});
                    },


  21 =>  /* stmt_or_begin: "`BEGIN'" $@2 begin_block  */
  /* "src/parser/parse.y":515  */
                    {
                        yyval = Value::None;
                    },


  22 =>  /* @3: %empty  */
  /* "src/parser/parse.y":521  */
                    {
                        self.yylexer.lex_state.set(EXPR_FNAME|EXPR_FITEM);
                        yyval = Value::None;
                    },


  23 =>  /* stmt: "`alias'" fitem @3 fitem  */
  /* "src/parser/parse.y":526  */
                    {
                        yyval = Value::Node(
                            self.builder.alias( Token::from(yystack.owned_value_at(3)),  BoxedNode::from(yystack.owned_value_at(2)),  BoxedNode::from(yystack.owned_value_at(0)))
                        );
                    },


  24 =>  /* stmt: "`alias'" "global variable" "global variable"  */
  /* "src/parser/parse.y":532  */
                    {
                        self.validate_alias_gvar(yystack.location_at (1))?;
                        yyval = Value::Node(
                            self.builder.alias(
                                 Token::from(yystack.owned_value_at(2)),
                                self.builder.gvar( Token::from(yystack.owned_value_at(1))),
                                self.builder.gvar( Token::from(yystack.owned_value_at(0))),
                            )
                        )
                    },


  25 =>  /* stmt: "`alias'" "global variable" "back reference"  */
  /* "src/parser/parse.y":543  */
                    {
                        self.validate_alias_gvar(yystack.location_at (1))?;
                        yyval = Value::Node(
                            self.builder.alias(
                                 Token::from(yystack.owned_value_at(2)),
                                self.builder.gvar( Token::from(yystack.owned_value_at(1))),
                                self.builder.back_ref( Token::from(yystack.owned_value_at(0))),
                            )
                        )
                    },


  26 =>  /* stmt: "`alias'" "global variable" "numbered reference"  */
  /* "src/parser/parse.y":554  */
                    {
                        return self.yyerror(yystack.location_at (0), DiagnosticMessage::AliasNthRef {});
                    },


  27 =>  /* stmt: "`undef'" undef_list  */
  /* "src/parser/parse.y":558  */
                    {
                        yyval = Value::Node(
                            self.builder.undef_method(
                                 Token::from(yystack.owned_value_at(1)),
                                 NodeList::from(yystack.owned_value_at(0))
                            )
                        )
                    },


  28 =>  /* stmt: stmt "`if' modifier" expr_value  */
  /* "src/parser/parse.y":567  */
                    {
                        yyval = Value::Node(
                            self.builder.condition_mod(
                                Some( BoxedNode::from(yystack.owned_value_at(2))),
                                None,
                                 Token::from(yystack.owned_value_at(1)),
                                 BoxedNode::from(yystack.owned_value_at(0)),
                            )
                        );
                    },


  29 =>  /* stmt: stmt "`unless' modifier" expr_value  */
  /* "src/parser/parse.y":578  */
                    {
                        yyval = Value::Node(
                            self.builder.condition_mod(
                                None,
                                Some( BoxedNode::from(yystack.owned_value_at(2))),
                                 Token::from(yystack.owned_value_at(1)),
                                 BoxedNode::from(yystack.owned_value_at(0)),
                            )
                        );
                    },


  30 =>  /* stmt: stmt "`while' modifier" expr_value  */
  /* "src/parser/parse.y":589  */
                    {
                        yyval = Value::Node(
                            self.builder.loop_mod(
                                LoopType::While,
                                 BoxedNode::from(yystack.owned_value_at(2)),
                                 Token::from(yystack.owned_value_at(1)),
                                 BoxedNode::from(yystack.owned_value_at(0)),
                            )
                        );
                    },


  31 =>  /* stmt: stmt "`until' modifier" expr_value  */
  /* "src/parser/parse.y":600  */
                    {
                        yyval = Value::Node(
                            self.builder.loop_mod(
                                LoopType::Until,
                                 BoxedNode::from(yystack.owned_value_at(2)),
                                 Token::from(yystack.owned_value_at(1)),
                                 BoxedNode::from(yystack.owned_value_at(0)),
                            )
                        );
                    },


  32 =>  /* stmt: stmt "`rescue' modifier" stmt  */
  /* "src/parser/parse.y":611  */
                    {
                        let rescue_body = self.builder.rescue_body(
                             Token::from(yystack.owned_value_at(1)),
                            None,
                            None,
                            None,
                            None,
                            Some( BoxedNode::from(yystack.owned_value_at(0)))
                        );

                        yyval = Value::Node(
                            self.builder.begin_body(
                                Some( BoxedNode::from(yystack.owned_value_at(2))),
                                vec![*rescue_body],
                                None,
                                None,
                            ).expect("expected begin_body to return Some (compound_stmt was given)")
                        );
                    },


  33 =>  /* stmt: "`END'" "{ (tLCURLY)" compstmt "}"  */
  /* "src/parser/parse.y":631  */
                    {
                        if self.context.in_def() {
                            self.warn(yystack.location_at (3), DiagnosticMessage::EndInMethod {});
                        }

                        yyval = Value::Node(
                            self.builder.postexe(
                                 Token::from(yystack.owned_value_at(3)),
                                 Token::from(yystack.owned_value_at(2)),
                                 MaybeBoxedNode::from(yystack.owned_value_at(1)),
                                 Token::from(yystack.owned_value_at(0)),
                            )
                        );
                    },


  34 =>  /* stmt: command_asgn  */
  /* "src/parser/parse.y":646  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  35 =>  /* stmt: mlhs "=" command_call  */
  /* "src/parser/parse.y":650  */
                    {
                        let command_call =  BoxedNode::from(yystack.owned_value_at(0));
                        self.value_expr(&command_call)?;

                        yyval = Value::Node(
                            self.builder.multi_assign(
                                 BoxedNode::from(yystack.owned_value_at(2)),
                                 Token::from(yystack.owned_value_at(1)),
                                command_call
                            )
                        );
                    },


  36 =>  /* stmt: lhs "=" mrhs  */
  /* "src/parser/parse.y":663  */
                    {
                        let mrhs = self.builder.array(
                            None,
                             NodeList::from(yystack.owned_value_at(0)),
                            None
                        );
                        self.value_expr(&mrhs)?;

                        yyval = Value::Node(
                            self.builder.assign(
                                 BoxedNode::from(yystack.owned_value_at(2)),
                                 Token::from(yystack.owned_value_at(1)),
                                mrhs
                            )
                        );
                    },


  37 =>  /* stmt: mlhs "=" mrhs_arg "`rescue' modifier" stmt  */
  /* "src/parser/parse.y":680  */
                    {
                        let hoisted = self.version < 27;
                        let rescue_body = self.builder.rescue_body(
                             Token::from(yystack.owned_value_at(1)),
                            None,
                            None,
                            None,
                            None,
                            Some( BoxedNode::from(yystack.owned_value_at(0)))
                        );

                        let mrhs_arg =  BoxedNode::from(yystack.owned_value_at(2));
                        self.value_expr(&mrhs_arg)?;

                        let compound_stmt = if hoisted {
                            self.builder.multi_assign(
                                 BoxedNode::from(yystack.owned_value_at(4)),
                                 Token::from(yystack.owned_value_at(3)),
                                mrhs_arg
                            )
                        } else {
                            mrhs_arg
                        };

                        let begin_body = self.builder.begin_body(
                            Some(compound_stmt),
                            vec![ *rescue_body ],
                            None,
                            None,
                        ).expect("expected begin_body to return Some (compound_stmt was given)");

                        yyval = Value::Node(
                            if hoisted {
                                begin_body
                            } else {
                                self.builder.multi_assign(
                                     BoxedNode::from(yystack.owned_value_at(4)),
                                     Token::from(yystack.owned_value_at(3)),
                                    begin_body
                                )
                            }
                        );
                    },


  38 =>  /* stmt: mlhs "=" mrhs_arg  */
  /* "src/parser/parse.y":724  */
                    {
                        yyval = Value::Node(
                            self.builder.multi_assign(
                                 BoxedNode::from(yystack.owned_value_at(2)),
                                 Token::from(yystack.owned_value_at(1)),
                                 BoxedNode::from(yystack.owned_value_at(0))
                            )
                        );
                    },


  39 =>  /* stmt: expr  */
  /* "src/parser/parse.y":734  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  40 =>  /* command_asgn: lhs "=" command_rhs  */
  /* "src/parser/parse.y":740  */
                    {
                        yyval = Value::Node(
                            self.builder.assign_command(
                                 BoxedNode::from(yystack.owned_value_at(2)),
                                 Token::from(yystack.owned_value_at(1)),
                                 BoxedNode::from(yystack.owned_value_at(0))
                            )?
                        );
                    },


  41 =>  /* command_asgn: var_lhs "operator-assignment" command_rhs  */
  /* "src/parser/parse.y":750  */
                    {
                        yyval = Value::Node(
                            self.builder.op_assign_command(
                                 BoxedNode::from(yystack.owned_value_at(2)),
                                 Token::from(yystack.owned_value_at(1)),
                                 BoxedNode::from(yystack.owned_value_at(0))
                            )?
                        );
                    },


  42 =>  /* command_asgn: primary_value "[ (tLBRACK2)" opt_call_args rbracket "operator-assignment" command_rhs  */
  /* "src/parser/parse.y":760  */
                    {
                        yyval = Value::Node(
                            self.builder.op_assign_command(
                                self.builder.index(
                                     BoxedNode::from(yystack.owned_value_at(5)),
                                     Token::from(yystack.owned_value_at(4)),
                                     NodeList::from(yystack.owned_value_at(3)),
                                     Token::from(yystack.owned_value_at(2))
                                ),
                                 Token::from(yystack.owned_value_at(1)),
                                 BoxedNode::from(yystack.owned_value_at(0))
                            )?
                        );
                    },


  43 =>  /* command_asgn: primary_value call_op "local variable or method" "operator-assignment" command_rhs  */
  /* "src/parser/parse.y":775  */
                    {
                        yyval = Value::Node(
                            self.builder.op_assign_command(
                                self.builder.call_method(
                                    Some( BoxedNode::from(yystack.owned_value_at(4))),
                                    Some( Token::from(yystack.owned_value_at(3))),
                                    Some( Token::from(yystack.owned_value_at(2))),
                                    None,
                                    vec![],
                                    None
                                ),
                                 Token::from(yystack.owned_value_at(1)),
                                 BoxedNode::from(yystack.owned_value_at(0))
                            )?
                        );
                    },


  44 =>  /* command_asgn: primary_value call_op "constant" "operator-assignment" command_rhs  */
  /* "src/parser/parse.y":792  */
                    {
                        yyval = Value::Node(
                            self.builder.op_assign_command(
                                self.builder.call_method(
                                    Some( BoxedNode::from(yystack.owned_value_at(4))),
                                    Some( Token::from(yystack.owned_value_at(3))),
                                    Some( Token::from(yystack.owned_value_at(2))),
                                    None,
                                    vec![],
                                    None
                                ),
                                 Token::from(yystack.owned_value_at(1)),
                                 BoxedNode::from(yystack.owned_value_at(0))
                            )?
                        );
                    },


  45 =>  /* command_asgn: primary_value "::" "constant" "operator-assignment" command_rhs  */
  /* "src/parser/parse.y":809  */
                    {
                        let const_ = self.builder.const_op_assignable(
                            self.builder.const_fetch(
                                 BoxedNode::from(yystack.owned_value_at(4)),
                                 Token::from(yystack.owned_value_at(3)),
                                 Token::from(yystack.owned_value_at(2))
                            )
                        );
                        yyval = Value::Node(
                            self.builder.op_assign_command(
                                const_,
                                 Token::from(yystack.owned_value_at(1)),
                                 BoxedNode::from(yystack.owned_value_at(0))
                            )?
                        );
                    },


  46 =>  /* command_asgn: primary_value "::" "local variable or method" "operator-assignment" command_rhs  */
  /* "src/parser/parse.y":826  */
                    {
                        yyval = Value::Node(
                            self.builder.op_assign_command(
                                self.builder.call_method(
                                    Some( BoxedNode::from(yystack.owned_value_at(4))),
                                    Some( Token::from(yystack.owned_value_at(3))),
                                    Some( Token::from(yystack.owned_value_at(2))),
                                    None,
                                    vec![],
                                    None
                                ),
                                 Token::from(yystack.owned_value_at(1)),
                                 BoxedNode::from(yystack.owned_value_at(0))
                            )?
                        );
                    },


  47 =>  /* command_asgn: endless_command_def  */
  /* "src/parser/parse.y":843  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  48 =>  /* command_asgn: backref "operator-assignment" command_rhs  */
  /* "src/parser/parse.y":847  */
                    {
                        yyval = Value::Node(
                            self.builder.op_assign_command(
                                 BoxedNode::from(yystack.owned_value_at(2)),
                                 Token::from(yystack.owned_value_at(1)),
                                 BoxedNode::from(yystack.owned_value_at(0))
                            )?
                        );
                    },


  49 =>  /* endless_not: "`not'" opt_nl arg  */
  /* "src/parser/parse.y":859  */
                    {
                        yyval = Value::Node(
                            self.builder.not_op(
                                 Token::from(yystack.owned_value_at(2)),
                                None,
                                Some( BoxedNode::from(yystack.owned_value_at(0))),
                                None
                            )?
                        );
                    },


  50 =>  /* endless_not: "`not'" opt_nl arg "`rescue' modifier" arg  */
  /* "src/parser/parse.y":870  */
                    {
                        let rescue_body = self.builder.rescue_body(
                             Token::from(yystack.owned_value_at(1)),
                            None,
                            None,
                            None,
                            None,
                            Some( BoxedNode::from(yystack.owned_value_at(0))),
                        );
                        let value = self.builder.begin_body(
                            Some( BoxedNode::from(yystack.owned_value_at(2))),
                            vec![ *rescue_body ],
                            None,
                            None,
                        );
                        yyval = Value::Node(
                            self.builder.not_op( Token::from(yystack.owned_value_at(4)), None, value, None)?
                        );
                    },


  51 =>  /* endless_command_def: defn_head f_opt_paren_args "=" command  */
  /* "src/parser/parse.y":892  */
                    {
                        self.builder.since(31, yystack.location_at (1))?;
                        let DefnHead { def_t, name_t } =  DefnHead::from(yystack.owned_value_at(3));
                        let TokenWithContext { token: name_t, ctx } = name_t;
                        self.validate_endless_method_name(&name_t)?;

                        yyval = Value::Node(
                            self.builder.def_endless_method(
                                def_t,
                                name_t,
                                 MaybeBoxedNode::from(yystack.owned_value_at(2)),
                                 Token::from(yystack.owned_value_at(1)),
                                Some( BoxedNode::from(yystack.owned_value_at(0))),
                            )?
                        );

                        self.local_pop();
                        self.current_arg_stack.pop();
                        self.context.set_in_def(ctx.in_def());
                    },


  52 =>  /* endless_command_def: defn_head f_opt_paren_args "=" "`not'" opt_nl command  */
  /* "src/parser/parse.y":913  */
                    {
                        self.builder.since(33, yystack.location_at (3))?;
                        let DefnHead { def_t, name_t } =  DefnHead::from(yystack.owned_value_at(5));
                        let TokenWithContext { token: name_t, ctx } = name_t;
                        self.validate_endless_method_name(&name_t)?;

                        yyval = Value::Node(
                            self.builder.def_endless_method(
                                def_t,
                                name_t,
                                 MaybeBoxedNode::from(yystack.owned_value_at(4)),
                                 Token::from(yystack.owned_value_at(3)),
                                Some(self.builder.not_op(
                                     Token::from(yystack.owned_value_at(2)),
                                    None,
                                    Some( BoxedNode::from(yystack.owned_value_at(0))),
                                    None
                                )?),
                            )?
                        );

                        self.local_pop();
                        self.current_arg_stack.pop();
                        self.context.set_in_def(ctx.in_def());
                    },


  53 =>  /* endless_command_def: defn_head f_opt_paren_args "=" command "`rescue' modifier" arg  */
  /* "src/parser/parse.y":939  */
                    {
                        self.builder.since(31, yystack.location_at (3))?;
                        let DefnHead { def_t, name_t } =  DefnHead::from(yystack.owned_value_at(5));
                        let TokenWithContext { token: name_t, ctx } = name_t;
                        self.validate_endless_method_name(&name_t)?;

                        let rescue_body = self.builder.rescue_body(
                             Token::from(yystack.owned_value_at(1)),
                            None,
                            None,
                            None,
                            None,
                            Some( BoxedNode::from(yystack.owned_value_at(0))),
                        );

                        let method_body = self.builder.begin_body(
                            Some( BoxedNode::from(yystack.owned_value_at(2))),
                            vec![ *rescue_body ],
                            None,
                            None,
                        );

                        yyval = Value::Node(
                            self.builder.def_endless_method(
                                def_t,
                                name_t,
                                 MaybeBoxedNode::from(yystack.owned_value_at(4)),
                                 Token::from(yystack.owned_value_at(3)),
                                method_body,
                            )?
                        );

                        self.local_pop();
                        self.current_arg_stack.pop();
                        self.context.set_in_def(ctx.in_def());
                    },


  54 =>  /* endless_command_def: defs_head f_opt_paren_args "=" command  */
  /* "src/parser/parse.y":976  */
                    {
                        self.builder.since(31, yystack.location_at (1))?;
                        let DefsHead { def_t, definee, dot_t, name_t } =  DefsHead::from(yystack.owned_value_at(3));
                        let TokenWithContext { token: name_t, ctx } = name_t;
                        self.validate_endless_method_name(&name_t)?;

                        yyval = Value::Node(
                            self.builder.def_endless_singleton(
                                def_t,
                                definee,
                                dot_t,
                                name_t,
                                 MaybeBoxedNode::from(yystack.owned_value_at(2)),
                                 Token::from(yystack.owned_value_at(1)),
                                Some( BoxedNode::from(yystack.owned_value_at(0))),
                            )?
                        );

                        self.local_pop();
                        self.current_arg_stack.pop();
                        self.context.set_in_def(ctx.in_def());
                    },


  55 =>  /* endless_command_def: defs_head f_opt_paren_args "=" command "`rescue' modifier" arg  */
  /* "src/parser/parse.y":999  */
                    {
                        self.builder.since(31, yystack.location_at (3))?;
                        let DefsHead { def_t, definee, dot_t, name_t } =  DefsHead::from(yystack.owned_value_at(5));
                        let TokenWithContext { token: name_t, ctx } = name_t;
                        self.validate_endless_method_name(&name_t)?;

                        let rescue_body = self.builder.rescue_body(
                             Token::from(yystack.owned_value_at(1)),
                            None,
                            None,
                            None,
                            None,
                            Some( BoxedNode::from(yystack.owned_value_at(0))),
                        );

                        let method_body = self.builder.begin_body(
                            Some( BoxedNode::from(yystack.owned_value_at(2))),
                            vec![ *rescue_body ],
                            None,
                            None,
                        );

                        yyval = Value::Node(
                            self.builder.def_endless_singleton(
                                def_t,
                                definee,
                                dot_t,
                                name_t,
                                 MaybeBoxedNode::from(yystack.owned_value_at(4)),
                                 Token::from(yystack.owned_value_at(3)),
                                method_body,
                            )?
                        );

                        self.local_pop();
                        self.current_arg_stack.pop();
                        self.context.set_in_def(ctx.in_def());
                    },


  56 =>  /* command_rhs: command_call  */
  /* "src/parser/parse.y":1040  */
                    {
                        let command_call =  BoxedNode::from(yystack.owned_value_at(0));
                        self.value_expr(&command_call)?;
                        yyval = Value::Node(command_call);
                    },


  57 =>  /* command_rhs: command_call "`rescue' modifier" stmt  */
  /* "src/parser/parse.y":1046  */
                    {
                        let command_call =  BoxedNode::from(yystack.owned_value_at(2));
                        self.value_expr(&command_call)?;

                        let rescue_body = self.builder.rescue_body(
                             Token::from(yystack.owned_value_at(1)),
                            None,
                            None,
                            None,
                            None,
                            Some( BoxedNode::from(yystack.owned_value_at(0)))
                        );

                        yyval = Value::Node(
                            self.builder.begin_body(
                                Some(command_call),
                                vec![ *rescue_body ],
                                None,
                                None,
                            ).expect("expected begin_body to return Some (compound_stmt was given)")
                        );
                    },


  58 =>  /* command_rhs: command_asgn  */
  /* "src/parser/parse.y":1069  */
                    {
                        let command_asgn =  BoxedNode::from(yystack.owned_value_at(0));
                        if matches!(*command_asgn, Node::OpAsgn(_) | Node::OrAsgn(_) | Node::AndAsgn(_)) {
                            self.builder.since(24, yystack.location_at (0))?;
                        }
                        yyval = Value::Node(command_asgn);
                    },


  59 =>  /* expr: command_call  */
  /* "src/parser/parse.y":1079  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  60 =>  /* expr: expr "`and'" expr  */
  /* "src/parser/parse.y":1083  */
                    {
                        yyval = Value::Node(
                            self.builder.logical_op(
                                LogicalOp::And,
                                 BoxedNode::from(yystack.owned_value_at(2)),
                                 Token::from(yystack.owned_value_at(1)),
                                 BoxedNode::from(yystack.owned_value_at(0))
                            )?
                        );
                    },


  61 =>  /* expr: expr "`or'" expr  */
  /* "src/parser/parse.y":1094  */
                    {
                        yyval = Value::Node(
                            self.builder.logical_op(
                                LogicalOp::Or,
                                 BoxedNode::from(yystack.owned_value_at(2)),
                                 Token::from(yystack.owned_value_at(1)),
                                 BoxedNode::from(yystack.owned_value_at(0))
                            )?
                        );
                    },


  62 =>  /* expr: "`not'" opt_nl expr  */
  /* "src/parser/parse.y":1105  */
                    {
                        yyval = Value::Node(
                            self.builder.not_op(
                                 Token::from(yystack.owned_value_at(2)),
                                None,
                                Some( BoxedNode::from(yystack.owned_value_at(0))),
                                None
                            )?
                        );
                    },


  63 =>  /* expr: "!" command_call  */
  /* "src/parser/parse.y":1116  */
                    {
                        yyval = Value::Node(
                            self.builder.not_op(
                                 Token::from(yystack.owned_value_at(1)),
                                None,
                                Some( BoxedNode::from(yystack.owned_value_at(0))),
                                None
                            )?
                        );
                    },


  64 =>  /* @4: %empty  */
  /* "src/parser/parse.y":1127  */
                    {
                        let arg = match yystack.borrow_value_at(1) {
                            Value::Node(node) => node,
                            other => unreachable!("expected Node, got {:?}", other)
                        };
                        self.value_expr(arg)?;

                        self.yylexer.lex_state.set(EXPR_BEG|EXPR_LABEL);
                        self.yylexer.command_start = false;
                        self.pattern_variables.push();
                        self.pattern_hash_keys.push();

                        yyval = Value::Bool(self.context.in_kwarg());
                        self.context.set_in_kwarg(true);
                    },


  65 =>  /* expr: arg "=>" @4 p_top_expr_body  */
  /* "src/parser/parse.y":1143  */
                    {
                        self.builder.since(30, yystack.location_at (2))?;
                        let pattern =  BoxedNode::from(yystack.owned_value_at(0));
                        self.builder.check_one_line_pattern(&pattern)?;
                        self.pattern_variables.pop();
                        self.pattern_hash_keys.pop();
                        self.context.set_in_kwarg( Bool::from(yystack.owned_value_at(1)));

                        yyval = Value::Node(
                            self.builder.match_pattern(
                                 BoxedNode::from(yystack.owned_value_at(3)),
                                 Token::from(yystack.owned_value_at(2)),
                                pattern
                            )
                        );
                    },


  66 =>  /* @5: %empty  */
  /* "src/parser/parse.y":1160  */
                    {
                        let arg = match yystack.borrow_value_at(1) {
                            Value::Node(node) => node,
                            other => unreachable!("expected Node, got {:?}", other)
                        };
                        self.value_expr(arg)?;

                        self.yylexer.lex_state.set(EXPR_BEG|EXPR_LABEL);
                        self.yylexer.command_start = false;
                        self.pattern_variables.push();
                        self.pattern_hash_keys.push();

                        yyval = Value::Bool(self.context.in_kwarg());
                        self.context.set_in_kwarg(true);
                    },


  67 =>  /* expr: arg "`in'" @5 p_top_expr_body  */
  /* "src/parser/parse.y":1176  */
                    {
                        self.builder.since(27, yystack.location_at (2))?;
                        let pattern =  BoxedNode::from(yystack.owned_value_at(0));
                        self.builder.check_one_line_pattern(&pattern)?;
                        self.pattern_variables.pop();
                        self.pattern_hash_keys.pop();
                        self.context.set_in_kwarg( Bool::from(yystack.owned_value_at(1)));

                        yyval = Value::Node(
                            self.builder.match_pattern_p(
                                 BoxedNode::from(yystack.owned_value_at(3)),
                                 Token::from(yystack.owned_value_at(2)),
                                pattern
                            )
                        );
                    },


  68 =>  /* expr: arg  */
  /* "src/parser/parse.y":1193  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  69 =>  /* def_name: fname  */
  /* "src/parser/parse.y":1199  */
                    {
                        self.local_push();
                        self.current_arg_stack.push(None);

                        yyval = Value::TokenWithContext(
                            Box::new(
                                TokenWithContext {
                                    token:  Token::from(yystack.owned_value_at(0)),
                                    ctx: self.context.dump()
                                }
                            )
                        );

                        self.context.set_in_def(true);
                    },


  70 =>  /* defn_head: k_def def_name  */
  /* "src/parser/parse.y":1217  */
                    {
                        yyval = Value::new_defn_head(
                            DefnHead {
                                def_t:  Token::from(yystack.owned_value_at(1)),
                                name_t:  TokenWithContext::from(yystack.owned_value_at(0))
                            }
                        );
                    },


  71 =>  /* @6: %empty  */
  /* "src/parser/parse.y":1228  */
                    {
                        self.yylexer.lex_state.set(EXPR_FNAME);
                        self.context.set_in_argdef(true);
                        yyval = Value::None;
                    },


  72 =>  /* defs_head: k_def singleton dot_or_colon @6 def_name  */
  /* "src/parser/parse.y":1234  */
                    {
                        self.yylexer.lex_state.set(EXPR_ENDFN|EXPR_LABEL);

                        yyval = Value::new_defs_head(
                            DefsHead {
                                def_t:  Token::from(yystack.owned_value_at(4)),
                                definee:  BoxedNode::from(yystack.owned_value_at(3)),
                                dot_t:  Token::from(yystack.owned_value_at(2)),
                                name_t:  TokenWithContext::from(yystack.owned_value_at(0))
                            }
                        );
                    },


  73 =>  /* expr_value: expr  */
  /* "src/parser/parse.y":1249  */
                    {
                        let expr =  BoxedNode::from(yystack.owned_value_at(0));
                        self.value_expr(&expr)?;
                        yyval = Value::Node(expr);
                    },


  74 =>  /* @7: %empty  */
  /* "src/parser/parse.y":1256  */
                    {
                        self.yylexer.cond.push(true);
                        yyval = Value::None;
                    },


  75 =>  /* expr_value_do: @7 expr_value do  */
  /* "src/parser/parse.y":1261  */
                    {
                        self.yylexer.cond.pop();

                        yyval = Value::new_expr_value_do(
                            ExprValueDo {
                                value:  BoxedNode::from(yystack.owned_value_at(1)),
                                do_t:  Token::from(yystack.owned_value_at(0))
                            }
                        );
                    },


  76 =>  /* command_call: command  */
  /* "src/parser/parse.y":1275  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  77 =>  /* command_call: block_command  */
  /* "src/parser/parse.y":1279  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  78 =>  /* block_command: block_call  */
  /* "src/parser/parse.y":1285  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  79 =>  /* block_command: block_call call_op2 operation2 command_args  */
  /* "src/parser/parse.y":1289  */
                    {
                        yyval = Value::Node(
                            self.builder.call_method(
                                Some( BoxedNode::from(yystack.owned_value_at(3))),
                                Some( Token::from(yystack.owned_value_at(2))),
                                Some( Token::from(yystack.owned_value_at(1))),
                                None,
                                 NodeList::from(yystack.owned_value_at(0)),
                                None
                            )
                        );
                    },


  80 =>  /* @8: %empty  */
  /* "src/parser/parse.y":1304  */
                    {
                        yyval = Value::Context(self.context.dump());
                        self.context.set_in_block(true);
                    },


  81 =>  /* cmd_brace_block: "{ arg" @8 brace_body "}"  */
  /* "src/parser/parse.y":1309  */
                    {
                        self.context.set_in_block( Context::from(yystack.owned_value_at(2)).in_block());
                        let BraceBody { args_type, body } =  BraceBody::from(yystack.owned_value_at(1));
                        yyval = Value::new_cmd_brace_block(
                            CmdBraceBlock {
                                begin_t:  Token::from(yystack.owned_value_at(3)),
                                args_type,
                                body,
                                end_t:  Token::from(yystack.owned_value_at(0))
                            }
                        );
                    },


  82 =>  /* fcall: operation  */
  /* "src/parser/parse.y":1324  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  83 =>  /* command: fcall command_args  */
  /* "src/parser/parse.y":1330  */
                    {
                        yyval = Value::Node(
                            self.builder.call_method(
                                None,
                                None,
                                Some( Token::from(yystack.owned_value_at(1))),
                                None,
                                 NodeList::from(yystack.owned_value_at(0)),
                                None
                            )
                        );
                    },


  84 =>  /* command: fcall command_args cmd_brace_block  */
  /* "src/parser/parse.y":1343  */
                    {
                        let method_call = self.builder.call_method(
                            None,
                            None,
                            Some( Token::from(yystack.owned_value_at(2))),
                            None,
                             NodeList::from(yystack.owned_value_at(1)),
                            None
                        );
                        let CmdBraceBlock { begin_t, args_type, body, end_t } =  CmdBraceBlock::from(yystack.owned_value_at(0));

                        yyval = Value::Node(
                            self.builder.block(
                                method_call,
                                begin_t,
                                args_type,
                                body,
                                end_t
                            )?
                        );
                    },


  85 =>  /* command: primary_value call_op operation2 command_args  */
  /* "src/parser/parse.y":1365  */
                    {
                        yyval = Value::Node(
                            self.builder.call_method(
                                Some( BoxedNode::from(yystack.owned_value_at(3))),
                                Some( Token::from(yystack.owned_value_at(2))),
                                Some( Token::from(yystack.owned_value_at(1))),
                                None,
                                 NodeList::from(yystack.owned_value_at(0)),
                                None
                            )
                        );
                    },


  86 =>  /* command: primary_value call_op operation2 command_args cmd_brace_block  */
  /* "src/parser/parse.y":1378  */
                    {
                        let method_call = self.builder.call_method(
                            Some( BoxedNode::from(yystack.owned_value_at(4))),
                            Some( Token::from(yystack.owned_value_at(3))),
                            Some( Token::from(yystack.owned_value_at(2))),
                            None,
                             NodeList::from(yystack.owned_value_at(1)),
                            None
                        );
                        let CmdBraceBlock { begin_t, args_type, body, end_t } =  CmdBraceBlock::from(yystack.owned_value_at(0));

                        yyval = Value::Node(
                            self.builder.block(
                                method_call,
                                begin_t,
                                args_type,
                                body,
                                end_t
                            )?
                        );
                    },


  87 =>  /* command: primary_value "::" operation2 command_args  */
  /* "src/parser/parse.y":1400  */
                    {
                        yyval = Value::Node(
                            self.builder.call_method(
                                Some( BoxedNode::from(yystack.owned_value_at(3))),
                                Some( Token::from(yystack.owned_value_at(2))),
                                Some( Token::from(yystack.owned_value_at(1))),
                                None,
                                 NodeList::from(yystack.owned_value_at(0)),
                                None
                            )
                        );
                    },


  88 =>  /* command: primary_value "::" operation2 command_args cmd_brace_block  */
  /* "src/parser/parse.y":1413  */
                    {
                        let method_call = self.builder.call_method(
                            Some( BoxedNode::from(yystack.owned_value_at(4))),
                            Some( Token::from(yystack.owned_value_at(3))),
                            Some( Token::from(yystack.owned_value_at(2))),
                            None,
                             NodeList::from(yystack.owned_value_at(1)),
                            None
                        );
                        let CmdBraceBlock { begin_t, args_type, body, end_t } =  CmdBraceBlock::from(yystack.owned_value_at(0));

                        yyval = Value::Node(
                            self.builder.block(
                                method_call,
                                begin_t,
                                args_type,
                                body,
                                end_t
                            )?
                        );
                    },


  89 =>  /* command: "`super'" command_args  */
  /* "src/parser/parse.y":1435  */
                    {
                        yyval = Value::Node(
                            self.builder.keyword_cmd(
                                KeywordCmd::Super,
                                 Token::from(yystack.owned_value_at(1)),
                                None,
                                 NodeList::from(yystack.owned_value_at(0)),
                                None
                            )?
                        );
                    },


  90 =>  /* command: "`yield'" command_args  */
  /* "src/parser/parse.y":1447  */
                    {
                        yyval = Value::Node(
                            self.builder.keyword_cmd(
                                KeywordCmd::Yield,
                                 Token::from(yystack.owned_value_at(1)),
                                None,
                                 NodeList::from(yystack.owned_value_at(0)),
                                None
                            )?
                        );
                    },


  91 =>  /* command: k_return call_args  */
  /* "src/parser/parse.y":1459  */
                    {
                        yyval = Value::Node(
                            self.builder.keyword_cmd(
                                KeywordCmd::Return,
                                 Token::from(yystack.owned_value_at(1)),
                                None,
                                 NodeList::from(yystack.owned_value_at(0)),
                                None
                            )?
                        );
                    },


  92 =>  /* command: "`break'" call_args  */
  /* "src/parser/parse.y":1471  */
                    {
                        yyval = Value::Node(
                            self.builder.keyword_cmd(
                                KeywordCmd::Break,
                                 Token::from(yystack.owned_value_at(1)),
                                None,
                                 NodeList::from(yystack.owned_value_at(0)),
                                None
                            )?
                        );
                    },


  93 =>  /* command: "`next'" call_args  */
  /* "src/parser/parse.y":1483  */
                    {
                        yyval = Value::Node(
                            self.builder.keyword_cmd(
                                KeywordCmd::Next,
                                 Token::from(yystack.owned_value_at(1)),
                                None,
                                 NodeList::from(yystack.owned_value_at(0)),
                                None
                            )?
                        );
                    },


  94 =>  /* mlhs: mlhs_basic  */
  /* "src/parser/parse.y":1497  */
                    {
                        yyval = Value::Node(
                            self.builder.multi_lhs(
                                None,
                                 NodeList::from(yystack.owned_value_at(0)),
                                None
                            )
                        );
                    },


  95 =>  /* mlhs: "(" mlhs_inner rparen  */
  /* "src/parser/parse.y":1507  */
                    {
                        yyval = Value::Node(
                            self.builder.begin(
                                 Token::from(yystack.owned_value_at(2)),
                                Some( BoxedNode::from(yystack.owned_value_at(1))),
                                 Token::from(yystack.owned_value_at(0))
                            )
                        );
                    },


  96 =>  /* mlhs_inner: mlhs_basic  */
  /* "src/parser/parse.y":1519  */
                    {
                        yyval = Value::Node(
                            self.builder.multi_lhs(
                                None,
                                 NodeList::from(yystack.owned_value_at(0)),
                                None
                            )
                        );
                    },


  97 =>  /* mlhs_inner: "(" mlhs_inner rparen  */
  /* "src/parser/parse.y":1529  */
                    {
                        yyval = Value::Node(
                            self.builder.begin(
                                 Token::from(yystack.owned_value_at(2)),
                                Some( BoxedNode::from(yystack.owned_value_at(1))),
                                 Token::from(yystack.owned_value_at(0))
                            )
                        );
                    },


  98 =>  /* mlhs_basic: mlhs_head  */
  /* "src/parser/parse.y":1541  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  99 =>  /* mlhs_basic: mlhs_head mlhs_item  */
  /* "src/parser/parse.y":1545  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(1));
                        nodes.push(  Node::from(yystack.owned_value_at(0)) );
                        yyval = Value::NodeList(nodes);
                    },


  100 =>  /* mlhs_basic: mlhs_head "*" mlhs_node  */
  /* "src/parser/parse.y":1551  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(2));
                        let mlhs_node = *self.builder.splat( Token::from(yystack.owned_value_at(1)), Some( BoxedNode::from(yystack.owned_value_at(0))));
                        nodes.push(mlhs_node);
                        yyval = Value::NodeList(nodes);
                    },


  101 =>  /* mlhs_basic: mlhs_head "*" mlhs_node "," mlhs_post  */
  /* "src/parser/parse.y":1558  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(4));
                        let mlhs_node = *self.builder.splat( Token::from(yystack.owned_value_at(3)), Some( BoxedNode::from(yystack.owned_value_at(2))));
                        let mut mlhs_post =  NodeList::from(yystack.owned_value_at(0));

                        nodes.reserve(1 + mlhs_post.len());
                        nodes.push(mlhs_node);
                        nodes.append(&mut mlhs_post);

                        yyval = Value::NodeList(nodes);
                    },


  102 =>  /* mlhs_basic: mlhs_head "*"  */
  /* "src/parser/parse.y":1570  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(1));
                        let splat = *self.builder.splat( Token::from(yystack.owned_value_at(0)), None);
                        nodes.push(splat);
                        yyval = Value::NodeList(nodes);
                    },


  103 =>  /* mlhs_basic: mlhs_head "*" "," mlhs_post  */
  /* "src/parser/parse.y":1577  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(3));
                        let splat = *self.builder.splat( Token::from(yystack.owned_value_at(2)), None);
                        let mut mlhs_post =  NodeList::from(yystack.owned_value_at(0));

                        nodes.reserve(1 + mlhs_post.len());
                        nodes.push(splat);
                        nodes.append(&mut mlhs_post);

                        yyval = Value::NodeList(nodes);
                    },


  104 =>  /* mlhs_basic: "*" mlhs_node  */
  /* "src/parser/parse.y":1589  */
                    {
                        yyval = Value::NodeList(
                            Box::new(
                                vec![
                                    *self.builder.splat(
                                         Token::from(yystack.owned_value_at(1)),
                                        Some( BoxedNode::from(yystack.owned_value_at(0)))
                                    )
                                ]
                            )
                        );
                    },


  105 =>  /* mlhs_basic: "*" mlhs_node "," mlhs_post  */
  /* "src/parser/parse.y":1602  */
                    {
                        let splat = *self.builder.splat( Token::from(yystack.owned_value_at(3)), Some( BoxedNode::from(yystack.owned_value_at(2))));
                        let mut mlhs_post =  NodeList::from(yystack.owned_value_at(0));

                        let mut nodes = Box::new(Vec::with_capacity(1 + mlhs_post.len()));
                        nodes.push(splat);
                        nodes.append(&mut mlhs_post);

                        yyval = Value::NodeList(nodes);
                    },


  106 =>  /* mlhs_basic: "*"  */
  /* "src/parser/parse.y":1613  */
                    {
                        yyval = Value::NodeList(
                            Box::new(
                                vec![
                                    *self.builder.splat(
                                         Token::from(yystack.owned_value_at(0)),
                                        None
                                    )
                                ]
                            )
                        );
                    },


  107 =>  /* mlhs_basic: "*" "," mlhs_post  */
  /* "src/parser/parse.y":1626  */
                    {
                        let splat = *self.builder.splat( Token::from(yystack.owned_value_at(2)), None);
                        let mut mlhs_post =  NodeList::from(yystack.owned_value_at(0));

                        let mut nodes = Box::new(Vec::with_capacity(1 + mlhs_post.len()));
                        nodes.push(splat);
                        nodes.append(&mut mlhs_post);

                        yyval = Value::NodeList(nodes);
                    },


  108 =>  /* mlhs_item: mlhs_node  */
  /* "src/parser/parse.y":1639  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  109 =>  /* mlhs_item: "(" mlhs_inner rparen  */
  /* "src/parser/parse.y":1643  */
                    {
                        yyval = Value::Node(
                            self.builder.begin(
                                 Token::from(yystack.owned_value_at(2)),
                                Some( BoxedNode::from(yystack.owned_value_at(1))),
                                 Token::from(yystack.owned_value_at(0))
                            )
                        );
                    },


  110 =>  /* mlhs_head: mlhs_item ","  */
  /* "src/parser/parse.y":1655  */
                    {
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(1)) ]) );
                    },


  111 =>  /* mlhs_head: mlhs_head mlhs_item ","  */
  /* "src/parser/parse.y":1659  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(2));
                        nodes.push(  Node::from(yystack.owned_value_at(1)) );
                        yyval = Value::NodeList(nodes);
                    },


  112 =>  /* mlhs_post: mlhs_item  */
  /* "src/parser/parse.y":1667  */
                    {
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  113 =>  /* mlhs_post: mlhs_post "," mlhs_item  */
  /* "src/parser/parse.y":1671  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(2));
                        nodes.push(  Node::from(yystack.owned_value_at(0)) );
                        yyval = Value::NodeList(nodes);
                    },


  114 =>  /* mlhs_node: user_variable  */
  /* "src/parser/parse.y":1679  */
                    {
                        yyval = Value::Node(
                            self.builder.assignable( BoxedNode::from(yystack.owned_value_at(0)))?
                        );
                    },


  115 =>  /* mlhs_node: keyword_variable  */
  /* "src/parser/parse.y":1685  */
                    {
                        yyval = Value::Node(
                            self.builder.assignable( BoxedNode::from(yystack.owned_value_at(0)))?
                        );
                    },


  116 =>  /* mlhs_node: primary_value "[ (tLBRACK2)" opt_call_args rbracket  */
  /* "src/parser/parse.y":1691  */
                    {
                        yyval = Value::Node(
                            self.builder.index_asgn(
                                 BoxedNode::from(yystack.owned_value_at(3)),
                                 Token::from(yystack.owned_value_at(2)),
                                 NodeList::from(yystack.owned_value_at(1)),
                                 Token::from(yystack.owned_value_at(0))
                            )?
                        );
                    },


  117 =>  /* mlhs_node: primary_value call_op "local variable or method"  */
  /* "src/parser/parse.y":1702  */
                    {
                        let op_t =  Token::from(yystack.owned_value_at(1));
                        if op_t.token_type == Lexer::tANDDOT && self.version >= 27 {
                            return self.yyerror(yystack.location_at (1), DiagnosticMessage::CsendInsideMasgn {});
                        }

                        yyval = Value::Node(
                            self.builder.attr_asgn(
                                 BoxedNode::from(yystack.owned_value_at(2)),
                                op_t,
                                 Token::from(yystack.owned_value_at(0))
                            )
                        );
                    },


  118 =>  /* mlhs_node: primary_value "::" "local variable or method"  */
  /* "src/parser/parse.y":1717  */
                    {
                        yyval = Value::Node(
                            self.builder.attr_asgn(
                                 BoxedNode::from(yystack.owned_value_at(2)),
                                 Token::from(yystack.owned_value_at(1)),
                                 Token::from(yystack.owned_value_at(0))
                            )
                        );
                    },


  119 =>  /* mlhs_node: primary_value call_op "constant"  */
  /* "src/parser/parse.y":1727  */
                    {
                        let op_t =  Token::from(yystack.owned_value_at(1));
                        if op_t.token_type == Lexer::tANDDOT && self.version >= 27 {
                            return self.yyerror(yystack.location_at (1), DiagnosticMessage::CsendInsideMasgn {});
                        }

                        yyval = Value::Node(
                            self.builder.attr_asgn(
                                 BoxedNode::from(yystack.owned_value_at(2)),
                                op_t,
                                 Token::from(yystack.owned_value_at(0))
                            )
                        );
                    },


  120 =>  /* mlhs_node: primary_value "::" "constant"  */
  /* "src/parser/parse.y":1742  */
                    {
                        yyval = Value::Node(
                            self.builder.assignable(
                                self.builder.const_fetch(
                                     BoxedNode::from(yystack.owned_value_at(2)),
                                     Token::from(yystack.owned_value_at(1)),
                                     Token::from(yystack.owned_value_at(0))
                                )
                            )?
                        );
                    },


  121 =>  /* mlhs_node: ":: at EXPR_BEG" "constant"  */
  /* "src/parser/parse.y":1754  */
                    {
                        yyval = Value::Node(
                            self.builder.assignable(
                                self.builder.const_global(
                                     Token::from(yystack.owned_value_at(1)),
                                     Token::from(yystack.owned_value_at(0))
                                )
                            )?
                        );
                    },


  122 =>  /* mlhs_node: backref  */
  /* "src/parser/parse.y":1765  */
                    {
                        yyval = Value::Node(
                            self.builder.assignable(
                                 BoxedNode::from(yystack.owned_value_at(0))
                            )?
                        );
                    },


  123 =>  /* lhs: user_variable  */
  /* "src/parser/parse.y":1775  */
                    {
                        yyval = Value::Node(
                            self.builder.assignable( BoxedNode::from(yystack.owned_value_at(0)))?
                        );
                    },


  124 =>  /* lhs: keyword_variable  */
  /* "src/parser/parse.y":1781  */
                    {
                        yyval = Value::Node(
                            self.builder.assignable( BoxedNode::from(yystack.owned_value_at(0)))?
                        );
                    },


  125 =>  /* lhs: primary_value "[ (tLBRACK2)" opt_call_args rbracket  */
  /* "src/parser/parse.y":1787  */
                    {
                        yyval = Value::Node(
                            self.builder.index_asgn(
                                 BoxedNode::from(yystack.owned_value_at(3)),
                                 Token::from(yystack.owned_value_at(2)),
                                 NodeList::from(yystack.owned_value_at(1)),
                                 Token::from(yystack.owned_value_at(0))
                            )?
                        )
                    },


  126 =>  /* lhs: primary_value call_op "local variable or method"  */
  /* "src/parser/parse.y":1798  */
                    {
                        yyval = Value::Node(
                            self.builder.attr_asgn(
                                 BoxedNode::from(yystack.owned_value_at(2)),
                                 Token::from(yystack.owned_value_at(1)),
                                 Token::from(yystack.owned_value_at(0))
                            )
                        );
                    },


  127 =>  /* lhs: primary_value "::" "local variable or method"  */
  /* "src/parser/parse.y":1808  */
                    {
                        yyval = Value::Node(
                            self.builder.attr_asgn(
                                 BoxedNode::from(yystack.owned_value_at(2)),
                                 Token::from(yystack.owned_value_at(1)),
                                 Token::from(yystack.owned_value_at(0))
                            )
                        );
                    },


  128 =>  /* lhs: primary_value call_op "constant"  */
  /* "src/parser/parse.y":1818  */
                    {
                        yyval = Value::Node(
                            self.builder.attr_asgn(
                                 BoxedNode::from(yystack.owned_value_at(2)),
                                 Token::from(yystack.owned_value_at(1)),
                                 Token::from(yystack.owned_value_at(0))
                            )
                        );
                    },


  129 =>  /* lhs: primary_value "::" "constant"  */
  /* "src/parser/parse.y":1828  */
                    {
                        yyval = Value::Node(
                            self.builder.assignable(
                                self.builder.const_fetch(
                                     BoxedNode::from(yystack.owned_value_at(2)),
                                     Token::from(yystack.owned_value_at(1)),
                                     Token::from(yystack.owned_value_at(0)),
                                )
                            )?
                        );
                    },


  130 =>  /* lhs: ":: at EXPR_BEG" "constant"  */
  /* "src/parser/parse.y":1840  */
                    {
                        yyval = Value::Node(
                            self.builder.assignable(
                                self.builder.const_global(
                                     Token::from(yystack.owned_value_at(1)),
                                     Token::from(yystack.owned_value_at(0)),
                                )
                            )?
                        );
                    },


  131 =>  /* lhs: backref  */
  /* "src/parser/parse.y":1851  */
                    {
                        yyval = Value::Node(
                            self.builder.assignable(
                                 BoxedNode::from(yystack.owned_value_at(0))
                            )?
                        );
                    },


  132 =>  /* cname: "local variable or method"  */
  /* "src/parser/parse.y":1861  */
                    {
                        return self.yyerror(yystack.location_at (0), DiagnosticMessage::ClassOrModuleNameMustBeConstant {});
                    },


  133 =>  /* cname: "constant"  */
  /* "src/parser/parse.y":1865  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  134 =>  /* cpath: ":: at EXPR_BEG" cname  */
  /* "src/parser/parse.y":1871  */
                    {
                        yyval = Value::Node(
                            self.builder.const_global( Token::from(yystack.owned_value_at(1)),  Token::from(yystack.owned_value_at(0)))
                        );
                    },


  135 =>  /* cpath: cname  */
  /* "src/parser/parse.y":1877  */
                    {
                        yyval = Value::Node(
                            self.builder.const_( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  136 =>  /* cpath: primary_value "::" cname  */
  /* "src/parser/parse.y":1883  */
                    {
                        yyval = Value::Node(
                            self.builder.const_fetch(
                                 BoxedNode::from(yystack.owned_value_at(2)),
                                 Token::from(yystack.owned_value_at(1)),
                                 Token::from(yystack.owned_value_at(0)),
                            )
                        );
                    },


  137 =>  /* fname: "local variable or method"  */
  /* "src/parser/parse.y":1895  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  138 =>  /* fname: "constant"  */
  /* "src/parser/parse.y":1899  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  139 =>  /* fname: "method"  */
  /* "src/parser/parse.y":1903  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  140 =>  /* fname: op  */
  /* "src/parser/parse.y":1907  */
                    {
                        self.yylexer.lex_state.set(EXPR_ENDFN);
                        yyval =  yystack.owned_value_at(0);
                    },


  141 =>  /* fname: reswords  */
  /* "src/parser/parse.y":1912  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  142 =>  /* fitem: fname  */
  /* "src/parser/parse.y":1918  */
                    {
                        yyval = Value::Node(
                            self.builder.symbol_internal( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  143 =>  /* fitem: symbol  */
  /* "src/parser/parse.y":1924  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  144 =>  /* undef_list: fitem  */
  /* "src/parser/parse.y":1930  */
                    {
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  145 =>  /* @9: %empty  */
  /* "src/parser/parse.y":1934  */
                    {
                        self.yylexer.lex_state.set(EXPR_FNAME|EXPR_FITEM);
                        yyval = Value::None;
                    },


  146 =>  /* undef_list: undef_list "," @9 fitem  */
  /* "src/parser/parse.y":1939  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(3));
                        nodes.push(  Node::from(yystack.owned_value_at(0)) );
                        yyval = Value::NodeList(nodes);
                    },


  147 =>  /* op: "|"  */
  /* "src/parser/parse.y":1946  */
                             { yyval =  yystack.owned_value_at(0); },


  148 =>  /* op: "^"  */
  /* "src/parser/parse.y":1947  */
                             { yyval =  yystack.owned_value_at(0); },


  149 =>  /* op: "& (tAMPER2)"  */
  /* "src/parser/parse.y":1948  */
                             { yyval =  yystack.owned_value_at(0); },


  150 =>  /* op: "<=>"  */
  /* "src/parser/parse.y":1949  */
                             { yyval =  yystack.owned_value_at(0); },


  151 =>  /* op: "=="  */
  /* "src/parser/parse.y":1950  */
                             { yyval =  yystack.owned_value_at(0); },


  152 =>  /* op: "==="  */
  /* "src/parser/parse.y":1951  */
                             { yyval =  yystack.owned_value_at(0); },


  153 =>  /* op: "=~"  */
  /* "src/parser/parse.y":1952  */
                             { yyval =  yystack.owned_value_at(0); },


  154 =>  /* op: "!~"  */
  /* "src/parser/parse.y":1953  */
                             { yyval =  yystack.owned_value_at(0); },


  155 =>  /* op: ">"  */
  /* "src/parser/parse.y":1954  */
                             { yyval =  yystack.owned_value_at(0); },


  156 =>  /* op: ">="  */
  /* "src/parser/parse.y":1955  */
                             { yyval =  yystack.owned_value_at(0); },


  157 =>  /* op: "<"  */
  /* "src/parser/parse.y":1956  */
                             { yyval =  yystack.owned_value_at(0); },


  158 =>  /* op: "<="  */
  /* "src/parser/parse.y":1957  */
                             { yyval =  yystack.owned_value_at(0); },


  159 =>  /* op: "!="  */
  /* "src/parser/parse.y":1958  */
                             { yyval =  yystack.owned_value_at(0); },


  160 =>  /* op: "<<"  */
  /* "src/parser/parse.y":1959  */
                             { yyval =  yystack.owned_value_at(0); },


  161 =>  /* op: ">>"  */
  /* "src/parser/parse.y":1960  */
                             { yyval =  yystack.owned_value_at(0); },


  162 =>  /* op: "+"  */
  /* "src/parser/parse.y":1961  */
                             { yyval =  yystack.owned_value_at(0); },


  163 =>  /* op: "-"  */
  /* "src/parser/parse.y":1962  */
                             { yyval =  yystack.owned_value_at(0); },


  164 =>  /* op: "* (tSTAR2)"  */
  /* "src/parser/parse.y":1963  */
                             { yyval =  yystack.owned_value_at(0); },


  165 =>  /* op: "*"  */
  /* "src/parser/parse.y":1964  */
                             { yyval =  yystack.owned_value_at(0); },


  166 =>  /* op: "/"  */
  /* "src/parser/parse.y":1965  */
                             { yyval =  yystack.owned_value_at(0); },


  167 =>  /* op: "%"  */
  /* "src/parser/parse.y":1966  */
                             { yyval =  yystack.owned_value_at(0); },


  168 =>  /* op: "**"  */
  /* "src/parser/parse.y":1967  */
                             { yyval =  yystack.owned_value_at(0); },


  169 =>  /* op: "**arg"  */
  /* "src/parser/parse.y":1968  */
                             { yyval =  yystack.owned_value_at(0); },


  170 =>  /* op: "!"  */
  /* "src/parser/parse.y":1969  */
                             { yyval =  yystack.owned_value_at(0); },


  171 =>  /* op: "~"  */
  /* "src/parser/parse.y":1970  */
                             { yyval =  yystack.owned_value_at(0); },


  172 =>  /* op: "unary+"  */
  /* "src/parser/parse.y":1971  */
                             { yyval =  yystack.owned_value_at(0); },


  173 =>  /* op: "unary-"  */
  /* "src/parser/parse.y":1972  */
                             { yyval =  yystack.owned_value_at(0); },


  174 =>  /* op: "[]"  */
  /* "src/parser/parse.y":1973  */
                             { yyval =  yystack.owned_value_at(0); },


  175 =>  /* op: "[]="  */
  /* "src/parser/parse.y":1974  */
                             { yyval =  yystack.owned_value_at(0); },


  176 =>  /* op: "`"  */
  /* "src/parser/parse.y":1975  */
                             { yyval =  yystack.owned_value_at(0); },


  177 =>  /* reswords: "`__LINE__'"  */
  /* "src/parser/parse.y":1978  */
                                { yyval =  yystack.owned_value_at(0); },


  178 =>  /* reswords: "`__FILE__'"  */
  /* "src/parser/parse.y":1979  */
                                { yyval =  yystack.owned_value_at(0); },


  179 =>  /* reswords: "`__ENCODING__'"  */
  /* "src/parser/parse.y":1980  */
                                { yyval =  yystack.owned_value_at(0); },


  180 =>  /* reswords: "`BEGIN'"  */
  /* "src/parser/parse.y":1981  */
                                { yyval =  yystack.owned_value_at(0); },


  181 =>  /* reswords: "`END'"  */
  /* "src/parser/parse.y":1982  */
                                { yyval =  yystack.owned_value_at(0); },


  182 =>  /* reswords: "`alias'"  */
  /* "src/parser/parse.y":1983  */
                                { yyval =  yystack.owned_value_at(0); },


  183 =>  /* reswords: "`and'"  */
  /* "src/parser/parse.y":1984  */
                                { yyval =  yystack.owned_value_at(0); },


  184 =>  /* reswords: "`begin'"  */
  /* "src/parser/parse.y":1985  */
                                { yyval =  yystack.owned_value_at(0); },


  185 =>  /* reswords: "`break'"  */
  /* "src/parser/parse.y":1986  */
                                { yyval =  yystack.owned_value_at(0); },


  186 =>  /* reswords: "`case'"  */
  /* "src/parser/parse.y":1987  */
                                { yyval =  yystack.owned_value_at(0); },


  187 =>  /* reswords: "`class'"  */
  /* "src/parser/parse.y":1988  */
                                { yyval =  yystack.owned_value_at(0); },


  188 =>  /* reswords: "`def'"  */
  /* "src/parser/parse.y":1989  */
                                { yyval =  yystack.owned_value_at(0); },


  189 =>  /* reswords: "`defined?'"  */
  /* "src/parser/parse.y":1990  */
                                { yyval =  yystack.owned_value_at(0); },


  190 =>  /* reswords: "`do'"  */
  /* "src/parser/parse.y":1991  */
                                { yyval =  yystack.owned_value_at(0); },


  191 =>  /* reswords: "`else'"  */
  /* "src/parser/parse.y":1992  */
                                { yyval =  yystack.owned_value_at(0); },


  192 =>  /* reswords: "`elsif'"  */
  /* "src/parser/parse.y":1993  */
                                { yyval =  yystack.owned_value_at(0); },


  193 =>  /* reswords: "`end'"  */
  /* "src/parser/parse.y":1994  */
                                { yyval =  yystack.owned_value_at(0); },


  194 =>  /* reswords: "`ensure'"  */
  /* "src/parser/parse.y":1995  */
                                { yyval =  yystack.owned_value_at(0); },


  195 =>  /* reswords: "`false'"  */
  /* "src/parser/parse.y":1996  */
                                { yyval =  yystack.owned_value_at(0); },


  196 =>  /* reswords: "`for'"  */
  /* "src/parser/parse.y":1997  */
                                { yyval =  yystack.owned_value_at(0); },


  197 =>  /* reswords: "`in'"  */
  /* "src/parser/parse.y":1998  */
                                { yyval =  yystack.owned_value_at(0); },


  198 =>  /* reswords: "`module'"  */
  /* "src/parser/parse.y":1999  */
                                { yyval =  yystack.owned_value_at(0); },


  199 =>  /* reswords: "`next'"  */
  /* "src/parser/parse.y":2000  */
                                { yyval =  yystack.owned_value_at(0); },


  200 =>  /* reswords: "`nil'"  */
  /* "src/parser/parse.y":2001  */
                                { yyval =  yystack.owned_value_at(0); },


  201 =>  /* reswords: "`not'"  */
  /* "src/parser/parse.y":2002  */
                                { yyval =  yystack.owned_value_at(0); },


  202 =>  /* reswords: "`or'"  */
  /* "src/parser/parse.y":2003  */
                                { yyval =  yystack.owned_value_at(0); },


  203 =>  /* reswords: "`redo'"  */
  /* "src/parser/parse.y":2004  */
                                { yyval =  yystack.owned_value_at(0); },


  204 =>  /* reswords: "`rescue'"  */
  /* "src/parser/parse.y":2005  */
                                { yyval =  yystack.owned_value_at(0); },


  205 =>  /* reswords: "`retry'"  */
  /* "src/parser/parse.y":2006  */
                                { yyval =  yystack.owned_value_at(0); },


  206 =>  /* reswords: "`return'"  */
  /* "src/parser/parse.y":2007  */
                                { yyval =  yystack.owned_value_at(0); },


  207 =>  /* reswords: "`self'"  */
  /* "src/parser/parse.y":2008  */
                                { yyval =  yystack.owned_value_at(0); },


  208 =>  /* reswords: "`super'"  */
  /* "src/parser/parse.y":2009  */
                                { yyval =  yystack.owned_value_at(0); },


  209 =>  /* reswords: "`then'"  */
  /* "src/parser/parse.y":2010  */
                                { yyval =  yystack.owned_value_at(0); },


  210 =>  /* reswords: "`true'"  */
  /* "src/parser/parse.y":2011  */
                                { yyval =  yystack.owned_value_at(0); },


  211 =>  /* reswords: "`undef'"  */
  /* "src/parser/parse.y":2012  */
                                { yyval =  yystack.owned_value_at(0); },


  212 =>  /* reswords: "`when'"  */
  /* "src/parser/parse.y":2013  */
                                { yyval =  yystack.owned_value_at(0); },


  213 =>  /* reswords: "`yield'"  */
  /* "src/parser/parse.y":2014  */
                                { yyval =  yystack.owned_value_at(0); },


  214 =>  /* reswords: "`if'"  */
  /* "src/parser/parse.y":2015  */
                                { yyval =  yystack.owned_value_at(0); },


  215 =>  /* reswords: "`unless'"  */
  /* "src/parser/parse.y":2016  */
                                { yyval =  yystack.owned_value_at(0); },


  216 =>  /* reswords: "`while'"  */
  /* "src/parser/parse.y":2017  */
                                { yyval =  yystack.owned_value_at(0); },


  217 =>  /* reswords: "`until'"  */
  /* "src/parser/parse.y":2018  */
                                { yyval =  yystack.owned_value_at(0); },


  218 =>  /* arg: lhs "=" arg_rhs  */
  /* "src/parser/parse.y":2022  */
                    {
                        yyval = Value::Node(
                            self.builder.assign(
                                 BoxedNode::from(yystack.owned_value_at(2)),
                                 Token::from(yystack.owned_value_at(1)),
                                 BoxedNode::from(yystack.owned_value_at(0))
                            )
                        );
                    },


  219 =>  /* arg: var_lhs "operator-assignment" arg_rhs  */
  /* "src/parser/parse.y":2032  */
                    {
                        yyval = Value::Node(
                            self.builder.op_assign_value(
                                 BoxedNode::from(yystack.owned_value_at(2)),
                                 Token::from(yystack.owned_value_at(1)),
                                 BoxedNode::from(yystack.owned_value_at(0))
                            )?
                        );
                    },


  220 =>  /* arg: primary_value "[ (tLBRACK2)" opt_call_args rbracket "operator-assignment" arg_rhs  */
  /* "src/parser/parse.y":2042  */
                    {
                        yyval = Value::Node(
                            self.builder.op_assign(
                                self.builder.index(
                                     BoxedNode::from(yystack.owned_value_at(5)),
                                     Token::from(yystack.owned_value_at(4)),
                                     NodeList::from(yystack.owned_value_at(3)),
                                     Token::from(yystack.owned_value_at(2))
                                ),
                                 Token::from(yystack.owned_value_at(1)),
                                 BoxedNode::from(yystack.owned_value_at(0))
                            )?
                        );
                    },


  221 =>  /* arg: primary_value call_op "local variable or method" "operator-assignment" arg_rhs  */
  /* "src/parser/parse.y":2057  */
                    {
                        yyval = Value::Node(
                            self.builder.op_assign(
                                self.builder.call_method(
                                    Some( BoxedNode::from(yystack.owned_value_at(4))),
                                    Some( Token::from(yystack.owned_value_at(3))),
                                    Some( Token::from(yystack.owned_value_at(2))),
                                    None,
                                    vec![],
                                    None
                                ),
                                 Token::from(yystack.owned_value_at(1)),
                                 BoxedNode::from(yystack.owned_value_at(0))
                            )?
                        );
                    },


  222 =>  /* arg: primary_value call_op "constant" "operator-assignment" arg_rhs  */
  /* "src/parser/parse.y":2074  */
                    {
                        yyval = Value::Node(
                            self.builder.op_assign(
                                self.builder.call_method(
                                    Some( BoxedNode::from(yystack.owned_value_at(4))),
                                    Some( Token::from(yystack.owned_value_at(3))),
                                    Some( Token::from(yystack.owned_value_at(2))),
                                    None,
                                    vec![],
                                    None
                                ),
                                 Token::from(yystack.owned_value_at(1)),
                                 BoxedNode::from(yystack.owned_value_at(0))
                            )?
                        );
                    },


  223 =>  /* arg: primary_value "::" "local variable or method" "operator-assignment" arg_rhs  */
  /* "src/parser/parse.y":2091  */
                    {
                        yyval = Value::Node(
                            self.builder.op_assign(
                                self.builder.call_method(
                                    Some( BoxedNode::from(yystack.owned_value_at(4))),
                                    Some( Token::from(yystack.owned_value_at(3))),
                                    Some( Token::from(yystack.owned_value_at(2))),
                                    None,
                                    vec![],
                                    None
                                ),
                                 Token::from(yystack.owned_value_at(1)),
                                 BoxedNode::from(yystack.owned_value_at(0))
                            )?
                        );
                    },


  224 =>  /* arg: primary_value "::" "constant" "operator-assignment" arg_rhs  */
  /* "src/parser/parse.y":2108  */
                    {
                        let const_ = self.builder.const_op_assignable(
                            self.builder.const_fetch(
                                 BoxedNode::from(yystack.owned_value_at(4)),
                                 Token::from(yystack.owned_value_at(3)),
                                 Token::from(yystack.owned_value_at(2))
                            )
                        );
                        yyval = Value::Node(
                            self.builder.op_assign(
                                const_,
                                 Token::from(yystack.owned_value_at(1)),
                                 BoxedNode::from(yystack.owned_value_at(0))
                            )?
                        );
                    },


  225 =>  /* arg: ":: at EXPR_BEG" "constant" "operator-assignment" arg_rhs  */
  /* "src/parser/parse.y":2125  */
                    {
                        let const_ = self.builder.const_op_assignable(
                            self.builder.const_global(
                                 Token::from(yystack.owned_value_at(3)),
                                 Token::from(yystack.owned_value_at(2))
                            )
                        );
                        yyval = Value::Node(
                            self.builder.op_assign(
                                const_,
                                 Token::from(yystack.owned_value_at(1)),
                                 BoxedNode::from(yystack.owned_value_at(0))
                            )?
                        );
                    },


  226 =>  /* arg: backref "operator-assignment" arg_rhs  */
  /* "src/parser/parse.y":2141  */
                    {
                        yyval = Value::Node(
                            self.builder.op_assign(
                                 BoxedNode::from(yystack.owned_value_at(2)),
                                 Token::from(yystack.owned_value_at(1)),
                                 BoxedNode::from(yystack.owned_value_at(0))
                            )?
                        );
                    },


  227 =>  /* arg: arg ".." arg  */
  /* "src/parser/parse.y":2151  */
                    {
                        let left =  BoxedNode::from(yystack.owned_value_at(2));
                        self.value_expr(&left)?;

                        let right =  BoxedNode::from(yystack.owned_value_at(0));
                        self.value_expr(&right)?;

                        yyval = Value::Node(
                            self.builder.range_inclusive(
                                Some(left),
                                 Token::from(yystack.owned_value_at(1)),
                                Some(right)
                            )
                        );
                    },


  228 =>  /* arg: arg "..." arg  */
  /* "src/parser/parse.y":2167  */
                    {
                        let left =  BoxedNode::from(yystack.owned_value_at(2));
                        self.value_expr(&left)?;

                        let right =  BoxedNode::from(yystack.owned_value_at(0));
                        self.value_expr(&right)?;

                        yyval = Value::Node(
                            self.builder.range_exclusive(
                                Some(left),
                                 Token::from(yystack.owned_value_at(1)),
                                Some(right)
                            )
                        );
                    },


  229 =>  /* arg: arg ".."  */
  /* "src/parser/parse.y":2183  */
                    {
                        self.builder.since_after(26, yystack.location_at (0))?;
                        let left =  BoxedNode::from(yystack.owned_value_at(1));
                        self.value_expr(&left)?;

                        yyval = Value::Node(
                            self.builder.range_inclusive(
                                Some(left),
                                 Token::from(yystack.owned_value_at(0)),
                                None
                            )
                        );
                    },


  230 =>  /* arg: arg "..."  */
  /* "src/parser/parse.y":2197  */
                    {
                        self.builder.since_after(26, yystack.location_at (0))?;
                        let left =  BoxedNode::from(yystack.owned_value_at(1));
                        self.value_expr(&left)?;

                        yyval = Value::Node(
                            self.builder.range_exclusive(
                                Some(left),
                                 Token::from(yystack.owned_value_at(0)),
                                None
                            )
                        );
                    },


  231 =>  /* arg: "(.." arg  */
  /* "src/parser/parse.y":2211  */
                    {
                        let right =  BoxedNode::from(yystack.owned_value_at(0));
                        self.value_expr(&right)?;

                        yyval = Value::Node(
                            self.builder.range_inclusive(
                                None,
                                 Token::from(yystack.owned_value_at(1)),
                                Some(right)
                            )
                        );
                    },


  232 =>  /* arg: "(..." arg  */
  /* "src/parser/parse.y":2224  */
                    {
                        let right =  BoxedNode::from(yystack.owned_value_at(0));
                        self.value_expr(&right)?;

                        yyval = Value::Node(
                            self.builder.range_exclusive(
                                None,
                                 Token::from(yystack.owned_value_at(1)),
                                Some(right)
                            )
                        );
                    },


  233 =>  /* arg: arg "+" arg  */
  /* "src/parser/parse.y":2237  */
                    {
                        yyval = Value::Node(
                            self.builder.binary_op( BoxedNode::from(yystack.owned_value_at(2)),  Token::from(yystack.owned_value_at(1)),  BoxedNode::from(yystack.owned_value_at(0)))?
                        );
                    },


  234 =>  /* arg: arg "-" arg  */
  /* "src/parser/parse.y":2243  */
                    {
                        yyval = Value::Node(
                            self.builder.binary_op( BoxedNode::from(yystack.owned_value_at(2)),  Token::from(yystack.owned_value_at(1)),  BoxedNode::from(yystack.owned_value_at(0)))?
                        );
                    },


  235 =>  /* arg: arg "* (tSTAR2)" arg  */
  /* "src/parser/parse.y":2249  */
                    {
                        yyval = Value::Node(
                            self.builder.binary_op( BoxedNode::from(yystack.owned_value_at(2)),  Token::from(yystack.owned_value_at(1)),  BoxedNode::from(yystack.owned_value_at(0)))?
                        );
                    },


  236 =>  /* arg: arg "/" arg  */
  /* "src/parser/parse.y":2255  */
                    {
                        yyval = Value::Node(
                            self.builder.binary_op( BoxedNode::from(yystack.owned_value_at(2)),  Token::from(yystack.owned_value_at(1)),  BoxedNode::from(yystack.owned_value_at(0)))?
                        );
                    },


  237 =>  /* arg: arg "%" arg  */
  /* "src/parser/parse.y":2261  */
                    {
                        yyval = Value::Node(
                            self.builder.binary_op( BoxedNode::from(yystack.owned_value_at(2)),  Token::from(yystack.owned_value_at(1)),  BoxedNode::from(yystack.owned_value_at(0)))?
                        );
                    },


  238 =>  /* arg: arg "**" arg  */
  /* "src/parser/parse.y":2267  */
                    {
                        yyval = Value::Node(
                            self.builder.binary_op( BoxedNode::from(yystack.owned_value_at(2)),  Token::from(yystack.owned_value_at(1)),  BoxedNode::from(yystack.owned_value_at(0)))?
                        );
                    },


  239 =>  /* arg: tUMINUS_NUM simple_numeric "**" arg  */
  /* "src/parser/parse.y":2273  */
                    {
                        yyval = Value::Node(
                            self.builder.unary_op(
                                 Token::from(yystack.owned_value_at(3)),
                                self.builder.binary_op(
                                     BoxedNode::from(yystack.owned_value_at(2)),
                                     Token::from(yystack.owned_value_at(1)),
                                     BoxedNode::from(yystack.owned_value_at(0))
                                )?
                            )?
                        );
                    },


  240 =>  /* arg: "unary+" arg  */
  /* "src/parser/parse.y":2286  */
                    {
                        yyval = Value::Node(
                            self.builder.unary_op(
                                 Token::from(yystack.owned_value_at(1)),
                                 BoxedNode::from(yystack.owned_value_at(0))
                            )?
                        );
                    },


  241 =>  /* arg: "unary-" arg  */
  /* "src/parser/parse.y":2295  */
                    {
                        yyval = Value::Node(
                            self.builder.unary_op(
                                 Token::from(yystack.owned_value_at(1)),
                                 BoxedNode::from(yystack.owned_value_at(0))
                            )?
                        );
                    },


  242 =>  /* arg: arg "|" arg  */
  /* "src/parser/parse.y":2304  */
                    {
                        yyval = Value::Node(
                            self.builder.binary_op( BoxedNode::from(yystack.owned_value_at(2)),  Token::from(yystack.owned_value_at(1)),  BoxedNode::from(yystack.owned_value_at(0)))?
                        );
                    },


  243 =>  /* arg: arg "^" arg  */
  /* "src/parser/parse.y":2310  */
                    {
                        yyval = Value::Node(
                            self.builder.binary_op( BoxedNode::from(yystack.owned_value_at(2)),  Token::from(yystack.owned_value_at(1)),  BoxedNode::from(yystack.owned_value_at(0)))?
                        );
                    },


  244 =>  /* arg: arg "& (tAMPER2)" arg  */
  /* "src/parser/parse.y":2316  */
                    {
                        yyval = Value::Node(
                            self.builder.binary_op( BoxedNode::from(yystack.owned_value_at(2)),  Token::from(yystack.owned_value_at(1)),  BoxedNode::from(yystack.owned_value_at(0)))?
                        );
                    },


  245 =>  /* arg: arg "<=>" arg  */
  /* "src/parser/parse.y":2322  */
                    {
                        yyval = Value::Node(
                            self.builder.binary_op( BoxedNode::from(yystack.owned_value_at(2)),  Token::from(yystack.owned_value_at(1)),  BoxedNode::from(yystack.owned_value_at(0)))?
                        );
                    },


  246 =>  /* arg: rel_expr  */
  /* "src/parser/parse.y":2328  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  247 =>  /* arg: arg "==" arg  */
  /* "src/parser/parse.y":2332  */
                    {
                        yyval = Value::Node(
                            self.builder.binary_op( BoxedNode::from(yystack.owned_value_at(2)),  Token::from(yystack.owned_value_at(1)),  BoxedNode::from(yystack.owned_value_at(0)))?
                        );
                    },


  248 =>  /* arg: arg "===" arg  */
  /* "src/parser/parse.y":2338  */
                    {
                        yyval = Value::Node(
                            self.builder.binary_op( BoxedNode::from(yystack.owned_value_at(2)),  Token::from(yystack.owned_value_at(1)),  BoxedNode::from(yystack.owned_value_at(0)))?
                        );
                    },


  249 =>  /* arg: arg "!=" arg  */
  /* "src/parser/parse.y":2344  */
                    {
                        yyval = Value::Node(
                            self.builder.binary_op( BoxedNode::from(yystack.owned_value_at(2)),  Token::from(yystack.owned_value_at(1)),  BoxedNode::from(yystack.owned_value_at(0)))?
                        );
                    },


  250 =>  /* arg: arg "=~" arg  */
  /* "src/parser/parse.y":2350  */
                    {
                        yyval = Value::Node(
                            self.builder.match_op( BoxedNode::from(yystack.owned_value_at(2)),  Token::from(yystack.owned_value_at(1)),  BoxedNode::from(yystack.owned_value_at(0)))?
                        );
                    },


  251 =>  /* arg: arg "!~" arg  */
  /* "src/parser/parse.y":2356  */
                    {
                        yyval = Value::Node(
                            self.builder.binary_op(
                                 BoxedNode::from(yystack.owned_value_at(2)),
                                 Token::from(yystack.owned_value_at(1)),
                                 BoxedNode::from(yystack.owned_value_at(0))
                            )?
                        );
                    },


  252 =>  /* arg: "!" arg  */
  /* "src/parser/parse.y":2366  */
                    {
                        yyval = Value::Node(
                            self.builder.not_op(
                                 Token::from(yystack.owned_value_at(1)),
                                None,
                                Some( BoxedNode::from(yystack.owned_value_at(0))),
                                None
                            )?
                        );
                    },


  253 =>  /* arg: "~" arg  */
  /* "src/parser/parse.y":2377  */
                    {
                        yyval = Value::Node(
                            self.builder.unary_op(
                                 Token::from(yystack.owned_value_at(1)),
                                 BoxedNode::from(yystack.owned_value_at(0))
                            )?
                        );
                    },


  254 =>  /* arg: arg "<<" arg  */
  /* "src/parser/parse.y":2386  */
                    {
                        yyval = Value::Node(
                            self.builder.binary_op( BoxedNode::from(yystack.owned_value_at(2)),  Token::from(yystack.owned_value_at(1)),  BoxedNode::from(yystack.owned_value_at(0)))?
                        );
                    },


  255 =>  /* arg: arg ">>" arg  */
  /* "src/parser/parse.y":2392  */
                    {
                        yyval = Value::Node(
                            self.builder.binary_op( BoxedNode::from(yystack.owned_value_at(2)),  Token::from(yystack.owned_value_at(1)),  BoxedNode::from(yystack.owned_value_at(0)))?
                        );
                    },


  256 =>  /* arg: arg "&&" arg  */
  /* "src/parser/parse.y":2398  */
                    {
                        yyval = Value::Node(
                            self.builder.logical_op(
                                LogicalOp::And,
                                 BoxedNode::from(yystack.owned_value_at(2)),
                                 Token::from(yystack.owned_value_at(1)),
                                 BoxedNode::from(yystack.owned_value_at(0))
                            )?
                        );
                    },


  257 =>  /* arg: arg "||" arg  */
  /* "src/parser/parse.y":2409  */
                    {
                        yyval = Value::Node(
                            self.builder.logical_op(
                                LogicalOp::Or,
                                 BoxedNode::from(yystack.owned_value_at(2)),
                                 Token::from(yystack.owned_value_at(1)),
                                 BoxedNode::from(yystack.owned_value_at(0))
                            )?
                        );
                    },


  258 =>  /* @10: %empty  */
  /* "src/parser/parse.y":2420  */
                    {
                        self.context.set_in_defined(true);
                        yyval = Value::None;
                    },


  259 =>  /* arg: "`defined?'" opt_nl @10 arg  */
  /* "src/parser/parse.y":2425  */
                    {
                        self.context.set_in_defined(false);
                        yyval = Value::Node(
                            self.builder.keyword_cmd(
                                KeywordCmd::Defined,
                                 Token::from(yystack.owned_value_at(3)),
                                None,
                                vec![  Node::from(yystack.owned_value_at(0)) ],
                                None
                            )?
                        );
                    },


  260 =>  /* arg: arg tEH arg opt_nl tCOLON arg  */
  /* "src/parser/parse.y":2438  */
                    {
                        let expr =  BoxedNode::from(yystack.owned_value_at(5));
                        self.value_expr(&expr)?;

                        yyval = Value::Node(
                            self.builder.ternary(
                                expr,
                                 Token::from(yystack.owned_value_at(4)),
                                 BoxedNode::from(yystack.owned_value_at(3)),
                                 Token::from(yystack.owned_value_at(1)),
                                 BoxedNode::from(yystack.owned_value_at(0))
                            )
                        );
                    },


  261 =>  /* arg: defn_head f_opt_paren_args "=" endless_not  */
  /* "src/parser/parse.y":2453  */
                    {
                        self.builder.since(33, yystack.location_at (1))?;
                        let DefnHead { def_t, name_t } =  DefnHead::from(yystack.owned_value_at(3));
                        let TokenWithContext { token: name_t, ctx } = name_t;
                        self.validate_endless_method_name(&name_t)?;

                        yyval = Value::Node(
                            self.builder.def_endless_method(
                                def_t,
                                name_t,
                                 MaybeBoxedNode::from(yystack.owned_value_at(2)),
                                 Token::from(yystack.owned_value_at(1)),
                                Some( BoxedNode::from(yystack.owned_value_at(0)))
                            )?
                        );

                        self.local_pop();
                        self.current_arg_stack.pop();
                        self.context.set_in_def(ctx.in_def());
                    },


  262 =>  /* arg: defn_head f_opt_paren_args "=" arg  */
  /* "src/parser/parse.y":2474  */
                    {
                        self.builder.since(30, yystack.location_at (1))?;
                        let DefnHead { def_t, name_t } =  DefnHead::from(yystack.owned_value_at(3));
                        let TokenWithContext { token: name_t, ctx } = name_t;
                        self.validate_endless_method_name(&name_t)?;

                        yyval = Value::Node(
                            self.builder.def_endless_method(
                                def_t,
                                name_t,
                                 MaybeBoxedNode::from(yystack.owned_value_at(2)),
                                 Token::from(yystack.owned_value_at(1)),
                                Some( BoxedNode::from(yystack.owned_value_at(0)))
                            )?
                        );

                        self.local_pop();
                        self.current_arg_stack.pop();
                        self.context.set_in_def(ctx.in_def());
                    },


  263 =>  /* arg: defn_head f_opt_paren_args "=" arg "`rescue' modifier" arg  */
  /* "src/parser/parse.y":2495  */
                    {
                        self.builder.since(30, yystack.location_at (3))?;
                        let DefnHead { def_t, name_t } =  DefnHead::from(yystack.owned_value_at(5));
                        let TokenWithContext { token: name_t, ctx } = name_t;
                        self.validate_endless_method_name(&name_t)?;

                        let rescue_body = self.builder.rescue_body(
                             Token::from(yystack.owned_value_at(1)),
                            None,
                            None,
                            None,
                            None,
                            Some( BoxedNode::from(yystack.owned_value_at(0)))
                        );

                        let method_body = self.builder.begin_body(
                            Some( BoxedNode::from(yystack.owned_value_at(2))),
                            vec![ *rescue_body ],
                            None,
                            None,
                        );

                        yyval = Value::Node(
                            self.builder.def_endless_method(
                                def_t,
                                name_t,
                                 MaybeBoxedNode::from(yystack.owned_value_at(4)),
                                 Token::from(yystack.owned_value_at(3)),
                                method_body
                            )?
                        );

                        self.local_pop();
                        self.current_arg_stack.pop();
                        self.context.set_in_def(ctx.in_def());
                    },


  264 =>  /* arg: defs_head f_opt_paren_args "=" arg  */
  /* "src/parser/parse.y":2532  */
                    {
                        self.builder.since(30, yystack.location_at (1))?;
                        let DefsHead { def_t, definee, dot_t, name_t } =  DefsHead::from(yystack.owned_value_at(3));
                        let TokenWithContext { token: name_t, ctx } = name_t;
                        self.validate_endless_method_name(&name_t)?;

                        yyval = Value::Node(
                            self.builder.def_endless_singleton(
                                def_t,
                                definee,
                                dot_t,
                                name_t,
                                 MaybeBoxedNode::from(yystack.owned_value_at(2)),
                                 Token::from(yystack.owned_value_at(1)),
                                Some( BoxedNode::from(yystack.owned_value_at(0)))
                            )?
                        );

                        self.local_pop();
                        self.current_arg_stack.pop();
                        self.context.set_in_def(ctx.in_def());
                    },


  265 =>  /* arg: defs_head f_opt_paren_args "=" arg "`rescue' modifier" arg  */
  /* "src/parser/parse.y":2555  */
                    {
                        self.builder.since(30, yystack.location_at (3))?;
                        let DefsHead { def_t, definee, dot_t, name_t } =  DefsHead::from(yystack.owned_value_at(5));
                        let TokenWithContext { token: name_t, ctx } = name_t;
                        self.validate_endless_method_name(&name_t)?;

                        let rescue_body = self.builder.rescue_body(
                             Token::from(yystack.owned_value_at(1)),
                            None,
                            None,
                            None,
                            None,
                            Some( BoxedNode::from(yystack.owned_value_at(0)))
                        );

                        let method_body = self.builder.begin_body(
                            Some( BoxedNode::from(yystack.owned_value_at(2))),
                            vec![ *rescue_body ],
                            None,
                            None,
                        );

                        yyval = Value::Node(
                            self.builder.def_endless_singleton(
                                def_t,
                                definee,
                                dot_t,
                                name_t,
                                 MaybeBoxedNode::from(yystack.owned_value_at(4)),
                                 Token::from(yystack.owned_value_at(3)),
                                method_body
                            )?
                        );

                        self.local_pop();
                        self.current_arg_stack.pop();
                        self.context.set_in_def(ctx.in_def());
                    },


  266 =>  /* arg: primary  */
  /* "src/parser/parse.y":2594  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  267 =>  /* relop: ">"  */
  /* "src/parser/parse.y":2600  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  268 =>  /* relop: "<"  */
  /* "src/parser/parse.y":2604  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  269 =>  /* relop: ">="  */
  /* "src/parser/parse.y":2608  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  270 =>  /* relop: "<="  */
  /* "src/parser/parse.y":2612  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  271 =>  /* rel_expr: arg relop arg  */
  /* "src/parser/parse.y":2618  */
                    {
                        yyval = Value::Node(
                            self.builder.binary_op(
                                 BoxedNode::from(yystack.owned_value_at(2)),
                                 Token::from(yystack.owned_value_at(1)),
                                 BoxedNode::from(yystack.owned_value_at(0))
                            )?
                        );
                    },


  272 =>  /* rel_expr: rel_expr relop arg  */
  /* "src/parser/parse.y":2628  */
                    {
                        let op_t =  Token::from(yystack.owned_value_at(1));
                        self.warn(
                            yystack.location_at (1),
                            DiagnosticMessage::ComparisonAfterComparison { comparison: clone_value(&op_t) }
                        );
                        yyval = Value::Node(
                            self.builder.binary_op(
                                 BoxedNode::from(yystack.owned_value_at(2)),
                                op_t,
                                 BoxedNode::from(yystack.owned_value_at(0))
                            )?
                        );
                    },


  273 =>  /* arg_value: arg  */
  /* "src/parser/parse.y":2645  */
                    {
                        let arg =  BoxedNode::from(yystack.owned_value_at(0));
                        self.value_expr(&arg)?;
                        yyval = Value::Node(arg);
                    },


  274 =>  /* aref_args: none  */
  /* "src/parser/parse.y":2653  */
                    {
                        yyval = Value::NodeList( Box::default() );
                    },


  275 =>  /* aref_args: args trailer  */
  /* "src/parser/parse.y":2657  */
                    {
                        yyval =  yystack.owned_value_at(1);
                    },


  276 =>  /* aref_args: args "," assocs trailer  */
  /* "src/parser/parse.y":2661  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(3));
                        nodes.push(
                            *self.builder.associate(
                                None,
                                 NodeList::from(yystack.owned_value_at(1)),
                                None
                            )
                        );
                        yyval = Value::NodeList(nodes);
                    },


  277 =>  /* aref_args: assocs trailer  */
  /* "src/parser/parse.y":2673  */
                    {
                        yyval = Value::NodeList(
                            Box::new(
                                vec![
                                    *self.builder.associate(
                                        None,
                                         NodeList::from(yystack.owned_value_at(1)),
                                        None
                                    )
                                ]
                            )
                        );
                    },


  278 =>  /* arg_rhs: arg  */
  /* "src/parser/parse.y":2689  */
                    {
                        let arg =  BoxedNode::from(yystack.owned_value_at(0));
                        self.value_expr(&arg)?;
                        yyval = Value::Node(arg);
                    },


  279 =>  /* arg_rhs: arg "`rescue' modifier" arg  */
  /* "src/parser/parse.y":2695  */
                    {
                        let arg =  BoxedNode::from(yystack.owned_value_at(2));
                        self.value_expr(&arg)?;

                        let rescue_body = self.builder.rescue_body(
                             Token::from(yystack.owned_value_at(1)),
                            None,
                            None,
                            None,
                            None,
                            Some( BoxedNode::from(yystack.owned_value_at(0)))
                        );

                        yyval = Value::Node(
                            self.builder.begin_body(
                                Some(arg),
                                vec![ *rescue_body ],
                                None,
                                None,
                            ).expect("expected begin_body to return Some (compound_stmt was given)")
                        );
                    },


  280 =>  /* paren_args: "( (tLPAREN2)" opt_call_args rparen  */
  /* "src/parser/parse.y":2720  */
                    {
                        yyval = Value::new_paren_args(
                            ParenArgs {
                                begin_t:  Token::from(yystack.owned_value_at(2)),
                                args:  NodeList::from(yystack.owned_value_at(1)),
                                end_t:  Token::from(yystack.owned_value_at(0))
                            }
                        );
                    },


  281 =>  /* paren_args: "( (tLPAREN2)" block_command rparen  */
  /* "src/parser/parse.y":2730  */
                    {
                        self.builder.since(34, yystack.location_at (1))?;
                        yyval = Value::new_paren_args(
                            ParenArgs {
                                begin_t:  Token::from(yystack.owned_value_at(2)),
                                args: vec![  Node::from(yystack.owned_value_at(1)) ],
                                end_t:  Token::from(yystack.owned_value_at(0))
                            }
                        );
                    },


  282 =>  /* paren_args: "( (tLPAREN2)" args "," args_forward rparen  */
  /* "src/parser/parse.y":2741  */
                    {
                        if !self.static_env.is_forward_args_declared() {
                            return self.yyerror(
                                yystack.location_at (1),
                                DiagnosticMessage::UnexpectedToken { token_name: "tBDOT3".to_string() }
                            );
                        }

                        let mut args =  NodeList::from(yystack.owned_value_at(3));
                        let forwarded_args = *self.builder.forwarded_args( Token::from(yystack.owned_value_at(1)));
                        args.push(forwarded_args);

                        yyval = Value::new_paren_args(
                            ParenArgs {
                                begin_t:  Token::from(yystack.owned_value_at(4)),
                                args,
                                end_t:  Token::from(yystack.owned_value_at(0))
                            }
                        );
                    },


  283 =>  /* paren_args: "( (tLPAREN2)" args_forward rparen  */
  /* "src/parser/parse.y":2762  */
                    {
                        if !self.static_env.is_forward_args_declared() {
                            return self.yyerror(yystack.location_at (1), DiagnosticMessage::UnexpectedToken { token_name: "tBDOT3".to_string() });
                        }

                        yyval = Value::new_paren_args(
                            ParenArgs {
                                begin_t:  Token::from(yystack.owned_value_at(2)),
                                args: vec![ *self.builder.forwarded_args( Token::from(yystack.owned_value_at(1))) ],
                                end_t:  Token::from(yystack.owned_value_at(0))
                            }
                        );
                    },


  284 =>  /* opt_paren_args: none  */
  /* "src/parser/parse.y":2778  */
                    {
                        yyval = Value::new_opt_paren_args(
                            OptParenArgs {
                                begin_t: None,
                                args: vec![],
                                end_t: None
                            }
                        );
                    },


  285 =>  /* opt_paren_args: paren_args  */
  /* "src/parser/parse.y":2788  */
                    {
                        let ParenArgs { begin_t, args, end_t } =  ParenArgs::from(yystack.owned_value_at(0));
                        yyval = Value::new_opt_paren_args(
                            OptParenArgs {
                                begin_t: Some(begin_t),
                                args,
                                end_t: Some(end_t)
                            }
                        );
                    },


  286 =>  /* opt_call_args: none  */
  /* "src/parser/parse.y":2801  */
                    {
                        yyval = Value::NodeList( Box::default() );
                    },


  287 =>  /* opt_call_args: call_args  */
  /* "src/parser/parse.y":2805  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  288 =>  /* opt_call_args: args ","  */
  /* "src/parser/parse.y":2809  */
                    {
                        yyval =  yystack.owned_value_at(1);
                    },


  289 =>  /* opt_call_args: args "," assocs ","  */
  /* "src/parser/parse.y":2813  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(3));
                        let pair = *self.builder.associate(None,  NodeList::from(yystack.owned_value_at(1)), None);
                        nodes.push(pair);
                        yyval = Value::NodeList(nodes);
                    },


  290 =>  /* opt_call_args: assocs ","  */
  /* "src/parser/parse.y":2820  */
                    {
                        yyval = Value::NodeList(
                            Box::new(
                                vec![
                                    *self.builder.associate(
                                        None,
                                         NodeList::from(yystack.owned_value_at(1)),
                                        None
                                    )
                                ]
                            )
                        );
                    },


  291 =>  /* call_args: command  */
  /* "src/parser/parse.y":2836  */
                    {
                        let command =  Node::from(yystack.owned_value_at(0));
                        self.value_expr(&command)?;
                        yyval = Value::NodeList( Box::new(vec![ command ]) );
                    },


  292 =>  /* call_args: endless_command_def  */
  /* "src/parser/parse.y":2842  */
                    {
                        self.builder.since(40, yystack.location_at (0))?;
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  293 =>  /* call_args: args opt_block_arg  */
  /* "src/parser/parse.y":2847  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(1));
                        nodes.append(&mut  NodeList::from(yystack.owned_value_at(0)));

                        yyval = Value::NodeList(nodes);
                    },


  294 =>  /* call_args: assocs opt_block_arg  */
  /* "src/parser/parse.y":2854  */
                    {
                        let hash = *self.builder.associate(None,  NodeList::from(yystack.owned_value_at(1)), None);
                        let mut opt_block_arg =  NodeList::from(yystack.owned_value_at(0));

                        let mut nodes = Box::new(Vec::with_capacity(1 + opt_block_arg.len()));
                        nodes.push(hash);
                        nodes.append(&mut opt_block_arg);

                        yyval = Value::NodeList(nodes);
                    },


  295 =>  /* call_args: args "," assocs opt_block_arg  */
  /* "src/parser/parse.y":2865  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(3));
                        let hash = *self.builder.associate(None,  NodeList::from(yystack.owned_value_at(1)), None);
                        let mut opt_block_arg =  NodeList::from(yystack.owned_value_at(0));

                        nodes.reserve(1 + opt_block_arg.len());
                        nodes.push(hash);
                        nodes.append(&mut opt_block_arg);

                        yyval = Value::NodeList(nodes);
                    },


  296 =>  /* call_args: block_arg  */
  /* "src/parser/parse.y":2877  */
                    {
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  297 =>  /* @11: %empty  */
  /* "src/parser/parse.y":2882  */
                    {
                        yyval = Value::Cmdarg(self.yylexer.cmdarg.clone());
                        let lookahead = self.yylexer.version >= 24
                            && matches!(
                                self.last_token_type,
                                Lexer::tLPAREN2
                                    | Lexer::tLPAREN
                                    | Lexer:: tLPAREN_ARG
                                    | Lexer::tLBRACK2
                                    | Lexer::tLBRACK
                            );

                        if lookahead { self.yylexer.cmdarg.pop() }
                        self.yylexer.cmdarg.push(true);
                        if lookahead { self.yylexer.cmdarg.push(false) }
                    },


  298 =>  /* command_args: @11 call_args  */
  /* "src/parser/parse.y":2899  */
                    {
                        let lookahead = matches!(self.last_token_type, Lexer::tLBRACE_ARG);

                        if self.yylexer.version < 24 {
                            self.yylexer.cmdarg =  Cmdarg::from(yystack.owned_value_at(1));
                        } else {
                            if lookahead { self.yylexer.cmdarg.pop() }
                            self.yylexer.cmdarg.pop();
                            if lookahead { self.yylexer.cmdarg.push(false) }
                        }

                        yyval =  yystack.owned_value_at(0);
                    },


  299 =>  /* block_arg: "&" arg_value  */
  /* "src/parser/parse.y":2915  */
                    {
                        yyval = Value::Node(
                            self.builder.block_pass(
                                 Token::from(yystack.owned_value_at(1)),
                                Some( BoxedNode::from(yystack.owned_value_at(0)))
                            )
                        );
                    },


  300 =>  /* block_arg: "&"  */
  /* "src/parser/parse.y":2924  */
                    {
                        self.builder.since_after(31, yystack.location_at (0))?;
                        if !self.static_env.is_anonymous_blockarg_declared() {
                            return self.yyerror(yystack.location_at (0), DiagnosticMessage::NoAnonymousBlockarg {});
                        }

                        yyval = Value::Node(
                            self.builder.block_pass(
                                 Token::from(yystack.owned_value_at(0)),
                                None,
                            )
                        );
                    },


  301 =>  /* opt_block_arg: "," block_arg  */
  /* "src/parser/parse.y":2940  */
                    {
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  302 =>  /* opt_block_arg: none  */
  /* "src/parser/parse.y":2944  */
                    {
                        yyval = Value::NodeList( Box::default() );
                    },


  303 =>  /* args: arg_value  */
  /* "src/parser/parse.y":2950  */
                    {
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  304 =>  /* args: "*" arg_value  */
  /* "src/parser/parse.y":2954  */
                    {
                        yyval = Value::NodeList(
                            Box::new(
                                vec![
                                    *self.builder.splat(
                                         Token::from(yystack.owned_value_at(1)),
                                        Some( BoxedNode::from(yystack.owned_value_at(0)))
                                    )
                                ]
                            )
                        );
                    },


  305 =>  /* args: "*"  */
  /* "src/parser/parse.y":2967  */
                    {
                        yyval = Value::NodeList(
                            Box::new(
                                vec![ *self.builder.forwarded_restarg( Token::from(yystack.owned_value_at(0)))? ]
                            )
                        );
                    },


  306 =>  /* args: args "," arg_value  */
  /* "src/parser/parse.y":2975  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(2));
                        nodes.push(  Node::from(yystack.owned_value_at(0)) );
                        yyval = Value::NodeList(nodes);
                    },


  307 =>  /* args: args "," "*" arg_value  */
  /* "src/parser/parse.y":2981  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(3));
                        let splat = *self.builder.splat( Token::from(yystack.owned_value_at(1)), Some( BoxedNode::from(yystack.owned_value_at(0))));
                        nodes.push(splat);
                        yyval = Value::NodeList(nodes);
                    },


  308 =>  /* args: args "," "*"  */
  /* "src/parser/parse.y":2988  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(2));
                        nodes.push(*self.builder.forwarded_restarg( Token::from(yystack.owned_value_at(0)))?);
                        yyval = Value::NodeList(nodes);
                    },


  309 =>  /* mrhs_arg: mrhs  */
  /* "src/parser/parse.y":2996  */
                    {
                        yyval = Value::Node(
                            self.builder.array(None,  NodeList::from(yystack.owned_value_at(0)), None)
                        );
                    },


  310 =>  /* mrhs_arg: arg_value  */
  /* "src/parser/parse.y":3002  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  311 =>  /* mrhs: args "," arg_value  */
  /* "src/parser/parse.y":3008  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(2));
                        nodes.push(  Node::from(yystack.owned_value_at(0)) );
                        yyval = Value::NodeList(nodes);
                    },


  312 =>  /* mrhs: args "," "*" arg_value  */
  /* "src/parser/parse.y":3014  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(3));
                        nodes.push(
                            *self.builder.splat( Token::from(yystack.owned_value_at(1)), Some( BoxedNode::from(yystack.owned_value_at(0))))
                        );
                        yyval = Value::NodeList(nodes);
                    },


  313 =>  /* mrhs: "*" arg_value  */
  /* "src/parser/parse.y":3022  */
                    {
                        yyval = Value::NodeList(
                            Box::new(
                                vec![
                                    *self.builder.splat(
                                         Token::from(yystack.owned_value_at(1)),
                                        Some( BoxedNode::from(yystack.owned_value_at(0)))
                                    )
                                ]
                            )
                        );
                    },


  314 =>  /* primary: literal  */
  /* "src/parser/parse.y":3037  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  315 =>  /* primary: strings  */
  /* "src/parser/parse.y":3041  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  316 =>  /* primary: xstring  */
  /* "src/parser/parse.y":3045  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  317 =>  /* primary: regexp  */
  /* "src/parser/parse.y":3049  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  318 =>  /* primary: words  */
  /* "src/parser/parse.y":3053  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  319 =>  /* primary: qwords  */
  /* "src/parser/parse.y":3057  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  320 =>  /* primary: symbols  */
  /* "src/parser/parse.y":3061  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  321 =>  /* primary: qsymbols  */
  /* "src/parser/parse.y":3065  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  322 =>  /* primary: var_ref  */
  /* "src/parser/parse.y":3069  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  323 =>  /* primary: backref  */
  /* "src/parser/parse.y":3073  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  324 =>  /* primary: "method"  */
  /* "src/parser/parse.y":3077  */
                    {
                        yyval = Value::Node(
                            self.builder.call_method(
                                None,
                                None,
                                Some( Token::from(yystack.owned_value_at(0))),
                                None,
                                vec![],
                                None
                            )
                        );
                    },


  325 =>  /* @12: %empty  */
  /* "src/parser/parse.y":3090  */
                    {
                        yyval = Value::Cmdarg(self.yylexer.enter_cmdarg());
                    },


  326 =>  /* primary: k_begin @12 bodystmt k_end  */
  /* "src/parser/parse.y":3095  */
                    {
                        self.yylexer.leave_cmdarg( Cmdarg::from(yystack.owned_value_at(2)));

                        yyval = Value::Node(
                            self.builder.begin_keyword( Token::from(yystack.owned_value_at(3)),  MaybeBoxedNode::from(yystack.owned_value_at(1)),  Token::from(yystack.owned_value_at(0)))
                        );
                    },


  327 =>  /* primary: "( arg" ")"  */
  /* "src/parser/parse.y":3103  */
                    {
                        self.yylexer.lex_state.set(EXPR_ENDARG);
                        yyval = Value::Node(self.builder.begin( Token::from(yystack.owned_value_at(1)), None,  Token::from(yystack.owned_value_at(0))));
                    },


  328 =>  /* @13: %empty  */
  /* "src/parser/parse.y":3107  */
                                                       { self.yylexer.lex_state.set(EXPR_ENDARG); yyval = Value::None; },


  329 =>  /* primary: "( arg" paren_arg_start compstmt @13 ")"  */
  /* "src/parser/parse.y":3108  */
                    {
                        if self.yylexer.version < 24 {
                            self.yylexer.cmdarg =  Cmdarg::from(yystack.owned_value_at(3));
                        }
                        let stmt =  MaybeBoxedNode::from(yystack.owned_value_at(2));
                        if let Some(stmt) = &stmt {
                            self.builder.check_paren_arg(stmt)?;
                        }
                        if let Some(separator) = self.separator(yystack.location_at (4), &stmt, yystack.location_at (0)) {
                            self.builder.since(33, &separator)?;
                        }
                        yyval = Value::Node(
                            self.builder.begin(
                                 Token::from(yystack.owned_value_at(4)),
                                stmt,
                                 Token::from(yystack.owned_value_at(0))
                            )
                        );
                    },


  330 =>  /* primary: "(" compstmt ")"  */
  /* "src/parser/parse.y":3128  */
                    {
                        yyval = Value::Node(
                            self.builder.begin(
                                 Token::from(yystack.owned_value_at(2)),
                                 MaybeBoxedNode::from(yystack.owned_value_at(1)),
                                 Token::from(yystack.owned_value_at(0))
                            )
                        );
                    },


  331 =>  /* primary: primary_value "::" "constant"  */
  /* "src/parser/parse.y":3138  */
                    {
                        yyval = Value::Node(
                            self.builder.const_fetch(
                                 BoxedNode::from(yystack.owned_value_at(2)),
                                 Token::from(yystack.owned_value_at(1)),
                                 Token::from(yystack.owned_value_at(0)),
                            )
                        );
                    },


  332 =>  /* primary: ":: at EXPR_BEG" "constant"  */
  /* "src/parser/parse.y":3148  */
                    {
                        yyval = Value::Node(
                            self.builder.const_global( Token::from(yystack.owned_value_at(1)),  Token::from(yystack.owned_value_at(0)))
                        );
                    },


  333 =>  /* primary: "[" aref_args "]"  */
  /* "src/parser/parse.y":3154  */
                    {
                        yyval = Value::Node(
                            self.builder.array(
                                Some( Token::from(yystack.owned_value_at(2))),
                                 NodeList::from(yystack.owned_value_at(1)),
                                Some( Token::from(yystack.owned_value_at(0)))
                            )
                        );
                    },


  334 =>  /* primary: "{" assoc_list "}"  */
  /* "src/parser/parse.y":3164  */
                    {
                        yyval = Value::Node(
                            self.builder.associate(
                                Some( Token::from(yystack.owned_value_at(2))),
                                 NodeList::from(yystack.owned_value_at(1)),
                                Some( Token::from(yystack.owned_value_at(0)))
                            )
                        );
                    },


  335 =>  /* primary: k_return  */
  /* "src/parser/parse.y":3174  */
                    {
                        yyval = Value::Node(
                            self.builder.keyword_cmd(
                                KeywordCmd::Return,
                                 Token::from(yystack.owned_value_at(0)),
                                None,
                                vec![],
                                None
                            )?
                        );
                    },


  336 =>  /* primary: "`yield'" "( (tLPAREN2)" call_args rparen  */
  /* "src/parser/parse.y":3186  */
                    {
                        yyval = Value::Node(
                            self.builder.keyword_cmd(
                                KeywordCmd::Yield,
                                 Token::from(yystack.owned_value_at(3)),
                                Some( Token::from(yystack.owned_value_at(2))),
                                 NodeList::from(yystack.owned_value_at(1)),
                                Some( Token::from(yystack.owned_value_at(0)))
                            )?
                        );
                    },


  337 =>  /* primary: "`yield'" "( (tLPAREN2)" block_command rparen  */
  /* "src/parser/parse.y":3198  */
                    {
                        self.builder.since(34, yystack.location_at (1))?;
                        yyval = Value::Node(
                            self.builder.keyword_cmd(
                                KeywordCmd::Yield,
                                 Token::from(yystack.owned_value_at(3)),
                                Some( Token::from(yystack.owned_value_at(2))),
                                vec![  Node::from(yystack.owned_value_at(1)) ],
                                Some( Token::from(yystack.owned_value_at(0)))
                            )?
                        );
                    },


  338 =>  /* primary: "`yield'" "( (tLPAREN2)" rparen  */
  /* "src/parser/parse.y":3211  */
                    {
                        yyval = Value::Node(
                            self.builder.keyword_cmd(
                                KeywordCmd::Yield,
                                 Token::from(yystack.owned_value_at(2)),
                                Some( Token::from(yystack.owned_value_at(1))),
                                vec![],
                                Some( Token::from(yystack.owned_value_at(0)))
                            )?
                        );
                    },


  339 =>  /* primary: "`yield'"  */
  /* "src/parser/parse.y":3223  */
                    {
                        yyval = Value::Node(
                            self.builder.keyword_cmd(
                                KeywordCmd::Yield,
                                 Token::from(yystack.owned_value_at(0)),
                                None,
                                vec![],
                                None
                            )?
                        );
                    },


  340 =>  /* @14: %empty  */
  /* "src/parser/parse.y":3235  */
                    {
                        self.context.set_in_defined(true);
                        yyval = Value::None;
                    },


  341 =>  /* primary: "`defined?'" opt_nl "( (tLPAREN2)" @14 expr rparen  */
  /* "src/parser/parse.y":3240  */
                    {
                        self.context.set_in_defined(false);
                        yyval = Value::Node(
                            self.builder.keyword_cmd(
                                KeywordCmd::Defined,
                                 Token::from(yystack.owned_value_at(5)),
                                Some( Token::from(yystack.owned_value_at(3))),
                                vec![  Node::from(yystack.owned_value_at(1)) ],
                                Some( Token::from(yystack.owned_value_at(0)))
                            )?
                        );
                    },


  342 =>  /* primary: "`not'" "( (tLPAREN2)" expr rparen  */
  /* "src/parser/parse.y":3253  */
                    {
                        yyval = Value::Node(
                            self.builder.not_op(
                                 Token::from(yystack.owned_value_at(3)),
                                Some( Token::from(yystack.owned_value_at(2))),
                                Some( BoxedNode::from(yystack.owned_value_at(1))),
                                Some( Token::from(yystack.owned_value_at(0)))
                            )?
                        );
                    },


  343 =>  /* primary: "`not'" "( (tLPAREN2)" rparen  */
  /* "src/parser/parse.y":3264  */
                    {
                        yyval = Value::Node(
                            self.builder.not_op(
                                 Token::from(yystack.owned_value_at(2)),
                                Some( Token::from(yystack.owned_value_at(1))),
                                None,
                                Some( Token::from(yystack.owned_value_at(0)))
                            )?
                        );
                    },


  344 =>  /* primary: fcall brace_block  */
  /* "src/parser/parse.y":3275  */
                    {
                        let method_call = self.builder.call_method(
                            None,
                            None,
                            Some( Token::from(yystack.owned_value_at(1))),
                            None,
                            vec![],
                            None
                        );
                        let BraceBlock { begin_t, args_type, body, end_t } =  BraceBlock::from(yystack.owned_value_at(0));

                        yyval = Value::Node(
                            self.builder.block(
                                method_call,
                                begin_t,
                                args_type,
                                body,
                                end_t
                            )?
                        );
                    },


  345 =>  /* primary: method_call  */
  /* "src/parser/parse.y":3297  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  346 =>  /* primary: method_call brace_block  */
  /* "src/parser/parse.y":3301  */
                    {
                        let BraceBlock { begin_t, args_type, body, end_t } =  BraceBlock::from(yystack.owned_value_at(0));
                        let method_call =  BoxedNode::from(yystack.owned_value_at(1));
                        if matches!(*method_call, Node::Index(_)) {
                            self.builder.since(24, &begin_t.loc)?;
                        }
                        yyval = Value::Node(
                            self.builder.block(
                                method_call,
                                begin_t,
                                args_type,
                                body,
                                end_t
                            )?
                        );
                    },


  347 =>  /* primary: lambda  */
  /* "src/parser/parse.y":3318  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  348 =>  /* primary: k_if expr_value then compstmt if_tail k_end  */
  /* "src/parser/parse.y":3325  */
                    {
                        let IfTail { keyword_t, body: else_body } =  IfTail::from(yystack.owned_value_at(1));

                        yyval = Value::Node(
                            self.builder.condition(
                                 Token::from(yystack.owned_value_at(5)),
                                 BoxedNode::from(yystack.owned_value_at(4)),
                                 Token::from(yystack.owned_value_at(3)),
                                 MaybeBoxedNode::from(yystack.owned_value_at(2)),
                                keyword_t,
                                else_body,
                                Some( Token::from(yystack.owned_value_at(0)))
                            )
                        );
                    },


  349 =>  /* primary: k_unless expr_value then compstmt opt_else k_end  */
  /* "src/parser/parse.y":3344  */
                    {
                        let (else_t, body) =  OptElse::from(yystack.owned_value_at(1)).map(|else_| (Some(else_.else_t), else_.body)).unwrap_or_else(|| (None, None));

                        yyval = Value::Node(
                            self.builder.condition(
                                 Token::from(yystack.owned_value_at(5)),
                                 BoxedNode::from(yystack.owned_value_at(4)),
                                 Token::from(yystack.owned_value_at(3)),
                                body,
                                else_t,
                                 MaybeBoxedNode::from(yystack.owned_value_at(2)),
                                Some( Token::from(yystack.owned_value_at(0)))
                            )
                        );
                    },


  350 =>  /* primary: k_while expr_value_do compstmt k_end  */
  /* "src/parser/parse.y":3362  */
                    {
                        let ExprValueDo { value, do_t } =  ExprValueDo::from(yystack.owned_value_at(2));
                        yyval = Value::Node(
                            self.builder.loop_(
                                LoopType::While,
                                 Token::from(yystack.owned_value_at(3)),
                                value,
                                do_t,
                                 MaybeBoxedNode::from(yystack.owned_value_at(1)),
                                 Token::from(yystack.owned_value_at(0))
                            )
                        );
                    },


  351 =>  /* primary: k_until expr_value_do compstmt k_end  */
  /* "src/parser/parse.y":3378  */
                    {
                        let ExprValueDo { value, do_t } =  ExprValueDo::from(yystack.owned_value_at(2));
                        yyval = Value::Node(
                            self.builder.loop_(
                                LoopType::Until,
                                 Token::from(yystack.owned_value_at(3)),
                                value,
                                do_t,
                                 MaybeBoxedNode::from(yystack.owned_value_at(1)),
                                 Token::from(yystack.owned_value_at(0))
                            )
                        );
                    },


  352 =>  /* @15: %empty  */
  /* "src/parser/parse.y":3392  */
                    {
                        // TODO: there's a warning that wq/parser doesn't trigger,
                        // search for `p->case_labels`
                        yyval = Value::None;
                    },


  353 =>  /* primary: k_case expr_value opt_terms @15 case_body k_end  */
  /* "src/parser/parse.y":3399  */
                    {
                        let CaseBody { when_bodies, opt_else } =  CaseBody::from(yystack.owned_value_at(1));
                        let (else_t, else_body) = opt_else.map(|else_| (Some(else_.else_t), else_.body)).unwrap_or_else(|| (None, None));

                        yyval = Value::Node(
                            self.builder.case(
                                 Token::from(yystack.owned_value_at(5)),
                                Some( BoxedNode::from(yystack.owned_value_at(4))),
                                when_bodies,
                                else_t,
                                else_body,
                                 Token::from(yystack.owned_value_at(0))
                            )
                        );
                    },


  354 =>  /* @16: %empty  */
  /* "src/parser/parse.y":3415  */
                    {
                        // TODO: there's a warning that wq/parser doesn't trigger,
                        // search for `p->case_labels`
                        yyval = Value::None;
                    },


  355 =>  /* primary: k_case opt_terms @16 case_body k_end  */
  /* "src/parser/parse.y":3422  */
                    {
                        let CaseBody { when_bodies, opt_else } =  CaseBody::from(yystack.owned_value_at(1));
                        let (else_t, else_body) = opt_else.map(|else_| (Some(else_.else_t), else_.body)).unwrap_or_else(|| (None, None));

                        yyval = Value::Node(
                            self.builder.case(
                                 Token::from(yystack.owned_value_at(4)),
                                None,
                                when_bodies,
                                else_t,
                                else_body,
                                 Token::from(yystack.owned_value_at(0))
                            )
                        );
                    },


  356 =>  /* primary: k_case expr_value opt_terms p_case_body k_end  */
  /* "src/parser/parse.y":3440  */
                    {
                        let PCaseBody { in_bodies, opt_else } =  PCaseBody::from(yystack.owned_value_at(1));
                        let (else_t, else_body) = opt_else.map(|else_| (Some(else_.else_t), else_.body)).unwrap_or_else(|| (None, None));

                        yyval = Value::Node(
                            self.builder.case_match(
                                 Token::from(yystack.owned_value_at(4)),
                                 BoxedNode::from(yystack.owned_value_at(3)),
                                in_bodies,
                                else_t,
                                else_body,
                                 Token::from(yystack.owned_value_at(0))
                            )
                        );
                    },


  357 =>  /* primary: k_for for_var "`in'" expr_value_do compstmt k_end  */
  /* "src/parser/parse.y":3458  */
                    {
                        let ExprValueDo { value, do_t } =  ExprValueDo::from(yystack.owned_value_at(2));
                        yyval = Value::Node(
                            self.builder.for_(
                                 Token::from(yystack.owned_value_at(5)),
                                 BoxedNode::from(yystack.owned_value_at(4)),
                                 Token::from(yystack.owned_value_at(3)),
                                value,
                                do_t,
                                 MaybeBoxedNode::from(yystack.owned_value_at(1)),
                                 Token::from(yystack.owned_value_at(0))
                            )
                        );
                    },


  358 =>  /* @17: %empty  */
  /* "src/parser/parse.y":3473  */
                    {
                        self.local_push();
                        self.context.set_in_class(true);
                        yyval = Value::None;
                    },


  359 =>  /* primary: k_class cpath superclass @17 bodystmt k_end  */
  /* "src/parser/parse.y":3480  */
                    {
                        let TokenWithContext { token: k_class, ctx } =  TokenWithContext::from(yystack.owned_value_at(5));
                        if self.context.in_def() {
                            return self.yyerror(&k_class.loc, DiagnosticMessage::ClassDefinitionInMethodBody {});
                        }

                        let Superclass { lt_t, value } =  Superclass::from(yystack.owned_value_at(3));

                        yyval = Value::Node(
                            self.builder.def_class(
                                k_class,
                                 BoxedNode::from(yystack.owned_value_at(4)),
                                lt_t,
                                value,
                                 MaybeBoxedNode::from(yystack.owned_value_at(1)),
                                 Token::from(yystack.owned_value_at(0))
                            )
                        );

                        self.local_pop();
                        self.context.set_in_class(ctx.in_class());
                    },


  360 =>  /* @18: %empty  */
  /* "src/parser/parse.y":3503  */
                    {
                        let in_class = self.version >= 34 && !self.context.in_def();
                        self.context.set_in_def(false);
                        self.context.set_in_class(in_class);
                        self.local_push();
                        yyval = Value::None;
                    },


  361 =>  /* primary: k_class "<<" expr @18 term bodystmt k_end  */
  /* "src/parser/parse.y":3513  */
                    {
                        let TokenWithContext { token: k_class, ctx } =  TokenWithContext::from(yystack.owned_value_at(6));
                        yyval = Value::Node(
                            self.builder.def_sclass(
                                k_class,
                                 Token::from(yystack.owned_value_at(5)),
                                 BoxedNode::from(yystack.owned_value_at(4)),
                                 MaybeBoxedNode::from(yystack.owned_value_at(1)),
                                 Token::from(yystack.owned_value_at(0))
                            )
                        );

                        self.local_pop();
                        self.context.set_in_def(ctx.in_def());
                        self.context.set_in_class(ctx.in_class());
                    },


  362 =>  /* @19: %empty  */
  /* "src/parser/parse.y":3530  */
                    {
                        self.local_push();
                        self.context.set_in_class(true);
                        yyval = Value::None;
                    },


  363 =>  /* primary: k_module cpath @19 bodystmt k_end  */
  /* "src/parser/parse.y":3537  */
                    {
                        let TokenWithContext { token: k_module, ctx } =  TokenWithContext::from(yystack.owned_value_at(4));
                        if self.context.in_def() {
                            return self.yyerror(&k_module.loc, DiagnosticMessage::ModuleDefinitionInMethodBody {});
                        }

                        yyval = Value::Node(
                            self.builder.def_module(
                                k_module,
                                 BoxedNode::from(yystack.owned_value_at(3)),
                                 MaybeBoxedNode::from(yystack.owned_value_at(1)),
                                 Token::from(yystack.owned_value_at(0))
                            )
                        );

                        self.local_pop();
                        self.context.set_in_class(ctx.in_class());
                    },


  364 =>  /* primary: defn_head f_arglist bodystmt k_end  */
  /* "src/parser/parse.y":3556  */
                    {
                        let DefnHead { def_t, name_t } =  DefnHead::from(yystack.owned_value_at(3));
                        let TokenWithContext { token: name_t, ctx } = name_t;

                        yyval = Value::Node(
                            self.builder.def_method(
                                def_t,
                                name_t,
                                 MaybeBoxedNode::from(yystack.owned_value_at(2)),
                                 MaybeBoxedNode::from(yystack.owned_value_at(1)),
                                 Token::from(yystack.owned_value_at(0))
                            )?
                        );

                        self.local_pop();
                        self.current_arg_stack.pop();
                        self.context.set_in_def(ctx.in_def());
                    },


  365 =>  /* primary: defs_head f_arglist bodystmt k_end  */
  /* "src/parser/parse.y":3575  */
                    {
                        let DefsHead { def_t, definee, dot_t, name_t } =  DefsHead::from(yystack.owned_value_at(3));
                        let TokenWithContext { token: name_t, ctx } = name_t;

                        yyval = Value::Node(
                            self.builder.def_singleton(
                                def_t,
                                definee,
                                dot_t,
                                name_t,
                                 MaybeBoxedNode::from(yystack.owned_value_at(2)),
                                 MaybeBoxedNode::from(yystack.owned_value_at(1)),
                                 Token::from(yystack.owned_value_at(0))
                            )?
                        );

                        self.local_pop();
                        self.current_arg_stack.pop();
                        self.context.set_in_def(ctx.in_def());
                    },


  366 =>  /* primary: "`break'"  */
  /* "src/parser/parse.y":3596  */
                    {
                        yyval = Value::Node(
                            self.builder.keyword_cmd(
                                KeywordCmd::Break,
                                 Token::from(yystack.owned_value_at(0)),
                                None,
                                vec![],
                                None
                            )?
                        );
                    },


  367 =>  /* primary: "`next'"  */
  /* "src/parser/parse.y":3608  */
                    {
                        yyval = Value::Node(
                            self.builder.keyword_cmd(
                                KeywordCmd::Next,
                                 Token::from(yystack.owned_value_at(0)),
                                None,
                                vec![],
                                None
                            )?
                        );
                    },


  368 =>  /* primary: "`redo'"  */
  /* "src/parser/parse.y":3620  */
                    {
                        yyval = Value::Node(
                            self.builder.keyword_cmd(
                                KeywordCmd::Redo,
                                 Token::from(yystack.owned_value_at(0)),
                                None,
                                vec![],
                                None
                            )?
                        );
                    },


  369 =>  /* primary: "`retry'"  */
  /* "src/parser/parse.y":3632  */
                    {
                        yyval = Value::Node(
                            self.builder.keyword_cmd(
                                KeywordCmd::Retry,
                                 Token::from(yystack.owned_value_at(0)),
                                None,
                                vec![],
                                None
                            )?
                        );
                    },


  370 =>  /* primary_value: primary  */
  /* "src/parser/parse.y":3646  */
                    {
                        let primary =  BoxedNode::from(yystack.owned_value_at(0));
                        self.value_expr(&primary)?;
                        yyval = Value::Node(primary);
                    },


  371 =>  /* k_begin: "`begin'"  */
  /* "src/parser/parse.y":3654  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  372 =>  /* k_if: "`if'"  */
  /* "src/parser/parse.y":3660  */
                    {
                        self.warn_eol(yystack.location_at (0), "if");
                        yyval =  yystack.owned_value_at(0);
                    },


  373 =>  /* k_unless: "`unless'"  */
  /* "src/parser/parse.y":3667  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  374 =>  /* k_while: "`while'"  */
  /* "src/parser/parse.y":3673  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  375 =>  /* k_until: "`until'"  */
  /* "src/parser/parse.y":3679  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  376 =>  /* k_case: "`case'"  */
  /* "src/parser/parse.y":3685  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  377 =>  /* k_for: "`for'"  */
  /* "src/parser/parse.y":3691  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  378 =>  /* k_class: "`class'"  */
  /* "src/parser/parse.y":3697  */
                    {
                        yyval = Value::TokenWithContext(
                            Box::new(
                                TokenWithContext {
                                    token:  Token::from(yystack.owned_value_at(0)),
                                    ctx: self.context.dump(),
                                }
                            )
                        );
                    },


  379 =>  /* k_module: "`module'"  */
  /* "src/parser/parse.y":3710  */
                    {
                        yyval = Value::TokenWithContext(
                            Box::new(
                                TokenWithContext {
                                    token:  Token::from(yystack.owned_value_at(0)),
                                    ctx: self.context.dump(),
                                }
                            )
                        );
                    },


  380 =>  /* k_def: "`def'"  */
  /* "src/parser/parse.y":3723  */
                    {
                        yyval =  yystack.owned_value_at(0);
                        self.context.set_in_argdef(true);
                    },


  381 =>  /* k_do: "`do'"  */
  /* "src/parser/parse.y":3730  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  382 =>  /* k_do_block: "`do' for block"  */
  /* "src/parser/parse.y":3736  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  383 =>  /* k_rescue: "`rescue'"  */
  /* "src/parser/parse.y":3742  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  384 =>  /* k_ensure: "`ensure'"  */
  /* "src/parser/parse.y":3748  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  385 =>  /* k_when: "`when'"  */
  /* "src/parser/parse.y":3754  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  386 =>  /* k_else: "`else'"  */
  /* "src/parser/parse.y":3760  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  387 =>  /* k_elsif: "`elsif'"  */
  /* "src/parser/parse.y":3766  */
                    {
                        self.warn_eol(yystack.location_at (0), "elsif");
                        yyval =  yystack.owned_value_at(0);
                    },


  388 =>  /* k_end: "`end'"  */
  /* "src/parser/parse.y":3773  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  389 =>  /* k_return: "`return'"  */
  /* "src/parser/parse.y":3779  */
                    {
                        if self.version >= 25 && self.context.in_class() && !self.context.in_def() && !(self.context.in_block() || self.context.in_lambda()) {
                            return self.yyerror(yystack.location_at (0), DiagnosticMessage::InvalidReturnInClassOrModuleBody {});
                        }
                        yyval =  yystack.owned_value_at(0);
                    },


  390 =>  /* then: term  */
  /* "src/parser/parse.y":3788  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  391 =>  /* then: "`then'"  */
  /* "src/parser/parse.y":3792  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  392 =>  /* then: term "`then'"  */
  /* "src/parser/parse.y":3796  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  393 =>  /* do: term  */
  /* "src/parser/parse.y":3802  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  394 =>  /* do: "`do' for condition"  */
  /* "src/parser/parse.y":3806  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  395 =>  /* if_tail: opt_else  */
  /* "src/parser/parse.y":3812  */
                    {
                        let (keyword_t, body) =  OptElse::from(yystack.owned_value_at(0)).map(|else_| (Some(else_.else_t), else_.body)).unwrap_or_else(|| (None, None));
                        yyval = Value::new_if_tail(IfTail { keyword_t, body });
                    },


  396 =>  /* if_tail: k_elsif expr_value then compstmt if_tail  */
  /* "src/parser/parse.y":3819  */
                    {
                        let IfTail { keyword_t, body: else_body } =  IfTail::from(yystack.owned_value_at(0));

                        let elsif_t =  Token::from(yystack.owned_value_at(4));

                        yyval = Value::new_if_tail(
                            IfTail {
                                keyword_t: Some(elsif_t.clone()),
                                body: Some(
                                    self.builder.condition(
                                        elsif_t,
                                         BoxedNode::from(yystack.owned_value_at(3)),
                                         Token::from(yystack.owned_value_at(2)),
                                         MaybeBoxedNode::from(yystack.owned_value_at(1)),
                                        keyword_t,
                                        else_body,
                                        None
                                    )
                                )
                            }
                        );
                    },


  397 =>  /* opt_else: none  */
  /* "src/parser/parse.y":3844  */
                    {
                        yyval = Value::new_opt_else(None);
                    },


  398 =>  /* opt_else: k_else compstmt  */
  /* "src/parser/parse.y":3848  */
                    {
                        let else_t =  Token::from(yystack.owned_value_at(1));
                        let body   =  MaybeBoxedNode::from(yystack.owned_value_at(0));
                        yyval = Value::new_opt_else(Some(Else { else_t, body }));
                    },


  399 =>  /* for_var: lhs  */
  /* "src/parser/parse.y":3856  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  400 =>  /* for_var: mlhs  */
  /* "src/parser/parse.y":3860  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  401 =>  /* f_marg: f_norm_arg  */
  /* "src/parser/parse.y":3866  */
                    {
                        yyval = Value::Node(
                            self.builder.arg( Token::from(yystack.owned_value_at(0)))?
                        );
                    },


  402 =>  /* f_marg: "(" f_margs rparen  */
  /* "src/parser/parse.y":3872  */
                    {
                        yyval = Value::Node(
                            self.builder.multi_lhs(
                                Some( Token::from(yystack.owned_value_at(2))),
                                 NodeList::from(yystack.owned_value_at(1)),
                                Some( Token::from(yystack.owned_value_at(0)))
                            )
                        );
                    },


  403 =>  /* f_marg_list: f_marg  */
  /* "src/parser/parse.y":3884  */
                    {
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  404 =>  /* f_marg_list: f_marg_list "," f_marg  */
  /* "src/parser/parse.y":3888  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(2));
                        nodes.push(  Node::from(yystack.owned_value_at(0)) );
                        yyval = Value::NodeList(nodes);
                    },


  405 =>  /* f_margs: f_marg_list  */
  /* "src/parser/parse.y":3896  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  406 =>  /* f_margs: f_marg_list "," f_rest_marg  */
  /* "src/parser/parse.y":3900  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(2));
                        nodes.push(  Node::from(yystack.owned_value_at(0)) );
                        yyval = Value::NodeList(nodes);
                    },


  407 =>  /* f_margs: f_marg_list "," f_rest_marg "," f_marg_list  */
  /* "src/parser/parse.y":3906  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(4));
                        let f_rest_marg =  Node::from(yystack.owned_value_at(2));
                        let mut f_marg_list =  NodeList::from(yystack.owned_value_at(0));

                        nodes.reserve(1 + f_marg_list.len());
                        nodes.push(f_rest_marg);
                        nodes.append(&mut f_marg_list);

                        yyval = Value::NodeList(nodes);
                    },


  408 =>  /* f_margs: f_rest_marg  */
  /* "src/parser/parse.y":3918  */
                    {
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  409 =>  /* f_margs: f_rest_marg "," f_marg_list  */
  /* "src/parser/parse.y":3922  */
                    {
                        let f_rest_marg =  Node::from(yystack.owned_value_at(2));
                        let mut f_marg_list =  NodeList::from(yystack.owned_value_at(0));

                        let mut nodes = Box::new( Vec::with_capacity(1 + f_marg_list.len()) );
                        nodes.push(f_rest_marg);
                        nodes.append(&mut f_marg_list);

                        yyval = Value::NodeList(nodes);
                    },


  410 =>  /* f_rest_marg: "*" f_norm_arg  */
  /* "src/parser/parse.y":3935  */
                    {
                        yyval = Value::Node(
                            self.builder.restarg( Token::from(yystack.owned_value_at(1)), Some( Token::from(yystack.owned_value_at(0))))?
                        );
                    },


  411 =>  /* f_rest_marg: "*"  */
  /* "src/parser/parse.y":3941  */
                    {
                        yyval = Value::Node(
                            self.builder.restarg( Token::from(yystack.owned_value_at(0)), None)?
                        );
                    },


  412 =>  /* f_any_kwrest: f_kwrest  */
  /* "src/parser/parse.y":3949  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  413 =>  /* f_any_kwrest: f_no_kwarg  */
  /* "src/parser/parse.y":3953  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  414 =>  /* @20: %empty  */
  /* "src/parser/parse.y":3958  */
                    {
                        self.context.set_in_argdef(false);
                        yyval = Value::None;
                    },


  415 =>  /* f_eq: @20 "="  */
  /* "src/parser/parse.y":3963  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  416 =>  /* block_args_tail: f_block_kwarg "," f_kwrest opt_f_block_arg  */
  /* "src/parser/parse.y":3969  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(3));
                        let mut f_kwrest =  NodeList::from(yystack.owned_value_at(1));
                        let mut opt_f_block_arg =  NodeList::from(yystack.owned_value_at(0));

                        nodes.reserve(f_kwrest.len() + opt_f_block_arg.len());
                        nodes.append(&mut f_kwrest);
                        nodes.append(&mut opt_f_block_arg);

                        yyval = Value::NodeList(nodes);
                    },


  417 =>  /* block_args_tail: f_block_kwarg opt_f_block_arg  */
  /* "src/parser/parse.y":3981  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(1));
                        nodes.append(&mut  NodeList::from(yystack.owned_value_at(0)));

                        yyval = Value::NodeList(nodes);
                    },


  418 =>  /* block_args_tail: f_any_kwrest opt_f_block_arg  */
  /* "src/parser/parse.y":3988  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(1));
                        nodes.append(&mut  NodeList::from(yystack.owned_value_at(0)));

                        yyval = Value::NodeList(nodes);
                    },


  419 =>  /* block_args_tail: f_block_arg  */
  /* "src/parser/parse.y":3995  */
                    {
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  420 =>  /* opt_block_args_tail: "," block_args_tail  */
  /* "src/parser/parse.y":4002  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  421 =>  /* opt_block_args_tail: %empty  */
  /* "src/parser/parse.y":4006  */
                    {
                        yyval = Value::NodeList( Box::default() );
                    },


  422 =>  /* excessed_comma: ","  */
  /* "src/parser/parse.y":4012  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  423 =>  /* block_param: f_arg "," f_block_optarg "," f_rest_arg opt_block_args_tail  */
  /* "src/parser/parse.y":4018  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(5));
                        let mut f_block_optarg =  NodeList::from(yystack.owned_value_at(3));
                        let mut f_rest_arg =  NodeList::from(yystack.owned_value_at(1));
                        let mut opt_block_args_tail =  NodeList::from(yystack.owned_value_at(0));

                        nodes.reserve(f_block_optarg.len() + f_rest_arg.len() + opt_block_args_tail.len());
                        nodes.append(&mut f_block_optarg);
                        nodes.append(&mut f_rest_arg);
                        nodes.append(&mut opt_block_args_tail);

                        yyval = Value::NodeList(nodes);
                    },


  424 =>  /* block_param: f_arg "," f_block_optarg "," f_rest_arg "," f_arg opt_block_args_tail  */
  /* "src/parser/parse.y":4032  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(7));
                        let mut f_block_optarg =  NodeList::from(yystack.owned_value_at(5));
                        let mut f_rest_arg =  NodeList::from(yystack.owned_value_at(3));
                        let mut f_arg =  NodeList::from(yystack.owned_value_at(1));
                        let mut opt_block_args_tail =  NodeList::from(yystack.owned_value_at(0));

                        nodes.reserve(f_block_optarg.len() + f_rest_arg.len() + f_arg.len() + opt_block_args_tail.len());
                        nodes.append(&mut f_block_optarg);
                        nodes.append(&mut f_rest_arg);
                        nodes.append(&mut f_arg);
                        nodes.append(&mut opt_block_args_tail);

                        yyval = Value::NodeList(nodes);
                    },


  425 =>  /* block_param: f_arg "," f_block_optarg opt_block_args_tail  */
  /* "src/parser/parse.y":4048  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(3));
                        let mut f_block_optarg =  NodeList::from(yystack.owned_value_at(1));
                        let mut opt_block_args_tail =  NodeList::from(yystack.owned_value_at(0));

                        nodes.reserve(f_block_optarg.len() + opt_block_args_tail.len());
                        nodes.append(&mut f_block_optarg);
                        nodes.append(&mut opt_block_args_tail);

                        yyval = Value::NodeList(nodes);
                    },


  426 =>  /* block_param: f_arg "," f_block_optarg "," f_arg opt_block_args_tail  */
  /* "src/parser/parse.y":4060  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(5));
                        let mut f_block_optarg =  NodeList::from(yystack.owned_value_at(3));
                        let mut f_arg =  NodeList::from(yystack.owned_value_at(1));
                        let mut opt_block_args_tail =  NodeList::from(yystack.owned_value_at(0));

                        nodes.reserve(f_block_optarg.len() + f_arg.len() + opt_block_args_tail.len());
                        nodes.append(&mut f_block_optarg);
                        nodes.append(&mut f_arg);
                        nodes.append(&mut opt_block_args_tail);

                        yyval = Value::NodeList(nodes);
                    },


  427 =>  /* block_param: f_arg "," f_rest_arg opt_block_args_tail  */
  /* "src/parser/parse.y":4074  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(3));
                        let mut f_rest_arg =  NodeList::from(yystack.owned_value_at(1));
                        let mut opt_block_args_tail =  NodeList::from(yystack.owned_value_at(0));

                        nodes.reserve(f_rest_arg.len() + opt_block_args_tail.len());
                        nodes.append(&mut f_rest_arg);
                        nodes.append(&mut opt_block_args_tail);

                        yyval = Value::NodeList(nodes);
                    },


  428 =>  /* block_param: f_arg excessed_comma  */
  /* "src/parser/parse.y":4086  */
                    {
                        yyval =  yystack.owned_value_at(1);
                    },


  429 =>  /* block_param: f_arg "," f_rest_arg "," f_arg opt_block_args_tail  */
  /* "src/parser/parse.y":4090  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(5));
                        let mut f_rest_arg =  NodeList::from(yystack.owned_value_at(3));
                        let mut f_arg =  NodeList::from(yystack.owned_value_at(1));
                        let mut opt_block_args_tail =  NodeList::from(yystack.owned_value_at(0));

                        nodes.reserve(f_rest_arg.len() + f_arg.len() + opt_block_args_tail.len());
                        nodes.append(&mut f_rest_arg);
                        nodes.append(&mut f_arg);
                        nodes.append(&mut opt_block_args_tail);

                        yyval = Value::NodeList(nodes);
                    },


  430 =>  /* block_param: f_arg opt_block_args_tail  */
  /* "src/parser/parse.y":4104  */
                    {
                        let f_arg =  BoxedNodeList::from(yystack.owned_value_at(1));
                        let mut opt_block_args_tail =  NodeList::from(yystack.owned_value_at(0));
                        let mut nodes;

                        if opt_block_args_tail.is_empty() && f_arg.len() == 1 {
                            let procarg0 = *self.builder.procarg0(
                                Box::new(f_arg.into_iter().next().unwrap())
                            );
                            nodes = Box::new( vec![ procarg0 ] );
                        } else {
                            nodes = f_arg;
                            nodes.append(&mut opt_block_args_tail);
                        }

                        yyval = Value::NodeList(nodes);
                    },


  431 =>  /* block_param: f_block_optarg "," f_rest_arg opt_block_args_tail  */
  /* "src/parser/parse.y":4122  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(3));
                        let mut f_rest_arg =  NodeList::from(yystack.owned_value_at(1));
                        let mut opt_block_args_tail =  NodeList::from(yystack.owned_value_at(0));

                        nodes.reserve(f_rest_arg.len() + opt_block_args_tail.len());
                        nodes.append(&mut f_rest_arg);
                        nodes.append(&mut opt_block_args_tail);

                        yyval = Value::NodeList(nodes);
                    },


  432 =>  /* block_param: f_block_optarg "," f_rest_arg "," f_arg opt_block_args_tail  */
  /* "src/parser/parse.y":4134  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(5));
                        let mut f_rest_arg =  NodeList::from(yystack.owned_value_at(3));
                        let mut f_arg =  NodeList::from(yystack.owned_value_at(1));
                        let mut opt_block_args_tail =  NodeList::from(yystack.owned_value_at(0));

                        nodes.reserve(f_rest_arg.len() + f_arg.len() + opt_block_args_tail.len());
                        nodes.append(&mut f_rest_arg);
                        nodes.append(&mut f_arg);
                        nodes.append(&mut opt_block_args_tail);

                        yyval = Value::NodeList(nodes);
                    },


  433 =>  /* block_param: f_block_optarg opt_block_args_tail  */
  /* "src/parser/parse.y":4148  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(1));
                        nodes.append(&mut  NodeList::from(yystack.owned_value_at(0)));

                        yyval = Value::NodeList(nodes);
                    },


  434 =>  /* block_param: f_block_optarg "," f_arg opt_block_args_tail  */
  /* "src/parser/parse.y":4155  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(3));
                        let mut f_arg =  NodeList::from(yystack.owned_value_at(1));
                        let mut opt_block_args_tail =  NodeList::from(yystack.owned_value_at(0));

                        nodes.reserve(f_arg.len() + opt_block_args_tail.len());
                        nodes.append(&mut f_arg);
                        nodes.append(&mut opt_block_args_tail);

                        yyval = Value::NodeList(nodes);
                    },


  435 =>  /* block_param: f_rest_arg opt_block_args_tail  */
  /* "src/parser/parse.y":4167  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(1));
                        nodes.append(&mut  NodeList::from(yystack.owned_value_at(0)));

                        yyval = Value::NodeList(nodes);
                    },


  436 =>  /* block_param: f_rest_arg "," f_arg opt_block_args_tail  */
  /* "src/parser/parse.y":4174  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(3));
                        let mut f_arg =  NodeList::from(yystack.owned_value_at(1));
                        let mut opt_block_args_tail =  NodeList::from(yystack.owned_value_at(0));

                        nodes.reserve(f_arg.len() + opt_block_args_tail.len());
                        nodes.append(&mut f_arg);
                        nodes.append(&mut opt_block_args_tail);

                        yyval = Value::NodeList(nodes);
                    },


  437 =>  /* block_param: block_args_tail  */
  /* "src/parser/parse.y":4186  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  438 =>  /* opt_block_param: none  */
  /* "src/parser/parse.y":4192  */
                    {
                        yyval = Value::MaybeNode(
                            self.builder.args(None, vec![], None)
                        );
                    },


  439 =>  /* opt_block_param: block_param_def  */
  /* "src/parser/parse.y":4198  */
                    {
                        self.yylexer.command_start = true;
                        yyval =  yystack.owned_value_at(0);
                    },


  440 =>  /* block_param_def: "|" opt_bv_decl "|"  */
  /* "src/parser/parse.y":4205  */
                    {
                        self.max_numparam_stack.set_has_ordinary_params();
                        self.current_arg_stack.set(None);
                        self.context.set_in_argdef(false);

                        yyval = Value::MaybeNode(
                            self.builder.empty_block_args(
                                 Token::from(yystack.owned_value_at(2)),
                                 NodeList::from(yystack.owned_value_at(1)),
                                 Token::from(yystack.owned_value_at(0))
                            )
                        );
                    },


  441 =>  /* block_param_def: "|" block_param opt_bv_decl "|"  */
  /* "src/parser/parse.y":4219  */
                    {
                        self.max_numparam_stack.set_has_ordinary_params();
                        self.current_arg_stack.set(None);
                        self.context.set_in_argdef(false);

                        let mut nodes =  NodeList::from(yystack.owned_value_at(2));
                        nodes.append(&mut  NodeList::from(yystack.owned_value_at(1)));

                        yyval = Value::MaybeNode(
                            self.builder.args(
                                Some( Token::from(yystack.owned_value_at(3))),
                                nodes,
                                Some( Token::from(yystack.owned_value_at(0)))
                            )
                        );
                    },


  442 =>  /* opt_bv_decl: opt_nl  */
  /* "src/parser/parse.y":4239  */
                    {
                        yyval = Value::NodeList( Box::default() );
                    },


  443 =>  /* opt_bv_decl: opt_nl ";" bv_decls opt_nl  */
  /* "src/parser/parse.y":4243  */
                    {
                        yyval =  yystack.owned_value_at(1);
                    },


  444 =>  /* bv_decls: bvar  */
  /* "src/parser/parse.y":4249  */
                    {
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  445 =>  /* bv_decls: bv_decls "," bvar  */
  /* "src/parser/parse.y":4253  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(2));
                        nodes.push(  Node::from(yystack.owned_value_at(0)) );
                        yyval = Value::NodeList(nodes);
                    },


  446 =>  /* bvar: "local variable or method"  */
  /* "src/parser/parse.y":4261  */
                    {
                        let ident_t =  Token::from(yystack.owned_value_at(0));
                        self.static_env.declare(clone_value(&ident_t).as_str());
                        yyval = Value::Node(
                            self.builder.shadowarg(ident_t)?
                        );
                    },


  447 =>  /* bvar: f_bad_arg  */
  /* "src/parser/parse.y":4269  */
                    {
                        yyval = Value::None;
                    },


  448 =>  /* paren_arg_start: %empty  */
  /* "src/parser/parse.y":4275  */
                    {
                        yyval = Value::Cmdarg(self.yylexer.cmdarg.clone());
                        if self.yylexer.version < 24 {
                            self.yylexer.cmdarg.clear();
                        }
                    },


  449 =>  /* @21: %empty  */
  /* "src/parser/parse.y":4284  */
                    {
                        self.static_env.extend_dynamic();
                        self.max_numparam_stack.push(false);
                        yyval = Value::Num(self.yylexer.lpar_beg);
                        self.yylexer.lpar_beg = self.yylexer.paren_nest;
                    },


  450 =>  /* @22: %empty  */
  /* "src/parser/parse.y":4290  */
                    {
                        yyval = Value::Context(self.context.dump());
                        self.context.set_in_lambda(true);
                    },


  451 =>  /* @23: %empty  */
  /* "src/parser/parse.y":4295  */
                    {
                        yyval = Value::Cmdarg(if self.yylexer.version == 20 {
                            self.yylexer.cmdarg.clone()
                        } else {
                            self.yylexer.enter_cmdarg()
                        });
                    },


  452 =>  /* lambda: "->" @21 @22 f_larglist @23 lambda_body  */
  /* "src/parser/parse.y":4303  */
                    {
                        self.yylexer.lpar_beg =  Num::from(yystack.owned_value_at(4));

                        let lambda_call = self.builder.call_lambda( Token::from(yystack.owned_value_at(5)));
                        let args = self.max_numparam_stack.args_type( MaybeBoxedNode::from(yystack.owned_value_at(2)));
                        let LambdaBody { begin_t, body, end_t } =  LambdaBody::from(yystack.owned_value_at(0));

                        self.max_numparam_stack.pop();
                        self.static_env.unextend();
                        if self.yylexer.version != 20 {
                            self.yylexer.leave_cmdarg( Cmdarg::from(yystack.owned_value_at(1)));
                            if self.yylexer.version < 24 {
                                self.yylexer.cmdarg.pop_active();
                            }
                        }
                        self.context.set_in_lambda( Context::from(yystack.owned_value_at(3)).in_lambda());

                        yyval = Value::Node(
                            self.builder.block(
                                lambda_call,
                                begin_t,
                                args,
                                body,
                                end_t
                            )?
                        );
                    },


  453 =>  /* f_larglist: "( (tLPAREN2)" f_args opt_bv_decl ")"  */
  /* "src/parser/parse.y":4333  */
                    {
                        self.context.set_in_argdef(false);
                        self.max_numparam_stack.set_has_ordinary_params();

                        let mut nodes =  NodeList::from(yystack.owned_value_at(2));
                        nodes.append(&mut  NodeList::from(yystack.owned_value_at(1)));

                        yyval = Value::MaybeNode(
                            self.builder.args(
                                Some( Token::from(yystack.owned_value_at(3))),
                                nodes,
                                Some( Token::from(yystack.owned_value_at(0)))
                            )
                        );
                    },


  454 =>  /* f_larglist: f_args  */
  /* "src/parser/parse.y":4349  */
                    {
                        self.context.set_in_argdef(false);
                        let args =  NodeList::from(yystack.owned_value_at(0));
                        if !args.is_empty() {
                            self.max_numparam_stack.set_has_ordinary_params();
                        }
                        yyval = Value::MaybeNode(
                            self.builder.args(None, args, None)
                        );
                    },


  455 =>  /* @24: %empty  */
  /* "src/parser/parse.y":4362  */
                    {
                        yyval = Value::Context(self.context.dump());
                        self.context.set_in_lambda(true);
                    },


  456 =>  /* lambda_body: tLAMBEG @24 compstmt "}"  */
  /* "src/parser/parse.y":4367  */
                    {
                        self.context.set_in_lambda( Context::from(yystack.owned_value_at(2)).in_lambda());
                        yyval = Value::new_lambda_body(
                            LambdaBody {
                                begin_t:  Token::from(yystack.owned_value_at(3)),
                                body:  MaybeBoxedNode::from(yystack.owned_value_at(1)),
                                end_t:  Token::from(yystack.owned_value_at(0))
                            }
                        );
                    },


  457 =>  /* @25: %empty  */
  /* "src/parser/parse.y":4378  */
                    {
                        yyval = Value::Context(self.context.dump());
                        self.context.set_in_lambda(true);
                    },


  458 =>  /* lambda_body: "`do' for lambda" @25 bodystmt k_end  */
  /* "src/parser/parse.y":4383  */
                    {
                        self.check_plain_body(26)?;
                        self.context.set_in_lambda( Context::from(yystack.owned_value_at(2)).in_lambda());
                        yyval = Value::new_lambda_body(
                            LambdaBody {
                                begin_t:  Token::from(yystack.owned_value_at(3)),
                                body:  MaybeBoxedNode::from(yystack.owned_value_at(1)),
                                end_t:  Token::from(yystack.owned_value_at(0))
                            }
                        );
                    },


  459 =>  /* @26: %empty  */
  /* "src/parser/parse.y":4397  */
                    {
                        yyval = Value::Context(self.context.dump());
                        self.context.set_in_block(true);
                    },


  460 =>  /* do_block: k_do_block @26 do_body k_end  */
  /* "src/parser/parse.y":4402  */
                    {
                        self.context.set_in_block( Context::from(yystack.owned_value_at(2)).in_block());
                        let DoBody { args_type, body } =  DoBody::from(yystack.owned_value_at(1));
                        yyval = Value::new_do_block(
                            DoBlock {
                                begin_t:  Token::from(yystack.owned_value_at(3)),
                                args_type,
                                body,
                                end_t:  Token::from(yystack.owned_value_at(0))
                            }
                        );
                    },


  461 =>  /* block_call: command do_block  */
  /* "src/parser/parse.y":4417  */
                    {
                        let DoBlock { begin_t, args_type, body, end_t } =  DoBlock::from(yystack.owned_value_at(0));
                        yyval = Value::Node(
                            self.builder.block(
                                 BoxedNode::from(yystack.owned_value_at(1)),
                                begin_t,
                                args_type,
                                body,
                                end_t
                            )?
                        );
                    },


  462 =>  /* block_call: block_call call_op2 operation2 opt_paren_args  */
  /* "src/parser/parse.y":4430  */
                    {
                        let OptParenArgs { begin_t, args, end_t } =  OptParenArgs::from(yystack.owned_value_at(0));
                        yyval = Value::Node(
                            self.builder.call_method(
                                Some( BoxedNode::from(yystack.owned_value_at(3))),
                                Some( Token::from(yystack.owned_value_at(2))),
                                Some( Token::from(yystack.owned_value_at(1))),
                                begin_t,
                                args,
                                end_t
                            )
                        );
                    },


  463 =>  /* block_call: block_call call_op2 paren_args  */
  /* "src/parser/parse.y":4444  */
                    {
                        self.builder.since(40, yystack.location_at (1))?;
                        let ParenArgs { begin_t, args, end_t } =  ParenArgs::from(yystack.owned_value_at(0));
                        yyval = Value::Node(
                            self.builder.call_method(
                                Some( BoxedNode::from(yystack.owned_value_at(2))),
                                Some( Token::from(yystack.owned_value_at(1))),
                                None,
                                Some(begin_t),
                                args,
                                Some(end_t)
                            )
                        );
                    },


  464 =>  /* block_call: block_call call_op2 operation2 opt_paren_args brace_block  */
  /* "src/parser/parse.y":4459  */
                    {
                        let OptParenArgs { begin_t, args, end_t } =  OptParenArgs::from(yystack.owned_value_at(1));
                        let method_call = self.builder.call_method(
                            Some( BoxedNode::from(yystack.owned_value_at(4))),
                            Some( Token::from(yystack.owned_value_at(3))),
                            Some( Token::from(yystack.owned_value_at(2))),
                            begin_t,
                            args,
                            end_t
                        );

                        let BraceBlock { begin_t, args_type, body, end_t } =  BraceBlock::from(yystack.owned_value_at(0));
                        yyval = Value::Node(
                            self.builder.block(
                                method_call,
                                begin_t,
                                args_type,
                                body,
                                end_t
                            )?
                        );
                    },


  465 =>  /* block_call: block_call call_op2 operation2 command_args do_block  */
  /* "src/parser/parse.y":4482  */
                    {
                        let method_call = self.builder.call_method(
                            Some( BoxedNode::from(yystack.owned_value_at(4))),
                            Some( Token::from(yystack.owned_value_at(3))),
                            Some( Token::from(yystack.owned_value_at(2))),
                            None,
                             NodeList::from(yystack.owned_value_at(1)),
                            None
                        );

                        let DoBlock { begin_t, args_type, body, end_t } =  DoBlock::from(yystack.owned_value_at(0));
                        yyval = Value::Node(
                            self.builder.block(
                                method_call,
                                begin_t,
                                args_type,
                                body,
                                end_t
                            )?
                        );
                    },


  466 =>  /* method_call: fcall paren_args  */
  /* "src/parser/parse.y":4506  */
                    {
                        let ParenArgs { begin_t, args, end_t } =  ParenArgs::from(yystack.owned_value_at(0));

                        yyval = Value::Node(
                            self.builder.call_method(
                                None,
                                None,
                                Some( Token::from(yystack.owned_value_at(1))),
                                Some(begin_t),
                                args,
                                Some(end_t)
                            )
                        );
                    },


  467 =>  /* method_call: primary_value call_op operation2 opt_paren_args  */
  /* "src/parser/parse.y":4521  */
                    {
                        let OptParenArgs { begin_t, args, end_t } =  OptParenArgs::from(yystack.owned_value_at(0));

                        yyval = Value::Node(
                            self.builder.call_method(
                                Some( BoxedNode::from(yystack.owned_value_at(3))),
                                Some( Token::from(yystack.owned_value_at(2))),
                                Some( Token::from(yystack.owned_value_at(1))),
                                begin_t,
                                args,
                                end_t
                            )
                        );
                    },


  468 =>  /* method_call: primary_value "::" operation2 paren_args  */
  /* "src/parser/parse.y":4536  */
                    {
                        let ParenArgs { begin_t, args, end_t } =  ParenArgs::from(yystack.owned_value_at(0));

                        yyval = Value::Node(
                            self.builder.call_method(
                                Some( BoxedNode::from(yystack.owned_value_at(3))),
                                Some( Token::from(yystack.owned_value_at(2))),
                                Some( Token::from(yystack.owned_value_at(1))),
                                Some(begin_t),
                                args,
                                Some(end_t)
                            )
                        );
                    },


  469 =>  /* method_call: primary_value "::" operation3  */
  /* "src/parser/parse.y":4551  */
                    {
                        yyval = Value::Node(
                            self.builder.call_method(
                                Some( BoxedNode::from(yystack.owned_value_at(2))),
                                Some( Token::from(yystack.owned_value_at(1))),
                                Some( Token::from(yystack.owned_value_at(0))),
                                None,
                                vec![],
                                None
                            )
                        );
                    },


  470 =>  /* method_call: primary_value call_op paren_args  */
  /* "src/parser/parse.y":4564  */
                    {
                        let ParenArgs { begin_t, args, end_t } =  ParenArgs::from(yystack.owned_value_at(0));

                        yyval = Value::Node(
                            self.builder.call_method(
                                Some( BoxedNode::from(yystack.owned_value_at(2))),
                                Some( Token::from(yystack.owned_value_at(1))),
                                None,
                                Some(begin_t),
                                args,
                                Some(end_t)
                            )
                        );
                    },


  471 =>  /* method_call: primary_value "::" paren_args  */
  /* "src/parser/parse.y":4579  */
                    {
                        let ParenArgs { begin_t, args, end_t } =  ParenArgs::from(yystack.owned_value_at(0));

                        yyval = Value::Node(
                            self.builder.call_method(
                                Some( BoxedNode::from(yystack.owned_value_at(2))),
                                Some( Token::from(yystack.owned_value_at(1))),
                                None,
                                Some(begin_t),
                                args,
                                Some(end_t)
                            )
                        );
                    },


  472 =>  /* method_call: "`super'" paren_args  */
  /* "src/parser/parse.y":4594  */
                    {
                        let ParenArgs { begin_t, args, end_t } =  ParenArgs::from(yystack.owned_value_at(0));

                        yyval = Value::Node(
                            self.builder.keyword_cmd(
                                KeywordCmd::Super,
                                 Token::from(yystack.owned_value_at(1)),
                                Some(begin_t),
                                args,
                                Some(end_t)
                            )?
                        );
                    },


  473 =>  /* method_call: "`super'"  */
  /* "src/parser/parse.y":4608  */
                    {
                        yyval = Value::Node(
                            self.builder.keyword_cmd(
                                KeywordCmd::Zsuper,
                                 Token::from(yystack.owned_value_at(0)),
                                None,
                                vec![],
                                None
                            )?
                        );
                    },


  474 =>  /* method_call: primary_value "[ (tLBRACK2)" block_command rbracket  */
  /* "src/parser/parse.y":4620  */
                    {
                        self.builder.since(34, yystack.location_at (1))?;
                        yyval = Value::Node(
                            self.builder.index(
                                 BoxedNode::from(yystack.owned_value_at(3)),
                                 Token::from(yystack.owned_value_at(2)),
                                vec![  Node::from(yystack.owned_value_at(1)) ],
                                 Token::from(yystack.owned_value_at(0))
                            )
                        );
                    },


  475 =>  /* method_call: primary_value "[ (tLBRACK2)" opt_call_args rbracket  */
  /* "src/parser/parse.y":4632  */
                    {
                        yyval = Value::Node(
                            self.builder.index(
                                 BoxedNode::from(yystack.owned_value_at(3)),
                                 Token::from(yystack.owned_value_at(2)),
                                 NodeList::from(yystack.owned_value_at(1)),
                                 Token::from(yystack.owned_value_at(0))
                            )
                        );
                    },


  476 =>  /* @27: %empty  */
  /* "src/parser/parse.y":4645  */
                    {
                        yyval = Value::Context(self.context.dump());
                        self.context.set_in_block(true);
                    },


  477 =>  /* brace_block: "{ (tLCURLY)" @27 brace_body "}"  */
  /* "src/parser/parse.y":4650  */
                    {
                        let BraceBody { args_type, body } =  BraceBody::from(yystack.owned_value_at(1));
                        self.context.set_in_block( Context::from(yystack.owned_value_at(2)).in_block());

                        yyval = Value::new_brace_block(
                            BraceBlock {
                                begin_t:  Token::from(yystack.owned_value_at(3)),
                                args_type,
                                body,
                                end_t:  Token::from(yystack.owned_value_at(0))
                            }
                        );
                    },


  478 =>  /* @28: %empty  */
  /* "src/parser/parse.y":4664  */
                    {
                        yyval = Value::Context(self.context.dump());
                        self.context.set_in_block(true);
                    },


  479 =>  /* brace_block: k_do @28 do_body k_end  */
  /* "src/parser/parse.y":4669  */
                    {
                        let DoBody { args_type, body } =  DoBody::from(yystack.owned_value_at(1));
                        self.context.set_in_block( Context::from(yystack.owned_value_at(2)).in_block());

                        yyval = Value::new_brace_block(
                            BraceBlock {
                                begin_t:  Token::from(yystack.owned_value_at(3)),
                                args_type,
                                body,
                                end_t:  Token::from(yystack.owned_value_at(0))
                            }
                        );
                    },


  480 =>  /* @29: %empty  */
  /* "src/parser/parse.y":4684  */
                    {
                        self.static_env.extend_dynamic();
                        self.max_numparam_stack.push(false);
                        yyval = Value::None;
                    },


  481 =>  /* brace_body: @29 opt_block_param compstmt  */
  /* "src/parser/parse.y":4690  */
                    {
                        let args_type = self.max_numparam_stack.args_type( MaybeBoxedNode::from(yystack.owned_value_at(1)));

                        self.max_numparam_stack.pop();
                        self.static_env.unextend();

                        yyval = Value::new_brace_body(
                            BraceBody {
                                args_type,
                                body:  MaybeBoxedNode::from(yystack.owned_value_at(0))
                            }
                        );
                    },


  482 =>  /* @30: %empty  */
  /* "src/parser/parse.y":4705  */
                    {
                        self.static_env.extend_dynamic();
                        self.max_numparam_stack.push(false);
                        if self.yylexer.version >= 24 {
                            self.yylexer.cmdarg.push(false);
                        }
                        yyval = Value::None;
                    },


  483 =>  /* do_body: @30 opt_block_param bodystmt  */
  /* "src/parser/parse.y":4714  */
                    {
                        self.check_plain_body(25)?;
                        let args_type = self.max_numparam_stack.args_type( MaybeBoxedNode::from(yystack.owned_value_at(1)));

                        self.max_numparam_stack.pop();
                        self.static_env.unextend();
                        if self.yylexer.version >= 24 {
                            self.yylexer.cmdarg.pop();
                        }

                        yyval = Value::new_do_body(
                            DoBody { args_type, body:  MaybeBoxedNode::from(yystack.owned_value_at(0)) }
                        );
                    },


  484 =>  /* case_args: arg_value  */
  /* "src/parser/parse.y":4731  */
                    {
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  485 =>  /* case_args: "*" arg_value  */
  /* "src/parser/parse.y":4735  */
                    {
                        yyval = Value::NodeList(
                            Box::new(
                                vec![
                                    *self.builder.splat(
                                         Token::from(yystack.owned_value_at(1)),
                                        Some( BoxedNode::from(yystack.owned_value_at(0)))
                                    )
                                ]
                            )
                        );
                    },


  486 =>  /* case_args: case_args "," arg_value  */
  /* "src/parser/parse.y":4748  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(2));
                        nodes.push(  Node::from(yystack.owned_value_at(0)) );
                        yyval = Value::NodeList(nodes);
                    },


  487 =>  /* case_args: case_args "," "*" arg_value  */
  /* "src/parser/parse.y":4754  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(3));
                        let splat = *self.builder.splat( Token::from(yystack.owned_value_at(1)), Some( BoxedNode::from(yystack.owned_value_at(0))));
                        nodes.push(splat);
                        yyval = Value::NodeList(nodes);
                    },


  488 =>  /* case_body: k_when case_args then compstmt cases  */
  /* "src/parser/parse.y":4765  */
                    {
                        let when = *self.builder.when( Token::from(yystack.owned_value_at(4)),  NodeList::from(yystack.owned_value_at(3)),  Token::from(yystack.owned_value_at(2)),  MaybeBoxedNode::from(yystack.owned_value_at(1)));
                        let Cases { mut when_bodies, opt_else } =  Cases::from(yystack.owned_value_at(0));

                        let mut nodes = Vec::with_capacity(1 + when_bodies.len());
                        nodes.push(when);
                        nodes.append(&mut when_bodies);

                        yyval = Value::new_case_body(CaseBody { when_bodies: nodes, opt_else });
                    },


  489 =>  /* cases: opt_else  */
  /* "src/parser/parse.y":4778  */
                    {
                        yyval = Value::new_cases(Cases { when_bodies: vec![], opt_else:  OptElse::from(yystack.owned_value_at(0)) });
                    },


  490 =>  /* cases: case_body  */
  /* "src/parser/parse.y":4782  */
                    {
                        let CaseBody { when_bodies, opt_else } =  CaseBody::from(yystack.owned_value_at(0));
                        yyval = Value::new_cases(Cases { when_bodies, opt_else });
                    },


  491 =>  /* @31: %empty  */
  /* "src/parser/parse.y":4789  */
                    {
                        self.builder.since(27, yystack.location_at (0))?;
                        self.yylexer.lex_state.set(EXPR_BEG|EXPR_LABEL);
                        self.yylexer.command_start = false;
                        self.pattern_variables.push();
                        self.pattern_hash_keys.push();

                        yyval = Value::Bool(self.context.in_kwarg());
                        self.context.set_in_kwarg(true);
                    },


  492 =>  /* @32: %empty  */
  /* "src/parser/parse.y":4800  */
                    {
                        self.context.set_in_kwarg( Bool::from(yystack.owned_value_at(2)));
                        self.pattern_variables.pop();
                        self.pattern_hash_keys.pop();
                        yyval = Value::None;
                    },


  493 =>  /* p_case_body: "`in'" @31 p_top_expr then @32 compstmt p_cases  */
  /* "src/parser/parse.y":4808  */
                    {
                        let PCases { mut in_bodies, opt_else } =  PCases::from(yystack.owned_value_at(0));
                        let PTopExpr { pattern, guard } =  PTopExpr::from(yystack.owned_value_at(4));

                        let mut nodes = Vec::with_capacity(1 + in_bodies.len());
                        nodes.push(
                            *self.builder.in_pattern(
                                 Token::from(yystack.owned_value_at(6)),
                                pattern,
                                guard,
                                 Token::from(yystack.owned_value_at(3)),
                                 MaybeBoxedNode::from(yystack.owned_value_at(1))
                            )
                        );
                        nodes.append(&mut in_bodies);

                        yyval = Value::new_p_case_body(PCaseBody { in_bodies: nodes, opt_else  });
                    },


  494 =>  /* p_cases: opt_else  */
  /* "src/parser/parse.y":4829  */
                    {
                        yyval = Value::new_p_cases(PCases { in_bodies: vec![], opt_else:  OptElse::from(yystack.owned_value_at(0)) });
                    },


  495 =>  /* p_cases: p_case_body  */
  /* "src/parser/parse.y":4833  */
                    {
                        let PCaseBody { in_bodies, opt_else } =  PCaseBody::from(yystack.owned_value_at(0));
                        yyval = Value::new_p_cases(PCases { in_bodies, opt_else });
                    },


  496 =>  /* p_top_expr: p_top_expr_body  */
  /* "src/parser/parse.y":4840  */
                    {
                        yyval = Value::new_p_top_expr(PTopExpr { pattern:  BoxedNode::from(yystack.owned_value_at(0)), guard: None });
                    },


  497 =>  /* p_top_expr: p_top_expr_body "`if' modifier" expr_value  */
  /* "src/parser/parse.y":4844  */
                    {
                        let guard = self.builder.if_guard( Token::from(yystack.owned_value_at(1)),  BoxedNode::from(yystack.owned_value_at(0)));
                        yyval = Value::new_p_top_expr(PTopExpr { pattern:  BoxedNode::from(yystack.owned_value_at(2)), guard: Some(guard) });
                    },


  498 =>  /* p_top_expr: p_top_expr_body "`unless' modifier" expr_value  */
  /* "src/parser/parse.y":4849  */
                    {
                        let guard = self.builder.unless_guard( Token::from(yystack.owned_value_at(1)),  BoxedNode::from(yystack.owned_value_at(0)));
                        yyval = Value::new_p_top_expr(PTopExpr { pattern:  BoxedNode::from(yystack.owned_value_at(2)), guard: Some(guard) });
                    },


  499 =>  /* p_top_expr_body: p_expr  */
  /* "src/parser/parse.y":4856  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  500 =>  /* p_top_expr_body: p_expr ","  */
  /* "src/parser/parse.y":4860  */
                    {
                        yyval = Value::Node(
                            self.builder.array_pattern(
                                None,
                                vec![  Node::from(yystack.owned_value_at(1)) ],
                                Some( Token::from(yystack.owned_value_at(0))),
                                None
                            )
                        );
                    },


  501 =>  /* p_top_expr_body: p_expr "," p_args  */
  /* "src/parser/parse.y":4871  */
                    {
                        let MatchPatternWithTrailingComma { mut elements, trailing_comma } =  MatchPatternWithTrailingComma::from(yystack.owned_value_at(0));

                        let mut nodes = Vec::with_capacity(1 + elements.len());
                        nodes.push( Node::from(yystack.owned_value_at(2)));
                        nodes.append(&mut elements);

                        yyval = Value::Node(
                            self.builder.array_pattern(None, nodes, trailing_comma, None)
                        );
                    },


  502 =>  /* p_top_expr_body: p_find  */
  /* "src/parser/parse.y":4883  */
                    {
                        yyval = Value::Node(
                            self.builder.find_pattern(None,  NodeList::from(yystack.owned_value_at(0)), None)
                        );
                    },


  503 =>  /* p_top_expr_body: p_args_tail  */
  /* "src/parser/parse.y":4889  */
                    {
                        yyval = Value::Node(
                            self.builder.array_pattern(None,  NodeList::from(yystack.owned_value_at(0)), None, None)
                        );
                    },


  504 =>  /* p_top_expr_body: p_kwargs  */
  /* "src/parser/parse.y":4895  */
                    {
                        yyval = Value::Node(
                            self.builder.hash_pattern(None,  NodeList::from(yystack.owned_value_at(0)), None)
                        );
                    },


  505 =>  /* p_expr: p_as  */
  /* "src/parser/parse.y":4903  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  506 =>  /* p_as: p_expr "=>" p_variable  */
  /* "src/parser/parse.y":4909  */
                    {
                        yyval = Value::Node(
                            self.builder.match_as(
                                 BoxedNode::from(yystack.owned_value_at(2)),
                                 Token::from(yystack.owned_value_at(1)),
                                 BoxedNode::from(yystack.owned_value_at(0))
                            )
                        );
                    },


  507 =>  /* p_as: p_alt  */
  /* "src/parser/parse.y":4919  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  508 =>  /* p_alt: p_alt "|" p_expr_basic  */
  /* "src/parser/parse.y":4925  */
                    {
                        yyval = Value::Node(
                            self.builder.match_alt(
                                 BoxedNode::from(yystack.owned_value_at(2)),
                                 Token::from(yystack.owned_value_at(1)),
                                 BoxedNode::from(yystack.owned_value_at(0))
                            )
                        );
                    },


  509 =>  /* p_alt: p_expr_basic  */
  /* "src/parser/parse.y":4935  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  510 =>  /* p_lparen: "( (tLPAREN2)"  */
  /* "src/parser/parse.y":4941  */
                    {
                        yyval =  yystack.owned_value_at(0);
                        self.pattern_hash_keys.push();
                    },


  511 =>  /* p_lbracket: "[ (tLBRACK2)"  */
  /* "src/parser/parse.y":4948  */
                    {
                        yyval =  yystack.owned_value_at(0);
                        self.pattern_hash_keys.push();
                    },


  512 =>  /* p_expr_basic: p_value  */
  /* "src/parser/parse.y":4955  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  513 =>  /* p_expr_basic: p_variable  */
  /* "src/parser/parse.y":4959  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  514 =>  /* p_expr_basic: p_const p_lparen p_args rparen  */
  /* "src/parser/parse.y":4963  */
                    {
                        self.pattern_hash_keys.pop();
                        let MatchPatternWithTrailingComma { elements, trailing_comma } =  MatchPatternWithTrailingComma::from(yystack.owned_value_at(1));
                        let pattern = self.builder.array_pattern(None, elements, trailing_comma, None);
                        yyval = Value::Node(
                            self.builder.const_pattern(
                                 BoxedNode::from(yystack.owned_value_at(3)),
                                 Token::from(yystack.owned_value_at(2)),
                                pattern,
                                 Token::from(yystack.owned_value_at(0))
                            )
                        );
                    },


  515 =>  /* p_expr_basic: p_const p_lparen p_find rparen  */
  /* "src/parser/parse.y":4977  */
                    {
                        self.pattern_hash_keys.pop();
                        let pattern = self.builder.find_pattern(None,  NodeList::from(yystack.owned_value_at(1)), None);
                        yyval = Value::Node(
                            self.builder.const_pattern(
                                 BoxedNode::from(yystack.owned_value_at(3)),
                                 Token::from(yystack.owned_value_at(2)),
                                pattern,
                                 Token::from(yystack.owned_value_at(0))
                            )
                        );
                    },


  516 =>  /* p_expr_basic: p_const p_lparen p_kwargs rparen  */
  /* "src/parser/parse.y":4990  */
                    {
                        self.pattern_hash_keys.pop();
                        let pattern = self.builder.hash_pattern(None,  NodeList::from(yystack.owned_value_at(1)), None);
                        yyval = Value::Node(
                            self.builder.const_pattern(
                                 BoxedNode::from(yystack.owned_value_at(3)),
                                 Token::from(yystack.owned_value_at(2)),
                                pattern,
                                 Token::from(yystack.owned_value_at(0))
                            )
                        );
                    },


  517 =>  /* p_expr_basic: p_const "( (tLPAREN2)" rparen  */
  /* "src/parser/parse.y":5003  */
                    {
                        let lparen =  Token::from(yystack.owned_value_at(1));
                        let rparen =  Token::from(yystack.owned_value_at(0));
                        let pattern = self.builder.array_pattern(
                            Some(lparen.clone()),
                            vec![],
                            None,
                            Some(rparen.clone())
                        );
                        yyval = Value::Node(
                            self.builder.const_pattern(
                                 BoxedNode::from(yystack.owned_value_at(2)),
                                lparen,
                                pattern,
                                rparen
                            )
                        );
                    },


  518 =>  /* p_expr_basic: p_const p_lbracket p_args rbracket  */
  /* "src/parser/parse.y":5022  */
                    {
                        self.pattern_hash_keys.pop();
                        let MatchPatternWithTrailingComma { elements, trailing_comma } =  MatchPatternWithTrailingComma::from(yystack.owned_value_at(1));
                        let pattern = self.builder.array_pattern(None, elements, trailing_comma, None);
                        yyval = Value::Node(
                            self.builder.const_pattern(
                                 BoxedNode::from(yystack.owned_value_at(3)),
                                 Token::from(yystack.owned_value_at(2)),
                                pattern,
                                 Token::from(yystack.owned_value_at(0))
                            )
                        );
                    },


  519 =>  /* p_expr_basic: p_const p_lbracket p_find rbracket  */
  /* "src/parser/parse.y":5036  */
                    {
                        self.pattern_hash_keys.pop();
                        let pattern = self.builder.find_pattern(None,  NodeList::from(yystack.owned_value_at(1)), None);
                        yyval = Value::Node(
                            self.builder.const_pattern(
                                 BoxedNode::from(yystack.owned_value_at(3)),
                                 Token::from(yystack.owned_value_at(2)),
                                pattern,
                                 Token::from(yystack.owned_value_at(0))
                            )
                        );
                    },


  520 =>  /* p_expr_basic: p_const p_lbracket p_kwargs rbracket  */
  /* "src/parser/parse.y":5049  */
                    {
                        self.pattern_hash_keys.pop();
                        let pattern = self.builder.hash_pattern(None,  NodeList::from(yystack.owned_value_at(1)), None);
                        yyval = Value::Node(
                            self.builder.const_pattern(
                                 BoxedNode::from(yystack.owned_value_at(3)),
                                 Token::from(yystack.owned_value_at(2)),
                                pattern,
                                 Token::from(yystack.owned_value_at(0))
                            )
                        );
                    },


  521 =>  /* p_expr_basic: p_const "[ (tLBRACK2)" rbracket  */
  /* "src/parser/parse.y":5062  */
                    {
                        let lparen =  Token::from(yystack.owned_value_at(1));
                        let rparen =  Token::from(yystack.owned_value_at(0));
                        let pattern = self.builder.array_pattern(
                            Some(lparen.clone()),
                            vec![],
                            None,
                            Some(rparen.clone())
                        );
                        yyval = Value::Node(
                            self.builder.const_pattern(
                                 BoxedNode::from(yystack.owned_value_at(2)),
                                lparen,
                                pattern,
                                rparen
                            )
                        );
                    },


  522 =>  /* p_expr_basic: "[" p_args rbracket  */
  /* "src/parser/parse.y":5081  */
                    {
                        let MatchPatternWithTrailingComma { elements, trailing_comma } =  MatchPatternWithTrailingComma::from(yystack.owned_value_at(1));
                        yyval = Value::Node(
                            self.builder.array_pattern(
                                Some( Token::from(yystack.owned_value_at(2))),
                                elements,
                                trailing_comma,
                                Some( Token::from(yystack.owned_value_at(0)))
                            )
                        );
                    },


  523 =>  /* p_expr_basic: "[" p_find rbracket  */
  /* "src/parser/parse.y":5093  */
                    {
                        yyval = Value::Node(
                            self.builder.find_pattern(
                                Some( Token::from(yystack.owned_value_at(2))),
                                 NodeList::from(yystack.owned_value_at(1)),
                                Some( Token::from(yystack.owned_value_at(0)))
                            )
                        );
                    },


  524 =>  /* p_expr_basic: "[" rbracket  */
  /* "src/parser/parse.y":5103  */
                    {
                        yyval = Value::Node(
                            self.builder.array_pattern(
                                Some( Token::from(yystack.owned_value_at(1))),
                                vec![],
                                None,
                                Some( Token::from(yystack.owned_value_at(0)))
                            )
                        );
                    },


  525 =>  /* @33: %empty  */
  /* "src/parser/parse.y":5114  */
                    {
                        self.pattern_hash_keys.push();
                        yyval = Value::Bool(self.context.in_kwarg());
                        self.context.set_in_kwarg(false);
                    },


  526 =>  /* p_expr_basic: "{" @33 p_kwargs rbrace  */
  /* "src/parser/parse.y":5120  */
                    {
                        self.pattern_hash_keys.pop();
                        self.context.set_in_kwarg( Bool::from(yystack.owned_value_at(2)));
                        yyval = Value::Node(
                            self.builder.hash_pattern(
                                Some( Token::from(yystack.owned_value_at(3))),
                                 NodeList::from(yystack.owned_value_at(1)),
                                Some( Token::from(yystack.owned_value_at(0)))
                            )
                        );
                    },


  527 =>  /* p_expr_basic: "{" rbrace  */
  /* "src/parser/parse.y":5132  */
                    {
                        yyval = Value::Node(
                            self.builder.hash_pattern(
                                Some( Token::from(yystack.owned_value_at(1))),
                                vec![],
                                Some( Token::from(yystack.owned_value_at(0))),
                            )
                        );
                    },


  528 =>  /* @34: %empty  */
  /* "src/parser/parse.y":5142  */
                    {
                        self.pattern_hash_keys.push();
                        yyval = Value::None;
                    },


  529 =>  /* p_expr_basic: "(" @34 p_expr rparen  */
  /* "src/parser/parse.y":5147  */
                    {
                        self.pattern_hash_keys.pop();
                        yyval = Value::Node(
                            self.builder.begin(
                                 Token::from(yystack.owned_value_at(3)),
                                Some( BoxedNode::from(yystack.owned_value_at(1))),
                                 Token::from(yystack.owned_value_at(0))
                            )
                        );
                    },


  530 =>  /* p_args: p_expr  */
  /* "src/parser/parse.y":5160  */
                    {
                        yyval = Value::new_match_pattern_with_trailing_comma(
                            MatchPatternWithTrailingComma {
                                elements: vec![  Node::from(yystack.owned_value_at(0)) ],
                                trailing_comma: None
                            }
                        );
                    },


  531 =>  /* p_args: p_args_head  */
  /* "src/parser/parse.y":5169  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  532 =>  /* p_args: p_args_head p_arg  */
  /* "src/parser/parse.y":5173  */
                    {
                        let mut elements =  MatchPatternWithTrailingComma::from(yystack.owned_value_at(1)).elements;
                        elements.push( Node::from(yystack.owned_value_at(0)));

                        yyval = Value::new_match_pattern_with_trailing_comma(
                            MatchPatternWithTrailingComma {
                                elements,
                                trailing_comma: None
                            }
                        );
                    },


  533 =>  /* p_args: p_args_head p_rest  */
  /* "src/parser/parse.y":5185  */
                    {
                        let mut elements =  MatchPatternWithTrailingComma::from(yystack.owned_value_at(1)).elements;
                        let p_rest =  Node::from(yystack.owned_value_at(0));
                        elements.push(p_rest);

                        yyval = Value::new_match_pattern_with_trailing_comma(
                            MatchPatternWithTrailingComma {
                                elements,
                                trailing_comma: None
                            }
                        );
                    },


  534 =>  /* p_args: p_args_head p_rest "," p_args_post  */
  /* "src/parser/parse.y":5198  */
                    {
                        let mut elements =  MatchPatternWithTrailingComma::from(yystack.owned_value_at(3)).elements;
                        let p_rest =  Node::from(yystack.owned_value_at(2));
                        let mut p_args_post =  NodeList::from(yystack.owned_value_at(0));

                        elements.reserve(1 + p_args_post.len());
                        elements.push(p_rest);
                        elements.append(&mut p_args_post);

                        yyval = Value::new_match_pattern_with_trailing_comma(
                            MatchPatternWithTrailingComma {
                                elements,
                                trailing_comma: None
                            }
                        );
                    },


  535 =>  /* p_args: p_args_tail  */
  /* "src/parser/parse.y":5215  */
                    {
                        yyval = Value::new_match_pattern_with_trailing_comma(
                            MatchPatternWithTrailingComma {
                                elements:  NodeList::from(yystack.owned_value_at(0)),
                                trailing_comma: None
                            }
                        );
                    },


  536 =>  /* p_args_head: p_arg ","  */
  /* "src/parser/parse.y":5226  */
                    {
                        yyval = Value::new_match_pattern_with_trailing_comma(
                            MatchPatternWithTrailingComma {
                                elements: vec![ Node::from(yystack.owned_value_at(1))],
                                trailing_comma: Some( Token::from(yystack.owned_value_at(0))),
                            }
                        );
                    },


  537 =>  /* p_args_head: p_args_head p_arg ","  */
  /* "src/parser/parse.y":5235  */
                    {
                        let mut elements =  MatchPatternWithTrailingComma::from(yystack.owned_value_at(2)).elements;
                        elements.push( Node::from(yystack.owned_value_at(1)));

                        yyval = Value::new_match_pattern_with_trailing_comma(
                            MatchPatternWithTrailingComma {
                                elements,
                                trailing_comma: Some( Token::from(yystack.owned_value_at(0))),
                            }
                        );
                    },


  538 =>  /* p_args_tail: p_rest  */
  /* "src/parser/parse.y":5249  */
                    {
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  539 =>  /* p_args_tail: p_rest "," p_args_post  */
  /* "src/parser/parse.y":5253  */
                    {
                        let mut p_args_post =  NodeList::from(yystack.owned_value_at(0));
                        let mut nodes = Box::new(Vec::with_capacity(1 + p_args_post.len()));
                        nodes.push( Node::from(yystack.owned_value_at(2)));
                        nodes.append(&mut p_args_post);

                        yyval = Value::NodeList(nodes);
                    },


  540 =>  /* p_find: p_rest "," p_args_post "," p_rest  */
  /* "src/parser/parse.y":5264  */
                    {
                        self.builder.since(30, yystack.location_at (0))?;
                        let mut p_args_post =  NodeList::from(yystack.owned_value_at(2));
                        let mut nodes = Box::new(Vec::with_capacity(1 + p_args_post.len() + 1));
                        nodes.push( Node::from(yystack.owned_value_at(4)));
                        nodes.append(&mut p_args_post);
                        nodes.push( Node::from(yystack.owned_value_at(0)));

                        yyval = Value::NodeList(nodes);
                    },


  541 =>  /* p_rest: "*" "local variable or method"  */
  /* "src/parser/parse.y":5278  */
                    {
                        yyval = Value::Node(
                            self.builder.match_rest( Token::from(yystack.owned_value_at(1)), Some( Token::from(yystack.owned_value_at(0))))?
                        );
                    },


  542 =>  /* p_rest: "*"  */
  /* "src/parser/parse.y":5284  */
                    {
                        yyval = Value::Node(
                            self.builder.match_rest( Token::from(yystack.owned_value_at(0)), None)?
                        );
                    },


  543 =>  /* p_args_post: p_arg  */
  /* "src/parser/parse.y":5292  */
                    {
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  544 =>  /* p_args_post: p_args_post "," p_arg  */
  /* "src/parser/parse.y":5296  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(2));
                        nodes.push(  Node::from(yystack.owned_value_at(0)) );
                        yyval = Value::NodeList(nodes);
                    },


  545 =>  /* p_arg: p_expr  */
  /* "src/parser/parse.y":5304  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  546 =>  /* p_kwargs: p_kwarg "," p_any_kwrest  */
  /* "src/parser/parse.y":5310  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(2));
                        nodes.append(&mut  NodeList::from(yystack.owned_value_at(0)));

                        yyval = Value::NodeList(nodes);
                    },


  547 =>  /* p_kwargs: p_kwarg  */
  /* "src/parser/parse.y":5317  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  548 =>  /* p_kwargs: p_kwarg ","  */
  /* "src/parser/parse.y":5321  */
                    {
                        yyval =  yystack.owned_value_at(1);
                    },


  549 =>  /* p_kwargs: p_any_kwrest  */
  /* "src/parser/parse.y":5325  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  550 =>  /* p_kwarg: p_kw  */
  /* "src/parser/parse.y":5331  */
                    {
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  551 =>  /* p_kwarg: p_kwarg "," p_kw  */
  /* "src/parser/parse.y":5335  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(2));
                        nodes.push(  Node::from(yystack.owned_value_at(0)) );
                        yyval = Value::NodeList(nodes);
                    },


  552 =>  /* p_kw: p_kw_label p_expr  */
  /* "src/parser/parse.y":5343  */
                    {
                        yyval = Value::Node(
                            self.builder.match_pair(
                                 PKwLabel::from(yystack.owned_value_at(1)),
                                 BoxedNode::from(yystack.owned_value_at(0))
                            )?
                        );
                    },


  553 =>  /* p_kw: p_kw_label  */
  /* "src/parser/parse.y":5352  */
                    {
                        yyval = Value::Node(
                            self.builder.match_label(
                                 PKwLabel::from(yystack.owned_value_at(0)),
                            )?
                        );
                    },


  554 =>  /* p_kw_label: "label"  */
  /* "src/parser/parse.y":5362  */
                    {
                        yyval = Value::new_p_kw_label(
                            PKwLabel::PlainLabel( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  555 =>  /* p_kw_label: "string begin" string_contents tLABEL_END  */
  /* "src/parser/parse.y":5368  */
                    {
                        yyval = Value::new_p_kw_label(
                            PKwLabel::QuotedLabel( ( Token::from(yystack.owned_value_at(2)),  NodeList::from(yystack.owned_value_at(1)),  Token::from(yystack.owned_value_at(0))) )
                        );
                    },


  556 =>  /* p_kwrest: kwrest_mark "local variable or method"  */
  /* "src/parser/parse.y":5376  */
                    {
                        yyval = Value::NodeList(
                            Box::new(
                                vec![
                                    *self.builder.match_rest(
                                         Token::from(yystack.owned_value_at(1)),
                                        Some( Token::from(yystack.owned_value_at(0)))
                                    )?
                                ]
                            )
                        );
                    },


  557 =>  /* p_kwrest: kwrest_mark  */
  /* "src/parser/parse.y":5389  */
                    {
                        yyval = Value::NodeList(
                            Box::new(
                                vec![
                                    *self.builder.match_rest(
                                         Token::from(yystack.owned_value_at(0)),
                                        None
                                    )?
                                ]
                            )
                        );
                    },


  558 =>  /* p_kwnorest: kwrest_mark "`nil'"  */
  /* "src/parser/parse.y":5404  */
                    {
                        yyval = Value::new_no_kw_rest(
                            NoKwRest {
                                kwrest_mark:  Token::from(yystack.owned_value_at(1)),
                                k_nil:  Token::from(yystack.owned_value_at(0))
                            }
                        );
                    },


  559 =>  /* p_any_kwrest: p_kwrest  */
  /* "src/parser/parse.y":5415  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  560 =>  /* p_any_kwrest: p_kwnorest  */
  /* "src/parser/parse.y":5419  */
                    {
                        let NoKwRest { kwrest_mark, k_nil } =  NoKwRest::from(yystack.owned_value_at(0));
                        yyval = Value::NodeList(
                            Box::new(
                                vec![
                                    *self.builder.match_nil_pattern(
                                        kwrest_mark,
                                        k_nil
                                    )
                                ]
                            )
                        );
                    },


  561 =>  /* p_value: p_primitive  */
  /* "src/parser/parse.y":5435  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  562 =>  /* p_value: p_primitive ".." p_primitive  */
  /* "src/parser/parse.y":5439  */
                    {
                        let left =  BoxedNode::from(yystack.owned_value_at(2));
                        self.value_expr(&left)?;

                        let right =  BoxedNode::from(yystack.owned_value_at(0));
                        self.value_expr(&right)?;

                        yyval = Value::Node(
                            self.builder.range_inclusive(
                                Some(left),
                                 Token::from(yystack.owned_value_at(1)),
                                Some(right)
                            )
                        );
                    },


  563 =>  /* p_value: p_primitive "..." p_primitive  */
  /* "src/parser/parse.y":5455  */
                    {
                        let left =  BoxedNode::from(yystack.owned_value_at(2));
                        self.value_expr(&left)?;

                        let right =  BoxedNode::from(yystack.owned_value_at(0));
                        self.value_expr(&right)?;

                        yyval = Value::Node(
                            self.builder.range_exclusive(
                                Some(left),
                                 Token::from(yystack.owned_value_at(1)),
                                Some(right)
                            )
                        );
                    },


  564 =>  /* p_value: p_primitive ".."  */
  /* "src/parser/parse.y":5471  */
                    {
                        let left =  BoxedNode::from(yystack.owned_value_at(1));
                        self.value_expr(&left)?;

                        yyval = Value::Node(
                            self.builder.range_inclusive(
                                Some(left),
                                 Token::from(yystack.owned_value_at(0)),
                                None
                            )
                        );
                    },


  565 =>  /* p_value: p_primitive "..."  */
  /* "src/parser/parse.y":5484  */
                    {
                        let left =  BoxedNode::from(yystack.owned_value_at(1));
                        self.value_expr(&left)?;

                        yyval = Value::Node(
                            self.builder.range_exclusive(
                                Some(left),
                                 Token::from(yystack.owned_value_at(0)),
                                None
                            )
                        );
                    },


  566 =>  /* p_value: p_var_ref  */
  /* "src/parser/parse.y":5497  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  567 =>  /* p_value: p_expr_ref  */
  /* "src/parser/parse.y":5501  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  568 =>  /* p_value: p_const  */
  /* "src/parser/parse.y":5505  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  569 =>  /* p_value: "(.." p_primitive  */
  /* "src/parser/parse.y":5509  */
                    {
                        let right =  BoxedNode::from(yystack.owned_value_at(0));
                        self.value_expr(&right)?;

                        yyval = Value::Node(
                            self.builder.range_inclusive(
                                None,
                                 Token::from(yystack.owned_value_at(1)),
                                Some(right)
                            )
                        );
                    },


  570 =>  /* p_value: "(..." p_primitive  */
  /* "src/parser/parse.y":5522  */
                    {
                        let right =  BoxedNode::from(yystack.owned_value_at(0));
                        self.value_expr(&right)?;

                        yyval = Value::Node(
                            self.builder.range_exclusive(
                                None,
                                 Token::from(yystack.owned_value_at(1)),
                                Some(right)
                            )
                        );
                    },


  571 =>  /* p_primitive: literal  */
  /* "src/parser/parse.y":5537  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  572 =>  /* p_primitive: strings  */
  /* "src/parser/parse.y":5541  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  573 =>  /* p_primitive: xstring  */
  /* "src/parser/parse.y":5545  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  574 =>  /* p_primitive: regexp  */
  /* "src/parser/parse.y":5549  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  575 =>  /* p_primitive: words  */
  /* "src/parser/parse.y":5553  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  576 =>  /* p_primitive: qwords  */
  /* "src/parser/parse.y":5557  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  577 =>  /* p_primitive: symbols  */
  /* "src/parser/parse.y":5561  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  578 =>  /* p_primitive: qsymbols  */
  /* "src/parser/parse.y":5565  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  579 =>  /* p_primitive: keyword_variable  */
  /* "src/parser/parse.y":5569  */
                    {
                        yyval = Value::Node(
                            self.builder.accessible( BoxedNode::from(yystack.owned_value_at(0)))
                        );
                    },


  580 =>  /* p_primitive: lambda  */
  /* "src/parser/parse.y":5575  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  581 =>  /* p_variable: "local variable or method"  */
  /* "src/parser/parse.y":5581  */
                    {
                        yyval = Value::Node(
                            self.builder.assignable(
                                self.builder.match_var( Token::from(yystack.owned_value_at(0)))?
                            )?
                        );
                    },


  582 =>  /* p_var_ref: "^" "local variable or method"  */
  /* "src/parser/parse.y":5591  */
                    {
                        let ident_t =  Token::from(yystack.owned_value_at(0));
                        let name = clone_value(&ident_t);
                        let implicit = self.version >= 34 && name == "it" && !self.max_numparam_stack.is_static();

                        if !implicit && self.builder.numparam(&name).is_none() && !self.static_env.is_declared(name.as_str()) {
                            return self.yyerror(
                                yystack.location_at (0),
                                DiagnosticMessage::NoSuchLocalVariable { var_name: name }
                            );
                        }

                        let lvar = self.builder.accessible(self.builder.lvar(ident_t));
                        yyval = Value::Node(
                            self.builder.pin( Token::from(yystack.owned_value_at(1)), lvar)
                        );
                    },


  583 =>  /* p_var_ref: "^" nonlocal_var  */
  /* "src/parser/parse.y":5609  */
                    {
                        self.builder.since(31, yystack.location_at (0))?;
                        let non_lvar = self.builder.accessible( BoxedNode::from(yystack.owned_value_at(0)));
                        yyval = Value::Node(
                            self.builder.pin(
                                 Token::from(yystack.owned_value_at(1)),
                                non_lvar,
                            )
                        );
                    },


  584 =>  /* p_expr_ref: "^" "(" expr_value rparen  */
  /* "src/parser/parse.y":5622  */
                    {
                        self.builder.since(31, yystack.location_at (2))?;
                        if self.yylexer.has_newline(yystack.location_at (0).begin, yystack.location_at (0).end) {
                            self.builder.since(32, yystack.location_at (0))?;
                        }
                        let expr = self.builder.begin(
                             Token::from(yystack.owned_value_at(2)),
                            Some( BoxedNode::from(yystack.owned_value_at(1))),
                             Token::from(yystack.owned_value_at(0))
                        );
                        yyval = Value::Node(
                            self.builder.pin(
                                 Token::from(yystack.owned_value_at(3)),
                                expr
                            )
                        );
                    },


  585 =>  /* p_const: ":: at EXPR_BEG" cname  */
  /* "src/parser/parse.y":5642  */
                    {
                        yyval = Value::Node(
                            self.builder.const_global( Token::from(yystack.owned_value_at(1)),  Token::from(yystack.owned_value_at(0)))
                        );
                    },


  586 =>  /* p_const: p_const "::" cname  */
  /* "src/parser/parse.y":5648  */
                    {
                        yyval = Value::Node(
                            self.builder.const_fetch(
                                 BoxedNode::from(yystack.owned_value_at(2)),
                                 Token::from(yystack.owned_value_at(1)),
                                 Token::from(yystack.owned_value_at(0)),
                            )
                        );
                    },


  587 =>  /* p_const: "constant"  */
  /* "src/parser/parse.y":5658  */
                    {
                        yyval = Value::Node(self.builder.const_( Token::from(yystack.owned_value_at(0))));
                    },


  588 =>  /* opt_rescue: k_rescue exc_list exc_var then compstmt opt_rescue  */
  /* "src/parser/parse.y":5666  */
                    {
                        let ExcVar { assoc_t, exc_var } =  ExcVar::from(yystack.owned_value_at(3));

                        let exc_list =  NodeList::from(yystack.owned_value_at(4));
                        let exc_list = if exc_list.is_empty() {
                            None
                        } else {
                            Some(self.builder.array(None, exc_list, None))
                        };

                        let rescue_body = *self.builder.rescue_body(
                             Token::from(yystack.owned_value_at(5)),
                            exc_list,
                            assoc_t,
                            exc_var,
                            Some( Token::from(yystack.owned_value_at(2))),
                             MaybeBoxedNode::from(yystack.owned_value_at(1))
                        );
                        let mut opt_rescue =  NodeList::from(yystack.owned_value_at(0));
                        let mut nodes = Box::new(Vec::with_capacity(1 + opt_rescue.len()));
                        nodes.push(rescue_body);
                        nodes.append(&mut opt_rescue);

                        yyval = Value::NodeList(nodes);
                    },


  589 =>  /* opt_rescue: none  */
  /* "src/parser/parse.y":5692  */
                    {
                        yyval = Value::NodeList( Box::default() );
                    },


  590 =>  /* exc_list: arg_value  */
  /* "src/parser/parse.y":5698  */
                    {
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  591 =>  /* exc_list: mrhs  */
  /* "src/parser/parse.y":5702  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  592 =>  /* exc_list: none  */
  /* "src/parser/parse.y":5706  */
                    {
                        yyval = Value::NodeList( Box::default() );
                    },


  593 =>  /* exc_var: "=>" lhs  */
  /* "src/parser/parse.y":5712  */
                    {
                        let assoc_t = Some( Token::from(yystack.owned_value_at(1)));
                        let exc_var = Some( BoxedNode::from(yystack.owned_value_at(0)));
                        yyval = Value::new_exc_var(ExcVar { assoc_t, exc_var });
                    },


  594 =>  /* exc_var: none  */
  /* "src/parser/parse.y":5718  */
                    {
                        yyval = Value::new_exc_var(ExcVar { assoc_t: None, exc_var: None });
                    },


  595 =>  /* opt_ensure: k_ensure compstmt  */
  /* "src/parser/parse.y":5724  */
                    {
                        let ensure_t =  Token::from(yystack.owned_value_at(1));
                        let body =  MaybeBoxedNode::from(yystack.owned_value_at(0));
                        yyval = Value::new_opt_ensure(Some(Ensure { ensure_t, body }));
                    },


  596 =>  /* opt_ensure: none  */
  /* "src/parser/parse.y":5730  */
                    {
                        yyval = Value::new_opt_ensure(None);
                    },


  597 =>  /* literal: numeric  */
  /* "src/parser/parse.y":5736  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  598 =>  /* literal: symbol  */
  /* "src/parser/parse.y":5740  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  599 =>  /* strings: string  */
  /* "src/parser/parse.y":5746  */
                    {
                        yyval = Value::Node(
                            self.builder.string_compose(
                                None,
                                 NodeList::from(yystack.owned_value_at(0)),
                                None
                            )
                        );
                    },


  600 =>  /* string: "char literal"  */
  /* "src/parser/parse.y":5758  */
                    {
                        yyval = Value::NodeList(
                            Box::new(
                                vec![
                                    *self.builder.character( Token::from(yystack.owned_value_at(0)))
                                ]
                            )
                        );
                    },


  601 =>  /* string: string1  */
  /* "src/parser/parse.y":5768  */
                    {
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  602 =>  /* string: string string1  */
  /* "src/parser/parse.y":5772  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(1));
                        nodes.push(  Node::from(yystack.owned_value_at(0)) );
                        yyval = Value::NodeList(nodes);
                    },


  603 =>  /* string1: "string begin" string_contents "string end"  */
  /* "src/parser/parse.y":5780  */
                    {
                        let mut string = self.builder.string_compose(
                            Some( Token::from(yystack.owned_value_at(2))),
                             NodeList::from(yystack.owned_value_at(1)),
                            Some( Token::from(yystack.owned_value_at(0)))
                        );
                        let indent = self.yylexer.buffer.heredoc_indent;
                        self.yylexer.buffer.heredoc_indent = 0;
                        string = self.builder.heredoc_dedent(string, indent);
                        yyval = Value::Node(string);
                    },


  604 =>  /* xstring: "backtick literal" xstring_contents "string end"  */
  /* "src/parser/parse.y":5794  */
                    {
                        let mut string = self.builder.xstring_compose(
                             Token::from(yystack.owned_value_at(2)),
                             NodeList::from(yystack.owned_value_at(1)),
                             Token::from(yystack.owned_value_at(0))
                        );
                        let indent = self.yylexer.buffer.heredoc_indent;
                        self.yylexer.buffer.heredoc_indent = 0;
                        string = self.builder.heredoc_dedent(string, indent);
                        yyval = Value::Node(string);
                    },


  605 =>  /* regexp: "regexp literal" regexp_contents tREGEXP_END  */
  /* "src/parser/parse.y":5808  */
                    {
                        let regexp_end =  Token::from(yystack.owned_value_at(0));
                        let opts = self.builder.regexp_options(regexp_end.clone());
                        let regexp = self.builder.regexp_compose(
                             Token::from(yystack.owned_value_at(2)),
                             NodeList::from(yystack.owned_value_at(1)),
                            regexp_end,
                            opts
                        );
                        if let (Some(check), Node::Regexp(regexp)) = (self.check_regexp, &*regexp) {
                            let source = &self.yylexer.buffer.input.decoded.bytes;
                            if let Some(error) = check(source, regexp, self.version) {
                                let loc = regexp.begin_l.join(&regexp.end_l);
                                return self.yyerror(&loc, DiagnosticMessage::RegexError { error });
                            }
                        }
                        yyval = Value::Node(regexp);
                    },


  606 =>  /* words: "word list" " " word_list "string end"  */
  /* "src/parser/parse.y":5829  */
                    {
                        yyval = Value::Node(
                            self.builder.words_compose(
                                 Token::from(yystack.owned_value_at(3)),
                                 NodeList::from(yystack.owned_value_at(1)),
                                 Token::from(yystack.owned_value_at(0))
                            )
                        );
                    },


  607 =>  /* word_list: %empty  */
  /* "src/parser/parse.y":5841  */
                    {
                        yyval = Value::NodeList( Box::default() );

                    },


  608 =>  /* word_list: word_list word " "  */
  /* "src/parser/parse.y":5846  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(2));
                        nodes.push(
                            *self.builder.word(  NodeList::from(yystack.owned_value_at(1)) )
                        );
                        yyval = Value::NodeList(nodes);
                    },


  609 =>  /* word: string_content  */
  /* "src/parser/parse.y":5856  */
                    {
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  610 =>  /* word: word string_content  */
  /* "src/parser/parse.y":5860  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(1));
                        nodes.push(  Node::from(yystack.owned_value_at(0)) );
                        yyval = Value::NodeList(nodes);
                    },


  611 =>  /* symbols: "symbol list" " " symbol_list "string end"  */
  /* "src/parser/parse.y":5868  */
                    {
                        yyval = Value::Node(
                            self.builder.symbols_compose(
                                 Token::from(yystack.owned_value_at(3)),
                                 NodeList::from(yystack.owned_value_at(1)),
                                 Token::from(yystack.owned_value_at(0))
                            )
                        );
                    },


  612 =>  /* symbol_list: %empty  */
  /* "src/parser/parse.y":5880  */
                    {
                        yyval = Value::NodeList( Box::default() );
                    },


  613 =>  /* symbol_list: symbol_list word " "  */
  /* "src/parser/parse.y":5884  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(2));
                        nodes.push(
                            *self.builder.word(  NodeList::from(yystack.owned_value_at(1)) )
                        );
                        yyval = Value::NodeList(nodes);
                    },


  614 =>  /* qwords: "verbatim word list" " " qword_list "string end"  */
  /* "src/parser/parse.y":5894  */
                    {
                        yyval = Value::Node(
                            self.builder.words_compose(
                                 Token::from(yystack.owned_value_at(3)),
                                 NodeList::from(yystack.owned_value_at(1)),
                                 Token::from(yystack.owned_value_at(0))
                            )
                        );
                    },


  615 =>  /* qsymbols: "verbatim symbol list" " " qsym_list "string end"  */
  /* "src/parser/parse.y":5906  */
                    {
                        yyval = Value::Node(
                            self.builder.symbols_compose(
                                 Token::from(yystack.owned_value_at(3)),
                                 NodeList::from(yystack.owned_value_at(1)),
                                 Token::from(yystack.owned_value_at(0))
                            )
                        );
                    },


  616 =>  /* qword_list: %empty  */
  /* "src/parser/parse.y":5918  */
                    {
                        yyval = Value::NodeList( Box::default() );
                    },


  617 =>  /* qword_list: qword_list "literal content" " "  */
  /* "src/parser/parse.y":5922  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(2));
                        nodes.push(
                            *self.builder.string_internal(  Token::from(yystack.owned_value_at(1)) )
                        );
                        yyval = Value::NodeList(nodes);
                    },


  618 =>  /* qsym_list: %empty  */
  /* "src/parser/parse.y":5932  */
                    {
                        yyval = Value::NodeList( Box::default() );
                    },


  619 =>  /* qsym_list: qsym_list "literal content" " "  */
  /* "src/parser/parse.y":5936  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(2));
                        nodes.push(
                            *self.builder.symbol_internal(  Token::from(yystack.owned_value_at(1)) )
                        );
                        yyval = Value::NodeList(nodes);
                    },


  620 =>  /* string_contents: %empty  */
  /* "src/parser/parse.y":5946  */
                    {
                        yyval = Value::NodeList( Box::default() );
                    },


  621 =>  /* string_contents: string_contents string_content  */
  /* "src/parser/parse.y":5950  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(1));
                        nodes.push( Node::from(yystack.owned_value_at(0)));
                        yyval = Value::NodeList(nodes);
                    },


  622 =>  /* xstring_contents: %empty  */
  /* "src/parser/parse.y":5958  */
                    {
                        yyval = Value::NodeList( Box::default() );
                    },


  623 =>  /* xstring_contents: xstring_contents string_content  */
  /* "src/parser/parse.y":5962  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(1));
                        nodes.push( Node::from(yystack.owned_value_at(0)));
                        yyval = Value::NodeList(nodes);
                    },


  624 =>  /* regexp_contents: %empty  */
  /* "src/parser/parse.y":5970  */
                    {
                        yyval = Value::NodeList( Box::default() );
                    },


  625 =>  /* regexp_contents: regexp_contents string_content  */
  /* "src/parser/parse.y":5974  */
                    {
                        let mut  nodes =  BoxedNodeList::from(yystack.owned_value_at(1));
                        nodes.push(  Node::from(yystack.owned_value_at(0)) );
                        yyval = Value::NodeList(nodes);
                    },


  626 =>  /* string_content: "literal content"  */
  /* "src/parser/parse.y":5982  */
                    {
                        yyval = Value::Node(
                            self.builder.string_internal( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  627 =>  /* @35: %empty  */
  /* "src/parser/parse.y":5988  */
                    {
                        yyval = Value::MaybeStrTerm(std::mem::take(&mut self.yylexer.strterm));
                        self.yylexer.lex_state.set(EXPR_BEG);
                    },


  628 =>  /* string_content: tSTRING_DVAR @35 string_dvar  */
  /* "src/parser/parse.y":5993  */
                    {
                        self.yylexer.strterm =  MaybeStrTerm::from(yystack.owned_value_at(1));
                        yyval =  yystack.owned_value_at(0);
                    },


  629 =>  /* @36: %empty  */
  /* "src/parser/parse.y":5998  */
                    {
                        self.yylexer.cmdarg.push(false);
                        self.yylexer.cond.push(false);
                        yyval = Value::None;
                    },


  630 =>  /* @37: %empty  */
  /* "src/parser/parse.y":6003  */
                    {
                        yyval = Value::MaybeStrTerm(std::mem::take(&mut self.yylexer.strterm));
                    },


  631 =>  /* @38: %empty  */
  /* "src/parser/parse.y":6006  */
                    {
                        yyval = Value::Num( self.yylexer.lex_state.get() );
                        self.yylexer.lex_state.set(EXPR_BEG);
                    },


  632 =>  /* @39: %empty  */
  /* "src/parser/parse.y":6010  */
                    {
                        yyval = Value::Num( self.yylexer.brace_nest );
                        self.yylexer.brace_nest = 0;
                    },


  633 =>  /* @40: %empty  */
  /* "src/parser/parse.y":6014  */
                    {
                        yyval = Value::Num( self.yylexer.buffer.heredoc_indent );
                        self.yylexer.buffer.heredoc_indent = 0;
                    },


  634 =>  /* string_content: tSTRING_DBEG @36 @37 @38 @39 @40 compstmt "tRCURLY"  */
  /* "src/parser/parse.y":6019  */
                    {
                        self.yylexer.pop_brackets();
                        self.yylexer.resume_literal( MaybeStrTerm::from(yystack.owned_value_at(5)));
                        self.yylexer.lex_state.set( Num::from(yystack.owned_value_at(4)));
                        self.yylexer.brace_nest =  Num::from(yystack.owned_value_at(3));
                        self.yylexer.buffer.heredoc_indent =  Num::from(yystack.owned_value_at(2));
                        self.yylexer.buffer.heredoc_line_indent = -1;

                        yyval = Value::Node(
                            self.builder.begin(
                                 Token::from(yystack.owned_value_at(7)),
                                 MaybeBoxedNode::from(yystack.owned_value_at(1)),
                                 Token::from(yystack.owned_value_at(0))
                            )
                        );
                    },


  635 =>  /* string_dvar: "global variable"  */
  /* "src/parser/parse.y":6038  */
                    {
                        yyval = Value::Node(self.builder.gvar( Token::from(yystack.owned_value_at(0))));
                    },


  636 =>  /* string_dvar: "instance variable"  */
  /* "src/parser/parse.y":6042  */
                    {
                        yyval = Value::Node(self.builder.ivar( Token::from(yystack.owned_value_at(0))));

                    },


  637 =>  /* string_dvar: "class variable"  */
  /* "src/parser/parse.y":6047  */
                    {
                        yyval = Value::Node(self.builder.cvar( Token::from(yystack.owned_value_at(0))));
                    },


  638 =>  /* string_dvar: backref  */
  /* "src/parser/parse.y":6051  */
                    {
                        let node = match  Node::from(yystack.owned_value_at(0)) {
                            Node::BackRef(nodes::BackRef { name, expression_l }) if self.version < 33 => {
                                Node::Gvar(nodes::Gvar { name, expression_l })
                            }
                            node => node,
                        };
                        yyval = Value::Node(Box::new(node));
                    },


  639 =>  /* symbol: ssym  */
  /* "src/parser/parse.y":6062  */
                       { yyval =  yystack.owned_value_at(0); },


  640 =>  /* symbol: dsym  */
  /* "src/parser/parse.y":6063  */
                       { yyval =  yystack.owned_value_at(0); },


  641 =>  /* ssym: "symbol literal" sym  */
  /* "src/parser/parse.y":6067  */
                    {
                        self.yylexer.lex_state.set(EXPR_END);
                        yyval = Value::Node(
                            self.builder.symbol( Token::from(yystack.owned_value_at(1)),  Token::from(yystack.owned_value_at(0)))
                        );
                    },


  642 =>  /* sym: fname  */
  /* "src/parser/parse.y":6075  */
                        { yyval =  yystack.owned_value_at(0); },


  643 =>  /* sym: "instance variable"  */
  /* "src/parser/parse.y":6076  */
                        { yyval =  yystack.owned_value_at(0); },


  644 =>  /* sym: "global variable"  */
  /* "src/parser/parse.y":6077  */
                        { yyval =  yystack.owned_value_at(0); },


  645 =>  /* sym: "class variable"  */
  /* "src/parser/parse.y":6078  */
                        { yyval =  yystack.owned_value_at(0); },


  646 =>  /* dsym: "symbol literal" string_contents "string end"  */
  /* "src/parser/parse.y":6082  */
                    {
                        self.yylexer.lex_state.set(EXPR_END);
                        yyval = Value::Node(
                            self.builder.symbol_compose( Token::from(yystack.owned_value_at(2)),  NodeList::from(yystack.owned_value_at(1)),  Token::from(yystack.owned_value_at(0)))
                        );
                    },


  647 =>  /* numeric: simple_numeric  */
  /* "src/parser/parse.y":6091  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  648 =>  /* numeric: tUMINUS_NUM simple_numeric  */
  /* "src/parser/parse.y":6095  */
                    {
                        yyval = Value::Node(
                            self.builder.unary_num(
                                 Token::from(yystack.owned_value_at(1)),
                                 BoxedNode::from(yystack.owned_value_at(0))
                            )
                        );
                    },


  649 =>  /* simple_numeric: "integer literal"  */
  /* "src/parser/parse.y":6106  */
                    {
                        yyval = Value::Node(
                            self.builder.integer( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  650 =>  /* simple_numeric: "float literal"  */
  /* "src/parser/parse.y":6112  */
                    {
                        yyval = Value::Node(
                            self.builder.float( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  651 =>  /* simple_numeric: "rational literal"  */
  /* "src/parser/parse.y":6118  */
                    {
                        yyval = Value::Node(
                            self.builder.rational( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  652 =>  /* simple_numeric: "imaginary literal"  */
  /* "src/parser/parse.y":6124  */
                    {
                        yyval = Value::Node(
                            self.builder.complex( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  653 =>  /* nonlocal_var: "instance variable"  */
  /* "src/parser/parse.y":6132  */
                    {
                        yyval = Value::Node(
                            self.builder.ivar( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  654 =>  /* nonlocal_var: "global variable"  */
  /* "src/parser/parse.y":6138  */
                    {
                        yyval = Value::Node(
                            self.builder.gvar( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  655 =>  /* nonlocal_var: "class variable"  */
  /* "src/parser/parse.y":6144  */
                    {
                        yyval = Value::Node(
                            self.builder.cvar( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  656 =>  /* user_variable: "local variable or method"  */
  /* "src/parser/parse.y":6152  */
                    {
                        yyval = Value::Node(
                            self.builder.lvar( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  657 =>  /* user_variable: "instance variable"  */
  /* "src/parser/parse.y":6158  */
                    {
                        yyval = Value::Node(
                            self.builder.ivar( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  658 =>  /* user_variable: "global variable"  */
  /* "src/parser/parse.y":6164  */
                    {
                        yyval = Value::Node(
                            self.builder.gvar( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  659 =>  /* user_variable: "constant"  */
  /* "src/parser/parse.y":6170  */
                    {
                        yyval = Value::Node(
                            self.builder.const_( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  660 =>  /* user_variable: "class variable"  */
  /* "src/parser/parse.y":6176  */
                    {
                        yyval = Value::Node(
                            self.builder.cvar( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  661 =>  /* keyword_variable: "`nil'"  */
  /* "src/parser/parse.y":6184  */
                    {
                        yyval = Value::Node(
                            self.builder.nil( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  662 =>  /* keyword_variable: "`self'"  */
  /* "src/parser/parse.y":6190  */
                    {
                        yyval = Value::Node(
                            self.builder.self_( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  663 =>  /* keyword_variable: "`true'"  */
  /* "src/parser/parse.y":6196  */
                    {
                        yyval = Value::Node(
                            self.builder.true_( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  664 =>  /* keyword_variable: "`false'"  */
  /* "src/parser/parse.y":6202  */
                    {
                        yyval = Value::Node(
                            self.builder.false_( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  665 =>  /* keyword_variable: "`__FILE__'"  */
  /* "src/parser/parse.y":6208  */
                    {
                        yyval = Value::Node(
                            self.builder.__file__( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  666 =>  /* keyword_variable: "`__LINE__'"  */
  /* "src/parser/parse.y":6214  */
                    {
                        yyval = Value::Node(
                            self.builder.__line__( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  667 =>  /* keyword_variable: "`__ENCODING__'"  */
  /* "src/parser/parse.y":6220  */
                    {
                        yyval = Value::Node(
                            self.builder.__encoding__( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  668 =>  /* var_ref: user_variable  */
  /* "src/parser/parse.y":6228  */
                    {
                        yyval = Value::Node(
                            self.builder.accessible( BoxedNode::from(yystack.owned_value_at(0)))
                        );
                    },


  669 =>  /* var_ref: keyword_variable  */
  /* "src/parser/parse.y":6234  */
                    {
                        yyval = Value::Node(
                            self.builder.accessible( BoxedNode::from(yystack.owned_value_at(0)))
                        );
                    },


  670 =>  /* var_lhs: user_variable  */
  /* "src/parser/parse.y":6242  */
                    {
                        yyval = Value::Node(
                            self.builder.assignable( BoxedNode::from(yystack.owned_value_at(0)))?
                        );
                    },


  671 =>  /* var_lhs: keyword_variable  */
  /* "src/parser/parse.y":6248  */
                    {
                        yyval = Value::Node(
                            self.builder.assignable( BoxedNode::from(yystack.owned_value_at(0)))?
                        );
                    },


  672 =>  /* backref: "numbered reference"  */
  /* "src/parser/parse.y":6256  */
                    {
                        yyval = Value::Node(
                            self.builder.nth_ref( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  673 =>  /* backref: "back reference"  */
  /* "src/parser/parse.y":6262  */
                    {
                        yyval = Value::Node(
                            self.builder.back_ref( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  674 =>  /* @41: %empty  */
  /* "src/parser/parse.y":6270  */
                    {
                        self.yylexer.lex_state.set(EXPR_BEG);
                        self.yylexer.command_start = true;
                        yyval = Value::None;
                    },


  675 =>  /* superclass: "<" @41 expr_value term  */
  /* "src/parser/parse.y":6276  */
                    {
                        let lt_t  = Some( Token::from(yystack.owned_value_at(3)));
                        let value = Some( BoxedNode::from(yystack.owned_value_at(1)));
                        yyval = Value::new_superclass(
                            Superclass { lt_t, value }
                        );
                    },


  676 =>  /* superclass: %empty  */
  /* "src/parser/parse.y":6284  */
                    {
                        if self.version < 23 && !self.yylexer.is_before_term((yyloc).end) {
                            self.builder.since(23, &(yyloc))?;
                        }
                        yyval = Value::new_superclass(Superclass { lt_t: None, value: None });
                    },


  677 =>  /* superclass: error term  */
  /* "src/parser/parse.y":6291  */
                    {
                        self.yyerrstatus_ = 0;
                        yyval = Value::new_superclass(Superclass { lt_t: None, value: None });
                    },


  678 =>  /* f_opt_paren_args: f_paren_args  */
  /* "src/parser/parse.y":6298  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  679 =>  /* f_opt_paren_args: none  */
  /* "src/parser/parse.y":6302  */
                    {
                        self.context.set_in_argdef(false);
                        yyval = Value::MaybeNode(None);
                    },


  680 =>  /* f_paren_args: "( (tLPAREN2)" f_args rparen  */
  /* "src/parser/parse.y":6309  */
                    {
                        let args =  NodeList::from(yystack.owned_value_at(1));
                        self.builder.check_forward_arg(&args, true)?;
                        let keeps_state = self.yylexer.version < 31
                            && args.len() > 1
                            && matches!(args.last(), Some(Node::ForwardArg(_)));
                        yyval = Value::MaybeNode(
                            self.builder.args(Some( Token::from(yystack.owned_value_at(2))), args, Some( Token::from(yystack.owned_value_at(0))))
                        );

                        if !keeps_state {
                            self.yylexer.lex_state.set(EXPR_BEG);
                            self.yylexer.command_start = true;
                        }
                        self.context.set_in_argdef(false);
                    },


  681 =>  /* f_arglist: f_paren_args  */
  /* "src/parser/parse.y":6328  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  682 =>  /* @42: %empty  */
  /* "src/parser/parse.y":6331  */
                    {
                        yyval = Value::Context(self.context.dump());
                        self.context.set_in_kwarg(true);
                        self.context.set_in_argdef(true);
                        self.yylexer.lex_state.set(self.yylexer.lex_state.get()|EXPR_LABEL);
                    },


  683 =>  /* f_arglist: @42 f_args term  */
  /* "src/parser/parse.y":6338  */
                    {
                        self.context.set_in_kwarg( Context::from(yystack.owned_value_at(2)).in_kwarg());
                        self.context.set_in_argdef(false);
                        let args =  NodeList::from(yystack.owned_value_at(1));
                        self.builder.check_forward_arg(&args, false)?;
                        yyval = Value::MaybeNode(
                            self.builder.args(None, args, None)
                        );
                        self.yylexer.lex_state.set(EXPR_BEG);
                        self.yylexer.command_start = true;
                    },


  684 =>  /* args_tail: f_kwarg "," f_kwrest opt_f_block_arg  */
  /* "src/parser/parse.y":6352  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(3));
                        let mut f_kwrest =  NodeList::from(yystack.owned_value_at(1));
                        let mut opt_f_block_arg =  NodeList::from(yystack.owned_value_at(0));

                        nodes.reserve(f_kwrest.len() + opt_f_block_arg.len());
                        nodes.append(&mut f_kwrest);
                        nodes.append(&mut opt_f_block_arg);

                        yyval = Value::NodeList(nodes);
                    },


  685 =>  /* args_tail: f_kwarg opt_f_block_arg  */
  /* "src/parser/parse.y":6364  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(1));
                        nodes.append(&mut  NodeList::from(yystack.owned_value_at(0)));

                        yyval = Value::NodeList(nodes);
                    },


  686 =>  /* args_tail: f_any_kwrest opt_f_block_arg  */
  /* "src/parser/parse.y":6371  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(1));
                        nodes.append(&mut  NodeList::from(yystack.owned_value_at(0)));

                        yyval = Value::NodeList(nodes);
                    },


  687 =>  /* args_tail: f_block_arg  */
  /* "src/parser/parse.y":6378  */
                    {
                        yyval = Value::NodeList(
                            Box::new(
                                vec![  Node::from(yystack.owned_value_at(0)) ]
                            )
                        );
                    },


  688 =>  /* args_tail: args_forward  */
  /* "src/parser/parse.y":6386  */
                    {
                        let forward_arg = *self.builder.forward_arg( Token::from(yystack.owned_value_at(0)));
                        self.static_env.declare_forward_args();
                        yyval = Value::NodeList(
                            Box::new(
                                vec![ forward_arg ]
                            )
                        );
                    },


  689 =>  /* opt_args_tail: "," args_tail  */
  /* "src/parser/parse.y":6398  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  690 =>  /* opt_args_tail: %empty  */
  /* "src/parser/parse.y":6402  */
                    {
                        yyval = Value::NodeList( Box::default() );
                    },


  691 =>  /* f_args: f_arg "," f_optarg "," f_rest_arg opt_args_tail  */
  /* "src/parser/parse.y":6408  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(5));
                        let mut f_optarg =  NodeList::from(yystack.owned_value_at(3));
                        let mut f_rest_arg =  NodeList::from(yystack.owned_value_at(1));
                        let mut opt_args_tail =  NodeList::from(yystack.owned_value_at(0));

                        nodes.reserve(f_optarg.len() + f_rest_arg.len() + opt_args_tail.len());
                        nodes.append(&mut f_optarg);
                        nodes.append(&mut f_rest_arg);
                        nodes.append(&mut opt_args_tail);

                        yyval = Value::NodeList(nodes);
                    },


  692 =>  /* f_args: f_arg "," f_optarg "," f_rest_arg "," f_arg opt_args_tail  */
  /* "src/parser/parse.y":6422  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(7));
                        let mut f_optarg =  NodeList::from(yystack.owned_value_at(5));
                        let mut f_rest_arg =  NodeList::from(yystack.owned_value_at(3));
                        let mut f_arg =  NodeList::from(yystack.owned_value_at(1));
                        let mut opt_args_tail =  NodeList::from(yystack.owned_value_at(0));

                        nodes.reserve(f_optarg.len() + f_rest_arg.len() + f_arg.len() + opt_args_tail.len());
                        nodes.append(&mut f_optarg);
                        nodes.append(&mut f_rest_arg);
                        nodes.append(&mut f_arg);
                        nodes.append(&mut opt_args_tail);

                        yyval = Value::NodeList(nodes);
                    },


  693 =>  /* f_args: f_arg "," f_optarg opt_args_tail  */
  /* "src/parser/parse.y":6438  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(3));
                        let mut f_optarg =  NodeList::from(yystack.owned_value_at(1));
                        let mut opt_args_tail =  NodeList::from(yystack.owned_value_at(0));

                        nodes.reserve(f_optarg.len() + opt_args_tail.len());
                        nodes.append(&mut f_optarg);
                        nodes.append(&mut opt_args_tail);

                        yyval = Value::NodeList(nodes);
                    },


  694 =>  /* f_args: f_arg "," f_optarg "," f_arg opt_args_tail  */
  /* "src/parser/parse.y":6450  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(5));
                        let mut f_optarg =  NodeList::from(yystack.owned_value_at(3));
                        let mut f_arg =  NodeList::from(yystack.owned_value_at(1));
                        let mut opt_args_tail =  NodeList::from(yystack.owned_value_at(0));

                        nodes.reserve(f_optarg.len() + f_arg.len() + opt_args_tail.len());
                        nodes.append(&mut f_optarg);
                        nodes.append(&mut f_arg);
                        nodes.append(&mut opt_args_tail);

                        yyval = Value::NodeList(nodes);
                    },


  695 =>  /* f_args: f_arg "," f_rest_arg opt_args_tail  */
  /* "src/parser/parse.y":6464  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(3));
                        let mut f_rest_arg =  NodeList::from(yystack.owned_value_at(1));
                        let mut opt_args_tail =  NodeList::from(yystack.owned_value_at(0));

                        nodes.reserve(f_rest_arg.len() + opt_args_tail.len());
                        nodes.append(&mut f_rest_arg);
                        nodes.append(&mut opt_args_tail);

                        yyval = Value::NodeList(nodes);
                    },


  696 =>  /* f_args: f_arg "," f_rest_arg "," f_arg opt_args_tail  */
  /* "src/parser/parse.y":6476  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(5));
                        let mut f_rest_arg =  NodeList::from(yystack.owned_value_at(3));
                        let mut f_arg =  NodeList::from(yystack.owned_value_at(1));
                        let mut opt_args_tail =  NodeList::from(yystack.owned_value_at(0));

                        nodes.reserve(f_rest_arg.len() + f_arg.len() + opt_args_tail.len());
                        nodes.append(&mut f_rest_arg);
                        nodes.append(&mut f_arg);
                        nodes.append(&mut opt_args_tail);

                        yyval = Value::NodeList(nodes);
                    },


  697 =>  /* f_args: f_arg opt_args_tail  */
  /* "src/parser/parse.y":6490  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(1));
                        nodes.append(&mut  NodeList::from(yystack.owned_value_at(0)));

                        yyval = Value::NodeList(nodes);
                    },


  698 =>  /* f_args: f_optarg "," f_rest_arg opt_args_tail  */
  /* "src/parser/parse.y":6497  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(3));
                        let mut f_rest_arg =  NodeList::from(yystack.owned_value_at(1));
                        let mut opt_args_tail =  NodeList::from(yystack.owned_value_at(0));

                        nodes.reserve(f_rest_arg.len() + opt_args_tail.len());
                        nodes.append(&mut f_rest_arg);
                        nodes.append(&mut opt_args_tail);

                        yyval = Value::NodeList(nodes);
                    },


  699 =>  /* f_args: f_optarg "," f_rest_arg "," f_arg opt_args_tail  */
  /* "src/parser/parse.y":6509  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(5));
                        let mut f_rest_arg =  NodeList::from(yystack.owned_value_at(3));
                        let mut f_arg =  NodeList::from(yystack.owned_value_at(1));
                        let mut opt_args_tail =  NodeList::from(yystack.owned_value_at(0));

                        nodes.reserve(f_rest_arg.len() + f_arg.len() + opt_args_tail.len());
                        nodes.append(&mut f_rest_arg);
                        nodes.append(&mut f_arg);
                        nodes.append(&mut opt_args_tail);

                        yyval = Value::NodeList(nodes);
                    },


  700 =>  /* f_args: f_optarg opt_args_tail  */
  /* "src/parser/parse.y":6523  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(1));
                        nodes.append(&mut  NodeList::from(yystack.owned_value_at(0)));

                        yyval = Value::NodeList(nodes);
                    },


  701 =>  /* f_args: f_optarg "," f_arg opt_args_tail  */
  /* "src/parser/parse.y":6530  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(3));
                        let mut f_arg =  NodeList::from(yystack.owned_value_at(1));
                        let mut opt_args_tail =  NodeList::from(yystack.owned_value_at(0));

                        nodes.reserve(f_arg.len() + opt_args_tail.len());
                        nodes.append(&mut f_arg);
                        nodes.append(&mut opt_args_tail);

                        yyval = Value::NodeList(nodes);
                    },


  702 =>  /* f_args: f_rest_arg opt_args_tail  */
  /* "src/parser/parse.y":6542  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(1));
                        nodes.append(&mut  NodeList::from(yystack.owned_value_at(0)));

                        yyval = Value::NodeList(nodes);
                    },


  703 =>  /* f_args: f_rest_arg "," f_arg opt_args_tail  */
  /* "src/parser/parse.y":6549  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(3));
                        let mut f_arg =  NodeList::from(yystack.owned_value_at(1));
                        let mut opt_args_tail =  NodeList::from(yystack.owned_value_at(0));

                        nodes.reserve(f_arg.len() + opt_args_tail.len());
                        nodes.append(&mut f_arg);
                        nodes.append(&mut opt_args_tail);

                        yyval = Value::NodeList(nodes);
                    },


  704 =>  /* f_args: args_tail  */
  /* "src/parser/parse.y":6561  */
                    {
                        yyval = Value::NodeList( BoxedNodeList::from(yystack.owned_value_at(0)));
                    },


  705 =>  /* f_args: %empty  */
  /* "src/parser/parse.y":6565  */
                    {
                        yyval = Value::NodeList( Box::default() );
                    },


  706 =>  /* args_forward: "(..."  */
  /* "src/parser/parse.y":6571  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  707 =>  /* f_bad_arg: "constant"  */
  /* "src/parser/parse.y":6577  */
                    {
                        return self.yyerror(yystack.location_at (0), DiagnosticMessage::ConstArgument {});
                    },


  708 =>  /* f_bad_arg: "instance variable"  */
  /* "src/parser/parse.y":6581  */
                    {
                        return self.yyerror(yystack.location_at (0), DiagnosticMessage::IvarArgument {});
                    },


  709 =>  /* f_bad_arg: "global variable"  */
  /* "src/parser/parse.y":6585  */
                    {
                        return self.yyerror(yystack.location_at (0), DiagnosticMessage::GvarArgument {});
                    },


  710 =>  /* f_bad_arg: "class variable"  */
  /* "src/parser/parse.y":6589  */
                    {
                        return self.yyerror(yystack.location_at (0), DiagnosticMessage::CvarArgument {});
                    },


  711 =>  /* f_norm_arg: f_bad_arg  */
  /* "src/parser/parse.y":6595  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  712 =>  /* f_norm_arg: "local variable or method"  */
  /* "src/parser/parse.y":6599  */
                    {
                        let ident_t =  Token::from(yystack.owned_value_at(0));
                        let name = clone_value(&ident_t);
                        self.static_env.declare(name.as_str());
                        self.max_numparam_stack.set_has_ordinary_params();
                        yyval = Value::Token(ident_t);
                    },


  713 =>  /* f_arg_asgn: f_norm_arg  */
  /* "src/parser/parse.y":6609  */
                    {
                        let arg_t =  Token::from(yystack.owned_value_at(0));
                        let arg_name = clone_value(&arg_t);
                        self.current_arg_stack.set(Some(arg_name));
                        yyval = Value::Token(arg_t);
                    },


  714 =>  /* f_arg_item: f_arg_asgn  */
  /* "src/parser/parse.y":6618  */
                    {
                        self.current_arg_stack.set(None);
                        yyval = Value::Node(
                            self.builder.arg( Token::from(yystack.owned_value_at(0)))?
                        );
                    },


  715 =>  /* f_arg_item: "(" f_margs rparen  */
  /* "src/parser/parse.y":6625  */
                    {
                        yyval = Value::Node(
                            self.builder.multi_lhs(
                                Some( Token::from(yystack.owned_value_at(2))),
                                 NodeList::from(yystack.owned_value_at(1)),
                                Some( Token::from(yystack.owned_value_at(0)))
                            )
                        );
                    },


  716 =>  /* f_arg: f_arg_item  */
  /* "src/parser/parse.y":6637  */
                    {
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  717 =>  /* f_arg: f_arg "," f_arg_item  */
  /* "src/parser/parse.y":6641  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(2));
                        nodes.push(  Node::from(yystack.owned_value_at(0)) );
                        yyval = Value::NodeList(nodes);
                    },


  718 =>  /* f_label: "label"  */
  /* "src/parser/parse.y":6650  */
                    {
                        let ident_t =  Token::from(yystack.owned_value_at(0));
                        self.check_kwarg_name(&ident_t)?;

                        let ident = clone_value(&ident_t);
                        self.static_env.declare(&ident);

                        self.max_numparam_stack.set_has_ordinary_params();

                        self.current_arg_stack.set(Some(ident));
                        self.context.set_in_argdef(false);

                        yyval = Value::Token(ident_t);
                    },


  719 =>  /* f_kw: f_label arg_value  */
  /* "src/parser/parse.y":6667  */
                    {
                        self.current_arg_stack.set(None);
                        self.context.set_in_argdef(true);
                        yyval = Value::Node(
                            self.builder.kwoptarg( Token::from(yystack.owned_value_at(1)),  BoxedNode::from(yystack.owned_value_at(0)))?
                        );
                    },


  720 =>  /* f_kw: f_label  */
  /* "src/parser/parse.y":6675  */
                    {
                        self.current_arg_stack.set(None);
                        self.context.set_in_argdef(true);
                        yyval = Value::Node(
                            self.builder.since_after(21, yystack.location_at (0)).and_then(|()| self.builder.kwarg( Token::from(yystack.owned_value_at(0))))?
                        );
                    },


  721 =>  /* f_block_kw: f_label primary_value  */
  /* "src/parser/parse.y":6685  */
                    {
                        self.context.set_in_argdef(true);
                        yyval = Value::Node(
                            self.builder.kwoptarg( Token::from(yystack.owned_value_at(1)),  BoxedNode::from(yystack.owned_value_at(0)))?
                        );
                    },


  722 =>  /* f_block_kw: f_label  */
  /* "src/parser/parse.y":6692  */
                    {
                        self.context.set_in_argdef(true);
                        yyval = Value::Node(
                            self.builder.since_after(21, yystack.location_at (0)).and_then(|()| self.builder.kwarg( Token::from(yystack.owned_value_at(0))))?
                        );
                    },


  723 =>  /* f_block_kwarg: f_block_kw  */
  /* "src/parser/parse.y":6701  */
                    {
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  724 =>  /* f_block_kwarg: f_block_kwarg "," f_block_kw  */
  /* "src/parser/parse.y":6705  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(2));
                        nodes.push(  Node::from(yystack.owned_value_at(0)) );
                        yyval = Value::NodeList(nodes);
                    },


  725 =>  /* f_kwarg: f_kw  */
  /* "src/parser/parse.y":6714  */
                    {
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  726 =>  /* f_kwarg: f_kwarg "," f_kw  */
  /* "src/parser/parse.y":6718  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(2));
                        nodes.push(  Node::from(yystack.owned_value_at(0)) );
                        yyval = Value::NodeList(nodes);
                    },


  727 =>  /* kwrest_mark: "**"  */
  /* "src/parser/parse.y":6726  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  728 =>  /* kwrest_mark: "**arg"  */
  /* "src/parser/parse.y":6730  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  729 =>  /* f_no_kwarg: p_kwnorest  */
  /* "src/parser/parse.y":6736  */
                    {
                        let NoKwRest { kwrest_mark, k_nil } =  NoKwRest::from(yystack.owned_value_at(0));
                        self.builder.since(27, &k_nil.loc)?;
                        yyval = Value::NodeList(
                            Box::new(
                                vec![
                                    *self.builder.kwnilarg(
                                        kwrest_mark,
                                        k_nil
                                    )
                                ]
                            )
                        );
                    },


  730 =>  /* f_kwrest: kwrest_mark "local variable or method"  */
  /* "src/parser/parse.y":6753  */
                    {
                        let ident_t =  Token::from(yystack.owned_value_at(0));
                        self.static_env.declare(clone_value(&ident_t).as_str());
                        yyval = Value::NodeList(
                            Box::new(
                                vec![
                                    *(self.builder.kwrestarg( Token::from(yystack.owned_value_at(1)), Some(ident_t))?)
                                ]
                            )
                        );
                    },


  731 =>  /* f_kwrest: kwrest_mark  */
  /* "src/parser/parse.y":6765  */
                    {
                        self.static_env.declare_anonymous_kwrestarg(self.version >= 33 && !self.max_numparam_stack.is_static());
                        yyval = Value::NodeList(
                            Box::new(
                                vec![
                                    *(self.builder.kwrestarg( Token::from(yystack.owned_value_at(0)), None)?)
                                ]
                            )
                        );
                    },


  732 =>  /* f_opt: f_arg_asgn f_eq arg_value  */
  /* "src/parser/parse.y":6778  */
                    {
                        self.current_arg_stack.set(None);
                        self.context.set_in_argdef(true);
                        yyval = Value::Node(
                            self.builder.optarg(
                                 Token::from(yystack.owned_value_at(2)),
                                 Token::from(yystack.owned_value_at(1)),
                                 BoxedNode::from(yystack.owned_value_at(0))
                            )?
                        );
                    },


  733 =>  /* f_block_opt: f_arg_asgn f_eq primary_value  */
  /* "src/parser/parse.y":6792  */
                    {
                        self.current_arg_stack.set(None);
                        self.context.set_in_argdef(true);
                        yyval = Value::Node(
                            self.builder.optarg(
                                 Token::from(yystack.owned_value_at(2)),
                                 Token::from(yystack.owned_value_at(1)),
                                 BoxedNode::from(yystack.owned_value_at(0))
                            )?
                        );
                    },


  734 =>  /* f_block_optarg: f_block_opt  */
  /* "src/parser/parse.y":6806  */
                    {
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  735 =>  /* f_block_optarg: f_block_optarg "," f_block_opt  */
  /* "src/parser/parse.y":6810  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(2));
                        nodes.push(  Node::from(yystack.owned_value_at(0)) );
                        yyval = Value::NodeList(nodes);
                    },


  736 =>  /* f_optarg: f_opt  */
  /* "src/parser/parse.y":6818  */
                    {
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  737 =>  /* f_optarg: f_optarg "," f_opt  */
  /* "src/parser/parse.y":6822  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(2));
                        nodes.push(  Node::from(yystack.owned_value_at(0)) );
                        yyval = Value::NodeList(nodes);
                    },


  738 =>  /* restarg_mark: "* (tSTAR2)"  */
  /* "src/parser/parse.y":6830  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  739 =>  /* restarg_mark: "*"  */
  /* "src/parser/parse.y":6834  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  740 =>  /* f_rest_arg: restarg_mark "local variable or method"  */
  /* "src/parser/parse.y":6840  */
                    {
                        let ident_t =  Token::from(yystack.owned_value_at(0));
                        self.static_env.declare(clone_value(&ident_t).as_str());

                        yyval = Value::NodeList(
                            Box::new(
                                vec![
                                    *(self.builder.restarg( Token::from(yystack.owned_value_at(1)), Some(ident_t))?)
                                ]
                            )
                        );
                    },


  741 =>  /* f_rest_arg: restarg_mark  */
  /* "src/parser/parse.y":6853  */
                    {
                        self.static_env.declare_anonymous_restarg(self.version >= 33 && !self.max_numparam_stack.is_static());
                        yyval = Value::NodeList(
                            Box::new(
                                vec![
                                    *(self.builder.restarg( Token::from(yystack.owned_value_at(0)), None)?)
                                ]
                            )
                        );
                    },


  742 =>  /* blkarg_mark: "& (tAMPER2)"  */
  /* "src/parser/parse.y":6866  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  743 =>  /* blkarg_mark: "&"  */
  /* "src/parser/parse.y":6870  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  744 =>  /* f_block_arg: blkarg_mark "local variable or method"  */
  /* "src/parser/parse.y":6876  */
                    {
                        let ident_t =  Token::from(yystack.owned_value_at(0));
                        self.static_env.declare(clone_value(&ident_t).as_str());
                        yyval = Value::Node(
                            self.builder.blockarg(
                                 Token::from(yystack.owned_value_at(1)),
                                Some(ident_t),
                            )?
                        );
                    },


  745 =>  /* f_block_arg: blkarg_mark  */
  /* "src/parser/parse.y":6887  */
                    {
                        self.builder.since_after(31, yystack.location_at (0))?;
                        self.static_env.declare_anonymous_blockarg(self.version >= 33 && !self.max_numparam_stack.is_static());
                        yyval = Value::Node(
                            self.builder.blockarg(
                                 Token::from(yystack.owned_value_at(0)),
                                None
                            )?
                        );
                    },


  746 =>  /* opt_f_block_arg: "," f_block_arg  */
  /* "src/parser/parse.y":6900  */
                    {
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  747 =>  /* opt_f_block_arg: none  */
  /* "src/parser/parse.y":6904  */
                    {
                        yyval = Value::NodeList( Box::default() );
                    },


  748 =>  /* singleton: var_ref  */
  /* "src/parser/parse.y":6910  */
                    {
                        let var_ref =  BoxedNode::from(yystack.owned_value_at(0));
                        self.value_expr(&var_ref)?;
                        if matches!(&*var_ref, Node::File(_) | Node::Line(_))
                            || (self.version >= 33 && matches!(&*var_ref, Node::Encoding(_)))
                        {
                            return self.yyerror(yystack.location_at (0), DiagnosticMessage::SingletonLiteral {});
                        }
                        yyval = Value::Node(var_ref);
                    },


  749 =>  /* @43: %empty  */
  /* "src/parser/parse.y":6920  */
                           { self.yylexer.lex_state.set(EXPR_BEG); yyval = Value::None; },


  750 =>  /* singleton: "( (tLPAREN2)" @43 expr rparen  */
  /* "src/parser/parse.y":6921  */
                    {
                        let expr =  BoxedNode::from(yystack.owned_value_at(1));

                        match &*expr {
                            Node::Hash(_) if self.version >= 33 => {}
                            Node::Int(nodes::Int { expression_l, .. })
                            | Node::Float(nodes::Float { expression_l, .. })
                            | Node::Rational(nodes::Rational { expression_l, .. })
                            | Node::Complex(nodes::Complex { expression_l, .. })
                            | Node::Str(nodes::Str { expression_l, .. })
                            | Node::Dstr(nodes::Dstr { expression_l, .. })
                            | Node::Sym(nodes::Sym { expression_l, .. })
                            | Node::Dsym(nodes::Dsym { expression_l, .. })
                            | Node::Heredoc(nodes::Heredoc { expression_l, .. })
                            | Node::XHeredoc(nodes::XHeredoc { expression_l, .. })
                            | Node::Regexp(nodes::Regexp { expression_l, .. })
                            | Node::Array(nodes::Array { expression_l, .. })
                            | Node::Hash(nodes::Hash { expression_l, .. }) => {
                                self.yyerror1(
                                    DiagnosticMessage::SingletonLiteral {},
                                    *expression_l,
                                )?;
                            }
                            other => {
                                self.value_expr(other)?
                            }
                        }

                        yyval = Value::Node(expr);
                    },


  751 =>  /* assoc_list: none  */
  /* "src/parser/parse.y":6954  */
                    {
                        yyval = Value::NodeList( Box::default() );
                    },


  752 =>  /* assoc_list: assocs trailer  */
  /* "src/parser/parse.y":6958  */
                    {
                        yyval =  yystack.owned_value_at(1);
                    },


  753 =>  /* assocs: assoc  */
  /* "src/parser/parse.y":6964  */
                    {
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  754 =>  /* assocs: assocs "," assoc  */
  /* "src/parser/parse.y":6968  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(2));
                        nodes.push( Node::from(yystack.owned_value_at(0)));
                        yyval = Value::NodeList(nodes);
                    },


  755 =>  /* assoc: arg_value "=>" arg_value  */
  /* "src/parser/parse.y":6976  */
                    {
                        yyval = Value::Node(
                            self.builder.pair(
                                 BoxedNode::from(yystack.owned_value_at(2)),
                                 Token::from(yystack.owned_value_at(1)),
                                 BoxedNode::from(yystack.owned_value_at(0))
                            )
                        );
                    },


  756 =>  /* assoc: "label" arg_value  */
  /* "src/parser/parse.y":6986  */
                    {
                        yyval = Value::Node(
                            self.builder.pair_keyword(
                                 Token::from(yystack.owned_value_at(1)),
                                 BoxedNode::from(yystack.owned_value_at(0))
                            )
                        );
                    },


  757 =>  /* assoc: "label"  */
  /* "src/parser/parse.y":6995  */
                    {
                        self.builder.since_after(31, yystack.location_at (0))?;
                        yyval = Value::Node(
                            self.builder.pair_label( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  758 =>  /* assoc: "string begin" string_contents tLABEL_END arg_value  */
  /* "src/parser/parse.y":7002  */
                    {
                        self.builder.since(22, yystack.location_at (1))?;
                        yyval = Value::Node(
                            self.builder.pair_quoted(
                                 Token::from(yystack.owned_value_at(3)),
                                 NodeList::from(yystack.owned_value_at(2)),
                                 Token::from(yystack.owned_value_at(1)),
                                 BoxedNode::from(yystack.owned_value_at(0))
                            )
                        );
                    },


  759 =>  /* assoc: "**arg" arg_value  */
  /* "src/parser/parse.y":7014  */
                    {
                        yyval = Value::Node(
                            self.builder.kwsplat( Token::from(yystack.owned_value_at(1)),  BoxedNode::from(yystack.owned_value_at(0)))
                        );
                    },


  760 =>  /* assoc: "**arg"  */
  /* "src/parser/parse.y":7020  */
                    {
                        yyval = Value::Node(
                            self.builder.forwarded_kwrestarg( Token::from(yystack.owned_value_at(0)))?
                        );
                    },


  761 =>  /* operation: "local variable or method"  */
  /* "src/parser/parse.y":7028  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  762 =>  /* operation: "constant"  */
  /* "src/parser/parse.y":7032  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  763 =>  /* operation: "method"  */
  /* "src/parser/parse.y":7036  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  764 =>  /* operation2: operation  */
  /* "src/parser/parse.y":7042  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  765 =>  /* operation2: op  */
  /* "src/parser/parse.y":7046  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  766 =>  /* operation3: "local variable or method"  */
  /* "src/parser/parse.y":7052  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  767 =>  /* operation3: "method"  */
  /* "src/parser/parse.y":7056  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  768 =>  /* operation3: op  */
  /* "src/parser/parse.y":7060  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  769 =>  /* dot_or_colon: tDOT  */
  /* "src/parser/parse.y":7066  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  770 =>  /* dot_or_colon: "::"  */
  /* "src/parser/parse.y":7070  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  771 =>  /* call_op: tDOT  */
  /* "src/parser/parse.y":7076  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  772 =>  /* call_op: "&."  */
  /* "src/parser/parse.y":7080  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  773 =>  /* call_op2: call_op  */
  /* "src/parser/parse.y":7086  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  774 =>  /* call_op2: "::"  */
  /* "src/parser/parse.y":7090  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  775 =>  /* opt_terms: %empty  */
  /* "src/parser/parse.y":7096  */
                    {
                        yyval = Value::None;
                    },


  776 =>  /* opt_terms: terms  */
  /* "src/parser/parse.y":7100  */
                    {
                        yyval = Value::None;
                    },


  777 =>  /* opt_nl: %empty  */
  /* "src/parser/parse.y":7106  */
                    {
                        yyval = Value::None;
                    },


  778 =>  /* opt_nl: "\n"  */
  /* "src/parser/parse.y":7110  */
                    {
                        yyval = Value::None;
                    },


  779 =>  /* rparen: opt_nl ")"  */
  /* "src/parser/parse.y":7116  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  780 =>  /* rbracket: opt_nl "]"  */
  /* "src/parser/parse.y":7122  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  781 =>  /* rbrace: opt_nl "}"  */
  /* "src/parser/parse.y":7128  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  782 =>  /* trailer: %empty  */
  /* "src/parser/parse.y":7134  */
                    {
                        yyval = Value::None;
                    },


  783 =>  /* trailer: "\n"  */
  /* "src/parser/parse.y":7138  */
                    {
                        yyval = Value::None;
                    },


  784 =>  /* trailer: ","  */
  /* "src/parser/parse.y":7142  */
                    {
                        yyval = Value::None;
                    },


  785 =>  /* term: ";"  */
  /* "src/parser/parse.y":7148  */
                    {
                        self.yyerrstatus_ = 0;
                        yyval =  yystack.owned_value_at(0);
                    },


  786 =>  /* term: "\n"  */
  /* "src/parser/parse.y":7153  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  787 =>  /* terms: term  */
  /* "src/parser/parse.y":7159  */
                    {
                        yyval = Value::None;
                    },


  788 =>  /* terms: terms ";"  */
  /* "src/parser/parse.y":7163  */
                    {
                        yyval = Value::None;
                    },


  789 =>  /* none: %empty  */
  /* "src/parser/parse.y":7169  */
                  {
                        yyval = Value::None;
                  },



/* "src/parser/parse.rs":11691  */

            _ => {}
        }

        assert!(
            !yyval.is_uninitialized(),
            "yyval is Uninitialized in rule at line {}",
            Self::yyrline_[i32_to_usize(yyn)],
        );

        self.yy_symbol_print(
            "-> $$ =",
            SymbolKind::get(Self::yyr1_[i32_to_usize(yyn)]),
            &yyval,
            &yyloc,
        );

        let depth = self.nested_depth(&yyval, yystack.depth(*yylen), *yylen);
        yystack.pop_n(*yylen);
        *yylen = 0;
        /* Shift the result of the reduction.  */
        let yystate = self.yy_lr_goto_state(yystack.state_at(0), Self::yyr1_[i32_to_usize(yyn)]);
        yystack.push_nested(yystate, yyval, yyloc, depth);
        Ok(Self::YYNEWSTATE)
    }

    // Print this symbol on YYOUTPUT.
    fn yy_symbol_print(&self, s: &str, yykind: &SymbolKind, yyvalue: &YYValue, yylocation: &YYLoc) {
        if false {
            self.yycdebug(&format!(
                "{}{} {:?} ( {:?}: {:?} )", // " fix highlighting
                s,
                if yykind.code() < Self::YYNTOKENS_ {
                    " token "
                } else {
                    " nterm "
                },
                yykind.name(),
                yylocation,
                yyvalue
            ))
        }
    }

    /// Parses given input. Returns true if the parsing was successful.
    #[allow(clippy::manual_range_contains)]
    pub fn parse(&mut self) -> bool {
        /* @$.  */
        let mut yyloc: YYLoc;

        /* Lookahead token kind.  */
        let mut yychar: i32 = Self::YYEMPTY_;
        /* Lookahead symbol kind.  */
        let mut yytoken = &DYMMY_SYMBOL_KIND;

        /* State.  */
        let mut yyn: i32 = 0;
        let mut yylen: usize = 0;
        let mut yystate: i32 = 0;
        let mut yystack = YYStack::new();
        let mut label: i32 = Self::YYNEWSTATE;

        let mut yystart: i32 = 0;

        /* The location where the error started.  */
        let mut yyerrloc: YYLoc = YYLoc { begin: 0, end: 0 };

        /* Location. */
        let mut yylloc: YYLoc = YYLoc { begin: 0, end: 0 };

        /* Semantic value of the lookahead.  */
        let mut yylval: YYValue = YYValue::new_uninitialized();

        self.yycdebug("Starting parse");
        self.yyerrstatus_ = 0;
        self.yynerrs = 0;

        /* Initialize the stack.  */
        yystack.push(yystate, yylval.clone(), yylloc);
        let mut snapshots = vec![self.snapshot(&yystack)];

        loop {
            if self.is_stopped() && label != Self::YYERROR {
                if self.is_abandoned(&yystack) {
                    std::mem::forget(yystack);
                    return false;
                }
                let Some(stack) = self.rewind(&mut snapshots) else {
                    return false;
                };
                yystack = stack;
                yystate = yystack.state_at(0);
                yychar = Self::YYEMPTY_;
                yylen = 0;
                label = Self::YYNEWSTATE;
            }
            match label {
                // New state.  Unlike in the C/C++ skeletons, the state is already
                // pushed when we come here.
                Self::YYNEWSTATE => {
                    if false {
                        self.yycdebug(&format!("Entering state {}", yystate));
                        eprintln!("{}", yystack);
                    }

                    /* Accept? */
                    if yystate == Self::YYFINAL_ {
                        return true;
                    }

                    /* Take a decision.  First try without lookahead.  */
                    yyn = Self::yypact_[i32_to_usize(yystate)];
                    if yy_pact_value_is_default(yyn) {
                        label = Self::YYDEFAULT;
                        continue;
                    }

                    if yystart == 0 {
                        yystart = yystate;
                    }

                    /* Read a lookahead token.  */
                    if yychar == Self::YYEMPTY_ {
                        if self.is_nested_too_deep(&yystack) {
                            return false;
                        }
                        self.save(&mut snapshots, &yystack);
                        self.yycdebug("Reading a token");
                        let token = self.next_token();
                        yychar = token.token_type;
                        yylloc = token.loc;
                        yylval = YYValue::from_token(token);
                    }

                    if self.is_stopped() {
                        continue;
                    }

                    /* Convert token to internal form.  */
                    yytoken = Self::yytranslate_(self.lookahead(yychar, &yylloc));
                    self.yy_symbol_print("Next token is", yytoken, &yylval, &yylloc);

                    if yytoken == SymbolKind::get(1) {
                        // The scanner already issued an error message, process directly
                        // to error recovery.  But do not keep the error token as
                        // lookahead, it is too special and may lead us to an endless
                        // loop in error recovery. */
                        yychar = Lexer::YYUNDEF;
                        yytoken = SymbolKind::get(2);
                        yyerrloc = yylloc;
                        label = Self::YYERRLAB1;
                    } else {
                        // If the proper action on seeing token YYTOKEN is to reduce or to
                        // detect an error, take that action.
                        yyn += yytoken.code();
                        if yyn < 0
                            || Self::YYLAST_ < yyn
                            || Self::yycheck_[i32_to_usize(yyn)] != yytoken.code()
                        {
                            label = Self::YYDEFAULT;
                        }
                        /* <= 0 means reduce or error.  */
                        else {
                            yyn = Self::yytable_[i32_to_usize(yyn)];
                            if yyn <= 0 {
                                if yy_table_value_is_error(yyn) {
                                    label = Self::YYERRLAB;
                                } else {
                                    yyn = -yyn;
                                    label = Self::YYREDUCE;
                                }
                            } else if self.is_rejected(&yylloc) {
                                label = Self::YYDEFAULT;
                            } else {
                                /* Shift the lookahead token.  */
                                self.yy_symbol_print("Shifting", yytoken, &yylval, &yylloc);

                                /* Count tokens shifted since error; after three, turn off error status.  */
                                if self.yyerrstatus_ > 0 {
                                    self.yyerrstatus_ -= self.count_shifted(yychar, &yylloc);
                                    self.yyerrstatus_ = self.yyerrstatus_.max(0);
                                }

                                /* Discard the token being shifted.  */
                                yychar = Self::YYEMPTY_;

                                yystate = yyn;
                                yystack.push(
                                    yystate,
                                    std::mem::take(&mut yylval),
                                    std::mem::take(&mut yylloc),
                                );
                                label = Self::YYNEWSTATE;
                            }
                        }
                    }
                    continue;
                } // YYNEWSTATE

                // yydefault -- do the default action for the current state.
                Self::YYDEFAULT => {
                    yyn = Self::yydefact_[i32_to_usize(yystate)];
                    if yyn == 0 {
                        label = Self::YYERRLAB;
                    } else {
                        label = Self::YYREDUCE;
                    }
                    continue;
                } // YYDEFAULT

                // yyreduce -- Do a reduction.
                Self::YYREDUCE => {
                    if self.is_open_block(Self::yyr1_[i32_to_usize(yyn)], yychar) {
                        label = Self::YYERRLAB;
                        continue;
                    }
                    yylen = i32_to_usize(Self::yyr2_[i32_to_usize(yyn)]);
                    label = match self.yyaction(yyn, &mut yystack, &mut yylen) {
                        Ok(label) => label,
                        Err(_) => Self::YYERROR,
                    };
                    yystate = yystack.state_at(0);
                    continue;
                } // YYREDUCE

                // yyerrlab -- here on detecting error
                Self::YYERRLAB => {
                    self.open_string = None;
                    self.next_rejected += usize::from(self.is_rejected(&yylloc));
                    /* If not already recovering from an error, report this error.  */
                    if self.yyerrstatus_ == 0 {
                        self.yynerrs += 1;
                        if yychar == Self::YYEMPTY_ {
                            yytoken = &DYMMY_SYMBOL_KIND;
                        }
                        self.report_syntax_error(&yystack, yytoken, yylloc);
                    }
                    if (27..33).contains(&self.version) && yystack.len() == 2 {
                        return false;
                    }
                    yyerrloc = yylloc;
                    if self.yyerrstatus_ == 3 {
                        // If just tried and failed to reuse lookahead token after an error, discard it.

                        if yychar <= Lexer::END_OF_INPUT {
                            /* Return failure if at end of input.  */
                            if yychar == Lexer::END_OF_INPUT {
                                return false;
                            }
                        } else {
                            yychar = Self::YYEMPTY_;
                        }
                    }

                    // Else will try to reuse lookahead token after shifting the error token.
                    label = Self::YYERRLAB1;
                    continue;
                } // YYERRLAB

                // errorlab -- error raised explicitly by YYERROR.
                Self::YYERROR => {
                    if self.is_known_rejection() {
                        label = Self::YYERRLAB;
                        continue;
                    }
                    if self.is_stopped() {
                        label = Self::YYNEWSTATE;
                        continue;
                    }
                    if self.yyerrstatus_ == 3 {
                        if yychar == Lexer::END_OF_INPUT {
                            return false;
                        }
                        yychar = Self::YYEMPTY_;
                    }
                    /* Do not reclaim the symbols of the rule which action triggered
                    this YYERROR.  */
                    yystack.pop_n(yylen);
                    yylen = 0;
                    if yystack.len() == 1 || self.version < 33 && yystack.len() == 2 {
                        return false;
                    }
                    yystack.pop();
                    yystate = yystack.state_at(0);
                    label = Self::YYERRLAB1;
                    continue;
                } // YYERROR

                // yyerrlab1 -- common code for both syntax error and YYERROR.
                Self::YYERRLAB1 => {
                    self.yyerrstatus_ = 3; /* Each real token shifted decrements this.  */

                    // Pop stack until we find a state that shifts the error token.
                    loop {
                        yyn = Self::yypact_[i32_to_usize(yystate)];
                        if !yy_pact_value_is_default(yyn) {
                            yyn += SymbolKind {
                                value: SymbolKind::S_YYerror,
                            }
                            .code();
                            if (0..=Self::YYLAST_).contains(&yyn) {
                                let yyn_usize = i32_to_usize(yyn);
                                if Self::yycheck_[yyn_usize] == SymbolKind::S_YYerror {
                                    yyn = Self::yytable_[yyn_usize];
                                    let symbol =
                                        |i| Self::yystos_[i32_to_usize(yystack.state_at(i))];
                                    if 0 < yyn && !self.is_superclass_error(symbol(0), || symbol(1))
                                    {
                                        break;
                                    }
                                }
                            }
                        }

                        // Pop the current state because it cannot handle the error token.
                        if yystack.len() == 1 {
                            if self.version >= 27 {
                                return false;
                            }
                            yystate = yystart;
                            yystack.push(yystate, YYValue::new_uninitialized(), yylloc);
                            continue;
                        }

                        yyerrloc = *yystack.location_at(0);
                        yystack.pop();
                        yystate = yystack.state_at(0);
                        if false {
                            eprintln!("{}", yystack);
                        }
                    }

                    if label == Self::YYABORT {
                        /* Leave the switch.  */
                        continue;
                    }

                    /* Muck with the stack to setup for yylloc.  */
                    yystack.push(0, YYValue::new_uninitialized(), yylloc);
                    yystack.push(0, YYValue::new_uninitialized(), yyerrloc);
                    yyloc = make_yylloc(&yystack, 2);
                    yystack.pop_n(2);

                    /* Shift the error token.  */
                    self.yy_symbol_print(
                        "Shifting",
                        SymbolKind::get(Self::yystos_[i32_to_usize(yyn)]),
                        &yylval,
                        &yyloc,
                    );

                    yystate = yyn;
                    yystack.push(yyn, yylval.clone(), yyloc);
                    label = Self::YYNEWSTATE;
                    continue;
                } // YYERRLAB1

                // Accept
                Self::YYACCEPT => {
                    return true;
                }

                // Abort.
                Self::YYABORT => {
                    return false;
                }

                _ => {
                    panic!("internal bison error: unknown label {}", label);
                }
            }
        }
    }
}

// Whether the given `yypact_` value indicates a defaulted state.
fn yy_pact_value_is_default(yyvalue: i32) -> bool {
    yyvalue == YYPACT_NINF_
}

// Whether the given `yytable_`
// value indicates a syntax error.
// yyvalue: the value to check
fn yy_table_value_is_error(yyvalue: i32) -> bool {
    yyvalue == YYTABLE_NINF_
}

const YYPACT_NINF_: i32 = -1067;
const YYTABLE_NINF_: i32 = -790;

impl Parser {
    /* YYPACT[STATE-NUM] -- Index in YYTABLE of the portion describing
    STATE-NUM.  */
    #[allow(non_upper_case_globals)]
    const yypact_: &'static [i32] = &[
        -1067, 208, 5534, -1067, 9377, -1067, -1067, -1067, 13943, -1067, -1067, -1067, -1067,
        -1067, -1067, -1067, 9652, 9652, -1067, -1067, -1067, 8518, 8226, -1067, -1067, -1067,
        -1067, 591, 13798, 75, 151, 199, -1067, -1067, -1067, 5108, 8080, -1067, -1067, 7496,
        -1067, -1067, -1067, -1067, -1067, -1067, -1067, -1067, 11846, 11846, 11846, 11846, 291,
        6671, 254, 10337, 10748, 4167, -1067, 13653, -1067, -1067, -1067, 229, 253, 287, 320,
        11846, 11983, 1122, -1067, 32, -1067, 1402, -1067, -1067, 802, 383, 383, -1067, -1067, 170,
        442, 357, -1067, 431, 12531, -1067, 462, 2423, 772, 412, 565, -1067, 12120, 12120, -1067,
        -1067, 10885, 12653, 12775, 13020, 13508, 9652, -1067, 746, 85, -1067, -1067, 519, -1067,
        -1067, -1067, -1067, -1067, -1067, -1067, -1067, -1067, -1067, -1067, -1067, 469, 509,
        -1067, 542, 597, -1067, -1067, -1067, -1067, -1067, -1067, -1067, -1067, -1067, -1067,
        -1067, -1067, -1067, -1067, -1067, -1067, -1067, -1067, -1067, -1067, -1067, -1067, -1067,
        -1067, -1067, -1067, -1067, -1067, -1067, -1067, -1067, -1067, -1067, -1067, -1067, -1067,
        -1067, -1067, -1067, -1067, -1067, -1067, -1067, -1067, -1067, -1067, -1067, -1067, -1067,
        -1067, -1067, -1067, -1067, -1067, -1067, -1067, -1067, -1067, -1067, -1067, -1067, -1067,
        -1067, -1067, -1067, -1067, -1067, -1067, -1067, -1067, -1067, -1067, -1067, -1067, -1067,
        -1067, -1067, -1067, -1067, 492, -1067, -1067, -1067, 517, 11846, 643, 6809, 11846, 11846,
        11846, -1067, 11846, -1067, -1067, 577, 15245, 617, -1067, -1067, 608, 582, 247, 250, 648,
        272, 632, -1067, -1067, 9514, -1067, 9652, 9789, -1067, -1067, 11023, -1067, 12120, 879,
        -1067, 606, 6947, -1067, 7085, -1067, -1067, 642, 682, 383, 383, 170, -1067, 779, -1067,
        691, 15318, 15318, 684, 9926, -1067, 6671, 681, 32, -1067, 1402, 75, 694, -1067, -1067,
        6809, 696, 356, 438, -1067, 617, 731, 438, -1067, 75, 805, 13142, 1122, 764, 764, 787,
        -1067, 824, 834, 892, 947, -1067, -1067, -1067, -1067, -1067, 468, -1067, 637, 650, 121,
        -1067, -1067, -1067, -1067, -1067, -1067, -1067, 820, -1067, -1067, -1067, -1067, 9103,
        12120, 12120, 12120, 12120, 9926, 12120, 12120, 1806, 786, 794, 5832, 1806, -1067, 797,
        5832, -1067, -1067, -1067, 832, -1067, -1067, -1067, -1067, -1067, 11161, -1067, 6671,
        12897, 817, 11161, -1067, 11846, 11846, 11846, 11846, 11846, -1067, -1067, 11846, 11846,
        11846, 11846, 11846, 11846, 11846, 11846, -1067, 11846, 11846, -1067, -1067, 11846, 11846,
        11846, 11846, 11846, 11846, 11846, 11846, 11846, -1067, -1067, 5385, 9652, 14264, 5832,
        802, 160, 160, 7223, 12120, 7223, 32, -1067, 821, 893, -1067, -1067, 1010, 951, 89, 109,
        184, 984, 1073, 12120, 688, -1067, 5683, 1026, -1067, -1067, -1067, -1067, 84, 97, 327,
        336, 352, 477, 560, 695, 760, -1067, -1067, -1067, -1067, 773, -1067, -1067, -1067, 14337,
        -1067, -1067, 11983, 11983, -1067, -1067, 300, -1067, -1067, -1067, 79, 11846, 11846,
        10063, -1067, -1067, 14410, 9652, 14483, 11846, 11846, 10474, -1067, 75, 442, 75, 877,
        -1067, -1067, 11846, 75, 75, -1067, 860, 75, 862, -1067, 117, -1067, -1067, -1067, -1067,
        -1067, 13943, -1067, 11846, 864, 880, 883, 887, 14410, 14483, 11846, 1402, 151, 75, -1067,
        -1067, 9240, 881, -1067, -1067, 10611, -1067, -1067, 10748, -1067, -1067, -1067, 606, 1079,
        -1067, 899, -1067, -1067, 13142, 14556, 9652, 14629, 2101, -1067, -1067, -1067, -1067,
        -1067, -1067, -1067, -1067, -1067, -1067, 873, 61, 955, 76, 11846, -1067, -1067, -1067,
        -1067, -1067, -1067, -1067, -1067, -1067, -1067, -1067, -1067, -1067, -1067, -1067, -1067,
        -1067, 765, -1067, -1067, -1067, -1067, -1067, 906, -1067, -1067, 75, -1067, -1067, -1067,
        909, -1067, 915, 11846, -1067, 929, 413, -1067, -1067, -1067, 936, 990, 942, 1027, -1067,
        12257, 1075, 1082, 32, 11983, 1075, -1067, -1067, -1067, -1067, -1067, 11846, -1067, 962,
        966, 1049, -1067, 75, 13142, 970, -1067, -1067, -1067, 1054, 973, 3277, -1067, -1067,
        -1067, 1093, 313, 4792, 691, 2917, 2917, 2917, 2917, 3360, 2506, 2917, 2917, 15318, 15318,
        857, 857, 4792, 1161, 1176, 1161, 607, 607, 691, 691, 691, 3596, 1757, 1757, 5285, 7642,
        8810, 7788, -1067, -1067, 682, -1067, 75, 75, 983, 707, -1067, 769, -1067, -1067, 8372,
        1075, -1067, 5970, 1103, 6384, 1075, 91, 1075, 1092, 1104, 188, 14702, 9652, 14775, -1067,
        802, -1067, 1079, -1067, 32, -1067, -1067, 14848, 9652, 14337, 5832, 12120, -1067, -1067,
        -1067, -1067, -1067, -1067, 2743, -1067, 4615, -1067, -1067, -1067, 13943, 11846, -1067,
        11846, 617, -1067, 632, 3815, 7934, 75, 391, 404, -1067, -1067, -1067, -1067, -1067, -1067,
        10200, -1067, 10474, -1067, -1067, 12120, 15245, -1067, -1067, 12394, 11846, 682, 682,
        -1067, -1067, 652, -1067, 1023, 438, 13142, 899, 709, 395, 75, 584, 761, 1806, -1067,
        -1067, -1067, 1287, -1067, 54, -1067, 988, -1067, -1067, 275, 989, -1067, 691, 765, 1208,
        -1067, 1006, 75, 1007, -1067, 53, -1067, -1067, -1067, 11846, 1013, 1806, -1067, -1067,
        721, -1067, -1067, -1067, 1806, -1067, -1067, 1904, -1067, -1067, 591, -1067, 1091, 4938,
        -1067, -1067, -1067, 11298, 671, -1067, -1067, 1105, 14159, -1067, 1016, 1018, -1067, 1075,
        1018, 1075, 1031, 11435, 9926, -1067, 899, 13142, 9926, 11983, 11846, 14921, 9652, 14994,
        -1067, -1067, -1067, 2257, 2257, 826, -1067, 2873, 142, 1100, -1067, 971, -1067, -1067,
        428, -1067, 1030, -1067, -1067, -1067, 1037, -1067, 1039, -1067, 4362, -1067, -1067, -1067,
        -1067, 72, -1067, -1067, -1067, 38, -1067, -1067, -1067, -1067, -1067, -1067, -1067, -1067,
        -1067, 512, -1067, 1015, 11983, 11983, -1067, 832, 1034, -1067, 811, 10063, 11983, 11983,
        -1067, -1067, 832, -1067, -1067, 903, -1067, 1153, -1067, -1067, -1067, -1067, -1067,
        -1067, 1104, 1075, -1067, 11572, 1075, 119, 124, 75, 280, 305, 7223, 32, -1067, 12120,
        5832, 1089, 395, -1067, 75, 1075, 117, 14088, 85, 442, -1067, -1067, -1067, -1067, 11846,
        11846, 426, 11846, 11846, 75, 1047, 117, 591, -1067, -1067, -1067, 766, 75, 103, -1067,
        -1067, -1067, -1067, -1067, -1067, -1067, -1067, -1067, -1067, -1067, 75, -1067, 765,
        -1067, 1304, -1067, -1067, -1067, -1067, -1067, 1052, 1062, -1067, 1136, 906, 1066, -1067,
        1068, -1067, 1066, 11983, 11846, 11846, 962, -1067, 1094, -1067, -1067, -1067, 7223, 6533,
        -1067, -1067, 11846, 11846, -1067, 2020, 7085, -1067, -1067, 1077, -1067, 5832, -1067,
        11846, 1088, -1067, 899, -1067, 15245, 8664, 8956, 75, 497, 508, -1067, -1067, -1067,
        -1067, 4362, 572, 75, 3086, -1067, 75, 1101, -1067, 502, 1097, -1067, -1067, 913, -1067,
        -1067, -1067, -1067, 12120, -1067, 1182, 3086, 4362, 4362, 502, 1135, 2257, 2257, 826, 527,
        83, 4792, 4792, -1067, 11846, -1067, -1067, -1067, -1067, -1067, -1067, 11983, -1067,
        -1067, -1067, -1067, -1067, -1067, 7223, 12120, 1075, -1067, -1067, 1075, 4792, 1075,
        -1067, 11846, -1067, 189, -1067, 311, 1075, 5832, 32, 1075, -1067, -1067, -1067, -1067,
        -1067, -1067, 11846, -1067, 10474, -1067, 11846, 1134, 1109, -1067, -1067, -1067, -1067,
        -1067, -1067, 1127, 1141, 1806, -1067, 1904, -1067, -1067, 1904, -1067, 1904, -1067, -1067,
        -1067, 14180, 15245, 15245, 13264, 160, -1067, -1067, 1250, 15245, 15245, 906, -1067, 75,
        1137, 909, 1143, 13386, -1067, 1147, -1067, 1150, 1154, -1067, -1067, -1067, -1067, 1155,
        536, 51, -1067, 1135, 1168, 1172, -1067, -1067, -1067, 75, -1067, -1067, 75, -1067, -1067,
        1174, -1067, 1190, -1067, -1067, -1067, -1067, -1067, -1067, -1067, -1067, 75, 75, 75, 75,
        75, 75, 15245, -1067, -1067, -1067, 160, -1067, -1067, 160, 917, -1067, -1067, 11709, 6108,
        -1067, 1075, -1067, -1067, -1067, 1311, 5832, 7085, -1067, 1304, 1304, 1066, 1191, 1066,
        1066, 11846, 1245, -1067, 1099, 226, 377, 378, 5832, -1067, -1067, 1177, -1067, 13386,
        1523, -1067, -1067, 1267, 1148, 721, -1067, 1523, -1067, 1673, -1067, -1067, 4362, -1067,
        289, -1067, -1067, 4362, 3086, -1067, -1067, -1067, -1067, -1067, -1067, 5970, -1067,
        12120, 12120, 11846, -1067, 833, -1067, -1067, 505, -1067, -1067, 1075, 1198, 7361, 1141,
        -1067, 1904, -1067, -1067, -1067, 15245, 410, 15067, 9652, 15140, 1082, -1067, 1148, -1067,
        1202, 1203, -1067, 15213, -1067, 906, 1213, -1067, 1218, 1213, 1221, 1221, -1067, -1067,
        903, 6246, -1067, -1067, -1067, -1067, -1067, -1067, 1311, -1067, -1067, -1067, 1228, 1066,
        82, 126, 75, 432, 444, -1067, 1523, -1067, 1673, -1067, 1214, 1234, -1067, 1673, -1067,
        1673, -1067, -1067, 4362, -1067, 138, -1067, -1067, -1067, 489, 1213, 1232, 1213, 1213,
        -1067, -1067, -1067, -1067, 1673, -1067, -1067, -1067, 1213, -1067,
    ];

    /* YYDEFACT[STATE-NUM] -- Default reduction number in state STATE-NUM.
    Performed when YYTABLE does not specify something else to do.  Zero
    means the default is an error.  */
    #[allow(non_upper_case_globals)]
    const yydefact_: &'static [i32] = &[
        2, 0, 0, 1, 0, 378, 379, 380, 0, 371, 372, 373, 376, 374, 375, 377, 366, 367, 368, 369,
        389, 297, 297, 662, 661, 663, 664, 777, 0, 777, 0, 0, 666, 665, 667, 761, 763, 658, 657,
        762, 660, 649, 650, 651, 652, 600, 672, 673, 0, 0, 0, 0, 0, 0, 448, 789, 789, 106, 449,
        620, 620, 622, 624, 0, 0, 0, 0, 0, 0, 0, 3, 775, 6, 9, 34, 47, 39, 682, 682, 59, 77, 297,
        76, 0, 94, 0, 98, 108, 0, 68, 246, 266, 0, 325, 0, 0, 74, 74, 775, 0, 0, 0, 0, 335, 347,
        78, 345, 314, 315, 599, 601, 316, 317, 318, 320, 319, 321, 598, 639, 640, 597, 647, 668,
        669, 322, 0, 323, 82, 5, 8, 187, 198, 188, 211, 184, 204, 194, 193, 214, 215, 209, 192,
        191, 186, 212, 216, 217, 196, 185, 199, 203, 205, 197, 190, 206, 213, 208, 207, 200, 210,
        195, 183, 202, 201, 182, 189, 180, 181, 177, 178, 179, 137, 139, 138, 172, 173, 168, 150,
        151, 152, 159, 156, 158, 153, 154, 174, 175, 160, 161, 165, 169, 147, 149, 155, 157, 176,
        148, 162, 163, 164, 166, 167, 171, 170, 142, 144, 27, 140, 141, 143, 0, 757, 0, 0, 305,
        760, 300, 620, 0, 292, 291, 0, 273, 303, 92, 296, 789, 0, 668, 669, 0, 323, 789, 753, 93,
        777, 90, 0, 789, 472, 89, 777, 778, 0, 0, 22, 258, 0, 10, 0, 366, 367, 339, 473, 682, 682,
        0, 240, 0, 335, 241, 231, 232, 332, 0, 20, 0, 0, 775, 16, 19, 777, 96, 15, 327, 0, 0, 782,
        782, 274, 0, 0, 782, 751, 777, 0, 0, 0, 682, 682, 104, 370, 0, 114, 115, 122, 450, 644,
        643, 645, 642, 0, 641, 0, 0, 0, 607, 616, 612, 618, 253, 63, 252, 648, 785, 786, 4, 787,
        776, 0, 0, 0, 0, 0, 0, 0, 705, 0, 681, 0, 705, 679, 0, 0, 381, 476, 466, 83, 478, 344, 382,
        459, 461, 0, 110, 0, 102, 99, 0, 66, 0, 0, 0, 0, 0, 269, 270, 0, 0, 0, 0, 229, 230, 0, 0,
        64, 0, 0, 267, 268, 0, 0, 0, 0, 0, 0, 0, 0, 0, 771, 772, 0, 789, 0, 0, 73, 0, 0, 0, 0, 0,
        775, 354, 776, 0, 400, 399, 0, 0, 668, 669, 323, 132, 133, 0, 0, 135, 0, 0, 668, 669, 323,
        362, 207, 200, 210, 195, 177, 178, 179, 137, 138, 749, 70, 69, 748, 0, 91, 774, 773, 0,
        346, 602, 0, 0, 145, 756, 332, 304, 759, 299, 0, 0, 0, 0, 293, 302, 0, 789, 0, 0, 0, 0,
        294, 777, 291, 777, 0, 338, 298, 706, 777, 777, 287, 789, 777, 789, 286, 777, 343, 62, 24,
        26, 25, 0, 340, 0, 0, 0, 0, 0, 0, 0, 0, 18, 0, 777, 330, 14, 776, 95, 328, 333, 784, 783,
        275, 784, 277, 334, 752, 0, 121, 112, 107, 648, 681, 0, 0, 789, 0, 705, 626, 646, 629, 627,
        621, 603, 604, 623, 605, 625, 0, 0, 0, 0, 0, 788, 7, 28, 29, 30, 31, 32, 60, 61, 712, 709,
        708, 707, 710, 718, 727, 706, 0, 739, 728, 743, 742, 738, 789, 729, 704, 777, 688, 711,
        713, 714, 716, 690, 720, 725, 789, 731, 413, 412, 736, 690, 741, 690, 745, 687, 0, 0, 789,
        0, 0, 0, 480, 80, 84, 482, 482, 305, 35, 310, 0, 38, 309, 777, 0, 100, 111, 58, 40, 56, 0,
        278, 303, 218, 36, 0, 323, 0, 238, 245, 247, 248, 249, 256, 257, 250, 251, 227, 228, 254,
        255, 0, 242, 244, 243, 233, 234, 235, 236, 237, 777, 271, 272, 761, 763, 762, 765, 471,
        764, 297, 469, 777, 777, 789, 761, 763, 762, 765, 470, 297, 0, 391, 0, 390, 0, 0, 0, 0,
        352, 0, 332, 0, 789, 0, 74, 360, 132, 133, 134, 0, 674, 358, 0, 789, 0, 0, 0, 769, 770, 71,
        761, 762, 463, 297, 41, 278, 219, 48, 226, 0, 0, 755, 308, 306, 301, 789, 761, 762, 777,
        761, 762, 754, 337, 336, 779, 281, 280, 288, 283, 290, 342, 23, 0, 259, 11, 33, 0, 0, 0,
        789, 225, 21, 97, 17, 0, 782, 0, 105, 766, 120, 777, 761, 762, 705, 451, 454, 630, 0, 606,
        0, 609, 0, 614, 611, 0, 0, 615, 239, 0, 411, 403, 405, 777, 408, 401, 0, 686, 747, 680, 0,
        0, 0, 697, 719, 0, 685, 558, 730, 0, 700, 740, 0, 702, 744, 777, 261, 51, 262, 388, 364,
        383, 789, 789, 589, 683, 54, 264, 365, 0, 789, 480, 0, 789, 0, 313, 0, 0, 109, 103, 0, 0,
        0, 0, 0, 789, 0, 581, 587, 554, 0, 0, 0, 528, 777, 525, 542, 620, 0, 580, 67, 499, 505,
        507, 509, 503, 502, 538, 504, 547, 550, 553, 559, 560, 549, 512, 561, 513, 566, 567, 568,
        571, 572, 573, 574, 575, 577, 576, 578, 579, 557, 65, 0, 0, 0, 468, 87, 0, 474, 475, 288,
        0, 0, 285, 467, 85, 284, 326, 789, 392, 789, 350, 394, 75, 393, 351, 491, 0, 0, 385, 0, 0,
        766, 331, 777, 761, 762, 0, 0, 677, 0, 0, 132, 133, 136, 777, 0, 777, 0, 462, 79, 146, 758,
        307, 295, 0, 0, 475, 0, 0, 777, 789, 777, 777, 329, 276, 113, 475, 777, 0, 631, 635, 636,
        637, 628, 638, 608, 610, 617, 613, 619, 777, 410, 0, 715, 0, 746, 732, 415, 689, 717, 690,
        690, 726, 731, 789, 690, 737, 690, 714, 690, 0, 0, 0, 590, 591, 789, 592, 384, 386, 0, 0,
        13, 596, 0, 0, 477, 777, 0, 439, 438, 0, 479, 0, 460, 308, 311, 37, 101, 57, 279, 761, 762,
        777, 761, 762, 569, 570, 133, 585, 0, 530, 777, 531, 535, 777, 0, 524, 0, 0, 527, 541, 0,
        582, 654, 653, 655, 0, 583, 0, 500, 0, 0, 548, 552, 564, 565, 0, 511, 510, 0, 0, 556, 0,
        46, 223, 45, 224, 88, 780, 0, 43, 221, 44, 222, 86, 387, 0, 0, 0, 395, 397, 0, 0, 0, 356,
        0, 484, 0, 355, 475, 0, 0, 0, 0, 475, 363, 750, 72, 464, 465, 0, 282, 289, 341, 0, 0, 442,
        457, 455, 452, 632, 402, 404, 406, 409, 0, 693, 0, 695, 684, 0, 701, 0, 698, 703, 52, 49,
        53, 263, 0, 0, 594, 595, 789, 55, 265, 789, 437, 777, 0, 714, 421, 722, 723, 789, 734, 421,
        421, 419, 481, 81, 483, 312, 475, 777, 522, 545, 533, 532, 523, 536, 620, 777, 781, 555,
        777, 506, 501, 538, 508, 539, 543, 551, 546, 562, 563, 586, 521, 517, 777, 777, 777, 777,
        777, 777, 260, 42, 220, 398, 0, 348, 349, 0, 496, 353, 485, 0, 0, 357, 0, 675, 359, 453, 0,
        0, 0, 633, 0, 0, 690, 690, 690, 690, 0, 0, 593, 0, 668, 669, 323, 0, 12, 418, 0, 440, 0,
        422, 430, 428, 0, 721, 0, 417, 0, 433, 0, 435, 529, 0, 537, 0, 526, 584, 0, 0, 514, 515,
        516, 518, 519, 520, 0, 492, 0, 0, 0, 486, 789, 361, 446, 777, 444, 447, 0, 0, 0, 407, 694,
        0, 691, 696, 699, 50, 332, 0, 789, 0, 789, 441, 733, 420, 421, 421, 332, 0, 724, 789, 421,
        735, 421, 421, 534, 539, 540, 544, 789, 0, 497, 498, 487, 489, 490, 488, 0, 443, 458, 456,
        0, 690, 766, 331, 777, 761, 762, 588, 0, 425, 0, 427, 766, 331, 416, 0, 434, 0, 431, 436,
        0, 396, 789, 445, 634, 692, 475, 421, 421, 421, 421, 494, 495, 493, 426, 0, 423, 429, 432,
        421, 424,
    ];

    /* YYPGOTO[NTERM-NUM].  */
    #[allow(non_upper_case_globals)]
    const yypgoto_: &'static [i32] = &[
        -1067, -1067, -1067, 1117, -1067, 6, 886, -292, 94, -1067, 885, -1067, 40, -1067, -244,
        -1067, 3, -326, 217, -1067, -1067, 480, 2360, 2840, -1067, 87, -62, -1067, -60, -213, -692,
        -1067, 1320, -10, 1276, -128, 9, -65, -1067, -412, 21, 3720, -391, 1277, -55, 11, -1067,
        -1067, 1, -1067, 4602, -1067, 1289, -1067, 123, -1067, 977, 5, 702, -371, 190, 47, -1067,
        -327, -216, 113, -1067, -308, -27, -1067, -1067, -1067, -1067, -1067, -1067, -1067, -1067,
        965, -1067, -1067, -1067, -1067, -1067, -1067, -1067, -1067, -1067, -1067, -1067, -1067,
        -1067, -1067, -1067, 604, -1067, -453, 2005, -374, -1067, 133, -831, -1067, -864, -839,
        646, 463, 205, 296, -1067, 433, 140, -1067, -1067, 605, -1067, -856, -1067, 139, -1067,
        -59, -1067, -1067, -1067, -1067, -1067, -1067, -1067, 506, -1067, -1067, -1067, -94, -1067,
        -1067, 619, -1067, 825, -1067, -1067, -826, -1067, 118, -1067, -1067, -1067, -1067, -559,
        -276, -1067, -1067, -1067, -1067, 403, -1067, -1067, 99, -1067, -537, -662, -891, -580,
        -926, 90, -1067, 402, -1067, -1067, -300, 405, -1067, -648, 416, -1067, -1067, -1067, 192,
        -1067, -1067, 328, 325, 453, -1067, 1312, 675, 785, 801, -1067, 897, 937, -1067, 1032,
        1532, -1067, -1067, -58, -1067, -1067, -267, -1067, -1067, -1067, -1067, -1067, -1067,
        -1067, 20, -1067, -1067, -1067, -1067, -3, -1067, 3374, -1, 1331, 3761, 3281, -1067, -1067,
        24, 685, -8, -1067, -239, -542, -221, -207, -1039, -511, -259, -733, -161, -426, 663, 248,
        -1067, -1067, -438, -1067, -713, -705, -1066, 255, 679, -1067, -630, -1067, -307, -518,
        -1067, -1067, -1067, 33, -384, -366, -299, -1067, -1067, -87, -1067, 12, 7, 585, 518, 321,
        -227, 26, 50, -2,
    ];

    /* YYDEFGOTO[NTERM-NUM].  */
    #[allow(non_upper_case_globals)]
    const yydefgoto_: &'static [i32] = &[
        0, 1, 2, 70, 71, 72, 248, 572, 573, 268, 269, 485, 270, 474, 74, 770, 75, 593, 76, 616,
        602, 423, 254, 255, 892, 386, 388, 389, 79, 80, 579, 785, 256, 82, 83, 271, 84, 85, 86,
        503, 87, 221, 406, 407, 204, 205, 206, 684, 631, 208, 89, 476, 377, 90, 223, 276, 598, 632,
        858, 462, 463, 236, 237, 225, 445, 638, 586, 587, 91, 384, 719, 707, 871, 654, 885, 882,
        670, 258, 93, 94, 95, 96, 97, 98, 99, 100, 101, 102, 338, 341, 776, 954, 874, 1031, 1032,
        774, 259, 647, 867, 1033, 1034, 398, 745, 746, 747, 748, 549, 754, 755, 1235, 1182, 1183,
        1093, 962, 963, 1060, 1215, 1216, 275, 104, 296, 510, 913, 729, 1064, 1160, 1159, 342, 581,
        105, 106, 339, 577, 580, 783, 784, 786, 787, 1042, 875, 1257, 872, 1037, 1251, 1295, 1147,
        814, 1111, 816, 817, 1014, 1015, 818, 992, 984, 986, 987, 988, 820, 821, 1125, 990, 822,
        823, 824, 825, 826, 550, 828, 829, 830, 831, 832, 833, 834, 777, 950, 1085, 956, 107, 108,
        109, 110, 111, 112, 113, 521, 734, 114, 523, 115, 116, 522, 524, 301, 304, 305, 515, 732,
        731, 914, 1065, 1161, 1220, 918, 117, 118, 302, 119, 120, 121, 1002, 228, 229, 124, 230,
        231, 666, 884, 327, 328, 329, 330, 933, 757, 552, 553, 554, 555, 943, 557, 558, 559, 560,
        1098, 1099, 561, 562, 563, 564, 565, 1100, 1101, 566, 567, 568, 569, 570, 751, 426, 671,
        281, 466, 233, 127, 713, 635, 674, 669, 430, 316, 457, 458, 852, 994, 495, 648, 393, 273,
    ];

    /* YYTABLE[YYPACT[STATE-NUM]] -- What to do in state STATE-NUM.  If
    positive, shift that token.  If negative, reduce the rule whose
    number is the opposite.  If YYTABLE_NINF, syntax error.  */
    #[allow(non_upper_case_globals)]
    const yytable_: &'static [i32] = &[
        128, 123, 303, 123, 300, 383, 220, 220, 311, 207, 129, 637, 431, 649, 663, 633, 453, 633,
        429, 219, 219, 347, 454, 934, 764, 461, 767, 239, 209, 207, 291, 465, 749, 1036, 243, 390,
        246, 518, 520, 245, 599, 576, 73, 760, 73, 1038, 939, 424, 209, 232, 232, 497, 123, 279,
        283, 499, 294, 845, 941, 291, 207, 1113, 272, 1067, 633, 819, 313, 556, 696, 240, 333, 556,
        291, 291, 291, 331, 331, 693, 290, 819, 1126, 633, 634, 633, 644, 294, 336, 551, 278, 282,
        1069, 551, 645, 220, 722, -127, 1112, 317, 400, 410, 410, 410, 332, 207, 592, 1094, 219,
        679, 682, 574, 392, 334, 696, 1123, -123, 633, 633, 689, 866, 1217, 511, 318, 1243, 782,
        317, 689, 936, 736, 337, 226, 226, 678, 1062, 942, -124, 1011, 232, 725, 486, -129, 449,
        633, 740, 633, -127, 511, 989, 267, 634, -129, 644, 1003, -662, 953, 324, 325, 980, 981,
        1022, 441, 1009, 1010, 546, 870, 844, -661, 1012, 1029, 277, 636, 314, 482, 315, 646, 1013,
        513, 514, 793, 844, 280, 737, -662, 387, 714, 547, 391, -777, 511, 519, 592, 592, 242, 861,
        920, -661, 741, 334, 865, 516, 869, 513, 514, 646, 685, 1243, 509, 224, 234, 3, -131, 714,
        335, 123, -130, -114, 242, 226, 588, -761, 1217, -127, 502, -127, 242, 446, 455, 1063, 220,
        455, 314, 446, 315, 749, 926, -115, 636, 467, 1178, 219, -123, 219, 219, 513, 514, -118,
        128, 123, 333, 123, -120, 453, 556, 331, 331, 735, -761, 735, 242, 239, 291, -762, 336,
        -762, 123, -129, 123, -129, 1126, 232, -777, 232, 551, 1126, 1249, 123, 272, 888, 247, 479,
        480, 488, 333, 242, 583, 504, 294, 878, 73, 594, 730, 633, 500, 633, 427, 317, 636, 335,
        889, 314, 1067, 315, 633, 827, 633, 484, -126, 238, 267, 1248, -122, 658, 385, 385, -121,
        1151, 385, 827, 123, 489, 291, 696, 938, 123, 1221, 527, 249, 815, 314, 123, 315, -128,
        1102, 123, 966, 436, 968, -125, 438, 439, 440, 815, 511, 934, 478, 123, 294, -670, 263,
        226, -671, 226, 464, 1135, 1138, 272, 511, 1249, 274, 73, 714, 267, 1129, 1130, 532, -123,
        941, -123, 590, 306, 491, 714, 451, 455, 594, 594, 689, -123, 689, 890, -124, 467, 1255,
        972, 123, 642, 219, 1256, 123, 643, 123, -124, -131, 307, 1071, 1073, -663, 513, 514, 1076,
        483, 1078, -131, 1079, 653, -664, -117, 528, 529, 530, 531, 513, 514, 434, 1119, 923, 983,
        749, 317, 749, 1039, -666, 1074, 1043, -130, -663, 456, 308, 459, 977, -130, -119, 642,
        633, -664, 633, 677, -116, 1050, 455, 267, 1165, 502, -131, 930, 636, -126, 467, 761, 934,
        -666, 642, 219, 930, 1293, 643, 636, 585, -128, 468, 309, 470, 585, 446, -331, 446, 762,
        584, 921, 949, 556, 340, 597, 921, 1241, 898, 207, 651, 690, 1148, 291, -370, 493, 650,
        642, 652, 706, 343, 643, 123, 551, 902, -331, -331, 909, 209, 904, 494, 556, 455, 634, 819,
        644, -125, 903, 556, 294, 467, 912, -370, -370, 642, 219, -789, 800, 643, -124, -131, -124,
        -131, 326, -126, 1018, 1020, -331, 502, 1055, 720, 689, 1003, 1025, 1027, -762, 985, -128,
        511, 1097, 385, 385, 385, 385, -370, 533, 534, 813, 934, -665, 761, 752, -130, 1008, -130,
        1237, 592, 1004, 844, -125, 344, 813, 1244, 752, 803, 771, 291, 496, 1016, 780, 686, 688,
        -670, 844, -126, 778, -126, 1177, -665, 280, 844, 844, 494, 541, 1145, 1187, -128, 1146,
        -128, 1149, 636, 512, 294, 513, 514, 348, 1153, 1048, -114, 1156, 855, 881, -123, 844, 779,
        843, 940, 592, 592, 944, 385, 856, -671, -117, 545, 592, 592, 1246, 1116, 843, 688, 435,
        1247, 280, 1131, 660, 1222, 1224, 1225, 1226, -126, -125, -667, -125, 1258, 60, 846, 379,
        -115, 1024, 446, -128, -124, 849, 1290, 433, 860, 851, 851, 242, 123, 455, 123, 857, 379,
        749, 749, 241, 1103, 467, 910, -667, 455, 642, 219, 380, 381, 643, -777, -125, 467, 242,
        1152, 123, 642, 219, 1003, 696, 643, 1106, 860, 868, 380, 447, 952, 850, 758, 857, 350,
        207, 953, -117, 446, 898, 883, 859, 827, 382, 291, 895, 434, -545, 1141, 437, 851, 1213,
        1095, 511, 209, 789, 442, 827, 1109, -117, 448, 1175, 860, -117, 827, 827, 511, 443, 849,
        857, 294, 1287, -122, 1276, -117, 894, -131, 241, 985, 502, 689, 242, 851, 444, -118, 905,
        594, 827, 985, 985, 661, 862, 475, 864, 662, 813, 813, 450, 938, 813, 373, 374, 375, 996,
        1154, 1097, 516, 452, 513, 514, 1097, 815, 1097, -656, 1097, 1260, 813, 291, 350, 517,
        1206, 513, 514, 1207, 951, 957, 945, -109, 235, 540, 592, -95, 964, 483, 487, 964, -119,
        594, 594, 455, 123, -116, -656, 294, 123, 594, 594, 467, 541, 1053, 1096, 642, 219, 843,
        843, 643, 855, 843, 896, -121, 897, 556, -118, -130, 379, 851, 993, 535, 238, 536, 537,
        538, 539, -94, 843, 688, 469, 280, -659, 545, 546, 971, -117, 492, -118, 973, -126, 424,
        -118, 324, 325, 672, 380, 428, 1097, -761, 1097, 379, 953, -118, 873, 1097, 547, 1097, 355,
        356, 490, -659, 498, 1266, 1035, 501, 1035, 633, -119, 633, 743, 1218, 856, -116, 673,
        1097, 744, 633, 1103, 380, 481, 931, 661, 930, 123, 1103, 982, 1103, 123, 851, -119, 905,
        891, 585, -119, -116, 379, 207, -119, -116, 851, 525, -128, 948, 326, -119, -668, 446, 368,
        369, -116, 448, 1046, 1164, 1024, 1166, 506, 970, 1059, 571, 1167, 1030, 953, 1061, 380,
        507, 1095, -678, 906, 813, 575, 835, 813, 1095, -668, -668, 714, 471, 350, 1080, -116, 752,
        578, 511, -125, 835, 591, 472, 473, 813, 813, 813, 1086, 655, 813, 813, 508, 123, 123, 813,
        813, 1208, 1209, 526, -669, 123, -668, 1103, 594, 1103, 123, 92, 1061, 92, 1103, 1047,
        1103, 505, 505, 1045, 659, 688, 813, 511, 699, 227, 227, 843, 851, 702, 843, 704, -669,
        -669, 1103, 709, 733, 851, 513, 514, 851, 1041, 371, 372, 373, 374, 375, 843, 843, 843,
        -109, 710, 843, 843, -761, 1095, 711, 843, 843, -323, 712, 636, 92, 851, -669, 511, 292,
        997, 721, 998, 999, 1242, 1000, 1245, 123, 750, 516, 227, 513, 514, 843, 1119, -414, 697,
        756, 698, 765, -323, -323, 123, 700, 701, 1087, 1088, 703, 292, -656, 705, 759, 836, 1104,
        291, 1195, 227, 227, 763, 1263, 227, 397, 408, 408, 766, 227, 836, 291, 717, 1001, 1155,
        738, -323, 513, 514, 379, 768, -656, -656, 1117, 1173, 1231, 773, 957, -303, 1120, 752,
        775, 790, 1107, 791, 379, 794, 410, 752, 795, -762, 1061, 385, 796, 1122, 1136, 1139, 380,
        656, 854, 1289, -761, 1291, -656, 1134, 1137, -766, 863, 870, 1292, 1144, -761, 873, 380,
        667, 993, 1143, 908, 922, 924, 835, 835, 927, 929, 835, 813, 946, 1301, 753, 657, 813, 813,
        -659, 932, 960, 851, 851, 851, -332, 961, 958, 835, 123, 995, 291, 668, 853, -304, -766,
        123, 123, 1005, 379, 1006, 1150, 1007, 1017, 1091, 379, 953, -659, -659, 1023, 1057, 792,
        123, -332, -332, 1070, 92, 410, 280, 41, 42, 43, 44, -766, -766, 1072, 762, 380, 798, 1075,
        843, 1077, 1084, 380, 1229, 843, 843, -762, 227, -659, 227, 227, 1105, 123, 227, -332, 227,
        -762, 1035, 901, 92, -306, 92, -766, 379, -766, 385, 123, 455, 799, 1259, 813, 1118, -761,
        1115, 1230, 467, 92, 778, 92, 642, 219, 801, 1003, 643, 1157, 350, 752, 92, 1189, 1191,
        911, 380, 1239, 1212, 1158, 1035, 385, 123, 292, 1162, 350, 1219, 363, 364, 836, 836, 952,
        535, 836, 536, 537, 538, 539, 1163, 1179, 1181, 1232, 363, 364, 1186, 851, 1211, 1188, 668,
        837, 836, 1190, -307, 843, 1035, 92, 227, 227, 227, 227, 92, 227, 227, 837, 367, 1193, 92,
        1252, 1253, 1194, 92, 1198, 1250, 1228, 371, 372, 373, 374, 375, 1233, 227, 835, 92, 292,
        835, 600, 1262, 1199, 1223, 371, 372, 373, 374, 375, 81, 1238, 81, 1261, 991, 1270, 1272,
        835, 835, 835, 928, 1254, 835, 835, 81, 81, 1277, 835, 835, 915, 916, 1279, 917, 1284,
        1282, 227, 1286, 92, -761, 46, 47, 92, 227, 92, 535, 1297, 536, 537, 538, 539, 835, 1214,
        477, 536, 537, 538, 539, 227, -762, 716, 1052, 81, 718, 395, 1271, 1273, 412, 378, 893,
        955, 1278, 1283, 1280, 1281, 1091, 838, 81, 925, 1068, 1180, 967, 1091, 1092, 1091, 1044,
        1285, 600, 600, 1054, 838, 1294, 839, 965, 743, 788, 1049, 1124, 1127, 681, 683, 1128, 227,
        81, 81, 1176, 839, 81, 1121, 739, 432, 937, 81, 1269, 385, 385, 681, 683, 1296, 1298, 1299,
        1300, 425, 1240, 935, 1236, 836, 1196, 0, 836, 1302, 319, 320, 321, 322, 323, 0, 0, 0, 0,
        0, 0, 0, 92, 0, 0, 836, 836, 836, 715, 0, 836, 836, 0, 0, 0, 836, 836, 0, 0, 292, 0, 227,
        0, 1091, 1051, 1091, 0, 837, 837, 0, 1091, 837, 1091, 0, 0, 0, 0, 1056, 836, 1058, 0, 0, 0,
        1108, 0, 0, 0, 0, 837, 0, 1091, 0, 1110, 0, 0, 1114, 0, 0, 1066, 0, 0, 0, 0, 0, 0, 0, 835,
        0, 0, 0, 0, 835, 835, 0, 0, 0, 0, 0, 1132, 0, 0, 81, 0, 0, 227, 0, 0, 840, 227, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 840, 292, 81, 0, 81, 81, 0, 0, 81, 0, 81, 0, 0, 0, 81, 0, 81, 0, 0,
        0, 0, 0, 535, 0, 536, 537, 538, 539, 540, 0, 0, 81, 0, 81, 0, 0, 838, 838, 0, 0, 838, 0,
        81, 0, 0, 1133, 0, 541, 0, 0, 0, 0, 839, 839, 835, 0, 839, 838, 0, 92, 0, 92, 0, 0, 0, 0,
        0, 0, 0, 227, 0, 543, 0, 839, 0, 0, 0, 544, 545, 546, 227, 841, 92, 227, 0, 81, 81, 81, 81,
        81, 81, 81, 81, 836, 0, 841, 81, 0, 836, 836, 81, 547, 1203, 1204, 1205, 0, 837, 0, 0, 837,
        81, 0, 81, 548, 0, 81, 0, 0, 0, 227, 0, 0, 0, 0, 0, 0, 837, 837, 837, 0, 0, 837, 837, 292,
        0, 0, 837, 837, 0, 0, 0, 1192, 0, 0, 0, 0, 0, 0, 0, 81, 0, 81, 1197, 0, 0, 81, 81, 81, 0,
        837, 0, 0, 0, 0, 0, 0, 1200, 1201, 1202, 0, 0, 81, 535, 0, 536, 537, 538, 539, 540, 0, 0,
        0, 836, 0, 0, 0, 0, 0, 840, 840, 0, 0, 840, 0, 0, 0, 0, 541, 0, 0, 81, 81, 0, 92, 0, 0,
        292, 92, 600, 840, 0, 227, 0, 0, 0, 81, 838, 0, 0, 838, 0, 543, 0, 0, 0, 0, 0, 0, 545, 546,
        0, 1288, 839, 0, 0, 839, 838, 838, 838, 0, 0, 838, 838, 0, 0, 0, 838, 838, 0, 0, 0, 547,
        839, 839, 839, 0, 81, 839, 839, 600, 600, 0, 839, 839, 0, 0, 0, 600, 600, 838, 0, 1019,
        1021, 0, 0, 81, 0, 0, 0, 1026, 1028, 350, 0, 841, 841, 839, 0, 841, 0, 0, 0, 0, 0, 92, 0,
        0, 227, 92, 363, 364, 0, 0, 0, 0, 841, 535, 0, 536, 537, 538, 539, 540, 0, 0, 0, 837, 0, 0,
        0, 0, 837, 837, 0, 1019, 1021, 0, 1026, 1028, 0, 0, 541, 0, 0, 0, 366, 367, 0, 0, 81, 370,
        0, 0, 81, 0, 542, 371, 372, 373, 374, 375, 0, 0, 0, 0, 543, 0, 0, 227, 0, 0, 544, 545, 546,
        0, 0, 0, 92, 92, 840, 0, 0, 840, 0, 0, 92, 0, 0, 0, 0, 92, 0, 0, 0, 0, 547, 0, 0, 0, 840,
        840, 840, 0, 0, 840, 840, 0, 548, 0, 840, 840, 0, 0, 0, 535, 837, 536, 537, 538, 539, 540,
        0, 0, 0, 227, 81, 0, 81, 0, 0, 0, 0, 840, 0, 0, 81, 838, 0, 0, 541, 0, 838, 838, 0, 0, 0,
        81, 600, 81, 81, 0, 0, 839, 542, 92, 227, 0, 839, 839, 1142, 0, 0, 0, 543, 0, 103, 0, 103,
        0, 92, 545, 546, 0, 0, 841, 0, 0, 841, 0, 103, 103, 0, 0, 0, 0, 81, 0, 0, 0, 0, 1142, 0, 0,
        547, 841, 841, 841, 0, 0, 841, 841, 0, 0, 0, 841, 841, 0, 1171, 0, 0, 0, 0, 0, 0, 0, 0,
        103, 0, 0, 0, 1185, 0, 0, 0, 0, 838, 0, 841, 0, 0, 535, 103, 536, 537, 538, 539, 540, 0, 0,
        0, 0, 839, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 541, 0, 103, 103, 0, 0, 103, 0, 0, 0, 0,
        103, 0, 0, 81, 0, 0, 0, 81, 81, 92, 0, 81, 0, 543, 0, 0, 92, 92, 0, 544, 545, 546, 840, 0,
        0, 0, 842, 840, 840, 0, 0, 0, 92, 0, 0, 0, 0, 1234, 0, 0, 842, 0, 0, 547, 0, 535, 0, 536,
        537, 538, 539, 540, 242, 0, 0, 548, 0, 0, 0, 81, 81, 0, 0, 92, 0, 227, 227, 81, 81, 0, 541,
        0, 0, 0, 0, 0, 0, 92, 0, 0, 0, 0, 0, 0, 542, 0, 0, 227, 0, 0, 0, 0, 0, 81, 543, 0, 81, 81,
        0, 0, 544, 545, 546, 0, 0, 0, 0, 0, 92, 0, 103, 840, 0, 0, 0, 0, 0, 841, 0, 0, 0, 0, 841,
        841, 547, 0, 0, 0, 0, 728, 0, 0, 103, 0, 103, 103, 548, 0, 103, 0, 103, 0, 0, 0, 103, 0,
        103, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 81, 0, 0, 0, 103, 0, 103, 0, 0, 81, 81, 0, 0, 0, 0, 103,
        0, 81, 0, 0, 0, 0, 81, 0, 0, 23, 24, 25, 26, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 32, 33,
        34, 0, 0, 0, 0, 0, 841, 0, 41, 42, 43, 44, 45, 81, 0, 103, 103, 103, 103, 103, 103, 103,
        103, 0, 0, 0, 103, 0, 842, 842, 103, 0, 842, 0, 0, 0, 81, 0, 0, 0, 103, 0, 103, 81, 81,
        103, 0, 0, 0, 842, 0, 0, 0, 0, 77, 0, 77, 0, 81, 58, 59, 60, 61, 62, 63, 64, 65, 66, 77,
        77, 0, 0, 0, 0, 0, 0, 0, 0, 0, 103, 0, 103, 0, 0, 0, 103, 103, 103, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 287, 103, 0, 0, 0, 77, 0, 0, 0, 288, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 103, 103, 0, 0, 0, 0, 0, 0, 288, 0, 349, 0, 0, 0, 0, 103, 0, 0, 0, 0, 0,
        288, 288, 288, 0, 77, 0, 0, 0, 0, 0, 0, 0, 0, 81, 0, 0, 0, 0, 0, 0, 81, 81, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 103, 81, 0, 0, 0, 0, 350, 351, 352, 353, 354, 355, 356, 357, 358,
        359, 360, 361, 362, 103, 0, 0, 842, 363, 364, 842, 0, 0, 0, 365, 0, 0, 81, 0, 81, 81, 0, 0,
        0, 0, 0, 0, 842, 842, 842, 0, 81, 842, 842, 0, 0, 0, 842, 842, 0, 0, 81, 0, 0, 366, 367,
        368, 369, 0, 370, 0, 0, 0, 0, 0, 371, 372, 373, 374, 375, 842, 0, 81, 376, 77, 0, 0, 103,
        0, 0, 0, 103, 0, 0, 350, 351, 352, 353, 354, 355, 356, 357, 0, 359, 360, 0, 77, 0, 77, 77,
        0, 363, 364, 0, 0, 0, 0, 0, 77, 0, 77, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 77, 0, 77,
        0, 0, 0, 0, 0, 0, 0, 0, 77, 366, 367, 368, 369, 0, 370, 0, 0, 0, 0, 288, 371, 372, 373,
        374, 375, 103, 0, 103, 0, 0, 0, 0, 0, 0, 0, 103, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 103, 0, 103,
        103, 0, 77, 0, 0, 0, 0, 77, 0, 0, 0, 0, 0, 77, 0, 0, 0, 77, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 77, 288, 0, 77, 0, 0, 0, 103, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 842, 0, 0, 0, 0, 842,
        842, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 77, -789, 77, 0, 0, 0, 77, 0, 77, -789, -789, -789, 0,
        0, -789, -789, -789, 0, -789, 0, 0, 0, 0, 0, 0, 0, -789, -789, -789, 0, 0, 0, 0, 0, 0, 0,
        0, 0, -789, -789, 0, -789, -789, -789, -789, -789, 0, 0, 0, 0, 0, 77, 77, 0, 103, 0, 0, 0,
        103, 103, 0, 0, 103, 0, 0, 0, 77, 0, 0, -789, 0, 0, 842, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -789, -789, 0, 78, 0, 78, 0, -789, 0, 0, 77, 0, 0,
        103, 103, 0, 0, 78, 78, 0, 0, 103, 103, 0, -789, 0, 0, 288, 0, 77, -789, -789, 0, 0, 0, 0,
        0, 0, 0, 0, 238, -789, -789, 0, -789, 0, 0, 103, 0, 0, 103, 103, 0, 0, 78, 0, 0, 0, 289, 0,
        0, 0, 0, 0, 0, 0, 0, 23, 24, 25, 26, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 32, 33, 34, 801,
        289, 0, 0, 802, 0, 0, 41, 42, 43, 44, 45, 0, 0, 289, 289, 289, 0, 78, 0, 0, 0, 0, 0, 288,
        103, 0, 0, 0, 0, 0, 0, 0, 0, 103, 103, 0, 0, 804, 805, 0, 0, 103, 0, 0, 0, 806, 103, 0,
        807, 0, 0, 808, 809, 0, 810, 0, 0, 58, 59, 60, 61, 62, 63, 64, 65, 66, 0, 0, 350, -790,
        -790, -790, -790, 355, 356, 0, 0, -790, -790, 0, 103, 77, 812, 77, 0, 363, 364, 242, 0, 0,
        0, 77, 0, 0, 0, 0, 0, 0, 287, 0, 0, 0, 77, 103, 77, 0, 0, 0, 0, 0, 103, 103, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 366, 367, 368, 369, 103, 370, 78, 0, 0, 0, 0, 371, 372, 373, 374, 375, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 78, 0, 78, 78, 0, 0, 288, 0, 0, 0, 0, 0, 78, 0, 78, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 78, 0, 78, 0, 0, 0, 0, 0, 0, 0, 0, 78, 0, 0, 0, 23, 24, 25,
        26, 0, 0, 0, 289, 0, 0, 0, 0, 0, 0, 0, 0, 32, 33, 34, 801, 0, 0, 0, 802, 0, 0, 41, 42, 43,
        44, 45, 0, 77, 0, 0, 288, 77, 77, 103, 78, 77, 0, 0, 0, 78, 103, 103, 0, 0, 0, 78, 0, 0, 0,
        78, 0, 0, 804, 805, 0, 0, 103, 0, 0, 0, 806, 78, 289, 807, 78, 0, 808, 809, 0, 810, 0, 0,
        58, 59, 60, 61, 62, 63, 64, 65, 66, 0, 0, 77, 77, 0, 0, 103, 0, 103, 103, 77, 77, 0, 0, 0,
        0, 812, 78, 0, 78, 103, 0, 0, 78, 0, 78, 0, 0, 0, 0, 103, 0, 287, 0, 0, 0, 77, 0, 0, 0, 77,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 103, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 78, 78,
        0, 0, 0, 0, 0, 0, 0, 0, 126, 0, 126, 0, 0, 78, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 77, 77, 0, 0, 0, 0, 0, 797, 77, 0, 0, 0, 0, 77, 0, 78, 0, 0,
        0, 0, 126, 0, 0, 0, 295, 0, 0, 0, 0, 0, 0, 0, 289, 0, 78, 0, 0, 0, 0, 0, 350, 351, 352,
        353, 354, 355, 356, 357, 358, 359, 360, 361, 362, 295, 0, 0, 0, 363, 364, 0, 0, 0, 122, 0,
        122, 0, 401, 411, 411, 0, 77, 0, 0, 0, 0, 0, 0, 77, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -273, 0,
        0, 0, 77, 366, 367, 368, 369, 0, 370, 0, 0, 0, 0, 0, 371, 372, 373, 374, 375, 0, 0, 0, 376,
        122, 0, 289, 0, 293, 0, 0, 0, 0, 0, 350, 351, 352, 353, 354, 355, 356, 288, 0, 359, 360, 0,
        0, 0, 0, 0, 0, 363, 364, 0, 288, 0, 0, 293, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 399, 409,
        409, 409, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 78, 0, 78, 366, 367, 368, 369, 126, 370, 0, 78, 0,
        0, 0, 371, 372, 373, 374, 375, 0, 0, 78, 0, 78, 0, 77, 0, 0, 0, 0, 0, 0, 77, 77, 0, 0, 0,
        0, 0, 0, 0, 126, 0, 126, 0, 0, 0, 0, 77, 0, 0, 0, 0, 288, 0, 0, 0, 0, 126, 0, 126, 0, 0, 0,
        0, 0, 0, 0, 0, 126, 0, 0, 0, 0, 289, 0, 0, 0, 0, 77, 295, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 77, 0, 0, 0, 0, 0, 0, 122, 0, 0, 77, 0, 0, 0, 0, 0, 0, 0, 0, 126, 0, 0, 0, 0, 126, 0, 0,
        0, 0, 0, 126, 77, 0, 0, 126, 0, 0, 0, 0, 0, 0, 122, 0, 122, 0, 0, 126, 295, 0, 601, 0, 78,
        0, 0, 289, 78, 78, 0, 122, 78, 122, 0, 0, 0, 0, 0, 0, 0, 0, 122, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 293, 0, 0, 0, 0, 126, 0, 0, 0, 126, 0, 126, 0, 350, 351, 352, 353, 354, 355, 356, 357,
        358, 359, 360, 361, 362, 0, 78, 78, 0, 363, 364, 122, 0, 0, 78, 78, 122, 0, 0, 0, 0, 0,
        122, 0, 0, 0, 122, 0, 0, 0, 0, 0, 0, 601, 601, 0, 0, 0, 122, 293, 78, 88, 0, 88, 78, 366,
        367, 368, 369, 0, 370, 0, 0, 0, 0, 242, 371, 372, 373, 374, 375, 0, 0, 0, 376, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 122, 0, 0, 0, 122, 125, 122, 125, 0, 0, 0, 0, 126, 0, 0, 88, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 295, 0, 0, 0, 0, 0, 0, 78, 78, 0, 0, 0, 0, 0, 0, 78, 0, 0,
        0, 0, 78, 0, 0, 0, 0, 0, 0, 125, -766, 0, 0, 0, 396, 0, 0, 0, -766, -766, -766, 0, 0, -766,
        -766, -766, 0, -766, 0, 0, 0, 0, 0, 0, 0, -766, -766, -766, -766, -766, 0, 0, 0, 0, 0, 0,
        0, -766, -766, 0, -766, -766, -766, -766, -766, 0, 0, 0, 122, 78, 0, 0, 0, 0, 0, 295, 78,
        0, 0, 0, 0, 0, 0, 0, 0, 293, 0, 0, -766, 0, 0, 78, 0, 0, 0, 0, 0, -766, -766, -766, -766,
        -766, -766, -766, -766, -766, -766, -766, -766, -766, 0, 0, 0, 0, -766, -766, -766, -766,
        0, 899, -766, 0, 0, -766, 0, 0, -766, 0, 0, 289, 0, 0, 0, 126, 0, 126, 0, 0, 88, 0, -766,
        0, 289, -766, 0, -766, -766, -766, -766, -127, -766, -766, -766, -766, 0, -766, 126, -766,
        -766, 0, -766, -766, -766, -766, -766, -766, 0, 0, 293, -766, -766, 0, 88, 0, 88, 0, 0, 0,
        0, 125, 0, 0, 0, 0, 0, 0, 0, 0, 0, 88, 0, 88, 0, 0, 0, 0, 0, 78, 0, 0, 88, 0, 0, 0, 78, 78,
        0, 295, 0, 0, 0, 0, 0, 125, 0, 125, 0, 0, 919, 0, 78, 0, 0, 0, 0, 289, 122, 0, 122, 0, 125,
        0, 125, 0, 0, 0, 0, 0, 0, 0, 0, 125, 0, 88, 0, 0, 0, 0, 88, 122, 0, 78, 0, 0, 88, 0, 0, 0,
        88, 0, 0, 0, 0, 0, 0, 78, 0, 0, 0, 0, 88, 0, 0, 595, 0, 78, 0, 126, 0, 0, 295, 126, 601, 0,
        125, 0, 0, 0, 0, 125, 0, 0, 0, 0, 0, 125, 78, 0, 0, 125, 293, 0, 0, 0, 0, 0, 0, 0, 0, 88,
        0, 125, 0, 88, 125, 88, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 601, 601, 0, 0,
        0, 0, 0, 0, 601, 601, 0, 0, 0, 0, 0, 0, 0, 125, 0, 0, 0, 125, 0, 125, 0, 595, 595, 0, 0, 0,
        0, 0, 0, 0, 126, 0, 0, 122, 126, 0, 293, 122, 5, 6, 7, 0, 9, 0, 0, 0, 10, 11, 0, 0, 0, 12,
        0, 13, 14, 15, 250, 251, 18, 19, 0, 0, 125, 125, 0, 20, 252, 253, 23, 24, 25, 26, 0, 0,
        210, 0, 0, 88, 0, 0, 0, 284, 0, 0, 32, 33, 34, 35, 36, 37, 38, 39, 40, 0, 41, 42, 43, 44,
        45, 46, 47, 0, 0, 126, 126, 0, 0, 0, 0, 0, 0, 126, 0, 0, 0, 0, 126, 0, 125, 0, 0, 0, 0,
        122, 0, 0, 0, 122, 0, 0, 0, 0, 0, 285, 0, 0, 213, 54, 0, 55, 56, 0, 0, 0, 0, 58, 59, 60,
        61, 62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 286, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 601, 0,
        0, 0, 0, 0, 0, 126, 0, 0, 0, 0, 0, 287, 0, 0, 0, 0, 0, 0, 0, 0, 126, 122, 122, 0, 0, 0, 0,
        0, 0, 122, 0, 0, 0, 0, 122, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 1174, 0, 88, 0, 88, 0, 0, 0, 0, 0, 0, 0, 0, 411, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 88,
        0, 0, 0, 0, 23, 24, 25, 26, 0, 0, 0, 0, 0, 0, 122, 0, 0, 125, 0, 125, 32, 33, 34, 801, 0,
        0, 0, 802, 0, 122, 41, 42, 43, 44, 45, 0, 0, 0, 0, 0, 125, 0, 126, 0, 0, 0, 0, 0, 0, 126,
        126, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 804, 805, 0, 0, 126, 0, 1172, 0, 806, 411, 0, 807, 0, 0,
        808, 809, 0, 0, 0, 409, 58, 59, 60, 61, 62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 126, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 812, 0, 0, 0, 126, 0, 0, 0, 0, 0, 0, 0, 0, 0, 88, 0, 287, 0, 88, 595, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 122, 0, 0, 0, 0, 0, 126, 122, 122, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 122, 0, 0, 125, 0, 409, 0, 125, 125, 0, 0, 0, 0, 0, 0, 0, 0, 0, 595, 595, 0, 0, 0,
        0, 0, 0, 595, 595, 0, 0, 0, 122, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 122, 0, 0, 0, 0, 0,
        0, 88, 0, 0, 0, 88, 0, 0, 125, 125, 0, 0, 0, 0, 0, 0, 125, 125, 222, 222, 0, 0, 0, 0, 0,
        122, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 125, 0, 0, 0, 125, 0, 0, 0, 257, 260,
        261, 262, 0, 0, 0, 222, 222, 797, 0, 0, 0, 0, 0, 0, 0, 0, 0, 310, 312, 0, 0, 0, 88, 88, 0,
        0, 0, 0, 0, 0, 88, 0, 0, 0, 0, 88, 0, 0, 0, 0, 350, 351, 352, 353, 354, 355, 356, 357, 358,
        359, 360, 361, 362, 222, 0, 0, 0, 363, 364, 0, 0, 0, 0, 125, 125, 0, 0, 0, 0, 0, 0, 125, 0,
        0, 0, 0, 125, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 595, 366, 367, 368, 369, 0, 370,
        88, 0, 0, 0, 0, 371, 372, 373, 374, 375, 0, 0, 0, 376, 0, 88, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 125, 0, 0, 0, 0, 0, 0, 125, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1170,
        0, 0, 125, 0, 0, 0, 0, 0, 222, 0, 0, 222, 222, 222, 0, 312, 0, 0, 0, 0, 23, 24, 25, 26, 0,
        0, 0, 0, 0, 0, 0, 0, 222, 0, 222, 222, 32, 33, 34, 801, 0, 0, 0, 802, 0, 803, 41, 42, 43,
        44, 45, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 541, 0, 0, 88, 0, 0, 0, 0, 0, 0, 88, 88, 0,
        804, 805, 0, 0, 0, 0, 0, 0, 806, 0, 0, 807, 0, 88, 808, 809, 0, 810, 545, 0, 58, 59, 811,
        61, 62, 63, 64, 65, 66, 0, 0, 125, 0, 0, 0, 0, 0, 0, 125, 125, 0, 0, 0, 0, 88, 812, 0, 0,
        0, 0, 0, 0, 0, 0, 125, 0, 0, 0, 88, 0, 0, 287, 0, 222, 0, 0, 0, 0, 596, 0, 603, 604, 605,
        606, 607, 0, 0, 608, 609, 610, 611, 612, 613, 614, 615, 125, 617, 618, 0, 88, 619, 620,
        621, 622, 623, 624, 625, 626, 627, 125, 947, 0, 222, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 125, 0, 0, 350, 351, 352, 353, 354, 355, 356,
        357, 358, 359, 360, 361, 362, 0, 0, 0, 0, 363, 364, 0, 680, 680, 0, 0, 0, 0, 0, 0, 0, 680,
        222, 222, 0, 0, 0, 222, 0, 680, 680, 222, 0, 0, 0, 0, 0, 0, 0, 262, 0, 0, 0, 0, 0, 366,
        367, 368, 369, 0, 370, 0, 0, 0, 0, 708, 371, 372, 373, 374, 375, 0, 680, 0, 376, 0, 0, 0,
        0, 0, 0, 0, 222, 0, 0, 222, 0, 0, 0, 0, 0, 0, 0, 0, 0, -656, 0, 222, 0, 0, 0, 0, 0, -656,
        -656, -656, 0, 0, -656, -656, -656, 0, -656, 0, 742, 0, 0, 0, 0, 0, -656, 0, -656, -656,
        -656, 0, 0, 0, 0, 0, 0, 0, -656, -656, 0, -656, -656, -656, -656, -656, 0, 0, 0, 0, 0, 0,
        0, 0, 222, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 772, 0, 0, -656, 781, 0, 0, 0, 0, 0, 0, 222,
        -656, -656, -656, -656, -656, -656, -656, -656, -656, -656, -656, -656, -656, 0, 0, 0, 0,
        -656, -656, -656, -656, 0, -656, -656, 0, 0, -656, 0, 0, -656, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, -656, 0, 0, -656, 0, -656, 0, -656, -656, -656, -656, -656, -656, -656, 0,
        -656, 0, -656, -656, 0, -656, -656, -656, -656, -656, -656, 0, 0, 0, -656, -656, 222, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 222, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -766, 0, 222, 0,
        222, 0, 0, 0, -766, -766, -766, 0, 0, 0, -766, -766, 0, -766, 0, 222, 0, 222, 0, 0, 0,
        -766, -766, 0, 772, 781, 0, 0, 0, 0, 0, 0, 0, -766, -766, 0, -766, -766, -766, -766, -766,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -766, 0, 0, 222, 0, 0,
        0, 0, 0, -766, -766, -766, -766, -766, -766, -766, -766, -766, -766, -766, -766, -766, 0,
        0, 0, 222, -766, -766, -766, -766, 0, 847, -766, 0, 0, -766, 0, 0, 0, 222, 0, 0, 0, 0, 0,
        680, 974, 0, 222, 0, 0, 0, -766, 0, 0, 0, 0, -118, -766, -766, -766, -127, -766, -766,
        -766, -766, 0, -766, 0, 0, -766, 0, -766, -766, -766, -766, -766, -766, 0, 0, 0, -766, 0,
        0, 628, 629, 0, 0, 630, 0, 0, 0, 0, 0, 0, 0, 680, 680, 0, 0, 0, 0, 0, 222, 680, 680, 0,
        174, 175, 176, 177, 178, 179, 180, 181, 182, 0, 0, 183, 184, 0, 0, 0, 222, 185, 186, 187,
        188, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 189, 190, 0, 0, 0, 0, 0, 0, 0, 680, 680, 0, 680, 680,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 191, 192, 193, 194, 195, 196, 238, 0, 0, 0, 0, 197, 198, 199,
        200, 201, 202, 203, 0, -789, 4, 0, 5, 6, 7, 8, 9, 0, 0, 0, 10, 11, 1081, 1082, 1083, 12, 0,
        13, 14, 15, 16, 17, 18, 19, 0, 1089, 1090, 0, 0, 20, 21, 22, 23, 24, 25, 26, 222, 0, 27, 0,
        0, 0, 0, 0, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 0, 41, 42, 43, 44, 45, 46,
        47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 48, 49, 0, 0, 0, 0, 0, 0, 0, 0, 1140, 0, 0, 0, 0, 50, 51,
        680, 0, 0, 0, 0, 0, 52, 0, 0, 53, 54, 0, 55, 56, 0, 57, 222, 0, 58, 59, 60, 61, 62, 63, 64,
        65, 66, 0, 0, 0, 0, 680, 0, 222, 0, 1081, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -789, 0, -789, 0,
        0, 0, 0, 0, 67, 68, 0, 0, 664, 69, -676, -676, -676, -676, -676, -676, -676, -676, -676,
        -676, 0, 0, -676, -676, 0, -676, -676, -676, -676, -676, -676, -676, 0, 0, 0, 0, 0, -676,
        -676, -676, -676, -676, -676, -676, 0, 0, -676, 0, 0, 0, 0, 0, -676, -676, -676, -676,
        -676, -676, -676, -676, -676, -676, -676, -676, -676, 0, -676, -676, -676, -676, -676,
        -676, -676, 0, 0, 0, 0, 222, 0, 0, 0, 0, -676, -676, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1227, 0,
        0, -676, -676, 0, 0, 0, 0, 0, 0, -676, 0, 0, -676, -676, 0, -676, -676, 0, -676, 0, 0,
        -676, -676, -676, -676, -676, -676, -676, -676, -676, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 222, 0,
        0, 0, 665, 0, 0, 0, 0, -676, 0, -676, 0, 0, 0, 0, 0, -676, -676, 0, 222, 264, -676, 5, 6,
        7, 8, 9, -789, -789, -789, 10, 11, 0, 0, -789, 12, 0, 13, 14, 15, 16, 17, 18, 19, 0, 0, 0,
        0, 0, 20, 21, 22, 23, 24, 25, 26, 0, 0, 27, 0, 0, 0, 0, 0, 28, 29, 265, 31, 32, 33, 34, 35,
        36, 37, 38, 39, 40, 0, 41, 42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 48, 49, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 50, 51, 0, 0, 0, 0, 0, 0, 52, 0, 0, 53, 54, 0, 55, 56, 0,
        57, 0, 0, 58, 59, 60, 61, 62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, -789, 264, -789, 5, 6, 7, 8, 9, 67, 68, -789, 10, 11, 69, -789, -789, 12, 0,
        13, 14, 15, 16, 17, 18, 19, 0, 0, 0, 0, 0, 20, 21, 22, 23, 24, 25, 26, 0, 0, 27, 0, 0, 0,
        0, 0, 28, 29, 265, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 0, 41, 42, 43, 44, 45, 46, 47,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 48, 49, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 50, 51, 0, 0, 0,
        0, 0, 0, 52, 0, 0, 53, 54, 0, 55, 56, 0, 57, 0, 0, 58, 59, 60, 61, 62, 63, 64, 65, 66, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -789, 264, -789, 5, 6, 7, 8, 9, 67,
        68, -789, 10, 11, 69, 0, -789, 12, -789, 13, 14, 15, 16, 17, 18, 19, 0, 0, 0, 0, 0, 20, 21,
        22, 23, 24, 25, 26, 0, 0, 27, 0, 0, 0, 0, 0, 28, 29, 265, 31, 32, 33, 34, 35, 36, 37, 38,
        39, 40, 0, 41, 42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 48, 49, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 50, 51, 0, 0, 0, 0, 0, 0, 52, 0, 0, 53, 54, 0, 55, 56, 0, 57, 0, 0,
        58, 59, 60, 61, 62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, -789, 264, -789, 5, 6, 7, 8, 9, 67, 68, -789, 10, 11, 69, 0, -789, 12, 0, 13, 14, 15,
        16, 17, 18, 19, -789, 0, 0, 0, 0, 20, 21, 22, 23, 24, 25, 26, 0, 0, 27, 0, 0, 0, 0, 0, 28,
        29, 265, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 0, 41, 42, 43, 44, 45, 46, 47, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 48, 49, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 50, 51, 0, 0, 0, 0, 0, 0, 52,
        0, 0, 53, 54, 0, 55, 56, 0, 57, 0, 0, 58, 59, 60, 61, 62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -789, 264, -789, 5, 6, 7, 8, 9, 67, 68, -789, 10,
        11, 69, 0, -789, 12, 0, 13, 14, 15, 16, 17, 18, 19, 0, 0, 0, 0, 0, 20, 21, 22, 23, 24, 25,
        26, 0, 0, 27, 0, 0, 0, 0, 0, 28, 29, 265, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 0, 41,
        42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 48, 49, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 50, 51, 0, 0, 0, 0, 0, 0, 52, 0, 0, 53, 54, 0, 55, 56, 0, 57, 0, 0, 58, 59, 60, 61,
        62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -789, 0, -789,
        0, 0, 0, 0, 0, 67, 68, 0, 0, 264, 69, 5, 6, 7, 8, 9, 0, -789, -789, 10, 11, 0, 0, 0, 12, 0,
        13, 14, 15, 16, 17, 18, 19, 0, 0, 0, 0, 0, 20, 21, 22, 23, 24, 25, 26, 0, 0, 27, 0, 0, 0,
        0, 0, 28, 29, 265, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 0, 41, 42, 43, 44, 45, 46, 47,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 48, 49, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 50, 51, 0, 0, 0,
        0, 0, 0, 52, 0, 0, 53, 54, 0, 55, 56, 0, 57, 0, 0, 58, 59, 60, 61, 62, 63, 64, 65, 66, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -789, 264, -789, 5, 6, 7, 8, 9, 67,
        68, 0, 10, 11, 69, 0, 0, 12, 0, 13, 14, 15, 16, 17, 18, 19, 0, 0, 0, 0, 0, 20, 21, 22, 23,
        24, 25, 26, 0, 0, 27, 0, 0, 0, 0, 0, 28, 29, 265, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40,
        0, 41, 42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 48, 49, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 50, 51, 0, 0, 0, 0, 0, 0, 52, 0, 0, 266, 54, -789, 55, 56, 0, 57, 0, 0, 58,
        59, 60, 61, 62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        -789, 264, -789, 5, 6, 7, 8, 9, 67, 68, 0, 10, 11, 69, 0, 0, 12, 0, 13, 14, 15, 16, 17, 18,
        19, 0, 0, 0, 0, 0, 20, 21, 22, 23, 24, 25, 26, 0, 0, 27, 0, 0, 0, 0, 0, 28, 29, 265, 31,
        32, 33, 34, 35, 36, 37, 38, 39, 40, 0, 41, 42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 48, 49, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 50, 51, 0, 0, 0, 0, 0, 0, 52, 0, 0, 53,
        54, -789, 55, 56, 0, 57, 0, 0, 58, 59, 60, 61, 62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -789, 4, -789, 5, 6, 7, 8, 9, 67, 68, 0, 10, 11, 69, 0, 0,
        12, 0, 13, 14, 15, 16, 17, 18, 19, 0, 0, 0, 0, 0, 20, 21, 22, 23, 24, 25, 26, 0, 0, 27, 0,
        0, 0, 0, 0, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 0, 41, 42, 43, 44, 45, 46,
        47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 48, 49, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 50, 51, 0, 0,
        0, 0, 0, 0, 52, 0, 0, 53, 54, 0, 55, 56, 0, 57, 0, 0, 58, 59, 60, 61, 62, 63, 64, 65, 66,
        0, 0, 0, 0, 0, 0, 0, 0, -789, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -789, 264, -789, 5, 6, 7, 8, 9,
        67, 68, 0, 10, 11, 69, 0, 0, 12, 0, 13, 14, 15, 16, 17, 18, 19, 0, 0, 0, 0, 0, 20, 21, 22,
        23, 24, 25, 26, 0, 0, 27, 0, 0, 0, 0, 0, 28, 29, 265, 31, 32, 33, 34, 35, 36, 37, 38, 39,
        40, 0, 41, 42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 48, 49, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 50, 51, 0, 0, 0, 0, 0, 0, 52, 0, 0, 53, 54, 0, 55, 56, 0, 57, 0, 0, 58,
        59, 60, 61, 62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 0, 0, -789, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        -789, 264, -789, 5, 6, 7, 8, 9, 67, 68, -789, 10, 11, 69, 0, 0, 12, 0, 13, 14, 15, 16, 17,
        18, 19, 0, 0, 0, 0, 0, 20, 21, 22, 23, 24, 25, 26, 0, 0, 27, 0, 0, 0, 0, 0, 28, 29, 265,
        31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 0, 41, 42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 48, 49, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 50, 51, 0, 0, 0, 0, 0, 0, 52, 0, 0,
        53, 54, 0, 55, 56, 0, 57, 0, 0, 58, 59, 60, 61, 62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -789, 264, -789, 5, 6, 7, 8, 9, 67, 68, 0, 10, 11, 69, 0,
        0, 12, 0, 13, 14, 15, 16, 17, 18, 19, 0, 0, 0, 0, 0, 20, 21, 22, 23, 24, 25, 26, 0, 0, 27,
        0, 0, 0, 0, 0, 28, 29, 265, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 0, 41, 42, 43, 44, 45,
        46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 48, 49, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 50, 51,
        0, 0, 0, 0, 0, 0, 52, 0, 0, 53, 54, 0, 55, 56, 0, 57, 0, 0, 58, 59, 60, 61, 62, 63, 64, 65,
        66, 0, -789, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -659, 0, 0, -789, 0, -789, 0, 0,
        -659, -659, -659, 67, 68, -659, -659, -659, 69, -659, 0, 0, 0, 0, 0, 0, 0, -659, 0, -659,
        -659, -659, 0, 0, 0, 0, 0, 0, 0, -659, -659, 0, -659, -659, -659, -659, -659, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -659, 0, 0, 0, 0, 0, 0, 0, 0,
        -659, -659, -659, -659, -659, -659, -659, -659, -659, -659, -659, -659, -659, 0, 0, 0, 0,
        -659, -659, -659, -659, 0, -659, -659, 0, 0, -659, 0, 0, -659, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, -659, 0, 0, -659, 0, -659, 0, -659, -659, -659, -659, -659, -659, -659, 0,
        -659, 0, -659, -659, 0, -659, -659, -659, -659, -659, -659, -767, 0, 0, -659, -659, 0, 0,
        0, -767, -767, -767, 0, 0, -767, -767, -767, 0, -767, 0, 0, 0, 0, 0, 0, 0, -767, -767,
        -767, -767, -767, 0, 0, 0, 0, 0, 0, 0, -767, -767, 0, -767, -767, -767, -767, -767, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -767, 0, 0, 0, 0, 0, 0, 0,
        0, -767, -767, -767, -767, -767, -767, -767, -767, -767, -767, -767, -767, -767, 0, 0, 0,
        0, -767, -767, -767, -767, 0, 0, -767, 0, 0, -767, 0, 0, -767, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, -767, 0, 0, -767, 0, -767, -767, -767, -767, 0, -767, -767, -767, -767, 0,
        -767, 0, -767, -767, 0, -767, -767, -767, -767, -767, -767, -768, 0, 0, -767, -767, 0, 0,
        0, -768, -768, -768, 0, 0, -768, -768, -768, 0, -768, 0, 0, 0, 0, 0, 0, 0, -768, -768,
        -768, -768, -768, 0, 0, 0, 0, 0, 0, 0, -768, -768, 0, -768, -768, -768, -768, -768, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -768, 0, 0, 0, 0, 0, 0, 0,
        0, -768, -768, -768, -768, -768, -768, -768, -768, -768, -768, -768, -768, -768, 0, 0, 0,
        0, -768, -768, -768, -768, 0, 0, -768, 0, 0, -768, 0, 0, -768, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, -768, 0, 0, -768, 0, -768, -768, -768, -768, 0, -768, -768, -768, -768, 0,
        -768, 0, -768, -768, 0, -768, -768, -768, -768, -768, -768, -331, 0, 0, -768, -768, 0, 0,
        0, -331, -331, -331, 0, 0, -331, -331, -331, 0, -331, 0, 0, 0, 0, 0, 0, 0, -331, 0, -331,
        -331, -331, 0, 0, 0, 0, 0, 0, 0, -331, -331, 0, -331, -331, -331, -331, -331, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -331, 0, 0, 0, 0, 0, 0, 0, 0,
        -331, -331, -331, -331, -331, -331, -331, -331, -331, -331, -331, -331, -331, 0, 0, 0, 0,
        -331, -331, -331, -331, 0, 900, -331, 0, 0, -331, 0, 0, -331, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, -331, 0, 0, -331, 0, -331, 0, -331, -331, -129, -331, -331, -331, -331, 0, -331,
        0, -331, -331, 0, -331, -331, -331, -331, -331, -331, -324, 0, 0, -331, -331, 0, 0, 0,
        -324, -324, -324, 0, 0, -324, -324, -324, 0, -324, 0, 0, 0, 0, 0, 0, 0, -324, 0, -324,
        -324, -324, 0, 0, 0, 0, 0, 0, 0, -324, -324, 0, -324, -324, -324, -324, -324, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -324, 0, 0, 0, 0, 0, 0, 0, 0,
        -324, -324, -324, -324, -324, -324, -324, -324, -324, -324, -324, -324, -324, 0, 0, 0, 0,
        -324, -324, -324, -324, 0, 0, -324, 0, 0, -324, 0, 0, -324, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, -324, 0, 0, -324, 0, -324, 0, -324, -324, 0, -324, -324, -324, -324, 0, -324, 0,
        -324, -324, 0, -324, -324, -324, -324, -324, -324, -473, 0, 0, -324, -324, 0, 0, 0, -473,
        -473, -473, 0, 0, -473, -473, -473, 0, -473, 0, 0, 0, 0, 0, 0, 0, -473, -473, -473, -473,
        0, 0, 0, 0, 0, 0, 0, 0, -473, -473, 0, -473, -473, -473, -473, -473, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -473, 0, 0, 0, 0, 0, 0, 0, 0, -473, -473,
        -473, -473, -473, -473, -473, -473, -473, -473, -473, -473, -473, 0, 0, 0, 0, -473, -473,
        -473, -473, 0, 0, -473, 0, 0, -473, 0, 0, -473, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        -473, 0, 0, 0, 0, -473, -473, -473, -473, 0, -473, -473, -473, -473, 0, -473, 238, -473,
        -473, 0, -473, -473, -473, -473, -473, -473, -789, 0, 0, -473, 0, 0, 0, 0, -789, -789,
        -789, 0, 0, -789, -789, -789, 0, -789, 0, 0, 0, 0, 0, 0, 0, -789, -789, -789, -789, 0, 0,
        0, 0, 0, 0, 0, 0, -789, -789, 0, -789, -789, -789, -789, -789, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -789, 0, 0, 0, 0, 0, 0, 0, 0, -789, -789, -789,
        -789, -789, -789, -789, -789, -789, -789, -789, -789, -789, 0, 0, 0, 0, -789, -789, -789,
        -789, 0, 0, -789, 0, 0, -789, 0, 0, -789, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -789, 0,
        0, 0, 0, -789, -789, -789, -789, 0, -789, -789, -789, -789, 0, -789, 238, -789, -789, 0,
        -789, -789, -789, -789, -789, -789, -339, 0, 0, -789, 0, 0, 0, 0, -339, -339, -339, 0, 0,
        -339, -339, -339, 0, -339, 0, 0, 0, 0, 0, 0, 0, -339, 0, -339, -339, 0, 0, 0, 0, 0, 0, 0,
        0, -339, -339, 0, -339, -339, -339, -339, -339, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, -339, 0, 0, 0, 0, 0, 0, 0, 0, -339, -339, -339, -339, -339,
        -339, -339, -339, -339, -339, -339, -339, -339, 0, 0, 0, 0, -339, -339, -339, -339, 0, 0,
        -339, 0, 0, -339, 0, 0, -339, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -339, 0, 0, 0, 0,
        -339, 0, -339, -339, 0, -339, -339, -339, -339, 0, -339, 235, -339, -339, 0, -339, -339,
        -339, -339, -339, -339, -766, 0, 0, -339, 0, 0, 0, 0, -766, -766, -766, 0, 0, 0, -766,
        -766, 0, -766, 0, 0, 0, 0, 0, 0, 0, -766, -766, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -766, -766,
        0, -766, -766, -766, -766, -766, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, -766, 0, 0, 0, 0, 0, 0, 0, 0, -766, -766, -766, -766, -766, -766, -766, -766,
        -766, -766, -766, -766, -766, 0, 0, 0, 0, -766, -766, -766, -766, 0, 847, -766, 0, 0, -766,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -766, 0, 0, 0, 0, -766, -766, -766, -766,
        -127, -766, -766, -766, -766, 0, -766, 0, 0, -766, 0, -766, -766, -766, -766, -766, -766,
        -331, 0, 0, -766, 0, 0, 0, 0, -331, -331, -331, 0, 0, 0, -331, -331, 0, -331, 0, 0, 0, 0,
        0, 0, 0, -331, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -331, -331, 0, -331, -331, -331, -331,
        -331, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -331, 0, 0, 0,
        0, 0, 0, 0, 0, -331, -331, -331, -331, -331, -331, -331, -331, -331, -331, -331, -331,
        -331, 0, 0, 0, 0, -331, -331, -331, -331, 0, 848, -331, 0, 0, -331, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, -331, 0, 0, 0, 0, -120, 0, -331, -331, -129, -331, -331, -331,
        -331, 0, -331, 0, 0, -331, 0, -331, -331, -331, -331, -331, -331, -331, 0, 0, -331, 0, 0,
        0, 0, -331, -331, -331, 0, 0, 0, -331, -331, 0, -331, 0, 0, 0, 0, 0, 0, 0, -331, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, -331, -331, 0, -331, -331, -331, -331, -331, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -331, 0, 0, 0, 0, 0, 0, 0, 0, -331, -331,
        -331, -331, -331, -331, -331, -331, -331, -331, -331, -331, -331, 0, 0, 0, 0, -331, -331,
        -331, -331, 0, 848, -331, 0, 0, -331, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -331,
        0, 0, 0, 0, -331, 0, -331, -331, -129, -331, -331, -331, -331, 0, -331, 0, 0, -331, 0,
        -331, -331, -331, -331, -331, -331, 0, 0, 0, -331, 5, 6, 7, 8, 9, 0, 0, 0, 10, 11, 0, 0, 0,
        12, 0, 13, 14, 15, 16, 17, 18, 19, 0, 0, 0, 0, 0, 20, 21, 22, 23, 24, 25, 26, 0, 0, 27, 0,
        0, 0, 0, 0, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 0, 41, 42, 43, 44, 45, 46,
        47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 48, 49, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 50, 51, 0, 0,
        0, 0, 0, 0, 52, 0, 0, 53, 54, 0, 55, 56, 0, 57, 0, 0, 58, 59, 60, 61, 62, 63, 64, 65, 66,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 526, 0, 5, 6, 7, 8, 9, 0, 67, 68,
        10, 11, 0, 69, 0, 12, 0, 13, 14, 15, 16, 17, 18, 19, 0, 0, 0, 0, 0, 20, 21, 22, 23, 24, 25,
        26, 0, 0, 27, 0, 0, 0, 0, 0, 28, 29, 265, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 0, 41,
        42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 48, 49, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 50, 51, 0, 0, 0, 0, 0, 0, 52, 0, 0, 53, 54, 0, 55, 56, 0, 57, 0, 0, 58, 59, 60, 61,
        62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 526, 0, 5, 6,
        7, 8, 9, 0, 67, 68, 10, 11, 0, 69, 0, 12, 0, 13, 14, 15, 16, 17, 18, 19, 0, 0, 0, 0, 0, 20,
        21, 22, 23, 24, 25, 26, 0, 0, 27, 0, 0, 0, 0, 0, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37,
        38, 39, 40, 0, 41, 42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 48, 49, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 50, 51, 0, 0, 0, 0, 0, 0, 52, 0, 0, 53, 54, 0, 55, 56, 0, 57, 0,
        0, 58, 59, 60, 61, 62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 5, 6, 7, 0, 9, 0, 67, 68, 10, 11, 0, 69, 0, 12, 0, 13, 14, 15, 16, 17, 18, 19,
        0, 0, 0, 0, 0, 20, 21, 22, 23, 24, 25, 26, 0, 0, 210, 0, 0, 0, 0, 0, 0, 29, 0, 0, 32, 33,
        34, 35, 36, 37, 38, 39, 40, 211, 41, 42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 48,
        49, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 50, 51, 0, 0, 0, 0, 0, 0, 212, 0, 0, 213, 54, 0,
        55, 56, 0, 214, 215, 216, 58, 59, 217, 61, 62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 242, 5, 6, 7, 0, 9, 67, 218, 0, 10, 11, 69, 0, 0, 12,
        0, 13, 14, 15, 16, 17, 18, 19, 0, 0, 0, 0, 0, 20, 21, 22, 23, 24, 25, 26, 0, 0, 210, 0, 0,
        0, 0, 0, 0, 29, 0, 0, 32, 33, 34, 35, 36, 37, 38, 39, 40, 211, 41, 42, 43, 44, 45, 46, 47,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 48, 49, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 50, 51, 0, 0, 0,
        0, 0, 0, 212, 0, 0, 213, 54, 0, 55, 56, 0, 214, 215, 216, 58, 59, 217, 61, 62, 63, 64, 65,
        66, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 6, 7, 0, 9, 0, 67,
        218, 10, 11, 0, 69, 0, 12, 0, 13, 14, 15, 16, 17, 18, 19, 0, 0, 0, 0, 0, 20, 21, 22, 23,
        24, 25, 26, 0, 0, 210, 0, 0, 0, 0, 0, 0, 29, 0, 0, 32, 33, 34, 35, 36, 37, 38, 39, 40, 211,
        41, 42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 48, 49, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 50, 460, 0, 0, 0, 0, 0, 0, 212, 0, 0, 213, 54, 0, 55, 56, 0, 214, 215, 216, 58,
        59, 217, 61, 62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 5, 6, 7, 8, 9, 0, 67, 218, 10, 11, 0, 69, 0, 12, 0, 13, 14, 15, 16, 17, 18, 19, 0, 0,
        0, 0, 0, 20, 21, 22, 23, 24, 25, 26, 0, 0, 27, 0, 0, 0, 0, 0, 28, 29, 0, 31, 32, 33, 34,
        35, 36, 37, 38, 39, 40, 0, 41, 42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 48, 49,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 50, 51, 0, 0, 0, 0, 0, 0, 52, 0, 0, 53, 54, 0, 55,
        56, 0, 57, 0, 0, 58, 59, 60, 61, 62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 5, 6, 7, 0, 9, 0, 67, 68, 10, 11, 0, 69, 0, 12, 0, 13, 14, 15, 250,
        251, 18, 19, 0, 0, 0, 0, 0, 20, 252, 253, 23, 24, 25, 26, 0, 0, 210, 0, 0, 0, 0, 0, 0, 29,
        0, 0, 32, 33, 34, 35, 36, 37, 38, 39, 40, 211, 41, 42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 48, 49, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 50, 51, 0, 0, 0, 0, 0, 0, 212,
        0, 0, 213, 54, 0, 55, 56, 0, 687, 215, 216, 58, 59, 217, 61, 62, 63, 64, 65, 66, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 6, 7, 0, 9, 0, 67, 218, 10, 11, 0,
        69, 0, 12, 0, 13, 14, 15, 250, 251, 18, 19, 0, 0, 0, 0, 0, 20, 252, 253, 23, 24, 25, 26, 0,
        0, 210, 0, 0, 0, 0, 0, 0, 29, 0, 0, 32, 33, 34, 35, 36, 37, 38, 39, 40, 211, 41, 42, 43,
        44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 48, 49, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        50, 460, 0, 0, 0, 0, 0, 0, 212, 0, 0, 213, 54, 0, 55, 56, 0, 687, 215, 216, 58, 59, 217,
        61, 62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5,
        6, 7, 0, 9, 0, 67, 218, 10, 11, 0, 69, 0, 12, 0, 13, 14, 15, 250, 251, 18, 19, 0, 0, 0, 0,
        0, 20, 252, 253, 23, 24, 25, 26, 0, 0, 210, 0, 0, 0, 0, 0, 0, 29, 0, 0, 32, 33, 34, 35, 36,
        37, 38, 39, 40, 211, 41, 42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 48, 49, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 50, 51, 0, 0, 0, 0, 0, 0, 212, 0, 0, 213, 54, 0, 55, 56,
        0, 214, 215, 0, 58, 59, 217, 61, 62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 5, 6, 7, 0, 9, 0, 67, 218, 10, 11, 0, 69, 0, 12, 0, 13, 14, 15,
        250, 251, 18, 19, 0, 0, 0, 0, 0, 20, 252, 253, 23, 24, 25, 26, 0, 0, 210, 0, 0, 0, 0, 0, 0,
        29, 0, 0, 32, 33, 34, 35, 36, 37, 38, 39, 40, 211, 41, 42, 43, 44, 45, 46, 47, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 48, 49, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 50, 51, 0, 0, 0, 0, 0, 0,
        212, 0, 0, 213, 54, 0, 55, 56, 0, 0, 215, 216, 58, 59, 217, 61, 62, 63, 64, 65, 66, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 6, 7, 0, 9, 0, 67, 218, 10, 11,
        0, 69, 0, 12, 0, 13, 14, 15, 250, 251, 18, 19, 0, 0, 0, 0, 0, 20, 252, 253, 23, 24, 25, 26,
        0, 0, 210, 0, 0, 0, 0, 0, 0, 29, 0, 0, 32, 33, 34, 35, 36, 37, 38, 39, 40, 211, 41, 42, 43,
        44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 48, 49, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        50, 51, 0, 0, 0, 0, 0, 0, 212, 0, 0, 213, 54, 0, 55, 56, 0, 687, 215, 0, 58, 59, 217, 61,
        62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 6, 7,
        0, 9, 0, 67, 218, 10, 11, 0, 69, 0, 12, 0, 13, 14, 15, 250, 251, 18, 19, 0, 0, 0, 0, 0, 20,
        252, 253, 23, 24, 25, 26, 0, 0, 210, 0, 0, 0, 0, 0, 0, 29, 0, 0, 32, 33, 34, 35, 36, 37,
        38, 39, 40, 211, 41, 42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 48, 49, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 50, 51, 0, 0, 0, 0, 0, 0, 212, 0, 0, 213, 54, 0, 55, 56, 0, 0,
        215, 0, 58, 59, 217, 61, 62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 5, 6, 7, 0, 9, 0, 67, 218, 10, 11, 0, 69, 0, 12, 0, 13, 14, 15, 16, 17,
        18, 19, 0, 0, 0, 0, 0, 20, 21, 22, 23, 24, 25, 26, 0, 0, 27, 0, 0, 0, 0, 0, 0, 29, 0, 0,
        32, 33, 34, 35, 36, 37, 38, 39, 40, 0, 41, 42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 48, 49, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 50, 51, 0, 0, 0, 0, 0, 0, 212, 0, 0, 213,
        54, 0, 55, 56, 0, 0, 0, 0, 58, 59, 60, 61, 62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 314, 0, 315, 5, 6, 7, 0, 9, 67, 68, 0, 10, 11, 69, 0, 0, 12,
        0, 13, 14, 15, 16, 17, 18, 19, 0, 0, 0, 0, 0, 20, 21, 22, 23, 24, 25, 26, 0, 0, 27, 0, 0,
        0, 0, 0, 0, 29, 0, 0, 32, 33, 34, 35, 36, 37, 38, 39, 40, 0, 41, 42, 43, 44, 45, 46, 47, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 48, 49, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 50, 51, 0, 0, 0, 0,
        0, 0, 212, 0, 0, 213, 54, 0, 55, 56, 0, 0, 0, 0, 58, 59, 60, 61, 62, 63, 64, 65, 66, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 242, 5, 6, 7, 0, 9, 67, 68, 0, 10,
        11, 69, 0, 0, 12, 0, 13, 14, 15, 16, 17, 18, 19, 0, 0, 0, 0, 0, 20, 21, 22, 23, 24, 25, 26,
        0, 0, 210, 0, 0, 0, 0, 0, 0, 29, 0, 0, 32, 33, 34, 35, 36, 37, 38, 39, 40, 0, 41, 42, 43,
        44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 48, 49, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        50, 51, 0, 0, 0, 0, 0, 0, 212, 0, 0, 213, 54, 0, 55, 56, 0, 582, 0, 0, 58, 59, 60, 61, 62,
        63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 6, 7, 0,
        9, 0, 67, 218, 10, 11, 0, 69, 0, 12, 0, 13, 14, 15, 250, 251, 18, 19, 0, 0, 0, 0, 0, 20,
        252, 253, 23, 24, 25, 26, 0, 0, 210, 0, 0, 0, 0, 0, 0, 29, 0, 0, 32, 33, 34, 35, 36, 37,
        38, 39, 40, 0, 41, 42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 48, 49, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 50, 51, 0, 0, 0, 0, 0, 0, 212, 0, 0, 213, 54, 0, 55, 56, 0, 582,
        0, 0, 58, 59, 60, 61, 62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 5, 6, 7, 0, 9, 0, 67, 218, 10, 11, 0, 69, 0, 12, 0, 13, 14, 15, 250, 251,
        18, 19, 0, 0, 0, 0, 0, 20, 252, 253, 23, 24, 25, 26, 0, 0, 210, 0, 0, 0, 0, 0, 0, 29, 0, 0,
        32, 33, 34, 35, 36, 37, 38, 39, 40, 0, 41, 42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 48, 49, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 50, 51, 0, 0, 0, 0, 0, 0, 212, 0, 0, 213,
        54, 0, 55, 56, 0, 969, 0, 0, 58, 59, 60, 61, 62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 6, 7, 0, 9, 0, 67, 218, 10, 11, 0, 69, 0, 12, 0, 13,
        14, 15, 250, 251, 18, 19, 0, 0, 0, 0, 0, 20, 252, 253, 23, 24, 25, 26, 0, 0, 210, 0, 0, 0,
        0, 0, 0, 29, 0, 0, 32, 33, 34, 35, 36, 37, 38, 39, 40, 0, 41, 42, 43, 44, 45, 46, 47, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 48, 49, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 50, 51, 0, 0, 0, 0, 0,
        0, 212, 0, 0, 213, 54, 0, 55, 56, 0, 1040, 0, 0, 58, 59, 60, 61, 62, 63, 64, 65, 66, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 6, 7, 0, 9, 0, 67, 218, 10, 11,
        0, 69, 0, 12, 0, 13, 14, 15, 250, 251, 18, 19, 0, 0, 0, 0, 0, 20, 252, 253, 23, 24, 25, 26,
        0, 0, 210, 0, 0, 0, 0, 0, 0, 29, 0, 0, 32, 33, 34, 35, 36, 37, 38, 39, 40, 0, 41, 42, 43,
        44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 48, 49, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        50, 51, 0, 0, 0, 0, 0, 0, 212, 0, 0, 213, 54, 0, 55, 56, 0, 1210, 0, 0, 58, 59, 60, 61, 62,
        63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 6, 7, 0,
        9, 0, 67, 218, 10, 11, 0, 69, 0, 12, 0, 13, 14, 15, 250, 251, 18, 19, 0, 0, 0, 0, 0, 20,
        252, 253, 23, 24, 25, 26, 0, 0, 210, 0, 0, 0, 0, 0, 0, 29, 0, 0, 32, 33, 34, 35, 36, 37,
        38, 39, 40, 0, 41, 42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 48, 49, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 50, 51, 0, 0, 0, 0, 0, 0, 212, 0, 0, 213, 54, 0, 55, 56, 0, 0,
        0, 0, 58, 59, 60, 61, 62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 5, 6, 7, 0, 9, 0, 67, 218, 10, 11, 0, 69, 0, 12, 0, 13, 14, 15, 16, 17, 18,
        19, 0, 0, 0, 0, 0, 20, 21, 22, 23, 24, 25, 26, 0, 0, 210, 0, 0, 0, 0, 0, 0, 29, 0, 0, 32,
        33, 34, 35, 36, 37, 38, 39, 40, 0, 41, 42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        48, 49, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 50, 51, 0, 0, 0, 0, 0, 0, 212, 0, 0, 213,
        54, 0, 55, 56, 0, 0, 0, 0, 58, 59, 60, 61, 62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 6, 7, 0, 9, 0, 67, 218, 10, 11, 0, 69, 0, 12, 0, 13,
        14, 15, 16, 17, 18, 19, 0, 0, 0, 0, 0, 20, 21, 22, 23, 24, 25, 26, 0, 0, 27, 0, 0, 0, 0, 0,
        0, 29, 0, 0, 32, 33, 34, 35, 36, 37, 38, 39, 40, 0, 41, 42, 43, 44, 45, 46, 47, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 48, 49, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 50, 51, 0, 0, 0, 0, 0, 0,
        212, 0, 0, 213, 54, 0, 55, 56, 0, 0, 0, 0, 58, 59, 60, 61, 62, 63, 64, 65, 66, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 6, 7, 0, 9, 0, 67, 68, 10, 11, 0, 69,
        0, 12, 0, 13, 14, 15, 16, 17, 18, 19, 0, 0, 0, 0, 0, 20, 21, 22, 23, 24, 25, 26, 0, 0, 769,
        0, 0, 0, 0, 0, 0, 29, 0, 0, 32, 33, 34, 35, 36, 37, 38, 39, 40, 0, 41, 42, 43, 44, 45, 46,
        47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 48, 49, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 50, 51, 0, 0,
        0, 0, 0, 0, 212, 0, 0, 213, 54, 0, 55, 56, 0, 0, 0, 0, 58, 59, 60, 61, 62, 63, 64, 65, 66,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 6, 7, 0, 9, 0, 67, 218,
        10, 11, 0, 69, 0, 12, 0, 13, 14, 15, 250, 251, 18, 19, 0, 0, 0, 0, 0, 20, 252, 253, 23, 24,
        25, 26, 0, 0, 907, 0, 0, 0, 0, 0, 0, 29, 0, 0, 32, 33, 34, 35, 36, 37, 38, 39, 40, 0, 41,
        42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 48, 49, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 50, 51, 0, 0, 0, 0, 0, 0, 212, 0, 0, 213, 54, 0, 55, 56, 0, 0, 0, 0, 58, 59, 60, 61,
        62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 6, 7,
        0, 9, 0, 67, 218, 10, 11, 0, 69, 0, 12, 0, 13, 14, 15, 250, 251, 18, 19, 0, 0, 0, 0, 0, 20,
        252, 253, 23, 24, 25, 26, 0, 0, 210, 0, 0, 0, 0, 0, 0, 284, 0, 0, 32, 33, 34, 35, 36, 37,
        38, 39, 40, 0, 41, 42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 285, 0, 0, 345, 54, 0, 55, 56, 0, 346, 0,
        0, 58, 59, 60, 61, 62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 5, 6, 7, 0, 9, 0, 0, 0, 10, 11, 0,
        0, 0, 12, 0, 13, 14, 15, 250, 251, 18, 19, 0, 0, 0, 0, 287, 20, 252, 253, 23, 24, 25, 26,
        0, 0, 210, 0, 0, 0, 0, 0, 0, 284, 0, 0, 32, 33, 34, 35, 36, 37, 38, 39, 40, 0, 41, 42, 43,
        44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 394, 0, 0, 53, 54, 0, 55, 56, 0, 57, 0, 0, 58, 59, 60, 61, 62, 63, 64,
        65, 66, 0, 0, 0, 0, 0, 0, 5, 6, 7, 0, 9, 0, 0, 0, 10, 11, 0, 0, 0, 12, 0, 13, 14, 15, 250,
        251, 18, 19, 0, 0, 0, 0, 287, 20, 252, 253, 23, 24, 25, 26, 0, 0, 210, 0, 0, 0, 0, 0, 0,
        284, 0, 0, 32, 33, 34, 402, 36, 37, 38, 403, 40, 0, 41, 42, 43, 44, 45, 46, 47, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 404, 0, 0, 0, 405,
        0, 0, 213, 54, 0, 55, 56, 0, 0, 0, 0, 58, 59, 60, 61, 62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0,
        5, 6, 7, 0, 9, 0, 0, 0, 10, 11, 0, 0, 0, 12, 0, 13, 14, 15, 250, 251, 18, 19, 0, 0, 0, 0,
        287, 20, 252, 253, 23, 24, 25, 26, 0, 0, 210, 0, 0, 0, 0, 0, 0, 284, 0, 0, 32, 33, 34, 35,
        36, 37, 38, 39, 40, 0, 41, 42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 285, 0, 0, 213, 54, 0, 55, 56, 0,
        0, 0, 0, 58, 59, 60, 61, 62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 589, 5, 6, 7, 0, 9, 0, 0, 0,
        10, 11, 0, 0, 0, 12, 0, 13, 14, 15, 250, 251, 18, 19, 0, 0, 0, 287, 0, 20, 252, 253, 23,
        24, 25, 26, 0, 0, 210, 0, 0, 0, 0, 0, 0, 284, 0, 0, 32, 33, 34, 402, 36, 37, 38, 403, 40,
        0, 41, 42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 405, 0, 0, 213, 54, 0, 55, 56, 0, 0, 0, 0, 58, 59, 60,
        61, 62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 5, 6, 7, 0, 9, 0, 0, 0, 10, 11, 0, 0, 0, 12, 0,
        13, 14, 15, 250, 251, 18, 19, 0, 0, 0, 0, 287, 20, 252, 253, 23, 24, 25, 26, 0, 0, 210, 0,
        0, 0, 0, 0, 0, 284, 0, 0, 32, 33, 34, 35, 36, 37, 38, 39, 40, 0, 41, 42, 43, 44, 45, 46,
        47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 285, 0, 0, 345, 54, 0, 55, 56, 0, 0, 0, 0, 58, 59, 60, 61, 62, 63, 64, 65, 66, 0,
        0, 0, 0, 0, 0, 5, 6, 7, 0, 9, 0, 0, 0, 10, 11, 0, 0, 0, 12, 0, 13, 14, 15, 250, 251, 18,
        19, 0, 0, 0, 0, 287, 20, 252, 253, 23, 24, 25, 26, 0, 0, 210, 0, 0, 0, 0, 0, 0, 284, 0, 0,
        32, 33, 34, 35, 36, 37, 38, 39, 40, 0, 41, 42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1169, 0, 0, 213,
        54, 0, 55, 56, 0, 0, 0, 0, 58, 59, 60, 61, 62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 5, 6, 7,
        0, 9, 0, 0, 0, 10, 11, 0, 0, 0, 12, 0, 13, 14, 15, 250, 251, 18, 19, 0, 0, 0, 0, 287, 20,
        252, 253, 23, 24, 25, 26, 0, 0, 210, 0, 0, 0, 0, 0, 0, 284, 0, 0, 32, 33, 34, 35, 36, 37,
        38, 39, 40, 0, 41, 42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1184, 0, 0, 213, 54, 0, 55, 56, 0, 0, 0, 0,
        58, 59, 60, 61, 62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 130, 131, 132, 133, 134, 135, 136,
        137, 138, 139, 140, 141, 142, 143, 144, 145, 146, 147, 148, 149, 150, 151, 152, 153, 0, 0,
        287, 154, 155, 156, 413, 414, 415, 416, 161, 162, 163, 0, 0, 0, 0, 0, 164, 165, 166, 167,
        417, 418, 419, 420, 172, 37, 38, 421, 40, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 174, 175, 176, 177, 178, 179, 180, 181, 182, 0, 0, 183, 184, 0, 0, 0, 0, 185, 186, 187,
        188, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 189, 190, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 191, 192, 193, 194, 195, 196, 422, 0, 0, 0, 0, 197, 198, 199, 200,
        201, 202, 203, 130, 131, 132, 133, 134, 135, 136, 137, 138, 139, 140, 141, 142, 143, 144,
        145, 146, 147, 148, 149, 150, 151, 152, 153, 0, 0, 0, 154, 155, 156, 157, 158, 159, 160,
        161, 162, 163, 0, 0, 0, 0, 0, 164, 165, 166, 167, 168, 169, 170, 171, 172, 297, 298, 173,
        299, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 174, 175, 176, 177, 178, 179, 180,
        181, 182, 0, 0, 183, 184, 0, 0, 0, 0, 185, 186, 187, 188, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        189, 190, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 191, 192, 193,
        194, 195, 196, 0, 0, 0, 0, 0, 197, 198, 199, 200, 201, 202, 203, 130, 131, 132, 133, 134,
        135, 136, 137, 138, 139, 140, 141, 142, 143, 144, 145, 146, 147, 148, 149, 150, 151, 152,
        153, 0, 0, 0, 154, 155, 156, 157, 158, 159, 160, 161, 162, 163, 0, 0, 0, 0, 0, 164, 165,
        166, 167, 168, 169, 170, 171, 172, 244, 0, 173, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 174, 175, 176, 177, 178, 179, 180, 181, 182, 0, 0, 183, 184, 0, 0, 0, 0, 185,
        186, 187, 188, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 189, 190, 0, 0, 59, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 191, 192, 193, 194, 195, 196, 0, 0, 0, 0, 0, 197, 198, 199,
        200, 201, 202, 203, 130, 131, 132, 133, 134, 135, 136, 137, 138, 139, 140, 141, 142, 143,
        144, 145, 146, 147, 148, 149, 150, 151, 152, 153, 0, 0, 0, 154, 155, 156, 157, 158, 159,
        160, 161, 162, 163, 0, 0, 0, 0, 0, 164, 165, 166, 167, 168, 169, 170, 171, 172, 0, 0, 173,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 174, 175, 176, 177, 178, 179, 180,
        181, 182, 0, 0, 183, 184, 0, 0, 0, 0, 185, 186, 187, 188, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        189, 190, 0, 0, 59, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 191, 192, 193,
        194, 195, 196, 0, 0, 0, 0, 0, 197, 198, 199, 200, 201, 202, 203, 130, 131, 132, 133, 134,
        135, 136, 137, 138, 139, 140, 141, 142, 143, 144, 145, 146, 147, 148, 149, 150, 151, 152,
        153, 0, 0, 0, 154, 155, 156, 157, 158, 159, 160, 161, 162, 163, 0, 0, 0, 0, 0, 164, 165,
        166, 167, 168, 169, 170, 171, 172, 0, 0, 173, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 174, 175, 176, 177, 178, 179, 180, 181, 182, 0, 0, 183, 184, 0, 0, 0, 0, 185, 186,
        187, 188, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 189, 190, 0, 0, 0, 0, 0, 0, 959, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 191, 192, 193, 194, 195, 196, 1168, 0, 0, 0, 0, 197, 198, 199,
        200, 201, 202, 203, 350, 351, 352, 353, 354, 355, 356, 357, 358, 359, 360, 361, 362, 0, 0,
        0, 0, 363, 364, 0, 0, 350, 351, 352, 353, 354, 355, 356, 357, 358, 359, 360, 361, 362, 0,
        0, 0, 0, 363, 364, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 366, 367, 368, 369, 0, 370, 0, 0,
        0, 0, 0, 371, 372, 373, 374, 375, 0, 0, 0, 376, 0, 366, 367, 368, 369, 0, 370, 639, 640, 0,
        0, 641, 371, 372, 373, 374, 375, 0, 0, 0, 376, 0, 0, 0, 0, 0, 0, 0, 0, 0, 174, 175, 176,
        177, 178, 179, 180, 181, 182, 0, 0, 183, 184, 0, 0, 0, 0, 185, 186, 187, 188, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 189, 190, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 675, 640, 0,
        0, 676, 191, 192, 193, 194, 195, 196, 238, 0, 0, 0, 0, 197, 198, 199, 200, 201, 202, 203,
        174, 175, 176, 177, 178, 179, 180, 181, 182, 0, 0, 183, 184, 0, 0, 0, 0, 185, 186, 187,
        188, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 189, 190, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 691, 629, 0, 0, 692, 191, 192, 193, 194, 195, 196, 238, 0, 0, 0, 0, 197, 198, 199,
        200, 201, 202, 203, 174, 175, 176, 177, 178, 179, 180, 181, 182, 0, 0, 183, 184, 0, 0, 0,
        0, 185, 186, 187, 188, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 189, 190, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 694, 640, 0, 0, 695, 191, 192, 193, 194, 195, 196, 238, 0, 0, 0, 0,
        197, 198, 199, 200, 201, 202, 203, 174, 175, 176, 177, 178, 179, 180, 181, 182, 0, 0, 183,
        184, 0, 0, 0, 0, 185, 186, 187, 188, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 189, 190, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 723, 629, 0, 0, 724, 191, 192, 193, 194, 195, 196, 238,
        0, 0, 0, 0, 197, 198, 199, 200, 201, 202, 203, 174, 175, 176, 177, 178, 179, 180, 181, 182,
        0, 0, 183, 184, 0, 0, 0, 0, 185, 186, 187, 188, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 189, 190,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 726, 640, 0, 0, 727, 191, 192, 193, 194,
        195, 196, 238, 0, 0, 0, 0, 197, 198, 199, 200, 201, 202, 203, 174, 175, 176, 177, 178, 179,
        180, 181, 182, 0, 0, 183, 184, 0, 0, 0, 0, 185, 186, 187, 188, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 189, 190, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 876, 629, 0, 0, 877, 191,
        192, 193, 194, 195, 196, 238, 0, 0, 0, 0, 197, 198, 199, 200, 201, 202, 203, 174, 175, 176,
        177, 178, 179, 180, 181, 182, 0, 0, 183, 184, 0, 0, 0, 0, 185, 186, 187, 188, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 189, 190, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 879, 640, 0,
        0, 880, 191, 192, 193, 194, 195, 196, 238, 0, 0, 0, 0, 197, 198, 199, 200, 201, 202, 203,
        174, 175, 176, 177, 178, 179, 180, 181, 182, 0, 0, 183, 184, 0, 0, 0, 0, 185, 186, 187,
        188, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 189, 190, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 886, 629, 0, 0, 887, 191, 192, 193, 194, 195, 196, 238, 0, 0, 0, 0, 197, 198, 199,
        200, 201, 202, 203, 174, 175, 176, 177, 178, 179, 180, 181, 182, 0, 0, 183, 184, 0, 0, 0,
        0, 185, 186, 187, 188, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 189, 190, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 975, 629, 0, 0, 976, 191, 192, 193, 194, 195, 196, 238, 0, 0, 0, 0,
        197, 198, 199, 200, 201, 202, 203, 174, 175, 176, 177, 178, 179, 180, 181, 182, 0, 0, 183,
        184, 0, 0, 0, 0, 185, 186, 187, 188, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 189, 190, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 978, 640, 0, 0, 979, 191, 192, 193, 194, 195, 196, 238,
        0, 0, 0, 0, 197, 198, 199, 200, 201, 202, 203, 174, 175, 176, 177, 178, 179, 180, 181, 182,
        0, 0, 183, 184, 0, 0, 0, 0, 185, 186, 187, 188, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 189, 190,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1264, 629, 0, 0, 1265, 191, 192, 193, 194,
        195, 196, 238, 0, 0, 0, 0, 197, 198, 199, 200, 201, 202, 203, 174, 175, 176, 177, 178, 179,
        180, 181, 182, 0, 0, 183, 184, 0, 0, 0, 0, 185, 186, 187, 188, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 189, 190, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1267, 640, 0, 0, 1268, 191,
        192, 193, 194, 195, 196, 238, 0, 0, 0, 0, 197, 198, 199, 200, 201, 202, 203, 174, 175, 176,
        177, 178, 179, 180, 181, 182, 0, 0, 183, 184, 0, 0, 0, 0, 185, 186, 187, 188, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 189, 190, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1274, 629,
        0, 0, 1275, 191, 192, 193, 194, 195, 196, 238, 0, 0, 0, 0, 197, 198, 199, 200, 201, 202,
        203, 174, 175, 176, 177, 178, 179, 180, 181, 182, 0, 0, 183, 184, 0, 0, 0, 0, 185, 186,
        187, 188, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 189, 190, 350, 351, 352, 353, 354, 355, 356,
        357, 358, 359, 360, 361, 362, 0, 0, 0, 0, 363, 364, 0, 0, 191, 192, 193, 194, 195, 196,
        238, 0, 0, 0, 0, 197, 198, 199, 200, 201, 202, 203, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 366, 367, 368, 369, 0, 370, 0, 0, 0, 0, 0, 371, 372, 373, 374, 375, 0, 0, 0, 376, 350,
        351, 352, 353, 354, 355, 356, 357, 358, 359, 360, -790, -790, 0, 0, 0, 0, 363, 364, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 366, 367, 368, 369, 0, 370, 0, 0, 0, 0, 0, 371, 372, 373, 374, 375,
    ];

    #[allow(non_upper_case_globals)]
    const yycheck_: &'static [i32] = &[
        2, 2, 60, 4, 59, 92, 16, 17, 68, 8, 4, 382, 106, 387, 405, 381, 232, 383, 105, 16, 17, 86,
        235, 756, 566, 238, 568, 22, 8, 28, 57, 238, 543, 864, 27, 97, 29, 304, 305, 28, 348, 333,
        2, 561, 4, 871, 759, 102, 28, 16, 17, 278, 53, 55, 56, 282, 57, 616, 763, 86, 59, 987, 53,
        927, 430, 602, 69, 326, 452, 22, 78, 330, 99, 100, 101, 77, 78, 448, 57, 616, 1006, 447,
        381, 449, 383, 86, 81, 326, 55, 56, 929, 330, 384, 103, 506, 13, 987, 71, 99, 100, 101,
        102, 78, 102, 348, 961, 103, 433, 434, 330, 98, 26, 496, 1004, 25, 481, 482, 444, 27, 1158,
        66, 71, 1188, 576, 98, 452, 756, 66, 81, 16, 17, 430, 29, 763, 25, 97, 103, 508, 266, 13,
        227, 507, 66, 509, 25, 66, 808, 53, 447, 25, 449, 100, 68, 15, 37, 38, 804, 805, 850, 217,
        88, 89, 109, 25, 602, 68, 128, 859, 55, 382, 138, 258, 140, 13, 136, 121, 122, 589, 616,
        56, 119, 97, 95, 482, 131, 98, 103, 66, 67, 433, 434, 140, 645, 139, 97, 119, 26, 650, 119,
        652, 121, 122, 13, 124, 1270, 292, 16, 17, 0, 25, 509, 126, 213, 25, 125, 140, 103, 345,
        136, 1258, 138, 286, 140, 140, 226, 235, 123, 237, 238, 138, 232, 140, 743, 744, 125, 448,
        238, 1093, 235, 13, 237, 238, 121, 122, 125, 247, 247, 255, 249, 125, 466, 510, 254, 255,
        521, 136, 523, 140, 253, 286, 136, 256, 136, 264, 138, 266, 140, 1193, 235, 127, 237, 510,
        1198, 1199, 275, 266, 667, 126, 254, 255, 268, 289, 140, 343, 287, 286, 657, 247, 348, 510,
        656, 284, 658, 103, 268, 508, 126, 668, 138, 1163, 140, 667, 602, 669, 264, 25, 136, 213,
        1199, 125, 397, 94, 95, 125, 125, 98, 616, 318, 268, 346, 704, 759, 323, 1162, 318, 126,
        602, 138, 329, 140, 25, 961, 333, 786, 211, 788, 25, 214, 215, 216, 616, 66, 1075, 249,
        345, 346, 99, 56, 235, 99, 237, 238, 1014, 1015, 345, 66, 1282, 103, 318, 658, 266, 1009,
        1010, 323, 138, 1070, 140, 346, 139, 275, 669, 99, 382, 433, 434, 702, 129, 704, 670, 129,
        382, 1212, 794, 384, 383, 382, 1212, 388, 383, 390, 13, 13, 139, 935, 936, 68, 121, 122,
        940, 99, 942, 129, 944, 391, 68, 125, 319, 320, 321, 322, 121, 122, 99, 124, 139, 806, 927,
        391, 929, 872, 68, 939, 875, 13, 97, 235, 139, 237, 799, 129, 125, 430, 798, 97, 800, 430,
        125, 890, 448, 345, 1070, 506, 129, 750, 657, 13, 448, 34, 1181, 97, 449, 448, 759, 1284,
        449, 668, 343, 13, 241, 139, 243, 348, 464, 68, 466, 52, 343, 734, 776, 728, 28, 348, 739,
        1186, 690, 474, 389, 444, 1037, 506, 68, 125, 388, 482, 390, 474, 129, 482, 489, 728, 99,
        96, 97, 720, 474, 702, 140, 756, 508, 798, 1037, 800, 13, 99, 763, 506, 508, 728, 96, 97,
        509, 508, 129, 600, 509, 138, 138, 140, 140, 136, 129, 847, 848, 128, 589, 99, 493, 854,
        100, 855, 856, 136, 808, 129, 66, 961, 319, 320, 321, 322, 128, 324, 325, 602, 1277, 68,
        34, 549, 138, 825, 140, 1181, 796, 125, 992, 129, 125, 616, 1188, 561, 58, 571, 589, 125,
        52, 575, 443, 444, 99, 1007, 138, 573, 140, 1091, 97, 452, 1014, 1015, 140, 77, 1033, 1099,
        138, 1036, 140, 1038, 799, 119, 589, 121, 122, 129, 1045, 885, 125, 1048, 99, 659, 129,
        1037, 574, 602, 763, 847, 848, 766, 389, 99, 99, 25, 108, 855, 856, 1193, 112, 616, 493,
        125, 1198, 496, 1011, 404, 1164, 1165, 1166, 1167, 129, 138, 68, 140, 125, 112, 625, 68,
        125, 99, 638, 129, 129, 634, 1270, 99, 644, 636, 637, 140, 647, 657, 649, 644, 68, 1162,
        1163, 136, 961, 657, 721, 97, 668, 658, 657, 96, 97, 658, 137, 129, 668, 140, 1042, 670,
        669, 668, 100, 1057, 669, 967, 678, 651, 96, 97, 9, 634, 559, 678, 77, 684, 15, 103, 690,
        905, 664, 644, 992, 128, 721, 684, 99, 125, 1024, 56, 693, 1154, 961, 66, 684, 582, 129,
        1007, 984, 125, 128, 1085, 714, 129, 1014, 1015, 66, 100, 713, 714, 721, 1263, 125, 1241,
        140, 678, 129, 136, 1004, 794, 1057, 140, 725, 125, 25, 702, 796, 1037, 1014, 1015, 52,
        647, 136, 649, 56, 804, 805, 99, 1186, 808, 143, 144, 145, 811, 1046, 1181, 119, 125, 121,
        122, 1186, 1037, 1188, 68, 1190, 1218, 825, 794, 77, 119, 1144, 121, 122, 1147, 776, 777,
        769, 125, 136, 58, 1024, 129, 784, 99, 103, 787, 25, 847, 848, 799, 791, 25, 97, 794, 795,
        855, 856, 799, 77, 893, 961, 800, 799, 804, 805, 800, 99, 808, 685, 125, 687, 1070, 103,
        129, 68, 808, 809, 52, 136, 54, 55, 56, 57, 129, 825, 702, 241, 704, 68, 108, 109, 791,
        125, 137, 125, 795, 129, 892, 129, 37, 38, 68, 96, 97, 1270, 136, 1272, 68, 15, 140, 17,
        1277, 131, 1279, 82, 83, 271, 97, 127, 1230, 862, 56, 864, 1229, 103, 1231, 101, 1159, 99,
        103, 97, 1297, 107, 1239, 1181, 96, 97, 754, 52, 1186, 881, 1188, 56, 1190, 885, 878, 125,
        854, 671, 776, 129, 125, 68, 892, 125, 129, 889, 77, 129, 776, 136, 140, 68, 905, 132, 133,
        140, 128, 882, 1070, 99, 1072, 125, 790, 907, 129, 1077, 14, 15, 912, 96, 97, 1181, 129,
        707, 984, 129, 602, 987, 1188, 96, 97, 1231, 54, 77, 945, 125, 939, 106, 66, 129, 616, 125,
        64, 65, 1004, 1005, 1006, 950, 56, 1009, 1010, 128, 954, 955, 1014, 1015, 40, 41, 138, 68,
        962, 128, 1270, 1024, 1272, 967, 2, 961, 4, 1277, 884, 1279, 288, 289, 881, 25, 854, 1037,
        66, 103, 16, 17, 984, 977, 125, 987, 125, 96, 97, 1297, 127, 119, 986, 121, 122, 989, 874,
        141, 142, 143, 144, 145, 1004, 1005, 1006, 125, 127, 1009, 1010, 26, 1270, 129, 1014, 1015,
        68, 129, 1230, 53, 1012, 128, 66, 57, 52, 125, 54, 55, 1188, 57, 1190, 1031, 125, 119, 68,
        121, 122, 1037, 124, 129, 454, 125, 456, 52, 96, 97, 1046, 461, 462, 954, 955, 465, 86, 68,
        468, 125, 602, 962, 1084, 1116, 94, 95, 125, 1223, 98, 99, 100, 101, 125, 103, 616, 1097,
        486, 101, 1047, 119, 128, 121, 122, 68, 52, 96, 97, 992, 1084, 1171, 10, 1088, 125, 1001,
        1091, 8, 125, 969, 44, 68, 125, 1097, 1099, 44, 26, 1093, 884, 129, 1004, 1014, 1015, 96,
        97, 125, 1270, 126, 1272, 128, 1014, 1015, 26, 13, 25, 1279, 1032, 136, 17, 96, 97, 1117,
        1031, 103, 139, 139, 804, 805, 125, 125, 808, 1193, 44, 1297, 552, 128, 1198, 1199, 68,
        129, 127, 1137, 1138, 1139, 68, 130, 44, 825, 1152, 52, 1180, 128, 637, 125, 68, 1159,
        1160, 130, 68, 125, 1040, 125, 150, 961, 68, 15, 96, 97, 137, 125, 588, 1175, 96, 97, 125,
        213, 1180, 1057, 59, 60, 61, 62, 96, 97, 125, 52, 96, 97, 125, 1193, 125, 100, 96, 97,
        1198, 1199, 126, 235, 128, 237, 238, 127, 1206, 241, 128, 243, 136, 1212, 693, 247, 125,
        249, 126, 68, 128, 1001, 1220, 1230, 128, 1215, 1282, 127, 136, 125, 128, 1230, 264, 1232,
        266, 1231, 1230, 52, 100, 1231, 103, 77, 1241, 275, 1101, 1102, 725, 96, 97, 1152, 138,
        1250, 1032, 1251, 286, 125, 77, 1160, 94, 95, 804, 805, 9, 52, 808, 54, 55, 56, 57, 125,
        130, 125, 1175, 94, 95, 125, 1266, 1151, 125, 128, 602, 825, 125, 125, 1282, 1284, 318,
        319, 320, 321, 322, 323, 324, 325, 616, 131, 125, 329, 1208, 1209, 125, 333, 125, 1206, 56,
        141, 142, 143, 144, 145, 130, 343, 984, 345, 346, 987, 348, 1220, 125, 125, 141, 142, 143,
        144, 145, 2, 56, 4, 127, 808, 125, 125, 1004, 1005, 1006, 747, 1210, 1009, 1010, 16, 17,
        125, 1014, 1015, 54, 55, 125, 57, 1251, 125, 382, 120, 384, 136, 64, 65, 388, 389, 390, 52,
        125, 54, 55, 56, 57, 1037, 52, 247, 54, 55, 56, 57, 404, 136, 485, 892, 53, 489, 99, 1236,
        1237, 101, 90, 678, 777, 1242, 1250, 1244, 1245, 1181, 602, 68, 743, 927, 1095, 787, 1188,
        961, 1190, 878, 1258, 433, 434, 894, 616, 1284, 602, 785, 101, 581, 889, 1005, 1007, 433,
        434, 1007, 448, 94, 95, 1088, 616, 98, 1003, 523, 109, 759, 103, 1232, 1208, 1209, 450,
        451, 1289, 1290, 1291, 1292, 102, 1186, 756, 1181, 984, 1117, -1, 987, 1301, 40, 41, 42,
        43, 44, -1, -1, -1, -1, -1, -1, -1, 489, -1, -1, 1004, 1005, 1006, 483, -1, 1009, 1010, -1,
        -1, -1, 1014, 1015, -1, -1, 506, -1, 508, -1, 1270, 891, 1272, -1, 804, 805, -1, 1277, 808,
        1279, -1, -1, -1, -1, 904, 1037, 906, -1, -1, -1, 977, -1, -1, -1, -1, 825, -1, 1297, -1,
        986, -1, -1, 989, -1, -1, 925, -1, -1, -1, -1, -1, -1, -1, 1193, -1, -1, -1, -1, 1198,
        1199, -1, -1, -1, -1, -1, 1012, -1, -1, 213, -1, -1, 571, -1, -1, 602, 575, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, 616, 589, 235, -1, 237, 238, -1, -1, 241, -1, 243, -1, -1,
        -1, 247, -1, 249, -1, -1, -1, -1, -1, 52, -1, 54, 55, 56, 57, 58, -1, -1, 264, -1, 266, -1,
        -1, 804, 805, -1, -1, 808, -1, 275, -1, -1, 1013, -1, 77, -1, -1, -1, -1, 804, 805, 1282,
        -1, 808, 825, -1, 647, -1, 649, -1, -1, -1, -1, -1, -1, -1, 657, -1, 101, -1, 825, -1, -1,
        -1, 107, 108, 109, 668, 602, 670, 671, -1, 318, 319, 320, 321, 322, 323, 324, 325, 1193,
        -1, 616, 329, -1, 1198, 1199, 333, 131, 1137, 1138, 1139, -1, 984, -1, -1, 987, 343, -1,
        345, 143, -1, 348, -1, -1, -1, 707, -1, -1, -1, -1, -1, -1, 1004, 1005, 1006, -1, -1, 1009,
        1010, 721, -1, -1, 1014, 1015, -1, -1, -1, 1109, -1, -1, -1, -1, -1, -1, -1, 382, -1, 384,
        1120, -1, -1, 388, 389, 390, -1, 1037, -1, -1, -1, -1, -1, -1, 1134, 1135, 1136, -1, -1,
        404, 52, -1, 54, 55, 56, 57, 58, -1, -1, -1, 1282, -1, -1, -1, -1, -1, 804, 805, -1, -1,
        808, -1, -1, -1, -1, 77, -1, -1, 433, 434, -1, 791, -1, -1, 794, 795, 796, 825, -1, 799,
        -1, -1, -1, 448, 984, -1, -1, 987, -1, 101, -1, -1, -1, -1, -1, -1, 108, 109, -1, 1266,
        984, -1, -1, 987, 1004, 1005, 1006, -1, -1, 1009, 1010, -1, -1, -1, 1014, 1015, -1, -1, -1,
        131, 1004, 1005, 1006, -1, 489, 1009, 1010, 847, 848, -1, 1014, 1015, -1, -1, -1, 855, 856,
        1037, -1, 847, 848, -1, -1, 508, -1, -1, -1, 855, 856, 77, -1, 804, 805, 1037, -1, 808, -1,
        -1, -1, -1, -1, 881, -1, -1, 884, 885, 94, 95, -1, -1, -1, -1, 825, 52, -1, 54, 55, 56, 57,
        58, -1, -1, -1, 1193, -1, -1, -1, -1, 1198, 1199, -1, 899, 900, -1, 902, 903, -1, -1, 77,
        -1, -1, -1, 130, 131, -1, -1, 571, 135, -1, -1, 575, -1, 91, 141, 142, 143, 144, 145, -1,
        -1, -1, -1, 101, -1, -1, 945, -1, -1, 107, 108, 109, -1, -1, -1, 954, 955, 984, -1, -1,
        987, -1, -1, 962, -1, -1, -1, -1, 967, -1, -1, -1, -1, 131, -1, -1, -1, 1004, 1005, 1006,
        -1, -1, 1009, 1010, -1, 143, -1, 1014, 1015, -1, -1, -1, 52, 1282, 54, 55, 56, 57, 58, -1,
        -1, -1, 1001, 647, -1, 649, -1, -1, -1, -1, 1037, -1, -1, 657, 1193, -1, -1, 77, -1, 1198,
        1199, -1, -1, -1, 668, 1024, 670, 671, -1, -1, 1193, 91, 1031, 1032, -1, 1198, 1199, 1024,
        -1, -1, -1, 101, -1, 2, -1, 4, -1, 1046, 108, 109, -1, -1, 984, -1, -1, 987, -1, 16, 17,
        -1, -1, -1, -1, 707, -1, -1, -1, -1, 1055, -1, -1, 131, 1004, 1005, 1006, -1, -1, 1009,
        1010, -1, -1, -1, 1014, 1015, -1, 1084, -1, -1, -1, -1, -1, -1, -1, -1, 53, -1, -1, -1,
        1097, -1, -1, -1, -1, 1282, -1, 1037, -1, -1, 52, 68, 54, 55, 56, 57, 58, -1, -1, -1, -1,
        1282, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 77, -1, 94, 95, -1, -1, 98, -1,
        -1, -1, -1, 103, -1, -1, 791, -1, -1, -1, 795, 796, 1152, -1, 799, -1, 101, -1, -1, 1159,
        1160, -1, 107, 108, 109, 1193, -1, -1, -1, 602, 1198, 1199, -1, -1, -1, 1175, -1, -1, -1,
        -1, 1180, -1, -1, 616, -1, -1, 131, -1, 52, -1, 54, 55, 56, 57, 58, 140, -1, -1, 143, -1,
        -1, -1, 847, 848, -1, -1, 1206, -1, 1208, 1209, 855, 856, -1, 77, -1, -1, -1, -1, -1, -1,
        1220, -1, -1, -1, -1, -1, -1, 91, -1, -1, 1230, -1, -1, -1, -1, -1, 881, 101, -1, 884, 885,
        -1, -1, 107, 108, 109, -1, -1, -1, -1, -1, 1251, -1, 213, 1282, -1, -1, -1, -1, -1, 1193,
        -1, -1, -1, -1, 1198, 1199, 131, -1, -1, -1, -1, 136, -1, -1, 235, -1, 237, 238, 143, -1,
        241, -1, 243, -1, -1, -1, 247, -1, 249, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 945, -1,
        -1, -1, 264, -1, 266, -1, -1, 954, 955, -1, -1, -1, -1, 275, -1, 962, -1, -1, -1, -1, 967,
        -1, -1, 33, 34, 35, 36, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 49, 50, 51, -1, -1,
        -1, -1, -1, 1282, -1, 59, 60, 61, 62, 63, 1001, -1, 318, 319, 320, 321, 322, 323, 324, 325,
        -1, -1, -1, 329, -1, 804, 805, 333, -1, 808, -1, -1, -1, 1024, -1, -1, -1, 343, -1, 345,
        1031, 1032, 348, -1, -1, -1, 825, -1, -1, -1, -1, 2, -1, 4, -1, 1046, 110, 111, 112, 113,
        114, 115, 116, 117, 118, 16, 17, -1, -1, -1, -1, -1, -1, -1, -1, -1, 382, -1, 384, -1, -1,
        -1, 388, 389, 390, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 151, 404, -1, -1, -1,
        53, -1, -1, -1, 57, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, 433, 434, -1, -1, -1, -1, -1, -1, 86, -1, 25, -1, -1, -1, -1, 448, -1, -1, -1, -1,
        -1, 99, 100, 101, -1, 103, -1, -1, -1, -1, -1, -1, -1, -1, 1152, -1, -1, -1, -1, -1, -1,
        1159, 1160, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 489, 1175, -1, -1, -1, -1,
        77, 78, 79, 80, 81, 82, 83, 84, 85, 86, 87, 88, 89, 508, -1, -1, 984, 94, 95, 987, -1, -1,
        -1, 100, -1, -1, 1206, -1, 1208, 1209, -1, -1, -1, -1, -1, -1, 1004, 1005, 1006, -1, 1220,
        1009, 1010, -1, -1, -1, 1014, 1015, -1, -1, 1230, -1, -1, 130, 131, 132, 133, -1, 135, -1,
        -1, -1, -1, -1, 141, 142, 143, 144, 145, 1037, -1, 1251, 149, 213, -1, -1, 571, -1, -1, -1,
        575, -1, -1, 77, 78, 79, 80, 81, 82, 83, 84, -1, 86, 87, -1, 235, -1, 237, 238, -1, 94, 95,
        -1, -1, -1, -1, -1, 247, -1, 249, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        264, -1, 266, -1, -1, -1, -1, -1, -1, -1, -1, 275, 130, 131, 132, 133, -1, 135, -1, -1, -1,
        -1, 286, 141, 142, 143, 144, 145, 647, -1, 649, -1, -1, -1, -1, -1, -1, -1, 657, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, 668, -1, 670, 671, -1, 318, -1, -1, -1, -1, 323, -1, -1,
        -1, -1, -1, 329, -1, -1, -1, 333, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 345, 346, -1,
        348, -1, -1, -1, 707, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 1193, -1, -1, -1, -1,
        1198, 1199, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 382, 0, 384, -1, -1, -1, 388, -1, 390,
        8, 9, 10, -1, -1, 13, 14, 15, -1, 17, -1, -1, -1, -1, -1, -1, -1, 25, 26, 27, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, 37, 38, -1, 40, 41, 42, 43, 44, -1, -1, -1, -1, -1, 433, 434, -1,
        791, -1, -1, -1, 795, 796, -1, -1, 799, -1, -1, -1, 448, -1, -1, 68, -1, -1, 1282, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 96,
        97, -1, 2, -1, 4, -1, 103, -1, -1, 489, -1, -1, 847, 848, -1, -1, 16, 17, -1, -1, 855, 856,
        -1, 120, -1, -1, 506, -1, 508, 126, 127, -1, -1, -1, -1, -1, -1, -1, -1, 136, 137, 138, -1,
        140, -1, -1, 881, -1, -1, 884, 885, -1, -1, 53, -1, -1, -1, 57, -1, -1, -1, -1, -1, -1, -1,
        -1, 33, 34, 35, 36, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 49, 50, 51, 52, 86, -1,
        -1, 56, -1, -1, 59, 60, 61, 62, 63, -1, -1, 99, 100, 101, -1, 103, -1, -1, -1, -1, -1, 589,
        945, -1, -1, -1, -1, -1, -1, -1, -1, 954, 955, -1, -1, 90, 91, -1, -1, 962, -1, -1, -1, 98,
        967, -1, 101, -1, -1, 104, 105, -1, 107, -1, -1, 110, 111, 112, 113, 114, 115, 116, 117,
        118, -1, -1, 77, 78, 79, 80, 81, 82, 83, -1, -1, 86, 87, -1, 1001, 647, 135, 649, -1, 94,
        95, 140, -1, -1, -1, 657, -1, -1, -1, -1, -1, -1, 151, -1, -1, -1, 668, 1024, 670, -1, -1,
        -1, -1, -1, 1031, 1032, -1, -1, -1, -1, -1, -1, -1, -1, -1, 130, 131, 132, 133, 1046, 135,
        213, -1, -1, -1, -1, 141, 142, 143, 144, 145, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, 235, -1, 237, 238, -1, -1, 721, -1, -1, -1, -1, -1, 247, -1, 249, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, 264, -1, 266, -1, -1, -1, -1, -1, -1, -1, -1, 275, -1,
        -1, -1, 33, 34, 35, 36, -1, -1, -1, 286, -1, -1, -1, -1, -1, -1, -1, -1, 49, 50, 51, 52,
        -1, -1, -1, 56, -1, -1, 59, 60, 61, 62, 63, -1, 791, -1, -1, 794, 795, 796, 1152, 318, 799,
        -1, -1, -1, 323, 1159, 1160, -1, -1, -1, 329, -1, -1, -1, 333, -1, -1, 90, 91, -1, -1,
        1175, -1, -1, -1, 98, 345, 346, 101, 348, -1, 104, 105, -1, 107, -1, -1, 110, 111, 112,
        113, 114, 115, 116, 117, 118, -1, -1, 847, 848, -1, -1, 1206, -1, 1208, 1209, 855, 856, -1,
        -1, -1, -1, 135, 382, -1, 384, 1220, -1, -1, 388, -1, 390, -1, -1, -1, -1, 1230, -1, 151,
        -1, -1, -1, 881, -1, -1, -1, 885, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 1251, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 433, 434, -1, -1, -1, -1, -1, -1, -1,
        -1, 2, -1, 4, -1, -1, 448, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, 954, 955, -1, -1, -1, -1, -1, 44, 962, -1, -1, -1, -1,
        967, -1, 489, -1, -1, -1, -1, 53, -1, -1, -1, 57, -1, -1, -1, -1, -1, -1, -1, 506, -1, 508,
        -1, -1, -1, -1, -1, 77, 78, 79, 80, 81, 82, 83, 84, 85, 86, 87, 88, 89, 86, -1, -1, -1, 94,
        95, -1, -1, -1, 2, -1, 4, -1, 99, 100, 101, -1, 1024, -1, -1, -1, -1, -1, -1, 1031, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, 125, -1, -1, -1, 1046, 130, 131, 132, 133, -1, 135, -1, -1,
        -1, -1, -1, 141, 142, 143, 144, 145, -1, -1, -1, 149, 53, -1, 589, -1, 57, -1, -1, -1, -1,
        -1, 77, 78, 79, 80, 81, 82, 83, 1084, -1, 86, 87, -1, -1, -1, -1, -1, -1, 94, 95, -1, 1097,
        -1, -1, 86, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 99, 100, 101, 102, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, 647, -1, 649, 130, 131, 132, 133, 213, 135, -1, 657, -1, -1,
        -1, 141, 142, 143, 144, 145, -1, -1, 668, -1, 670, -1, 1152, -1, -1, -1, -1, -1, -1, 1159,
        1160, -1, -1, -1, -1, -1, -1, -1, 247, -1, 249, -1, -1, -1, -1, 1175, -1, -1, -1, -1, 1180,
        -1, -1, -1, -1, 264, -1, 266, -1, -1, -1, -1, -1, -1, -1, -1, 275, -1, -1, -1, -1, 721, -1,
        -1, -1, -1, 1206, 286, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 1220, -1, -1, -1,
        -1, -1, -1, 213, -1, -1, 1230, -1, -1, -1, -1, -1, -1, -1, -1, 318, -1, -1, -1, -1, 323,
        -1, -1, -1, -1, -1, 329, 1251, -1, -1, 333, -1, -1, -1, -1, -1, -1, 247, -1, 249, -1, -1,
        345, 346, -1, 348, -1, 791, -1, -1, 794, 795, 796, -1, 264, 799, 266, -1, -1, -1, -1, -1,
        -1, -1, -1, 275, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 286, -1, -1, -1, -1, 384, -1, -1,
        -1, 388, -1, 390, -1, 77, 78, 79, 80, 81, 82, 83, 84, 85, 86, 87, 88, 89, -1, 847, 848, -1,
        94, 95, 318, -1, -1, 855, 856, 323, -1, -1, -1, -1, -1, 329, -1, -1, -1, 333, -1, -1, -1,
        -1, -1, -1, 433, 434, -1, -1, -1, 345, 346, 881, 2, -1, 4, 885, 130, 131, 132, 133, -1,
        135, -1, -1, -1, -1, 140, 141, 142, 143, 144, 145, -1, -1, -1, 149, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, 384, -1, -1, -1, 388, 2, 390, 4, -1, -1, -1, -1, 489, -1, -1, 53,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 506, -1, -1, -1, -1, -1, -1, 954, 955,
        -1, -1, -1, -1, -1, -1, 962, -1, -1, -1, -1, 967, -1, -1, -1, -1, -1, -1, 53, 0, -1, -1,
        -1, 99, -1, -1, -1, 8, 9, 10, -1, -1, 13, 14, 15, -1, 17, -1, -1, -1, -1, -1, -1, -1, 25,
        26, 27, 28, 29, -1, -1, -1, -1, -1, -1, -1, 37, 38, -1, 40, 41, 42, 43, 44, -1, -1, -1,
        489, 1024, -1, -1, -1, -1, -1, 589, 1031, -1, -1, -1, -1, -1, -1, -1, -1, 506, -1, -1, 68,
        -1, -1, 1046, -1, -1, -1, -1, -1, 77, 78, 79, 80, 81, 82, 83, 84, 85, 86, 87, 88, 89, -1,
        -1, -1, -1, 94, 95, 96, 97, -1, 99, 100, -1, -1, 103, -1, -1, 106, -1, -1, 1084, -1, -1,
        -1, 647, -1, 649, -1, -1, 213, -1, 120, -1, 1097, 123, -1, 125, 126, 127, 128, 129, 130,
        131, 132, 133, -1, 135, 670, 137, 138, -1, 140, 141, 142, 143, 144, 145, -1, -1, 589, 149,
        150, -1, 247, -1, 249, -1, -1, -1, -1, 213, -1, -1, -1, -1, -1, -1, -1, -1, -1, 264, -1,
        266, -1, -1, -1, -1, -1, 1152, -1, -1, 275, -1, -1, -1, 1159, 1160, -1, 721, -1, -1, -1,
        -1, -1, 247, -1, 249, -1, -1, 732, -1, 1175, -1, -1, -1, -1, 1180, 647, -1, 649, -1, 264,
        -1, 266, -1, -1, -1, -1, -1, -1, -1, -1, 275, -1, 318, -1, -1, -1, -1, 323, 670, -1, 1206,
        -1, -1, 329, -1, -1, -1, 333, -1, -1, -1, -1, -1, -1, 1220, -1, -1, -1, -1, 345, -1, -1,
        348, -1, 1230, -1, 791, -1, -1, 794, 795, 796, -1, 318, -1, -1, -1, -1, 323, -1, -1, -1,
        -1, -1, 329, 1251, -1, -1, 333, 721, -1, -1, -1, -1, -1, -1, -1, -1, 384, -1, 345, -1, 388,
        348, 390, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 847, 848, -1,
        -1, -1, -1, -1, -1, 855, 856, -1, -1, -1, -1, -1, -1, -1, 384, -1, -1, -1, 388, -1, 390,
        -1, 433, 434, -1, -1, -1, -1, -1, -1, -1, 881, -1, -1, 791, 885, -1, 794, 795, 3, 4, 5, -1,
        7, -1, -1, -1, 11, 12, -1, -1, -1, 16, -1, 18, 19, 20, 21, 22, 23, 24, -1, -1, 433, 434,
        -1, 30, 31, 32, 33, 34, 35, 36, -1, -1, 39, -1, -1, 489, -1, -1, -1, 46, -1, -1, 49, 50,
        51, 52, 53, 54, 55, 56, 57, -1, 59, 60, 61, 62, 63, 64, 65, -1, -1, 954, 955, -1, -1, -1,
        -1, -1, -1, 962, -1, -1, -1, -1, 967, -1, 489, -1, -1, -1, -1, 881, -1, -1, -1, 885, -1,
        -1, -1, -1, -1, 98, -1, -1, 101, 102, -1, 104, 105, -1, -1, -1, -1, 110, 111, 112, 113,
        114, 115, 116, 117, 118, -1, -1, -1, -1, -1, -1, 125, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, 1024, -1, -1, -1, -1, -1, -1, 1031, -1, -1, -1, -1, -1, 151, -1, -1, -1, -1,
        -1, -1, -1, -1, 1046, 954, 955, -1, -1, -1, -1, -1, -1, 962, -1, -1, -1, -1, 967, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 1084,
        -1, 647, -1, 649, -1, -1, -1, -1, -1, -1, -1, -1, 1097, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, 670, -1, -1, -1, -1, 33, 34, 35, 36, -1, -1, -1, -1, -1, -1, 1031, -1, -1, 647, -1,
        649, 49, 50, 51, 52, -1, -1, -1, 56, -1, 1046, 59, 60, 61, 62, 63, -1, -1, -1, -1, -1, 670,
        -1, 1152, -1, -1, -1, -1, -1, -1, 1159, 1160, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 90,
        91, -1, -1, 1175, -1, 1084, -1, 98, 1180, -1, 101, -1, -1, 104, 105, -1, -1, -1, 1097, 110,
        111, 112, 113, 114, 115, 116, 117, 118, -1, -1, -1, -1, -1, -1, 1206, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, 135, -1, -1, -1, 1220, -1, -1, -1, -1, -1, -1, -1, -1, -1, 791, -1, 151,
        -1, 795, 796, -1, -1, -1, -1, -1, -1, -1, -1, -1, 1152, -1, -1, -1, -1, -1, 1251, 1159,
        1160, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 1175, -1, -1, 791, -1, 1180,
        -1, 795, 796, -1, -1, -1, -1, -1, -1, -1, -1, -1, 847, 848, -1, -1, -1, -1, -1, -1, 855,
        856, -1, -1, -1, 1206, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 1220, -1, -1,
        -1, -1, -1, -1, 881, -1, -1, -1, 885, -1, -1, 847, 848, -1, -1, -1, -1, -1, -1, 855, 856,
        16, 17, -1, -1, -1, -1, -1, 1251, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, 881, -1, -1, -1, 885, -1, -1, -1, 48, 49, 50, 51, -1, -1, -1, 55, 56, 44, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, 67, 68, -1, -1, -1, 954, 955, -1, -1, -1, -1, -1, -1, 962, -1,
        -1, -1, -1, 967, -1, -1, -1, -1, 77, 78, 79, 80, 81, 82, 83, 84, 85, 86, 87, 88, 89, 103,
        -1, -1, -1, 94, 95, -1, -1, -1, -1, 954, 955, -1, -1, -1, -1, -1, -1, 962, -1, -1, -1, -1,
        967, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 1024, 130, 131, 132, 133,
        -1, 135, 1031, -1, -1, -1, -1, 141, 142, 143, 144, 145, -1, -1, -1, 149, -1, 1046, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 1024, -1, -1, -1, -1, -1,
        -1, 1031, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 1084, -1, -1, 1046, -1, -1, -1, -1,
        -1, 211, -1, -1, 214, 215, 216, -1, 218, -1, -1, -1, -1, 33, 34, 35, 36, -1, -1, -1, -1,
        -1, -1, -1, -1, 235, -1, 237, 238, 49, 50, 51, 52, -1, -1, -1, 56, -1, 58, 59, 60, 61, 62,
        63, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 77, -1, -1, 1152, -1, -1, -1, -1,
        -1, -1, 1159, 1160, -1, 90, 91, -1, -1, -1, -1, -1, -1, 98, -1, -1, 101, -1, 1175, 104,
        105, -1, 107, 108, -1, 110, 111, 112, 113, 114, 115, 116, 117, 118, -1, -1, 1152, -1, -1,
        -1, -1, -1, -1, 1159, 1160, -1, -1, -1, -1, 1206, 135, -1, -1, -1, -1, -1, -1, -1, -1,
        1175, -1, -1, -1, 1220, -1, -1, 151, -1, 343, -1, -1, -1, -1, 348, -1, 350, 351, 352, 353,
        354, -1, -1, 357, 358, 359, 360, 361, 362, 363, 364, 1206, 366, 367, -1, 1251, 370, 371,
        372, 373, 374, 375, 376, 377, 378, 1220, 44, -1, 382, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 1251, -1, -1, 77,
        78, 79, 80, 81, 82, 83, 84, 85, 86, 87, 88, 89, -1, -1, -1, -1, 94, 95, -1, 433, 434, -1,
        -1, -1, -1, -1, -1, -1, 442, 443, 444, -1, -1, -1, 448, -1, 450, 451, 452, -1, -1, -1, -1,
        -1, -1, -1, 460, -1, -1, -1, -1, -1, 130, 131, 132, 133, -1, 135, -1, -1, -1, -1, 476, 141,
        142, 143, 144, 145, -1, 483, -1, 149, -1, -1, -1, -1, -1, -1, -1, 493, -1, -1, 496, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, 0, -1, 508, -1, -1, -1, -1, -1, 8, 9, 10, -1, -1, 13, 14, 15,
        -1, 17, -1, 525, -1, -1, -1, -1, -1, 25, -1, 27, 28, 29, -1, -1, -1, -1, -1, -1, -1, 37,
        38, -1, 40, 41, 42, 43, 44, -1, -1, -1, -1, -1, -1, -1, -1, 559, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, 571, -1, -1, 68, 575, -1, -1, -1, -1, -1, -1, 582, 77, 78, 79, 80, 81,
        82, 83, 84, 85, 86, 87, 88, 89, -1, -1, -1, -1, 94, 95, 96, 97, -1, 99, 100, -1, -1, 103,
        -1, -1, 106, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 120, -1, -1, 123, -1, 125,
        -1, 127, 128, 129, 130, 131, 132, 133, -1, 135, -1, 137, 138, -1, 140, 141, 142, 143, 144,
        145, -1, -1, -1, 149, 150, 657, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 668, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 0, -1, 685, -1, 687, -1, -1, -1, 8, 9, 10, -1,
        -1, -1, 14, 15, -1, 17, -1, 702, -1, 704, -1, -1, -1, 25, 26, -1, 711, 712, -1, -1, -1, -1,
        -1, -1, -1, 37, 38, -1, 40, 41, 42, 43, 44, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 68, -1, -1, 754, -1, -1, -1, -1, -1, 77, 78,
        79, 80, 81, 82, 83, 84, 85, 86, 87, 88, 89, -1, -1, -1, 776, 94, 95, 96, 97, -1, 99, 100,
        -1, -1, 103, -1, -1, -1, 790, -1, -1, -1, -1, -1, 796, 797, -1, 799, -1, -1, -1, 120, -1,
        -1, -1, -1, 125, 126, 127, 128, 129, 130, 131, 132, 133, -1, 135, -1, -1, 138, -1, 140,
        141, 142, 143, 144, 145, -1, -1, -1, 149, -1, -1, 52, 53, -1, -1, 56, -1, -1, -1, -1, -1,
        -1, -1, 847, 848, -1, -1, -1, -1, -1, 854, 855, 856, -1, 75, 76, 77, 78, 79, 80, 81, 82,
        83, -1, -1, 86, 87, -1, -1, -1, 874, 92, 93, 94, 95, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, 107, 108, -1, -1, -1, -1, -1, -1, -1, 899, 900, -1, 902, 903, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, 130, 131, 132, 133, 134, 135, 136, -1, -1, -1, -1, 141, 142, 143, 144, 145,
        146, 147, -1, 0, 1, -1, 3, 4, 5, 6, 7, -1, -1, -1, 11, 12, 945, 946, 947, 16, -1, 18, 19,
        20, 21, 22, 23, 24, -1, 958, 959, -1, -1, 30, 31, 32, 33, 34, 35, 36, 969, -1, 39, -1, -1,
        -1, -1, -1, 45, 46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, -1, 59, 60, 61, 62, 63, 64,
        65, -1, -1, -1, -1, -1, -1, -1, -1, -1, 75, 76, -1, -1, -1, -1, -1, -1, -1, -1, 1017, -1,
        -1, -1, -1, 90, 91, 1024, -1, -1, -1, -1, -1, 98, -1, -1, 101, 102, -1, 104, 105, -1, 107,
        1040, -1, 110, 111, 112, 113, 114, 115, 116, 117, 118, -1, -1, -1, -1, 1055, -1, 1057, -1,
        1059, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 138, -1, 140, -1, -1, -1, -1, -1, 146, 147,
        -1, -1, 1, 151, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, -1, -1, 15, 16, -1, 18, 19, 20, 21, 22,
        23, 24, -1, -1, -1, -1, -1, 30, 31, 32, 33, 34, 35, 36, -1, -1, 39, -1, -1, -1, -1, -1, 45,
        46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, -1, 59, 60, 61, 62, 63, 64, 65, -1, -1, -1,
        -1, 1151, -1, -1, -1, -1, 75, 76, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 1168, -1, -1, 90,
        91, -1, -1, -1, -1, -1, -1, 98, -1, -1, 101, 102, -1, 104, 105, -1, 107, -1, -1, 110, 111,
        112, 113, 114, 115, 116, 117, 118, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 1210, -1, -1,
        -1, 133, -1, -1, -1, -1, 138, -1, 140, -1, -1, -1, -1, -1, 146, 147, -1, 1230, 1, 151, 3,
        4, 5, 6, 7, 8, 9, 10, 11, 12, -1, -1, 15, 16, -1, 18, 19, 20, 21, 22, 23, 24, -1, -1, -1,
        -1, -1, 30, 31, 32, 33, 34, 35, 36, -1, -1, 39, -1, -1, -1, -1, -1, 45, 46, 47, 48, 49, 50,
        51, 52, 53, 54, 55, 56, 57, -1, 59, 60, 61, 62, 63, 64, 65, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, 75, 76, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 90, 91, -1, -1, -1, -1, -1,
        -1, 98, -1, -1, 101, 102, -1, 104, 105, -1, 107, -1, -1, 110, 111, 112, 113, 114, 115, 116,
        117, 118, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 138,
        1, 140, 3, 4, 5, 6, 7, 146, 147, 10, 11, 12, 151, 14, 15, 16, -1, 18, 19, 20, 21, 22, 23,
        24, -1, -1, -1, -1, -1, 30, 31, 32, 33, 34, 35, 36, -1, -1, 39, -1, -1, -1, -1, -1, 45, 46,
        47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, -1, 59, 60, 61, 62, 63, 64, 65, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, 75, 76, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 90, 91, -1,
        -1, -1, -1, -1, -1, 98, -1, -1, 101, 102, -1, 104, 105, -1, 107, -1, -1, 110, 111, 112,
        113, 114, 115, 116, 117, 118, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, 138, 1, 140, 3, 4, 5, 6, 7, 146, 147, 10, 11, 12, 151, -1, 15, 16, 17, 18,
        19, 20, 21, 22, 23, 24, -1, -1, -1, -1, -1, 30, 31, 32, 33, 34, 35, 36, -1, -1, 39, -1, -1,
        -1, -1, -1, 45, 46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, -1, 59, 60, 61, 62, 63, 64,
        65, -1, -1, -1, -1, -1, -1, -1, -1, -1, 75, 76, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, 90, 91, -1, -1, -1, -1, -1, -1, 98, -1, -1, 101, 102, -1, 104, 105, -1, 107, -1,
        -1, 110, 111, 112, 113, 114, 115, 116, 117, 118, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, 138, 1, 140, 3, 4, 5, 6, 7, 146, 147, 10, 11, 12, 151,
        -1, 15, 16, -1, 18, 19, 20, 21, 22, 23, 24, 25, -1, -1, -1, -1, 30, 31, 32, 33, 34, 35, 36,
        -1, -1, 39, -1, -1, -1, -1, -1, 45, 46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, -1, 59,
        60, 61, 62, 63, 64, 65, -1, -1, -1, -1, -1, -1, -1, -1, -1, 75, 76, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, 90, 91, -1, -1, -1, -1, -1, -1, 98, -1, -1, 101, 102, -1, 104,
        105, -1, 107, -1, -1, 110, 111, 112, 113, 114, 115, 116, 117, 118, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 138, 1, 140, 3, 4, 5, 6, 7, 146, 147,
        10, 11, 12, 151, -1, 15, 16, -1, 18, 19, 20, 21, 22, 23, 24, -1, -1, -1, -1, -1, 30, 31,
        32, 33, 34, 35, 36, -1, -1, 39, -1, -1, -1, -1, -1, 45, 46, 47, 48, 49, 50, 51, 52, 53, 54,
        55, 56, 57, -1, 59, 60, 61, 62, 63, 64, 65, -1, -1, -1, -1, -1, -1, -1, -1, -1, 75, 76, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 90, 91, -1, -1, -1, -1, -1, -1, 98, -1, -1,
        101, 102, -1, 104, 105, -1, 107, -1, -1, 110, 111, 112, 113, 114, 115, 116, 117, 118, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 138, -1, 140, -1,
        -1, -1, -1, -1, 146, 147, -1, -1, 1, 151, 3, 4, 5, 6, 7, -1, 9, 10, 11, 12, -1, -1, -1, 16,
        -1, 18, 19, 20, 21, 22, 23, 24, -1, -1, -1, -1, -1, 30, 31, 32, 33, 34, 35, 36, -1, -1, 39,
        -1, -1, -1, -1, -1, 45, 46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, -1, 59, 60, 61, 62,
        63, 64, 65, -1, -1, -1, -1, -1, -1, -1, -1, -1, 75, 76, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, 90, 91, -1, -1, -1, -1, -1, -1, 98, -1, -1, 101, 102, -1, 104, 105, -1,
        107, -1, -1, 110, 111, 112, 113, 114, 115, 116, 117, 118, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 138, 1, 140, 3, 4, 5, 6, 7, 146, 147, -1, 11,
        12, 151, -1, -1, 16, -1, 18, 19, 20, 21, 22, 23, 24, -1, -1, -1, -1, -1, 30, 31, 32, 33,
        34, 35, 36, -1, -1, 39, -1, -1, -1, -1, -1, 45, 46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56,
        57, -1, 59, 60, 61, 62, 63, 64, 65, -1, -1, -1, -1, -1, -1, -1, -1, -1, 75, 76, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 90, 91, -1, -1, -1, -1, -1, -1, 98, -1, -1, 101,
        102, 103, 104, 105, -1, 107, -1, -1, 110, 111, 112, 113, 114, 115, 116, 117, 118, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 138, 1, 140, 3, 4, 5,
        6, 7, 146, 147, -1, 11, 12, 151, -1, -1, 16, -1, 18, 19, 20, 21, 22, 23, 24, -1, -1, -1,
        -1, -1, 30, 31, 32, 33, 34, 35, 36, -1, -1, 39, -1, -1, -1, -1, -1, 45, 46, 47, 48, 49, 50,
        51, 52, 53, 54, 55, 56, 57, -1, 59, 60, 61, 62, 63, 64, 65, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, 75, 76, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 90, 91, -1, -1, -1, -1, -1,
        -1, 98, -1, -1, 101, 102, 103, 104, 105, -1, 107, -1, -1, 110, 111, 112, 113, 114, 115,
        116, 117, 118, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        138, 1, 140, 3, 4, 5, 6, 7, 146, 147, -1, 11, 12, 151, -1, -1, 16, -1, 18, 19, 20, 21, 22,
        23, 24, -1, -1, -1, -1, -1, 30, 31, 32, 33, 34, 35, 36, -1, -1, 39, -1, -1, -1, -1, -1, 45,
        46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, -1, 59, 60, 61, 62, 63, 64, 65, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, 75, 76, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 90, 91,
        -1, -1, -1, -1, -1, -1, 98, -1, -1, 101, 102, -1, 104, 105, -1, 107, -1, -1, 110, 111, 112,
        113, 114, 115, 116, 117, 118, -1, -1, -1, -1, -1, -1, -1, -1, 127, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, 138, 1, 140, 3, 4, 5, 6, 7, 146, 147, -1, 11, 12, 151, -1, -1, 16, -1, 18,
        19, 20, 21, 22, 23, 24, -1, -1, -1, -1, -1, 30, 31, 32, 33, 34, 35, 36, -1, -1, 39, -1, -1,
        -1, -1, -1, 45, 46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, -1, 59, 60, 61, 62, 63, 64,
        65, -1, -1, -1, -1, -1, -1, -1, -1, -1, 75, 76, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, 90, 91, -1, -1, -1, -1, -1, -1, 98, -1, -1, 101, 102, -1, 104, 105, -1, 107, -1,
        -1, 110, 111, 112, 113, 114, 115, 116, 117, 118, -1, -1, -1, -1, -1, -1, -1, -1, 127, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, 138, 1, 140, 3, 4, 5, 6, 7, 146, 147, 10, 11, 12, 151,
        -1, -1, 16, -1, 18, 19, 20, 21, 22, 23, 24, -1, -1, -1, -1, -1, 30, 31, 32, 33, 34, 35, 36,
        -1, -1, 39, -1, -1, -1, -1, -1, 45, 46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, -1, 59,
        60, 61, 62, 63, 64, 65, -1, -1, -1, -1, -1, -1, -1, -1, -1, 75, 76, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, 90, 91, -1, -1, -1, -1, -1, -1, 98, -1, -1, 101, 102, -1, 104,
        105, -1, 107, -1, -1, 110, 111, 112, 113, 114, 115, 116, 117, 118, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 138, 1, 140, 3, 4, 5, 6, 7, 146, 147,
        -1, 11, 12, 151, -1, -1, 16, -1, 18, 19, 20, 21, 22, 23, 24, -1, -1, -1, -1, -1, 30, 31,
        32, 33, 34, 35, 36, -1, -1, 39, -1, -1, -1, -1, -1, 45, 46, 47, 48, 49, 50, 51, 52, 53, 54,
        55, 56, 57, -1, 59, 60, 61, 62, 63, 64, 65, -1, -1, -1, -1, -1, -1, -1, -1, -1, 75, 76, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 90, 91, -1, -1, -1, -1, -1, -1, 98, -1, -1,
        101, 102, -1, 104, 105, -1, 107, -1, -1, 110, 111, 112, 113, 114, 115, 116, 117, 118, -1,
        120, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 0, -1, -1, 138, -1, 140, -1,
        -1, 8, 9, 10, 146, 147, 13, 14, 15, 151, 17, -1, -1, -1, -1, -1, -1, -1, 25, -1, 27, 28,
        29, -1, -1, -1, -1, -1, -1, -1, 37, 38, -1, 40, 41, 42, 43, 44, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 68, -1, -1, -1, -1, -1, -1,
        -1, -1, 77, 78, 79, 80, 81, 82, 83, 84, 85, 86, 87, 88, 89, -1, -1, -1, -1, 94, 95, 96, 97,
        -1, 99, 100, -1, -1, 103, -1, -1, 106, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        120, -1, -1, 123, -1, 125, -1, 127, 128, 129, 130, 131, 132, 133, -1, 135, -1, 137, 138,
        -1, 140, 141, 142, 143, 144, 145, 0, -1, -1, 149, 150, -1, -1, -1, 8, 9, 10, -1, -1, 13,
        14, 15, -1, 17, -1, -1, -1, -1, -1, -1, -1, 25, 26, 27, 28, 29, -1, -1, -1, -1, -1, -1, -1,
        37, 38, -1, 40, 41, 42, 43, 44, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, 68, -1, -1, -1, -1, -1, -1, -1, -1, 77, 78, 79, 80, 81, 82,
        83, 84, 85, 86, 87, 88, 89, -1, -1, -1, -1, 94, 95, 96, 97, -1, -1, 100, -1, -1, 103, -1,
        -1, 106, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 120, -1, -1, 123, -1, 125,
        126, 127, 128, -1, 130, 131, 132, 133, -1, 135, -1, 137, 138, -1, 140, 141, 142, 143, 144,
        145, 0, -1, -1, 149, 150, -1, -1, -1, 8, 9, 10, -1, -1, 13, 14, 15, -1, 17, -1, -1, -1, -1,
        -1, -1, -1, 25, 26, 27, 28, 29, -1, -1, -1, -1, -1, -1, -1, 37, 38, -1, 40, 41, 42, 43, 44,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        68, -1, -1, -1, -1, -1, -1, -1, -1, 77, 78, 79, 80, 81, 82, 83, 84, 85, 86, 87, 88, 89, -1,
        -1, -1, -1, 94, 95, 96, 97, -1, -1, 100, -1, -1, 103, -1, -1, 106, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, 120, -1, -1, 123, -1, 125, 126, 127, 128, -1, 130, 131, 132,
        133, -1, 135, -1, 137, 138, -1, 140, 141, 142, 143, 144, 145, 0, -1, -1, 149, 150, -1, -1,
        -1, 8, 9, 10, -1, -1, 13, 14, 15, -1, 17, -1, -1, -1, -1, -1, -1, -1, 25, -1, 27, 28, 29,
        -1, -1, -1, -1, -1, -1, -1, 37, 38, -1, 40, 41, 42, 43, 44, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 68, -1, -1, -1, -1, -1, -1, -1,
        -1, 77, 78, 79, 80, 81, 82, 83, 84, 85, 86, 87, 88, 89, -1, -1, -1, -1, 94, 95, 96, 97, -1,
        99, 100, -1, -1, 103, -1, -1, 106, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 120,
        -1, -1, 123, -1, 125, -1, 127, 128, 129, 130, 131, 132, 133, -1, 135, -1, 137, 138, -1,
        140, 141, 142, 143, 144, 145, 0, -1, -1, 149, 150, -1, -1, -1, 8, 9, 10, -1, -1, 13, 14,
        15, -1, 17, -1, -1, -1, -1, -1, -1, -1, 25, -1, 27, 28, 29, -1, -1, -1, -1, -1, -1, -1, 37,
        38, -1, 40, 41, 42, 43, 44, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, 68, -1, -1, -1, -1, -1, -1, -1, -1, 77, 78, 79, 80, 81, 82, 83,
        84, 85, 86, 87, 88, 89, -1, -1, -1, -1, 94, 95, 96, 97, -1, -1, 100, -1, -1, 103, -1, -1,
        106, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 120, -1, -1, 123, -1, 125, -1,
        127, 128, -1, 130, 131, 132, 133, -1, 135, -1, 137, 138, -1, 140, 141, 142, 143, 144, 145,
        0, -1, -1, 149, 150, -1, -1, -1, 8, 9, 10, -1, -1, 13, 14, 15, -1, 17, -1, -1, -1, -1, -1,
        -1, -1, 25, 26, 27, 28, -1, -1, -1, -1, -1, -1, -1, -1, 37, 38, -1, 40, 41, 42, 43, 44, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 68,
        -1, -1, -1, -1, -1, -1, -1, -1, 77, 78, 79, 80, 81, 82, 83, 84, 85, 86, 87, 88, 89, -1, -1,
        -1, -1, 94, 95, 96, 97, -1, -1, 100, -1, -1, 103, -1, -1, 106, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, 120, -1, -1, -1, -1, 125, 126, 127, 128, -1, 130, 131, 132, 133,
        -1, 135, 136, 137, 138, -1, 140, 141, 142, 143, 144, 145, 0, -1, -1, 149, -1, -1, -1, -1,
        8, 9, 10, -1, -1, 13, 14, 15, -1, 17, -1, -1, -1, -1, -1, -1, -1, 25, 26, 27, 28, -1, -1,
        -1, -1, -1, -1, -1, -1, 37, 38, -1, 40, 41, 42, 43, 44, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 68, -1, -1, -1, -1, -1, -1, -1, -1,
        77, 78, 79, 80, 81, 82, 83, 84, 85, 86, 87, 88, 89, -1, -1, -1, -1, 94, 95, 96, 97, -1, -1,
        100, -1, -1, 103, -1, -1, 106, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 120, -1,
        -1, -1, -1, 125, 126, 127, 128, -1, 130, 131, 132, 133, -1, 135, 136, 137, 138, -1, 140,
        141, 142, 143, 144, 145, 0, -1, -1, 149, -1, -1, -1, -1, 8, 9, 10, -1, -1, 13, 14, 15, -1,
        17, -1, -1, -1, -1, -1, -1, -1, 25, -1, 27, 28, -1, -1, -1, -1, -1, -1, -1, -1, 37, 38, -1,
        40, 41, 42, 43, 44, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, 68, -1, -1, -1, -1, -1, -1, -1, -1, 77, 78, 79, 80, 81, 82, 83, 84, 85,
        86, 87, 88, 89, -1, -1, -1, -1, 94, 95, 96, 97, -1, -1, 100, -1, -1, 103, -1, -1, 106, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 120, -1, -1, -1, -1, 125, -1, 127, 128, -1,
        130, 131, 132, 133, -1, 135, 136, 137, 138, -1, 140, 141, 142, 143, 144, 145, 0, -1, -1,
        149, -1, -1, -1, -1, 8, 9, 10, -1, -1, -1, 14, 15, -1, 17, -1, -1, -1, -1, -1, -1, -1, 25,
        26, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 37, 38, -1, 40, 41, 42, 43, 44, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 68, -1, -1, -1,
        -1, -1, -1, -1, -1, 77, 78, 79, 80, 81, 82, 83, 84, 85, 86, 87, 88, 89, -1, -1, -1, -1, 94,
        95, 96, 97, -1, 99, 100, -1, -1, 103, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, 120, -1, -1, -1, -1, 125, 126, 127, 128, 129, 130, 131, 132, 133, -1, 135, -1,
        -1, 138, -1, 140, 141, 142, 143, 144, 145, 0, -1, -1, 149, -1, -1, -1, -1, 8, 9, 10, -1,
        -1, -1, 14, 15, -1, 17, -1, -1, -1, -1, -1, -1, -1, 25, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, 37, 38, -1, 40, 41, 42, 43, 44, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 68, -1, -1, -1, -1, -1, -1, -1, -1, 77, 78, 79, 80,
        81, 82, 83, 84, 85, 86, 87, 88, 89, -1, -1, -1, -1, 94, 95, 96, 97, -1, 99, 100, -1, -1,
        103, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 120, -1, -1, -1, -1,
        125, -1, 127, 128, 129, 130, 131, 132, 133, -1, 135, -1, -1, 138, -1, 140, 141, 142, 143,
        144, 145, 0, -1, -1, 149, -1, -1, -1, -1, 8, 9, 10, -1, -1, -1, 14, 15, -1, 17, -1, -1, -1,
        -1, -1, -1, -1, 25, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 37, 38, -1, 40, 41, 42, 43,
        44, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, 68, -1, -1, -1, -1, -1, -1, -1, -1, 77, 78, 79, 80, 81, 82, 83, 84, 85, 86, 87, 88, 89,
        -1, -1, -1, -1, 94, 95, 96, 97, -1, 99, 100, -1, -1, 103, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, 120, -1, -1, -1, -1, 125, -1, 127, 128, 129, 130, 131, 132,
        133, -1, 135, -1, -1, 138, -1, 140, 141, 142, 143, 144, 145, -1, -1, -1, 149, 3, 4, 5, 6,
        7, -1, -1, -1, 11, 12, -1, -1, -1, 16, -1, 18, 19, 20, 21, 22, 23, 24, -1, -1, -1, -1, -1,
        30, 31, 32, 33, 34, 35, 36, -1, -1, 39, -1, -1, -1, -1, -1, 45, 46, 47, 48, 49, 50, 51, 52,
        53, 54, 55, 56, 57, -1, 59, 60, 61, 62, 63, 64, 65, -1, -1, -1, -1, -1, -1, -1, -1, -1, 75,
        76, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 90, 91, -1, -1, -1, -1, -1, -1, 98,
        -1, -1, 101, 102, -1, 104, 105, -1, 107, -1, -1, 110, 111, 112, 113, 114, 115, 116, 117,
        118, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 138, -1,
        3, 4, 5, 6, 7, -1, 146, 147, 11, 12, -1, 151, -1, 16, -1, 18, 19, 20, 21, 22, 23, 24, -1,
        -1, -1, -1, -1, 30, 31, 32, 33, 34, 35, 36, -1, -1, 39, -1, -1, -1, -1, -1, 45, 46, 47, 48,
        49, 50, 51, 52, 53, 54, 55, 56, 57, -1, 59, 60, 61, 62, 63, 64, 65, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, 75, 76, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 90, 91, -1, -1, -1,
        -1, -1, -1, 98, -1, -1, 101, 102, -1, 104, 105, -1, 107, -1, -1, 110, 111, 112, 113, 114,
        115, 116, 117, 118, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, 138, -1, 3, 4, 5, 6, 7, -1, 146, 147, 11, 12, -1, 151, -1, 16, -1, 18, 19, 20, 21, 22,
        23, 24, -1, -1, -1, -1, -1, 30, 31, 32, 33, 34, 35, 36, -1, -1, 39, -1, -1, -1, -1, -1, 45,
        46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, -1, 59, 60, 61, 62, 63, 64, 65, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, 75, 76, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 90, 91,
        -1, -1, -1, -1, -1, -1, 98, -1, -1, 101, 102, -1, 104, 105, -1, 107, -1, -1, 110, 111, 112,
        113, 114, 115, 116, 117, 118, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, 3, 4, 5, -1, 7, -1, 146, 147, 11, 12, -1, 151, -1, 16, -1, 18, 19,
        20, 21, 22, 23, 24, -1, -1, -1, -1, -1, 30, 31, 32, 33, 34, 35, 36, -1, -1, 39, -1, -1, -1,
        -1, -1, -1, 46, -1, -1, 49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62, 63, 64, 65,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, 75, 76, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, 90, 91, -1, -1, -1, -1, -1, -1, 98, -1, -1, 101, 102, -1, 104, 105, -1, 107, 108, 109,
        110, 111, 112, 113, 114, 115, 116, 117, 118, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 140, 3, 4, 5, -1, 7, 146, 147, -1, 11, 12, 151, -1,
        -1, 16, -1, 18, 19, 20, 21, 22, 23, 24, -1, -1, -1, -1, -1, 30, 31, 32, 33, 34, 35, 36, -1,
        -1, 39, -1, -1, -1, -1, -1, -1, 46, -1, -1, 49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60,
        61, 62, 63, 64, 65, -1, -1, -1, -1, -1, -1, -1, -1, -1, 75, 76, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, 90, 91, -1, -1, -1, -1, -1, -1, 98, -1, -1, 101, 102, -1, 104, 105,
        -1, 107, 108, 109, 110, 111, 112, 113, 114, 115, 116, 117, 118, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 3, 4, 5, -1, 7, -1, 146, 147, 11,
        12, -1, 151, -1, 16, -1, 18, 19, 20, 21, 22, 23, 24, -1, -1, -1, -1, -1, 30, 31, 32, 33,
        34, 35, 36, -1, -1, 39, -1, -1, -1, -1, -1, -1, 46, -1, -1, 49, 50, 51, 52, 53, 54, 55, 56,
        57, 58, 59, 60, 61, 62, 63, 64, 65, -1, -1, -1, -1, -1, -1, -1, -1, -1, 75, 76, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 90, 91, -1, -1, -1, -1, -1, -1, 98, -1, -1, 101,
        102, -1, 104, 105, -1, 107, 108, 109, 110, 111, 112, 113, 114, 115, 116, 117, 118, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 3, 4, 5, 6, 7,
        -1, 146, 147, 11, 12, -1, 151, -1, 16, -1, 18, 19, 20, 21, 22, 23, 24, -1, -1, -1, -1, -1,
        30, 31, 32, 33, 34, 35, 36, -1, -1, 39, -1, -1, -1, -1, -1, 45, 46, -1, 48, 49, 50, 51, 52,
        53, 54, 55, 56, 57, -1, 59, 60, 61, 62, 63, 64, 65, -1, -1, -1, -1, -1, -1, -1, -1, -1, 75,
        76, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 90, 91, -1, -1, -1, -1, -1, -1, 98,
        -1, -1, 101, 102, -1, 104, 105, -1, 107, -1, -1, 110, 111, 112, 113, 114, 115, 116, 117,
        118, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 3,
        4, 5, -1, 7, -1, 146, 147, 11, 12, -1, 151, -1, 16, -1, 18, 19, 20, 21, 22, 23, 24, -1, -1,
        -1, -1, -1, 30, 31, 32, 33, 34, 35, 36, -1, -1, 39, -1, -1, -1, -1, -1, -1, 46, -1, -1, 49,
        50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62, 63, 64, 65, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, 75, 76, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 90, 91, -1, -1, -1, -1,
        -1, -1, 98, -1, -1, 101, 102, -1, 104, 105, -1, 107, 108, 109, 110, 111, 112, 113, 114,
        115, 116, 117, 118, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, 3, 4, 5, -1, 7, -1, 146, 147, 11, 12, -1, 151, -1, 16, -1, 18, 19, 20, 21, 22,
        23, 24, -1, -1, -1, -1, -1, 30, 31, 32, 33, 34, 35, 36, -1, -1, 39, -1, -1, -1, -1, -1, -1,
        46, -1, -1, 49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62, 63, 64, 65, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, 75, 76, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 90, 91,
        -1, -1, -1, -1, -1, -1, 98, -1, -1, 101, 102, -1, 104, 105, -1, 107, 108, 109, 110, 111,
        112, 113, 114, 115, 116, 117, 118, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, 3, 4, 5, -1, 7, -1, 146, 147, 11, 12, -1, 151, -1, 16, -1, 18,
        19, 20, 21, 22, 23, 24, -1, -1, -1, -1, -1, 30, 31, 32, 33, 34, 35, 36, -1, -1, 39, -1, -1,
        -1, -1, -1, -1, 46, -1, -1, 49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62, 63, 64,
        65, -1, -1, -1, -1, -1, -1, -1, -1, -1, 75, 76, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, 90, 91, -1, -1, -1, -1, -1, -1, 98, -1, -1, 101, 102, -1, 104, 105, -1, 107, 108,
        -1, 110, 111, 112, 113, 114, 115, 116, 117, 118, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 3, 4, 5, -1, 7, -1, 146, 147, 11, 12, -1, 151,
        -1, 16, -1, 18, 19, 20, 21, 22, 23, 24, -1, -1, -1, -1, -1, 30, 31, 32, 33, 34, 35, 36, -1,
        -1, 39, -1, -1, -1, -1, -1, -1, 46, -1, -1, 49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60,
        61, 62, 63, 64, 65, -1, -1, -1, -1, -1, -1, -1, -1, -1, 75, 76, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, 90, 91, -1, -1, -1, -1, -1, -1, 98, -1, -1, 101, 102, -1, 104, 105,
        -1, -1, 108, 109, 110, 111, 112, 113, 114, 115, 116, 117, 118, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 3, 4, 5, -1, 7, -1, 146, 147, 11,
        12, -1, 151, -1, 16, -1, 18, 19, 20, 21, 22, 23, 24, -1, -1, -1, -1, -1, 30, 31, 32, 33,
        34, 35, 36, -1, -1, 39, -1, -1, -1, -1, -1, -1, 46, -1, -1, 49, 50, 51, 52, 53, 54, 55, 56,
        57, 58, 59, 60, 61, 62, 63, 64, 65, -1, -1, -1, -1, -1, -1, -1, -1, -1, 75, 76, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 90, 91, -1, -1, -1, -1, -1, -1, 98, -1, -1, 101,
        102, -1, 104, 105, -1, 107, 108, -1, 110, 111, 112, 113, 114, 115, 116, 117, 118, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 3, 4, 5, -1, 7,
        -1, 146, 147, 11, 12, -1, 151, -1, 16, -1, 18, 19, 20, 21, 22, 23, 24, -1, -1, -1, -1, -1,
        30, 31, 32, 33, 34, 35, 36, -1, -1, 39, -1, -1, -1, -1, -1, -1, 46, -1, -1, 49, 50, 51, 52,
        53, 54, 55, 56, 57, 58, 59, 60, 61, 62, 63, 64, 65, -1, -1, -1, -1, -1, -1, -1, -1, -1, 75,
        76, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 90, 91, -1, -1, -1, -1, -1, -1, 98,
        -1, -1, 101, 102, -1, 104, 105, -1, -1, 108, -1, 110, 111, 112, 113, 114, 115, 116, 117,
        118, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 3,
        4, 5, -1, 7, -1, 146, 147, 11, 12, -1, 151, -1, 16, -1, 18, 19, 20, 21, 22, 23, 24, -1, -1,
        -1, -1, -1, 30, 31, 32, 33, 34, 35, 36, -1, -1, 39, -1, -1, -1, -1, -1, -1, 46, -1, -1, 49,
        50, 51, 52, 53, 54, 55, 56, 57, -1, 59, 60, 61, 62, 63, 64, 65, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, 75, 76, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 90, 91, -1, -1, -1, -1,
        -1, -1, 98, -1, -1, 101, 102, -1, 104, 105, -1, -1, -1, -1, 110, 111, 112, 113, 114, 115,
        116, 117, 118, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        138, -1, 140, 3, 4, 5, -1, 7, 146, 147, -1, 11, 12, 151, -1, -1, 16, -1, 18, 19, 20, 21,
        22, 23, 24, -1, -1, -1, -1, -1, 30, 31, 32, 33, 34, 35, 36, -1, -1, 39, -1, -1, -1, -1, -1,
        -1, 46, -1, -1, 49, 50, 51, 52, 53, 54, 55, 56, 57, -1, 59, 60, 61, 62, 63, 64, 65, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, 75, 76, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 90,
        91, -1, -1, -1, -1, -1, -1, 98, -1, -1, 101, 102, -1, 104, 105, -1, -1, -1, -1, 110, 111,
        112, 113, 114, 115, 116, 117, 118, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, 140, 3, 4, 5, -1, 7, 146, 147, -1, 11, 12, 151, -1, -1, 16, -1,
        18, 19, 20, 21, 22, 23, 24, -1, -1, -1, -1, -1, 30, 31, 32, 33, 34, 35, 36, -1, -1, 39, -1,
        -1, -1, -1, -1, -1, 46, -1, -1, 49, 50, 51, 52, 53, 54, 55, 56, 57, -1, 59, 60, 61, 62, 63,
        64, 65, -1, -1, -1, -1, -1, -1, -1, -1, -1, 75, 76, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, 90, 91, -1, -1, -1, -1, -1, -1, 98, -1, -1, 101, 102, -1, 104, 105, -1, 107,
        -1, -1, 110, 111, 112, 113, 114, 115, 116, 117, 118, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 3, 4, 5, -1, 7, -1, 146, 147, 11, 12, -1,
        151, -1, 16, -1, 18, 19, 20, 21, 22, 23, 24, -1, -1, -1, -1, -1, 30, 31, 32, 33, 34, 35,
        36, -1, -1, 39, -1, -1, -1, -1, -1, -1, 46, -1, -1, 49, 50, 51, 52, 53, 54, 55, 56, 57, -1,
        59, 60, 61, 62, 63, 64, 65, -1, -1, -1, -1, -1, -1, -1, -1, -1, 75, 76, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, 90, 91, -1, -1, -1, -1, -1, -1, 98, -1, -1, 101, 102, -1,
        104, 105, -1, 107, -1, -1, 110, 111, 112, 113, 114, 115, 116, 117, 118, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 3, 4, 5, -1, 7, -1, 146,
        147, 11, 12, -1, 151, -1, 16, -1, 18, 19, 20, 21, 22, 23, 24, -1, -1, -1, -1, -1, 30, 31,
        32, 33, 34, 35, 36, -1, -1, 39, -1, -1, -1, -1, -1, -1, 46, -1, -1, 49, 50, 51, 52, 53, 54,
        55, 56, 57, -1, 59, 60, 61, 62, 63, 64, 65, -1, -1, -1, -1, -1, -1, -1, -1, -1, 75, 76, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 90, 91, -1, -1, -1, -1, -1, -1, 98, -1, -1,
        101, 102, -1, 104, 105, -1, 107, -1, -1, 110, 111, 112, 113, 114, 115, 116, 117, 118, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 3, 4, 5,
        -1, 7, -1, 146, 147, 11, 12, -1, 151, -1, 16, -1, 18, 19, 20, 21, 22, 23, 24, -1, -1, -1,
        -1, -1, 30, 31, 32, 33, 34, 35, 36, -1, -1, 39, -1, -1, -1, -1, -1, -1, 46, -1, -1, 49, 50,
        51, 52, 53, 54, 55, 56, 57, -1, 59, 60, 61, 62, 63, 64, 65, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, 75, 76, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 90, 91, -1, -1, -1, -1, -1,
        -1, 98, -1, -1, 101, 102, -1, 104, 105, -1, 107, -1, -1, 110, 111, 112, 113, 114, 115, 116,
        117, 118, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, 3, 4, 5, -1, 7, -1, 146, 147, 11, 12, -1, 151, -1, 16, -1, 18, 19, 20, 21, 22, 23, 24,
        -1, -1, -1, -1, -1, 30, 31, 32, 33, 34, 35, 36, -1, -1, 39, -1, -1, -1, -1, -1, -1, 46, -1,
        -1, 49, 50, 51, 52, 53, 54, 55, 56, 57, -1, 59, 60, 61, 62, 63, 64, 65, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, 75, 76, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 90, 91, -1, -1,
        -1, -1, -1, -1, 98, -1, -1, 101, 102, -1, 104, 105, -1, 107, -1, -1, 110, 111, 112, 113,
        114, 115, 116, 117, 118, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, 3, 4, 5, -1, 7, -1, 146, 147, 11, 12, -1, 151, -1, 16, -1, 18, 19, 20,
        21, 22, 23, 24, -1, -1, -1, -1, -1, 30, 31, 32, 33, 34, 35, 36, -1, -1, 39, -1, -1, -1, -1,
        -1, -1, 46, -1, -1, 49, 50, 51, 52, 53, 54, 55, 56, 57, -1, 59, 60, 61, 62, 63, 64, 65, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, 75, 76, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        90, 91, -1, -1, -1, -1, -1, -1, 98, -1, -1, 101, 102, -1, 104, 105, -1, -1, -1, -1, 110,
        111, 112, 113, 114, 115, 116, 117, 118, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, 3, 4, 5, -1, 7, -1, 146, 147, 11, 12, -1, 151, -1, 16, -1,
        18, 19, 20, 21, 22, 23, 24, -1, -1, -1, -1, -1, 30, 31, 32, 33, 34, 35, 36, -1, -1, 39, -1,
        -1, -1, -1, -1, -1, 46, -1, -1, 49, 50, 51, 52, 53, 54, 55, 56, 57, -1, 59, 60, 61, 62, 63,
        64, 65, -1, -1, -1, -1, -1, -1, -1, -1, -1, 75, 76, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, 90, 91, -1, -1, -1, -1, -1, -1, 98, -1, -1, 101, 102, -1, 104, 105, -1, -1, -1,
        -1, 110, 111, 112, 113, 114, 115, 116, 117, 118, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 3, 4, 5, -1, 7, -1, 146, 147, 11, 12, -1, 151,
        -1, 16, -1, 18, 19, 20, 21, 22, 23, 24, -1, -1, -1, -1, -1, 30, 31, 32, 33, 34, 35, 36, -1,
        -1, 39, -1, -1, -1, -1, -1, -1, 46, -1, -1, 49, 50, 51, 52, 53, 54, 55, 56, 57, -1, 59, 60,
        61, 62, 63, 64, 65, -1, -1, -1, -1, -1, -1, -1, -1, -1, 75, 76, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, 90, 91, -1, -1, -1, -1, -1, -1, 98, -1, -1, 101, 102, -1, 104, 105,
        -1, -1, -1, -1, 110, 111, 112, 113, 114, 115, 116, 117, 118, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 3, 4, 5, -1, 7, -1, 146, 147, 11,
        12, -1, 151, -1, 16, -1, 18, 19, 20, 21, 22, 23, 24, -1, -1, -1, -1, -1, 30, 31, 32, 33,
        34, 35, 36, -1, -1, 39, -1, -1, -1, -1, -1, -1, 46, -1, -1, 49, 50, 51, 52, 53, 54, 55, 56,
        57, -1, 59, 60, 61, 62, 63, 64, 65, -1, -1, -1, -1, -1, -1, -1, -1, -1, 75, 76, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 90, 91, -1, -1, -1, -1, -1, -1, 98, -1, -1, 101,
        102, -1, 104, 105, -1, -1, -1, -1, 110, 111, 112, 113, 114, 115, 116, 117, 118, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 3, 4, 5, -1, 7, -1,
        146, 147, 11, 12, -1, 151, -1, 16, -1, 18, 19, 20, 21, 22, 23, 24, -1, -1, -1, -1, -1, 30,
        31, 32, 33, 34, 35, 36, -1, -1, 39, -1, -1, -1, -1, -1, -1, 46, -1, -1, 49, 50, 51, 52, 53,
        54, 55, 56, 57, -1, 59, 60, 61, 62, 63, 64, 65, -1, -1, -1, -1, -1, -1, -1, -1, -1, 75, 76,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 90, 91, -1, -1, -1, -1, -1, -1, 98, -1,
        -1, 101, 102, -1, 104, 105, -1, -1, -1, -1, 110, 111, 112, 113, 114, 115, 116, 117, 118,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 3, 4,
        5, -1, 7, -1, 146, 147, 11, 12, -1, 151, -1, 16, -1, 18, 19, 20, 21, 22, 23, 24, -1, -1,
        -1, -1, -1, 30, 31, 32, 33, 34, 35, 36, -1, -1, 39, -1, -1, -1, -1, -1, -1, 46, -1, -1, 49,
        50, 51, 52, 53, 54, 55, 56, 57, -1, 59, 60, 61, 62, 63, 64, 65, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, 98, -1, -1, 101, 102, -1, 104, 105, -1, 107, -1, -1, 110, 111, 112, 113, 114, 115,
        116, 117, 118, -1, -1, -1, -1, -1, -1, 3, 4, 5, -1, 7, -1, -1, -1, 11, 12, -1, -1, -1, 16,
        -1, 18, 19, 20, 21, 22, 23, 24, -1, -1, -1, -1, 151, 30, 31, 32, 33, 34, 35, 36, -1, -1,
        39, -1, -1, -1, -1, -1, -1, 46, -1, -1, 49, 50, 51, 52, 53, 54, 55, 56, 57, -1, 59, 60, 61,
        62, 63, 64, 65, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 98, -1, -1, 101, 102, -1, 104, 105, -1,
        107, -1, -1, 110, 111, 112, 113, 114, 115, 116, 117, 118, -1, -1, -1, -1, -1, -1, 3, 4, 5,
        -1, 7, -1, -1, -1, 11, 12, -1, -1, -1, 16, -1, 18, 19, 20, 21, 22, 23, 24, -1, -1, -1, -1,
        151, 30, 31, 32, 33, 34, 35, 36, -1, -1, 39, -1, -1, -1, -1, -1, -1, 46, -1, -1, 49, 50,
        51, 52, 53, 54, 55, 56, 57, -1, 59, 60, 61, 62, 63, 64, 65, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 94, -1, -1,
        -1, 98, -1, -1, 101, 102, -1, 104, 105, -1, -1, -1, -1, 110, 111, 112, 113, 114, 115, 116,
        117, 118, -1, -1, -1, -1, -1, -1, 3, 4, 5, -1, 7, -1, -1, -1, 11, 12, -1, -1, -1, 16, -1,
        18, 19, 20, 21, 22, 23, 24, -1, -1, -1, -1, 151, 30, 31, 32, 33, 34, 35, 36, -1, -1, 39,
        -1, -1, -1, -1, -1, -1, 46, -1, -1, 49, 50, 51, 52, 53, 54, 55, 56, 57, -1, 59, 60, 61, 62,
        63, 64, 65, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 98, -1, -1, 101, 102, -1, 104, 105, -1, -1,
        -1, -1, 110, 111, 112, 113, 114, 115, 116, 117, 118, -1, -1, -1, -1, -1, -1, 125, 3, 4, 5,
        -1, 7, -1, -1, -1, 11, 12, -1, -1, -1, 16, -1, 18, 19, 20, 21, 22, 23, 24, -1, -1, -1, 151,
        -1, 30, 31, 32, 33, 34, 35, 36, -1, -1, 39, -1, -1, -1, -1, -1, -1, 46, -1, -1, 49, 50, 51,
        52, 53, 54, 55, 56, 57, -1, 59, 60, 61, 62, 63, 64, 65, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        98, -1, -1, 101, 102, -1, 104, 105, -1, -1, -1, -1, 110, 111, 112, 113, 114, 115, 116, 117,
        118, -1, -1, -1, -1, -1, -1, 3, 4, 5, -1, 7, -1, -1, -1, 11, 12, -1, -1, -1, 16, -1, 18,
        19, 20, 21, 22, 23, 24, -1, -1, -1, -1, 151, 30, 31, 32, 33, 34, 35, 36, -1, -1, 39, -1,
        -1, -1, -1, -1, -1, 46, -1, -1, 49, 50, 51, 52, 53, 54, 55, 56, 57, -1, 59, 60, 61, 62, 63,
        64, 65, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 98, -1, -1, 101, 102, -1, 104, 105, -1, -1, -1,
        -1, 110, 111, 112, 113, 114, 115, 116, 117, 118, -1, -1, -1, -1, -1, -1, 3, 4, 5, -1, 7,
        -1, -1, -1, 11, 12, -1, -1, -1, 16, -1, 18, 19, 20, 21, 22, 23, 24, -1, -1, -1, -1, 151,
        30, 31, 32, 33, 34, 35, 36, -1, -1, 39, -1, -1, -1, -1, -1, -1, 46, -1, -1, 49, 50, 51, 52,
        53, 54, 55, 56, 57, -1, 59, 60, 61, 62, 63, 64, 65, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 98,
        -1, -1, 101, 102, -1, 104, 105, -1, -1, -1, -1, 110, 111, 112, 113, 114, 115, 116, 117,
        118, -1, -1, -1, -1, -1, -1, 3, 4, 5, -1, 7, -1, -1, -1, 11, 12, -1, -1, -1, 16, -1, 18,
        19, 20, 21, 22, 23, 24, -1, -1, -1, -1, 151, 30, 31, 32, 33, 34, 35, 36, -1, -1, 39, -1,
        -1, -1, -1, -1, -1, 46, -1, -1, 49, 50, 51, 52, 53, 54, 55, 56, 57, -1, 59, 60, 61, 62, 63,
        64, 65, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 98, -1, -1, 101, 102, -1, 104, 105, -1, -1, -1,
        -1, 110, 111, 112, 113, 114, 115, 116, 117, 118, -1, -1, -1, -1, -1, -1, 3, 4, 5, 6, 7, 8,
        9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, -1, -1, 151, 30, 31,
        32, 33, 34, 35, 36, 37, 38, 39, -1, -1, -1, -1, -1, 45, 46, 47, 48, 49, 50, 51, 52, 53, 54,
        55, 56, 57, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 75, 76, 77,
        78, 79, 80, 81, 82, 83, -1, -1, 86, 87, -1, -1, -1, -1, 92, 93, 94, 95, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, 107, 108, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, 130, 131, 132, 133, 134, 135, 136, -1, -1, -1, -1, 141, 142,
        143, 144, 145, 146, 147, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20,
        21, 22, 23, 24, 25, 26, -1, -1, -1, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, -1, -1, -1, -1,
        -1, 45, 46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, 75, 76, 77, 78, 79, 80, 81, 82, 83, -1, -1, 86, 87, -1, -1,
        -1, -1, 92, 93, 94, 95, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 107, 108, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 130, 131, 132, 133,
        134, 135, -1, -1, -1, -1, -1, 141, 142, 143, 144, 145, 146, 147, 3, 4, 5, 6, 7, 8, 9, 10,
        11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, -1, -1, -1, 30, 31, 32, 33,
        34, 35, 36, 37, 38, 39, -1, -1, -1, -1, -1, 45, 46, 47, 48, 49, 50, 51, 52, 53, 54, -1, 56,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 75, 76, 77, 78, 79,
        80, 81, 82, 83, -1, -1, 86, 87, -1, -1, -1, -1, 92, 93, 94, 95, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, 107, 108, -1, -1, 111, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, 130, 131, 132, 133, 134, 135, -1, -1, -1, -1, -1, 141, 142, 143, 144,
        145, 146, 147, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23,
        24, 25, 26, -1, -1, -1, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, -1, -1, -1, -1, -1, 45, 46,
        47, 48, 49, 50, 51, 52, 53, -1, -1, 56, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, 75, 76, 77, 78, 79, 80, 81, 82, 83, -1, -1, 86, 87, -1, -1, -1, -1, 92,
        93, 94, 95, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 107, 108, -1, -1, 111, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 130, 131, 132, 133, 134, 135,
        -1, -1, -1, -1, -1, 141, 142, 143, 144, 145, 146, 147, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13,
        14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, -1, -1, -1, 30, 31, 32, 33, 34, 35, 36,
        37, 38, 39, -1, -1, -1, -1, -1, 45, 46, 47, 48, 49, 50, 51, 52, 53, -1, -1, 56, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 75, 76, 77, 78, 79, 80, 81, 82,
        83, -1, -1, 86, 87, -1, -1, -1, -1, 92, 93, 94, 95, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, 107, 108, -1, -1, -1, -1, -1, -1, 44, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, 130, 131, 132, 133, 134, 135, 44, -1, -1, -1, -1, 141, 142, 143, 144, 145, 146,
        147, 77, 78, 79, 80, 81, 82, 83, 84, 85, 86, 87, 88, 89, -1, -1, -1, -1, 94, 95, -1, -1,
        77, 78, 79, 80, 81, 82, 83, 84, 85, 86, 87, 88, 89, -1, -1, -1, -1, 94, 95, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, 130, 131, 132, 133, -1, 135, -1, -1, -1, -1, -1, 141,
        142, 143, 144, 145, -1, -1, -1, 149, -1, 130, 131, 132, 133, -1, 135, 52, 53, -1, -1, 56,
        141, 142, 143, 144, 145, -1, -1, -1, 149, -1, -1, -1, -1, -1, -1, -1, -1, -1, 75, 76, 77,
        78, 79, 80, 81, 82, 83, -1, -1, 86, 87, -1, -1, -1, -1, 92, 93, 94, 95, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, 107, 108, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, 52, 53, -1, -1, 56, 130, 131, 132, 133, 134, 135, 136, -1, -1, -1, -1, 141, 142,
        143, 144, 145, 146, 147, 75, 76, 77, 78, 79, 80, 81, 82, 83, -1, -1, 86, 87, -1, -1, -1,
        -1, 92, 93, 94, 95, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 107, 108, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 52, 53, -1, -1, 56, 130, 131, 132, 133,
        134, 135, 136, -1, -1, -1, -1, 141, 142, 143, 144, 145, 146, 147, 75, 76, 77, 78, 79, 80,
        81, 82, 83, -1, -1, 86, 87, -1, -1, -1, -1, 92, 93, 94, 95, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, 107, 108, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 52,
        53, -1, -1, 56, 130, 131, 132, 133, 134, 135, 136, -1, -1, -1, -1, 141, 142, 143, 144, 145,
        146, 147, 75, 76, 77, 78, 79, 80, 81, 82, 83, -1, -1, 86, 87, -1, -1, -1, -1, 92, 93, 94,
        95, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 107, 108, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, 52, 53, -1, -1, 56, 130, 131, 132, 133, 134, 135, 136, -1,
        -1, -1, -1, 141, 142, 143, 144, 145, 146, 147, 75, 76, 77, 78, 79, 80, 81, 82, 83, -1, -1,
        86, 87, -1, -1, -1, -1, 92, 93, 94, 95, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 107,
        108, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 52, 53, -1, -1, 56,
        130, 131, 132, 133, 134, 135, 136, -1, -1, -1, -1, 141, 142, 143, 144, 145, 146, 147, 75,
        76, 77, 78, 79, 80, 81, 82, 83, -1, -1, 86, 87, -1, -1, -1, -1, 92, 93, 94, 95, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, 107, 108, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, 52, 53, -1, -1, 56, 130, 131, 132, 133, 134, 135, 136, -1, -1, -1, -1, 141,
        142, 143, 144, 145, 146, 147, 75, 76, 77, 78, 79, 80, 81, 82, 83, -1, -1, 86, 87, -1, -1,
        -1, -1, 92, 93, 94, 95, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 107, 108, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 52, 53, -1, -1, 56, 130, 131, 132, 133,
        134, 135, 136, -1, -1, -1, -1, 141, 142, 143, 144, 145, 146, 147, 75, 76, 77, 78, 79, 80,
        81, 82, 83, -1, -1, 86, 87, -1, -1, -1, -1, 92, 93, 94, 95, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, 107, 108, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 52,
        53, -1, -1, 56, 130, 131, 132, 133, 134, 135, 136, -1, -1, -1, -1, 141, 142, 143, 144, 145,
        146, 147, 75, 76, 77, 78, 79, 80, 81, 82, 83, -1, -1, 86, 87, -1, -1, -1, -1, 92, 93, 94,
        95, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 107, 108, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, 52, 53, -1, -1, 56, 130, 131, 132, 133, 134, 135, 136, -1,
        -1, -1, -1, 141, 142, 143, 144, 145, 146, 147, 75, 76, 77, 78, 79, 80, 81, 82, 83, -1, -1,
        86, 87, -1, -1, -1, -1, 92, 93, 94, 95, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 107,
        108, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 52, 53, -1, -1, 56,
        130, 131, 132, 133, 134, 135, 136, -1, -1, -1, -1, 141, 142, 143, 144, 145, 146, 147, 75,
        76, 77, 78, 79, 80, 81, 82, 83, -1, -1, 86, 87, -1, -1, -1, -1, 92, 93, 94, 95, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, 107, 108, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, 52, 53, -1, -1, 56, 130, 131, 132, 133, 134, 135, 136, -1, -1, -1, -1, 141,
        142, 143, 144, 145, 146, 147, 75, 76, 77, 78, 79, 80, 81, 82, 83, -1, -1, 86, 87, -1, -1,
        -1, -1, 92, 93, 94, 95, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 107, 108, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 52, 53, -1, -1, 56, 130, 131, 132, 133,
        134, 135, 136, -1, -1, -1, -1, 141, 142, 143, 144, 145, 146, 147, 75, 76, 77, 78, 79, 80,
        81, 82, 83, -1, -1, 86, 87, -1, -1, -1, -1, 92, 93, 94, 95, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, 107, 108, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 52,
        53, -1, -1, 56, 130, 131, 132, 133, 134, 135, 136, -1, -1, -1, -1, 141, 142, 143, 144, 145,
        146, 147, 75, 76, 77, 78, 79, 80, 81, 82, 83, -1, -1, 86, 87, -1, -1, -1, -1, 92, 93, 94,
        95, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 107, 108, 77, 78, 79, 80, 81, 82, 83, 84,
        85, 86, 87, 88, 89, -1, -1, -1, -1, 94, 95, -1, -1, 130, 131, 132, 133, 134, 135, 136, -1,
        -1, -1, -1, 141, 142, 143, 144, 145, 146, 147, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, 130, 131, 132, 133, -1, 135, -1, -1, -1, -1, -1, 141, 142, 143, 144, 145, -1,
        -1, -1, 149, 77, 78, 79, 80, 81, 82, 83, 84, 85, 86, 87, 88, 89, -1, -1, -1, -1, 94, 95,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 130, 131, 132, 133, -1, 135, -1, -1, -1, -1,
        -1, 141, 142, 143, 144, 145,
    ];

    /* YYSTOS[STATE-NUM] -- The symbol kind of the accessing symbol of
    state STATE-NUM.  */
    #[allow(non_upper_case_globals)]
    const yystos_: &'static [i32] = &[
        0, 154, 155, 0, 1, 3, 4, 5, 6, 7, 11, 12, 16, 18, 19, 20, 21, 22, 23, 24, 30, 31, 32, 33,
        34, 35, 36, 39, 45, 46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 59, 60, 61, 62, 63, 64,
        65, 75, 76, 90, 91, 98, 101, 102, 104, 105, 107, 110, 111, 112, 113, 114, 115, 116, 117,
        118, 146, 147, 151, 156, 157, 158, 165, 167, 169, 171, 175, 176, 181, 182, 185, 186, 187,
        189, 190, 191, 193, 194, 203, 206, 221, 230, 231, 232, 233, 234, 235, 236, 237, 238, 239,
        240, 249, 272, 282, 283, 332, 333, 334, 335, 336, 337, 338, 341, 343, 344, 358, 359, 361,
        362, 363, 365, 366, 367, 368, 369, 407, 421, 158, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14,
        15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 45,
        46, 47, 48, 49, 50, 51, 52, 53, 56, 75, 76, 77, 78, 79, 80, 81, 82, 83, 86, 87, 92, 93, 94,
        95, 107, 108, 130, 131, 132, 133, 134, 135, 141, 142, 143, 144, 145, 146, 147, 197, 198,
        199, 201, 202, 358, 39, 58, 98, 101, 107, 108, 109, 112, 147, 169, 186, 194, 203, 207, 213,
        216, 218, 230, 365, 366, 368, 369, 405, 406, 213, 136, 214, 215, 136, 210, 214, 136, 140,
        414, 54, 198, 414, 126, 159, 126, 21, 22, 31, 32, 175, 176, 185, 203, 230, 249, 203, 203,
        203, 56, 1, 47, 101, 161, 162, 163, 165, 188, 189, 421, 103, 271, 208, 218, 405, 421, 207,
        404, 405, 421, 46, 98, 125, 151, 175, 176, 193, 221, 230, 365, 366, 369, 273, 54, 55, 57,
        197, 347, 360, 347, 348, 349, 139, 139, 139, 139, 203, 181, 203, 363, 138, 140, 413, 419,
        420, 40, 41, 42, 43, 44, 37, 38, 136, 372, 373, 374, 375, 421, 372, 374, 26, 126, 210, 214,
        241, 284, 28, 242, 280, 129, 125, 101, 107, 190, 129, 25, 77, 78, 79, 80, 81, 82, 83, 84,
        85, 86, 87, 88, 89, 94, 95, 100, 130, 131, 132, 133, 135, 141, 142, 143, 144, 145, 149,
        205, 205, 68, 96, 97, 128, 411, 222, 171, 178, 178, 179, 180, 179, 178, 413, 420, 98, 187,
        194, 230, 254, 365, 366, 369, 52, 56, 94, 98, 195, 196, 230, 365, 366, 369, 196, 33, 34,
        35, 36, 49, 50, 51, 52, 56, 136, 174, 197, 367, 402, 213, 97, 411, 412, 284, 335, 99, 99,
        125, 207, 56, 207, 207, 207, 347, 129, 100, 125, 217, 421, 97, 128, 411, 99, 99, 125, 217,
        182, 186, 213, 414, 415, 213, 91, 182, 212, 213, 218, 379, 405, 421, 171, 415, 171, 54, 64,
        65, 166, 136, 204, 156, 161, 372, 372, 97, 411, 99, 165, 164, 188, 103, 413, 420, 415, 161,
        137, 125, 140, 418, 125, 418, 127, 418, 414, 56, 190, 192, 363, 373, 125, 97, 128, 411,
        274, 66, 119, 121, 122, 350, 119, 119, 350, 67, 350, 339, 345, 342, 346, 77, 138, 158, 178,
        178, 178, 178, 165, 171, 171, 52, 54, 55, 56, 57, 58, 77, 91, 101, 107, 108, 109, 131, 143,
        259, 320, 376, 378, 379, 380, 381, 382, 383, 384, 385, 386, 389, 390, 391, 392, 393, 396,
        397, 398, 399, 400, 129, 160, 161, 378, 129, 160, 285, 106, 183, 286, 281, 107, 181, 207,
        218, 219, 220, 188, 125, 193, 125, 167, 170, 181, 194, 203, 207, 209, 220, 230, 369, 173,
        203, 203, 203, 203, 203, 203, 203, 203, 203, 203, 203, 203, 203, 172, 203, 203, 203, 203,
        203, 203, 203, 203, 203, 203, 203, 52, 53, 56, 201, 210, 407, 408, 409, 182, 212, 218, 52,
        53, 56, 201, 210, 408, 160, 13, 250, 419, 250, 161, 178, 161, 413, 226, 56, 97, 128, 411,
        25, 171, 52, 56, 195, 1, 133, 370, 97, 128, 411, 229, 403, 68, 97, 410, 52, 56, 210, 408,
        170, 203, 209, 170, 209, 200, 124, 207, 107, 207, 216, 405, 52, 56, 212, 52, 56, 406, 415,
        415, 103, 415, 415, 125, 415, 125, 415, 198, 224, 203, 127, 127, 129, 129, 408, 408, 209,
        159, 415, 163, 223, 405, 125, 192, 52, 56, 212, 52, 56, 136, 276, 378, 352, 351, 119, 340,
        350, 66, 119, 119, 340, 66, 119, 203, 101, 107, 255, 256, 257, 258, 381, 125, 401, 421,
        415, 260, 261, 125, 377, 207, 125, 401, 34, 52, 125, 377, 52, 125, 377, 52, 39, 168, 186,
        203, 10, 248, 8, 243, 328, 421, 419, 186, 203, 248, 287, 288, 184, 289, 290, 289, 207, 125,
        44, 415, 192, 125, 44, 129, 44, 97, 128, 411, 52, 56, 58, 90, 91, 98, 101, 104, 105, 107,
        112, 135, 272, 299, 300, 301, 302, 305, 310, 311, 312, 315, 316, 317, 318, 319, 320, 321,
        322, 323, 324, 325, 326, 327, 332, 333, 336, 337, 338, 341, 343, 344, 366, 390, 299, 414,
        99, 99, 210, 214, 414, 416, 416, 125, 99, 99, 210, 211, 214, 421, 248, 161, 13, 161, 248,
        27, 251, 419, 248, 25, 225, 294, 17, 245, 292, 52, 56, 212, 52, 56, 179, 228, 419, 371,
        227, 52, 56, 195, 212, 160, 171, 177, 211, 214, 198, 207, 207, 217, 99, 99, 416, 99, 99,
        379, 405, 171, 39, 103, 418, 190, 416, 378, 275, 353, 54, 55, 57, 357, 369, 139, 350, 139,
        139, 139, 257, 381, 125, 415, 125, 400, 207, 129, 376, 383, 396, 398, 386, 390, 392, 384,
        393, 398, 382, 384, 414, 44, 44, 207, 220, 329, 421, 9, 15, 244, 246, 331, 421, 44, 44,
        127, 130, 266, 267, 421, 287, 248, 266, 248, 107, 207, 165, 192, 165, 203, 52, 56, 212, 52,
        56, 323, 323, 56, 195, 307, 300, 308, 309, 310, 311, 314, 416, 306, 414, 417, 52, 347, 52,
        54, 55, 57, 101, 364, 100, 125, 130, 125, 125, 300, 88, 89, 97, 128, 136, 303, 304, 52,
        150, 170, 209, 170, 209, 183, 137, 99, 170, 209, 170, 209, 183, 14, 246, 247, 252, 253,
        421, 253, 295, 292, 248, 107, 207, 291, 248, 416, 161, 419, 178, 160, 416, 248, 415, 174,
        284, 280, 99, 415, 125, 415, 414, 268, 414, 29, 123, 277, 354, 415, 255, 258, 256, 125,
        377, 125, 377, 401, 125, 377, 125, 377, 377, 186, 203, 203, 203, 100, 330, 421, 161, 161,
        203, 203, 259, 262, 265, 268, 382, 384, 385, 387, 388, 394, 395, 398, 400, 161, 127, 160,
        207, 416, 300, 416, 300, 312, 314, 416, 125, 112, 315, 127, 124, 178, 324, 308, 312, 305,
        313, 314, 317, 321, 323, 323, 195, 416, 415, 308, 311, 315, 308, 311, 315, 203, 170, 209,
        161, 178, 248, 248, 298, 299, 248, 207, 125, 250, 248, 160, 419, 248, 103, 138, 279, 278,
        355, 125, 125, 384, 398, 384, 384, 44, 98, 194, 230, 365, 366, 369, 250, 331, 401, 268,
        130, 260, 125, 263, 264, 98, 230, 125, 401, 125, 263, 125, 263, 415, 125, 125, 347, 417,
        415, 125, 125, 415, 415, 415, 416, 416, 416, 250, 250, 40, 41, 107, 207, 161, 248, 52, 269,
        270, 380, 160, 161, 356, 256, 377, 125, 377, 377, 377, 203, 56, 97, 128, 411, 161, 130,
        230, 262, 395, 398, 56, 97, 387, 392, 384, 394, 398, 384, 313, 313, 312, 314, 161, 296,
        178, 178, 207, 253, 292, 293, 125, 414, 248, 127, 161, 384, 52, 56, 212, 52, 56, 328, 125,
        263, 125, 263, 52, 56, 401, 125, 263, 125, 263, 263, 125, 252, 161, 270, 120, 377, 416,
        384, 398, 384, 384, 253, 294, 297, 263, 125, 263, 263, 263, 384, 263,
    ];

    /* YYR1[RULE-NUM] -- Symbol kind of the left-hand side of rule RULE-NUM.  */
    #[allow(non_upper_case_globals)]
    const yyr1_: &'static [i32] = &[
        0, 153, 155, 154, 156, 157, 157, 157, 157, 158, 158, 159, 160, 160, 161, 162, 162, 162,
        162, 163, 164, 163, 166, 165, 165, 165, 165, 165, 165, 165, 165, 165, 165, 165, 165, 165,
        165, 165, 165, 165, 167, 167, 167, 167, 167, 167, 167, 167, 167, 168, 168, 169, 169, 169,
        169, 169, 170, 170, 170, 171, 171, 171, 171, 171, 172, 171, 173, 171, 171, 174, 175, 177,
        176, 178, 180, 179, 181, 181, 182, 182, 184, 183, 185, 186, 186, 186, 186, 186, 186, 186,
        186, 186, 186, 186, 187, 187, 188, 188, 189, 189, 189, 189, 189, 189, 189, 189, 189, 189,
        190, 190, 191, 191, 192, 192, 193, 193, 193, 193, 193, 193, 193, 193, 193, 194, 194, 194,
        194, 194, 194, 194, 194, 194, 195, 195, 196, 196, 196, 197, 197, 197, 197, 197, 198, 198,
        199, 200, 199, 201, 201, 201, 201, 201, 201, 201, 201, 201, 201, 201, 201, 201, 201, 201,
        201, 201, 201, 201, 201, 201, 201, 201, 201, 201, 201, 201, 201, 201, 201, 202, 202, 202,
        202, 202, 202, 202, 202, 202, 202, 202, 202, 202, 202, 202, 202, 202, 202, 202, 202, 202,
        202, 202, 202, 202, 202, 202, 202, 202, 202, 202, 202, 202, 202, 202, 202, 202, 202, 202,
        202, 202, 203, 203, 203, 203, 203, 203, 203, 203, 203, 203, 203, 203, 203, 203, 203, 203,
        203, 203, 203, 203, 203, 203, 203, 203, 203, 203, 203, 203, 203, 203, 203, 203, 203, 203,
        203, 203, 203, 203, 203, 203, 204, 203, 203, 203, 203, 203, 203, 203, 203, 205, 205, 205,
        205, 206, 206, 207, 208, 208, 208, 208, 209, 209, 210, 210, 210, 210, 211, 211, 212, 212,
        212, 212, 212, 213, 213, 213, 213, 213, 213, 215, 214, 216, 216, 217, 217, 218, 218, 218,
        218, 218, 218, 219, 219, 220, 220, 220, 221, 221, 221, 221, 221, 221, 221, 221, 221, 221,
        221, 222, 221, 221, 223, 221, 221, 221, 221, 221, 221, 221, 221, 221, 221, 221, 224, 221,
        221, 221, 221, 221, 221, 221, 221, 221, 221, 221, 225, 221, 226, 221, 221, 221, 227, 221,
        228, 221, 229, 221, 221, 221, 221, 221, 221, 221, 230, 231, 232, 233, 234, 235, 236, 237,
        238, 239, 240, 241, 242, 243, 244, 245, 246, 247, 248, 249, 250, 250, 250, 251, 251, 252,
        252, 253, 253, 254, 254, 255, 255, 256, 256, 257, 257, 257, 257, 257, 258, 258, 259, 259,
        261, 260, 262, 262, 262, 262, 263, 263, 264, 265, 265, 265, 265, 265, 265, 265, 265, 265,
        265, 265, 265, 265, 265, 265, 266, 266, 267, 267, 268, 268, 269, 269, 270, 270, 271, 273,
        274, 275, 272, 276, 276, 278, 277, 279, 277, 281, 280, 282, 282, 282, 282, 282, 283, 283,
        283, 283, 283, 283, 283, 283, 283, 283, 285, 284, 286, 284, 288, 287, 290, 289, 291, 291,
        291, 291, 292, 293, 293, 295, 296, 294, 297, 297, 298, 298, 298, 299, 299, 299, 299, 299,
        299, 300, 301, 301, 302, 302, 303, 304, 305, 305, 305, 305, 305, 305, 305, 305, 305, 305,
        305, 305, 305, 306, 305, 305, 307, 305, 308, 308, 308, 308, 308, 308, 309, 309, 310, 310,
        311, 312, 312, 313, 313, 314, 315, 315, 315, 315, 316, 316, 317, 317, 318, 318, 319, 319,
        320, 321, 321, 322, 322, 322, 322, 322, 322, 322, 322, 322, 322, 323, 323, 323, 323, 323,
        323, 323, 323, 323, 323, 324, 325, 325, 326, 327, 327, 327, 328, 328, 329, 329, 329, 330,
        330, 331, 331, 332, 332, 333, 334, 334, 334, 335, 336, 337, 338, 339, 339, 340, 340, 341,
        342, 342, 343, 344, 345, 345, 346, 346, 347, 347, 348, 348, 349, 349, 350, 351, 350, 352,
        353, 354, 355, 356, 350, 357, 357, 357, 357, 358, 358, 359, 360, 360, 360, 360, 361, 362,
        362, 363, 363, 363, 363, 364, 364, 364, 365, 365, 365, 365, 365, 366, 366, 366, 366, 366,
        366, 366, 367, 367, 368, 368, 369, 369, 371, 370, 370, 370, 372, 372, 373, 374, 375, 374,
        376, 376, 376, 376, 376, 377, 377, 378, 378, 378, 378, 378, 378, 378, 378, 378, 378, 378,
        378, 378, 378, 378, 379, 380, 380, 380, 380, 381, 381, 382, 383, 383, 384, 384, 385, 386,
        386, 387, 387, 388, 388, 389, 389, 390, 390, 391, 392, 392, 393, 394, 395, 395, 396, 396,
        397, 397, 398, 398, 399, 399, 400, 400, 401, 401, 402, 403, 402, 404, 404, 405, 405, 406,
        406, 406, 406, 406, 406, 407, 407, 407, 408, 408, 409, 409, 409, 410, 410, 411, 411, 412,
        412, 413, 413, 414, 414, 415, 416, 417, 418, 418, 418, 419, 419, 420, 420, 421,
    ];

    /* YYR2[RULE-NUM] -- Number of symbols on the right-hand side of rule RULE-NUM.  */
    #[allow(non_upper_case_globals)]
    const yyr2_: &'static [i32] = &[
        0, 2, 0, 2, 2, 1, 1, 3, 2, 1, 2, 3, 5, 3, 2, 1, 1, 3, 2, 1, 0, 3, 0, 4, 3, 3, 3, 2, 3, 3,
        3, 3, 3, 4, 1, 3, 3, 5, 3, 1, 3, 3, 6, 5, 5, 5, 5, 1, 3, 3, 5, 4, 6, 6, 4, 6, 1, 3, 1, 1,
        3, 3, 3, 2, 0, 4, 0, 4, 1, 1, 2, 0, 5, 1, 0, 3, 1, 1, 1, 4, 0, 4, 1, 2, 3, 4, 5, 4, 5, 2,
        2, 2, 2, 2, 1, 3, 1, 3, 1, 2, 3, 5, 2, 4, 2, 4, 1, 3, 1, 3, 2, 3, 1, 3, 1, 1, 4, 3, 3, 3,
        3, 2, 1, 1, 1, 4, 3, 3, 3, 3, 2, 1, 1, 1, 2, 1, 3, 1, 1, 1, 1, 1, 1, 1, 1, 0, 4, 1, 1, 1,
        1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
        1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
        1, 1, 1, 1, 1, 1, 1, 1, 3, 3, 6, 5, 5, 5, 5, 4, 3, 3, 3, 2, 2, 2, 2, 3, 3, 3, 3, 3, 3, 4,
        2, 2, 3, 3, 3, 3, 1, 3, 3, 3, 3, 3, 2, 2, 3, 3, 3, 3, 0, 4, 6, 4, 4, 6, 4, 6, 1, 1, 1, 1,
        1, 3, 3, 1, 1, 2, 4, 2, 1, 3, 3, 3, 5, 3, 1, 1, 1, 1, 2, 4, 2, 1, 1, 2, 2, 4, 1, 0, 2, 2,
        1, 2, 1, 1, 2, 1, 3, 4, 3, 1, 1, 3, 4, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 4, 2, 0, 5,
        3, 3, 2, 3, 3, 1, 4, 4, 3, 1, 0, 6, 4, 3, 2, 1, 2, 1, 6, 6, 4, 4, 0, 6, 0, 5, 5, 6, 0, 6,
        0, 7, 0, 5, 4, 4, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
        1, 1, 2, 1, 1, 1, 5, 1, 2, 1, 1, 1, 3, 1, 3, 1, 3, 5, 1, 3, 2, 1, 1, 1, 0, 2, 4, 2, 2, 1,
        2, 0, 1, 6, 8, 4, 6, 4, 2, 6, 2, 4, 6, 2, 4, 2, 4, 1, 1, 1, 3, 4, 1, 4, 1, 3, 1, 1, 0, 0,
        0, 0, 6, 4, 1, 0, 4, 0, 4, 0, 4, 2, 4, 3, 5, 5, 2, 4, 4, 3, 3, 3, 2, 1, 4, 4, 0, 4, 0, 4,
        0, 3, 0, 3, 1, 2, 3, 4, 5, 1, 1, 0, 0, 7, 1, 1, 1, 3, 3, 1, 2, 3, 1, 1, 1, 1, 3, 1, 3, 1,
        1, 1, 1, 1, 4, 4, 4, 3, 4, 4, 4, 3, 3, 3, 2, 0, 4, 2, 0, 4, 1, 1, 2, 2, 4, 1, 2, 3, 1, 3,
        5, 2, 1, 1, 3, 1, 3, 1, 2, 1, 1, 3, 2, 1, 1, 3, 2, 1, 2, 1, 1, 1, 3, 3, 2, 2, 1, 1, 1, 2,
        2, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 2, 2, 4, 2, 3, 1, 6, 1, 1, 1, 1, 2, 1, 2, 1, 1, 1, 1,
        1, 1, 2, 3, 3, 3, 4, 0, 3, 1, 2, 4, 0, 3, 4, 4, 0, 3, 0, 3, 0, 2, 0, 2, 0, 2, 1, 0, 3, 0,
        0, 0, 0, 0, 8, 1, 1, 1, 1, 1, 1, 2, 1, 1, 1, 1, 3, 1, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
        1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 4, 0, 2, 1, 1, 3, 1, 0, 3, 4, 2, 2, 1, 1, 2,
        0, 6, 8, 4, 6, 4, 6, 2, 4, 6, 2, 4, 2, 4, 1, 0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 3, 1, 3, 1, 2,
        1, 2, 1, 1, 3, 1, 3, 1, 1, 1, 2, 1, 3, 3, 1, 3, 1, 3, 1, 1, 2, 1, 1, 1, 2, 1, 2, 1, 1, 0,
        4, 1, 2, 1, 3, 3, 2, 1, 4, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 1, 0, 1, 2,
        2, 2, 0, 1, 1, 1, 1, 1, 2, 0,
    ];

    /* YYRLINE[YYN] -- Source line where rule number YYN was defined.  */
    #[allow(non_upper_case_globals)]
    const yyrline_: &'static [i32] = &[
        0, 355, 355, 355, 375, 384, 388, 392, 398, 404, 408, 417, 429, 453, 477, 486, 490, 494,
        500, 506, 511, 510, 521, 520, 531, 542, 553, 557, 566, 577, 588, 599, 610, 630, 645, 649,
        662, 679, 723, 733, 739, 749, 759, 774, 791, 808, 825, 842, 846, 858, 869, 891, 912, 938,
        975, 998, 1039, 1045, 1068, 1078, 1082, 1093, 1104, 1115, 1127, 1126, 1160, 1159, 1192,
        1198, 1216, 1228, 1227, 1248, 1256, 1256, 1274, 1278, 1284, 1288, 1304, 1303, 1323, 1329,
        1342, 1364, 1377, 1399, 1412, 1434, 1446, 1458, 1470, 1482, 1496, 1506, 1518, 1528, 1540,
        1544, 1550, 1557, 1569, 1576, 1588, 1601, 1612, 1625, 1638, 1642, 1654, 1658, 1666, 1670,
        1678, 1684, 1690, 1701, 1716, 1726, 1741, 1753, 1764, 1774, 1780, 1786, 1797, 1807, 1817,
        1827, 1839, 1850, 1860, 1864, 1870, 1876, 1882, 1894, 1898, 1902, 1906, 1911, 1917, 1923,
        1929, 1934, 1933, 1946, 1947, 1948, 1949, 1950, 1951, 1952, 1953, 1954, 1955, 1956, 1957,
        1958, 1959, 1960, 1961, 1962, 1963, 1964, 1965, 1966, 1967, 1968, 1969, 1970, 1971, 1972,
        1973, 1974, 1975, 1978, 1979, 1980, 1981, 1982, 1983, 1984, 1985, 1986, 1987, 1988, 1989,
        1990, 1991, 1992, 1993, 1994, 1995, 1996, 1997, 1998, 1999, 2000, 2001, 2002, 2003, 2004,
        2005, 2006, 2007, 2008, 2009, 2010, 2011, 2012, 2013, 2014, 2015, 2016, 2017, 2018, 2021,
        2031, 2041, 2056, 2073, 2090, 2107, 2124, 2140, 2150, 2166, 2182, 2196, 2210, 2223, 2236,
        2242, 2248, 2254, 2260, 2266, 2272, 2285, 2294, 2303, 2309, 2315, 2321, 2327, 2331, 2337,
        2343, 2349, 2355, 2365, 2376, 2385, 2391, 2397, 2408, 2420, 2419, 2437, 2452, 2473, 2494,
        2531, 2554, 2593, 2599, 2603, 2607, 2611, 2617, 2627, 2644, 2652, 2656, 2660, 2672, 2688,
        2694, 2719, 2729, 2740, 2761, 2777, 2787, 2800, 2804, 2808, 2812, 2819, 2835, 2841, 2846,
        2853, 2864, 2876, 2882, 2882, 2914, 2923, 2939, 2943, 2949, 2953, 2966, 2974, 2980, 2987,
        2995, 3001, 3007, 3013, 3021, 3036, 3040, 3044, 3048, 3052, 3056, 3060, 3064, 3068, 3072,
        3076, 3090, 3089, 3102, 3107, 3107, 3127, 3137, 3147, 3153, 3163, 3173, 3185, 3197, 3210,
        3222, 3235, 3234, 3252, 3263, 3274, 3296, 3300, 3317, 3321, 3340, 3359, 3375, 3392, 3391,
        3415, 3414, 3437, 3455, 3473, 3472, 3503, 3502, 3530, 3529, 3555, 3574, 3595, 3607, 3619,
        3631, 3645, 3653, 3659, 3666, 3672, 3678, 3684, 3690, 3696, 3709, 3722, 3729, 3735, 3741,
        3747, 3753, 3759, 3765, 3772, 3778, 3787, 3791, 3795, 3801, 3805, 3811, 3816, 3843, 3847,
        3855, 3859, 3865, 3871, 3883, 3887, 3895, 3899, 3905, 3917, 3921, 3934, 3940, 3948, 3952,
        3958, 3958, 3968, 3980, 3987, 3994, 4001, 4006, 4011, 4017, 4031, 4047, 4059, 4073, 4085,
        4089, 4103, 4121, 4133, 4147, 4154, 4166, 4173, 4185, 4191, 4197, 4204, 4218, 4238, 4242,
        4248, 4252, 4260, 4268, 4274, 4284, 4290, 4295, 4283, 4332, 4348, 4362, 4361, 4378, 4377,
        4397, 4396, 4416, 4429, 4443, 4458, 4481, 4505, 4520, 4535, 4550, 4563, 4578, 4593, 4607,
        4619, 4631, 4645, 4644, 4664, 4663, 4684, 4684, 4705, 4705, 4730, 4734, 4747, 4753, 4762,
        4777, 4781, 4789, 4800, 4788, 4828, 4832, 4839, 4843, 4848, 4855, 4859, 4870, 4882, 4888,
        4894, 4902, 4908, 4918, 4924, 4934, 4940, 4947, 4954, 4958, 4962, 4976, 4989, 5002, 5021,
        5035, 5048, 5061, 5080, 5092, 5102, 5114, 5113, 5131, 5142, 5141, 5159, 5168, 5172, 5184,
        5197, 5214, 5225, 5234, 5248, 5252, 5263, 5277, 5283, 5291, 5295, 5303, 5309, 5316, 5320,
        5324, 5330, 5334, 5342, 5351, 5361, 5367, 5375, 5388, 5403, 5414, 5418, 5434, 5438, 5454,
        5470, 5483, 5496, 5500, 5504, 5508, 5521, 5536, 5540, 5544, 5548, 5552, 5556, 5560, 5564,
        5568, 5574, 5580, 5590, 5608, 5621, 5641, 5647, 5657, 5663, 5691, 5697, 5701, 5705, 5711,
        5717, 5723, 5729, 5735, 5739, 5745, 5757, 5767, 5771, 5779, 5793, 5807, 5828, 5841, 5845,
        5855, 5859, 5867, 5880, 5883, 5893, 5905, 5918, 5921, 5932, 5935, 5946, 5949, 5958, 5961,
        5970, 5973, 5981, 5988, 5987, 5998, 6003, 6006, 6010, 6014, 5997, 6037, 6041, 6046, 6050,
        6062, 6063, 6066, 6075, 6076, 6077, 6078, 6081, 6090, 6094, 6105, 6111, 6117, 6123, 6131,
        6137, 6143, 6151, 6157, 6163, 6169, 6175, 6183, 6189, 6195, 6201, 6207, 6213, 6219, 6227,
        6233, 6241, 6247, 6255, 6261, 6270, 6269, 6283, 6290, 6297, 6301, 6308, 6327, 6331, 6331,
        6351, 6363, 6370, 6377, 6385, 6397, 6402, 6407, 6421, 6437, 6449, 6463, 6475, 6489, 6496,
        6508, 6522, 6529, 6541, 6548, 6560, 6565, 6570, 6576, 6580, 6584, 6588, 6594, 6598, 6608,
        6617, 6624, 6636, 6640, 6649, 6666, 6674, 6684, 6691, 6700, 6704, 6713, 6717, 6725, 6729,
        6735, 6752, 6764, 6777, 6791, 6805, 6809, 6817, 6821, 6829, 6833, 6839, 6852, 6865, 6869,
        6875, 6886, 6899, 6903, 6909, 6920, 6920, 6953, 6957, 6963, 6967, 6975, 6985, 6994, 7001,
        7013, 7019, 7027, 7031, 7035, 7041, 7045, 7051, 7055, 7059, 7065, 7069, 7075, 7079, 7085,
        7089, 7096, 7099, 7106, 7109, 7115, 7121, 7127, 7134, 7137, 7141, 7147, 7152, 7158, 7162,
        7169,
    ];

    // Report on the debug stream that the rule yyrule is going to be reduced.
    fn yy_reduce_print(&self, yyrule: i32, yystack: &YYStack) {
        if !(false) {
            return;
        }

        let yylno = Self::yyrline_[i32_to_usize(yyrule)];
        let yynrhs = Self::yyr2_[i32_to_usize(yyrule)];
        // Print the symbols being reduced, and their result.
        self.yycdebug(&format!(
            "Reducing stack by rule {} (line {}):",
            /* " fix */ yyrule - 1,
            yylno
        ));

        // The symbols being reduced.
        for yyi in 0..yynrhs {
            let state: usize = i32_to_usize(yystack.state_at(i32_to_usize(yynrhs - (yyi + 1))));
            self.yy_symbol_print(
                &format!("   ${} =", yyi + 1),
                SymbolKind::get(Self::yystos_[state]),
                yystack.borrow_value_at(i32_to_usize(yynrhs - (yyi + 1))),
                yystack.location_at(i32_to_usize(yynrhs - (yyi + 1))),
            );
        }
    }

    /* YYTRANSLATE_(TOKEN-NUM) -- Symbol number corresponding to TOKEN-NUM
    as returned by yylex, with out-of-bounds checking.  */
    fn yytranslate_(t: i32) -> &'static SymbolKind {
        // Last valid token kind.
        let code_max: i32 = 407;
        if t <= 0 {
            SymbolKind::get(0)
        } else if t <= code_max {
            let t = i32_to_usize(t);
            SymbolKind::get(Self::yytranslate_table_[t])
        } else {
            SymbolKind::get(2)
        }
    }
    #[allow(non_upper_case_globals)]
    const yytranslate_table_: &'static [i32] = &[
        0, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2,
        2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2,
        2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2,
        2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2,
        2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2,
        2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2,
        2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2,
        2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2,
        2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13,
        14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36,
        37, 38, 39, 40, 41, 42, 43, 44, 45, 46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59,
        60, 61, 62, 63, 64, 65, 66, 67, 68, 69, 70, 71, 72, 73, 74, 75, 76, 77, 78, 79, 80, 81, 82,
        83, 84, 85, 86, 87, 88, 89, 90, 91, 92, 93, 94, 95, 96, 97, 98, 99, 100, 101, 102, 103,
        104, 105, 106, 107, 108, 109, 110, 111, 112, 113, 114, 115, 116, 117, 118, 119, 120, 121,
        122, 123, 124, 125, 126, 127, 128, 129, 130, 131, 132, 133, 134, 135, 136, 137, 138, 139,
        140, 141, 142, 143, 144, 145, 146, 147, 148, 149, 150, 151, 152,
    ];

    const YYLAST_: i32 = 15463;
    const YYEMPTY_: i32 = -2;
    const YYFINAL_: i32 = 3;
    const YYNTOKENS_: i32 = 153;
}

/* Unqualified %code blocks.  */
/* "src/parser/parse.y":80  */

// pre-code

/* "src/parser/parse.rs":15972  */

/* "src/parser/parse.y":7174  */

const SNAPSHOT_DISTANCE: usize = 256;
const MAX_SNAPSHOTS: usize = 16;
const MAX_STACK: usize = 10_000;
const MAX_DEPTH: usize = 5_000;

impl Parser {
    fn check_plain_body(&self, version: u16) -> Result<(), ()> {
        self.body_clause
            .map_or(Ok(()), |clause| self.builder.since(version, &clause))
    }

    /// Constructs a parser with given `input` and `options`.
    ///
    /// Returns an error if given `input` is invalid.
    pub fn new<TInput>(input: TInput, options: ParserOptions) -> Self
    where
        TInput: Into<Vec<u8>>,
    {
        let ParserOptions {
            buffer_name,
            record_tokens,
            version,
            is_binary,
            check_regexp,
        } = options;

        let context = ParserContext::new();
        let current_arg_stack = CurrentArgStack::new();
        let max_numparam_stack = MaxNumparamStack::new();
        let pattern_variables = VariablesStack::new();
        let pattern_hash_keys = VariablesStack::new();
        let static_env = StaticEnvironment::new();
        let diagnostics = Diagnostics::new();

        let input: Vec<u8> = input.into();
        let buffer_name: String = buffer_name;

        let mut lexer = Lexer::new(input, buffer_name);
        lexer.context = context.clone();
        lexer.static_env = static_env.clone();
        lexer.diagnostics = diagnostics.clone();
        lexer.version = version;
        lexer.is_binary = is_binary;
        lexer.command_start = true;

        let mut builder = Builder::new(
            static_env.clone(),
            context.clone(),
            current_arg_stack.clone(),
            max_numparam_stack.clone(),
            pattern_variables.clone(),
            pattern_hash_keys.clone(),
            diagnostics.clone(),
            version,
        );
        builder.is_binary = is_binary;

        let last_token_type = 0;

        Self {
            yy_error_verbose: true,
            yynerrs: 0,
            yyerrstatus_: 0,
            result: None,

            builder,
            context,
            current_arg_stack,
            max_numparam_stack,
            pattern_variables,
            pattern_hash_keys,
            static_env,
            last_token_type,
            body_clause: None,
            tokens: vec![],
            diagnostics,
            yylexer: lexer,
            check_regexp,
            rejected: vec![],
            read_end: 0,
            next_rejected: 0,
            last_shifted: 0,
            open_string: None,
            is_too_deep: false,
            record_tokens,
            version,
        }
    }

    /// Parses given input and returns:
    ///
    /// 1. AST
    /// 2. tokens
    /// 3. diagnostics
    /// 4. comments
    pub fn do_parse(mut self) -> ParserResult {
        if !self.parse() && self.version >= 33 {
            let count = self.diagnostics.len();
            while self.next_token().token_type != Lexer::END_OF_INPUT {}
            self.diagnostics.truncate(count);
        }

        ParserResult {
            ast: self.result,
            tokens: self.tokens,
            diagnostics: self.diagnostics.take_inner(),
            comments: self.yylexer.comments,
            is_too_deep: self.is_too_deep,
            input: self.yylexer.buffer.input.decoded,
        }
    }

    #[doc(hidden)]
    pub fn do_parse_with_state_validation(mut self) -> ParserResult {
        self.parse();

        self.assert_state_is_final();

        ParserResult {
            ast: self.result,
            tokens: self.tokens,
            diagnostics: self.diagnostics.take_inner(),
            comments: self.yylexer.comments,
            is_too_deep: self.is_too_deep,
            input: self.yylexer.buffer.input.decoded,
        }
    }

    fn warn(&mut self, loc: &Loc, message: DiagnosticMessage) {
        let diagnostic = Diagnostic {
            level: ErrorLevel::Warning,
            message,
            loc: *loc,
        };
        self.diagnostics.emit(diagnostic);
    }

    fn yylex(&mut self) -> Box<Token> {
        self.yylexer.yylex()
    }

    fn snapshot(&mut self, stack: &YYStack) -> Snapshot {
        let input = std::mem::take(&mut self.yylexer.buffer.input);
        let comments = std::mem::take(&mut self.yylexer.comments);
        let lexer = self.yylexer.clone();
        let comment_count = comments.len();
        self.yylexer.buffer.input = input;
        self.yylexer.comments = comments;
        Snapshot {
            stack: stack.clone(),
            shared: vec![
                restorer(&self.static_env.variables),
                restorer(&self.static_env.stack),
                restorer(&self.context.value),
                restorer(&self.current_arg_stack.stack),
                restorer(&self.max_numparam_stack.stack),
                restorer(&self.pattern_variables.stack),
                restorer(&self.pattern_hash_keys.stack),
            ],
            comment_count,
            token_count: self.tokens.len(),
            diagnostic_count: self.diagnostics.len(),
            last_token_type: self.last_token_type,
            body_clause: self.body_clause,
            read_end: self.read_end,
            next_rejected: self.next_rejected,
            last_shifted: self.last_shifted,
            open_string: self.open_string,
            error_status: self.yyerrstatus_,
            error_count: self.yynerrs,
            lexer,
        }
    }

    fn is_nested_too_deep(&mut self, stack: &YYStack) -> bool {
        self.is_too_deep |= !self.rejected.is_empty() && stack.len() > MAX_STACK;
        self.is_too_deep
    }

    fn is_abandoned(&mut self, stack: &YYStack) -> bool {
        self.is_too_deep |= stack.len() > MAX_STACK || stack.depth(stack.len()) > MAX_DEPTH;
        self.is_too_deep
    }

    fn nested_depth(&mut self, value: &Value, inner: usize, len: usize) -> usize {
        let depth = match value {
            Value::None | Value::Token(_) => 0,
            Value::NodeList(_) => inner,
            _ => inner + usize::from(len > 1),
        };
        self.is_too_deep |= !self.rejected.is_empty() && depth > MAX_DEPTH;
        depth
    }

    fn save(&mut self, snapshots: &mut Vec<Snapshot>, stack: &YYStack) {
        let (Some(first), Some(last)) = (snapshots.first(), snapshots.last()) else {
            return;
        };
        let distance = SNAPSHOT_DISTANCE.max((last.read_end - first.read_end) / 64);
        if self.rejected.is_empty() || self.read_end < last.read_end + distance {
            return;
        }
        snapshots.push(self.snapshot(stack));
        if snapshots.len() > MAX_SNAPSHOTS {
            let mut index = 0;
            snapshots.retain(|_| {
                index += 1;
                index % 2 == 1
            });
        }
    }

    fn rewind(&mut self, snapshots: &mut Vec<Snapshot>) -> Option<YYStack> {
        let begin = self.diagnostics.rejects()?;
        self.rejected.insert(
            self.rejected.partition_point(|other| *other <= begin),
            begin,
        );
        while snapshots.len() > 1 && snapshots.last()?.read_end > begin {
            snapshots.pop();
        }
        let snapshot = snapshots.last()?;
        let mut lexer = snapshot.lexer.clone();
        lexer.buffer.input = std::mem::take(&mut self.yylexer.buffer.input);
        lexer.comments = std::mem::take(&mut self.yylexer.comments);
        lexer.comments.truncate(snapshot.comment_count);
        self.yylexer = lexer;
        for restore in &snapshot.shared {
            restore();
        }
        self.tokens.truncate(snapshot.token_count);
        self.diagnostics.truncate(snapshot.diagnostic_count);
        self.diagnostics.resume();
        self.last_token_type = snapshot.last_token_type;
        self.body_clause = snapshot.body_clause;
        self.read_end = snapshot.read_end;
        self.next_rejected = snapshot.next_rejected;
        self.last_shifted = snapshot.last_shifted;
        self.open_string = snapshot.open_string;
        self.yyerrstatus_ = snapshot.error_status;
        self.yynerrs = snapshot.error_count;
        Some(snapshot.stack.clone())
    }

    fn add_statement(&self, nodes: &mut Vec<Node>, node: Node) {
        nodes.push(node);
        if !self.rejected.is_empty() && nodes.len() > 2 {
            nodes.remove(0);
        }
    }

    fn is_stopped(&self) -> bool {
        self.diagnostics.is_stopped()
    }

    fn is_rejected(&self, loc: &Loc) -> bool {
        self.rejected
            .get(self.next_rejected)
            .is_some_and(|begin| *begin <= loc.begin)
    }

    fn lookahead(&self, token_type: i32, loc: &Loc) -> i32 {
        if token_type == Lexer::tEQL && self.is_rejected(loc) {
            Lexer::tNL
        } else {
            token_type
        }
    }

    fn is_open_block(&self, reduced: i32, token_type: i32) -> bool {
        self.version < 24
            && (reduced == SymbolKind::S_do_body && token_type != Lexer::kEND
                || reduced == SymbolKind::S_brace_body && token_type != Lexer::tRCURLY)
    }

    fn is_superclass_error(&self, last: i32, previous: impl FnOnce() -> i32) -> bool {
        self.version >= 23 && last == SymbolKind::S_cpath && previous() == SymbolKind::S_k_class
    }

    fn is_known_rejection(&self) -> bool {
        let begin = self.rejected.get(self.next_rejected).copied();
        let is_known = begin.is_some() && self.diagnostics.rejects() == begin;
        if is_known {
            self.diagnostics.resume();
        }
        is_known
    }

    fn count_shifted(&mut self, token_type: i32, loc: &Loc) -> i32 {
        let bytes = &self.yylexer.buffer.input.decoded.bytes;
        let text = bytes.get(loc.begin..loc.end).unwrap_or_default();
        let last = std::mem::replace(&mut self.last_shifted, token_type);
        if self.version >= 33 {
            return 1;
        }
        let count = match token_type {
            Lexer::tSTRING_BEG if text.len() == 1 => {
                self.open_string = Some(1);
                return 0;
            }
            Lexer::tSTRING_CONTENT => text.split_inclusive(|byte| *byte == b'\n').count() as i32,
            Lexer::tSTRING_END if self.open_string.is_some_and(|count| count <= 2) => {
                self.open_string = None;
                1
            }
            Lexer::tSYMBEG if text.len() == 1 => 0,
            Lexer::tSPACE if last != Lexer::tSTRING_CONTENT => 0,
            Lexer::tREGEXP_END => 2,
            Lexer::tINTEGER | Lexer::tFLOAT | Lexer::tRATIONAL | Lexer::tIMAGINARY
                if text.starts_with(b"-") || text.starts_with(b"+") =>
            {
                2
            }
            _ => 1,
        };
        match &mut self.open_string {
            Some(pending) if token_type == Lexer::tSTRING_CONTENT => {
                *pending += count;
                0
            }
            pending => pending.take().unwrap_or(0) + count,
        }
    }

    fn next_token(&mut self) -> Box<Token> {
        let token = self.yylex();

        self.last_token_type = token.token_type;
        self.read_end = self.read_end.max(token.loc.end);

        if self.record_tokens {
            let token = token.clone();
            self.tokens.push(*token);
        }

        token
    }

    fn separator(&self, begin: &Loc, statements: &Option<Box<Node>>, end: &Loc) -> Option<Loc> {
        let is_semicolon = |token: &&Token| token.token_type == Lexer::tSEMI;
        let first = self
            .tokens
            .iter()
            .rev()
            .take_while(|token| token.loc.begin > begin.begin)
            .last();
        if let Some(first) = first.filter(is_semicolon) {
            return Some(first.loc);
        }
        if let Some(Node::Begin(list)) = statements.as_deref() {
            if list.begin_l.is_none() {
                let end = list.statements.first()?.expression().end;
                return Some(Loc { begin: end, end });
            }
        }
        self.tokens
            .iter()
            .rev()
            .find(|token| token.loc.begin < end.begin && token.token_type != Lexer::tNL)
            .filter(is_semicolon)
            .map(|token| token.loc)
    }

    fn check_kwarg_name(&self, ident_t: &Token) -> Result<(), ()> {
        let name = clone_value(ident_t);
        let first_char = name
            .as_str()
            .chars()
            .next()
            .expect("kwarg name can't be empty");
        let has_suffix = self.version >= 33 && name.ends_with(['?', '!']);
        if !has_suffix && (first_char.is_lowercase() || first_char == '_') {
            Ok(())
        } else {
            let loc = ident_t.loc;
            self.diagnostics.emit(Diagnostic {
                level: ErrorLevel::Error,
                message: DiagnosticMessage::ConstArgument {},
                loc,
            });
            Err(())
        }
    }

    fn validate_endless_method_name(&mut self, name_t: &Token) -> Result<(), ()> {
        let name = clone_value(name_t);
        match &name[..] {
            "==" | "===" | ">=" | "<=" | "!=" => Ok(()),
            other if other.ends_with('=') => self
                .yyerror(&name_t.loc, DiagnosticMessage::EndlessSetterDefinition {})
                .map(|_| ()),
            _ => Ok(()),
        }
    }

    fn validate_alias_gvar(&mut self, loc: &Loc) -> Result<(), ()> {
        if self.version < 33
            && matches!(
                self.yylexer.buffer.byte_at(loc.begin + 1).as_option(),
                Some(b'1'..=b'9' | b'&' | b'`' | b'\'' | b'+')
            )
        {
            self.yyerror(loc, DiagnosticMessage::AliasNthRef {})?;
        }
        Ok(())
    }

    fn yyerror(&mut self, loc: &Loc, message: DiagnosticMessage) -> Result<i32, ()> {
        self.yyerror1(message, *loc)
    }

    fn yyerror1(&mut self, message: DiagnosticMessage, loc: Loc) -> Result<i32, ()> {
        let diagnostic = Diagnostic {
            level: ErrorLevel::Error,
            message,
            loc,
        };
        self.diagnostics.emit(diagnostic);
        Err(())
    }

    fn report_syntax_error(&mut self, _stack: &YYStack, yytoken: &SymbolKind, loc: YYLoc) {
        let id: usize = yytoken
            .code()
            .try_into()
            .expect("failed to convert token code into i32, is it too big?");
        let diagnostic = Diagnostic {
            level: ErrorLevel::Error,
            message: DiagnosticMessage::UnexpectedToken {
                token_name: Lexer::TOKEN_NAMES[id].to_string(),
            },
            loc,
        };
        self.diagnostics.emit(diagnostic);
    }

    fn warn_eol(&mut self, loc: &Loc, tok: &str) {
        if self.yylexer.buffer.is_looking_at_eol() {
            self.warn(
                loc,
                DiagnosticMessage::TokAtEolWithoutExpression {
                    token_name: tok.to_string(),
                },
            );
        }
    }

    fn value_expr(&self, node: &Node) -> Result<(), ()> {
        self.builder.value_expr(node)
    }

    #[doc(hidden)]
    fn assert_state_is_final(&self) {
        debug_assert!(self.yylexer.cmdarg.is_empty());
        debug_assert!(self.yylexer.cond.is_empty());
        debug_assert!(self.yylexer.paren_nest == 0);

        debug_assert!(self.static_env.is_empty());
        debug_assert!(self.context.is_empty());
        debug_assert!(self.max_numparam_stack.is_empty());
        debug_assert!(self.current_arg_stack.is_empty());
        debug_assert!(self.pattern_variables.is_empty());
        debug_assert!(self.pattern_hash_keys.is_empty());
    }

    fn local_push(&mut self) {
        self.static_env.extend_static();
        self.yylexer.cmdarg.push(false);
        self.yylexer.cond.push(false);
        self.max_numparam_stack.push(true);
    }

    fn local_pop(&mut self) {
        self.static_env.unextend();
        self.yylexer.cmdarg.pop();
        self.yylexer.cond.pop();
        self.max_numparam_stack.pop();
    }
}
