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
/* "src/parser/parse.y":52  */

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
use crate::{Diagnostic, DiagnosticMessage, ErrorLevel};
use crate::{ParserOptions, ParserResult};

/* "src/parser/parse.rs":64  */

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
    max_numparam_stack: MaxNumparamStack,
    pattern_variables: VariablesStack,
    pattern_hash_keys: VariablesStack,
    tokens: Vec<Token>,
    diagnostics: Diagnostics,
    record_tokens: bool,
    version: u16,
    /* "src/parser/parse.rs":123  */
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
    const S_lambda: i32 = 271; /* lambda  */

    #[allow(non_upper_case_globals)]
    const S_272_21: i32 = 272; /* @21  */

    #[allow(non_upper_case_globals)]
    const S_273_22: i32 = 273; /* @22  */

    #[allow(non_upper_case_globals)]
    const S_274_23: i32 = 274; /* @23  */

    #[allow(non_upper_case_globals)]
    const S_f_larglist: i32 = 275; /* f_larglist  */

    #[allow(non_upper_case_globals)]
    const S_lambda_body: i32 = 276; /* lambda_body  */

    #[allow(non_upper_case_globals)]
    const S_277_24: i32 = 277; /* @24  */

    #[allow(non_upper_case_globals)]
    const S_278_25: i32 = 278; /* @25  */

    #[allow(non_upper_case_globals)]
    const S_do_block: i32 = 279; /* do_block  */

    #[allow(non_upper_case_globals)]
    const S_280_26: i32 = 280; /* @26  */

    #[allow(non_upper_case_globals)]
    const S_block_call: i32 = 281; /* block_call  */

    #[allow(non_upper_case_globals)]
    const S_method_call: i32 = 282; /* method_call  */

    #[allow(non_upper_case_globals)]
    const S_brace_block: i32 = 283; /* brace_block  */

    #[allow(non_upper_case_globals)]
    const S_284_27: i32 = 284; /* @27  */

    #[allow(non_upper_case_globals)]
    const S_285_28: i32 = 285; /* @28  */

    #[allow(non_upper_case_globals)]
    const S_brace_body: i32 = 286; /* brace_body  */

    #[allow(non_upper_case_globals)]
    const S_287_29: i32 = 287; /* @29  */

    #[allow(non_upper_case_globals)]
    const S_do_body: i32 = 288; /* do_body  */

    #[allow(non_upper_case_globals)]
    const S_289_30: i32 = 289; /* @30  */

    #[allow(non_upper_case_globals)]
    const S_case_args: i32 = 290; /* case_args  */

    #[allow(non_upper_case_globals)]
    const S_case_body: i32 = 291; /* case_body  */

    #[allow(non_upper_case_globals)]
    const S_cases: i32 = 292; /* cases  */

    #[allow(non_upper_case_globals)]
    const S_p_case_body: i32 = 293; /* p_case_body  */

    #[allow(non_upper_case_globals)]
    const S_294_31: i32 = 294; /* @31  */

    #[allow(non_upper_case_globals)]
    const S_295_32: i32 = 295; /* @32  */

    #[allow(non_upper_case_globals)]
    const S_p_cases: i32 = 296; /* p_cases  */

    #[allow(non_upper_case_globals)]
    const S_p_top_expr: i32 = 297; /* p_top_expr  */

    #[allow(non_upper_case_globals)]
    const S_p_top_expr_body: i32 = 298; /* p_top_expr_body  */

    #[allow(non_upper_case_globals)]
    const S_p_expr: i32 = 299; /* p_expr  */

    #[allow(non_upper_case_globals)]
    const S_p_as: i32 = 300; /* p_as  */

    #[allow(non_upper_case_globals)]
    const S_p_alt: i32 = 301; /* p_alt  */

    #[allow(non_upper_case_globals)]
    const S_p_lparen: i32 = 302; /* p_lparen  */

    #[allow(non_upper_case_globals)]
    const S_p_lbracket: i32 = 303; /* p_lbracket  */

    #[allow(non_upper_case_globals)]
    const S_p_expr_basic: i32 = 304; /* p_expr_basic  */

    #[allow(non_upper_case_globals)]
    const S_305_33: i32 = 305; /* @33  */

    #[allow(non_upper_case_globals)]
    const S_306_34: i32 = 306; /* @34  */

    #[allow(non_upper_case_globals)]
    const S_p_args: i32 = 307; /* p_args  */

    #[allow(non_upper_case_globals)]
    const S_p_args_head: i32 = 308; /* p_args_head  */

    #[allow(non_upper_case_globals)]
    const S_p_args_tail: i32 = 309; /* p_args_tail  */

    #[allow(non_upper_case_globals)]
    const S_p_find: i32 = 310; /* p_find  */

    #[allow(non_upper_case_globals)]
    const S_p_rest: i32 = 311; /* p_rest  */

    #[allow(non_upper_case_globals)]
    const S_p_args_post: i32 = 312; /* p_args_post  */

    #[allow(non_upper_case_globals)]
    const S_p_arg: i32 = 313; /* p_arg  */

    #[allow(non_upper_case_globals)]
    const S_p_kwargs: i32 = 314; /* p_kwargs  */

    #[allow(non_upper_case_globals)]
    const S_p_kwarg: i32 = 315; /* p_kwarg  */

    #[allow(non_upper_case_globals)]
    const S_p_kw: i32 = 316; /* p_kw  */

    #[allow(non_upper_case_globals)]
    const S_p_kw_label: i32 = 317; /* p_kw_label  */

    #[allow(non_upper_case_globals)]
    const S_p_kwrest: i32 = 318; /* p_kwrest  */

    #[allow(non_upper_case_globals)]
    const S_p_kwnorest: i32 = 319; /* p_kwnorest  */

    #[allow(non_upper_case_globals)]
    const S_p_any_kwrest: i32 = 320; /* p_any_kwrest  */

    #[allow(non_upper_case_globals)]
    const S_p_value: i32 = 321; /* p_value  */

    #[allow(non_upper_case_globals)]
    const S_p_primitive: i32 = 322; /* p_primitive  */

    #[allow(non_upper_case_globals)]
    const S_p_variable: i32 = 323; /* p_variable  */

    #[allow(non_upper_case_globals)]
    const S_p_var_ref: i32 = 324; /* p_var_ref  */

    #[allow(non_upper_case_globals)]
    const S_p_expr_ref: i32 = 325; /* p_expr_ref  */

    #[allow(non_upper_case_globals)]
    const S_p_const: i32 = 326; /* p_const  */

    #[allow(non_upper_case_globals)]
    const S_opt_rescue: i32 = 327; /* opt_rescue  */

    #[allow(non_upper_case_globals)]
    const S_exc_list: i32 = 328; /* exc_list  */

    #[allow(non_upper_case_globals)]
    const S_exc_var: i32 = 329; /* exc_var  */

    #[allow(non_upper_case_globals)]
    const S_opt_ensure: i32 = 330; /* opt_ensure  */

    #[allow(non_upper_case_globals)]
    const S_literal: i32 = 331; /* literal  */

    #[allow(non_upper_case_globals)]
    const S_strings: i32 = 332; /* strings  */

    #[allow(non_upper_case_globals)]
    const S_string: i32 = 333; /* string  */

    #[allow(non_upper_case_globals)]
    const S_string1: i32 = 334; /* string1  */

    #[allow(non_upper_case_globals)]
    const S_xstring: i32 = 335; /* xstring  */

    #[allow(non_upper_case_globals)]
    const S_regexp: i32 = 336; /* regexp  */

    #[allow(non_upper_case_globals)]
    const S_words: i32 = 337; /* words  */

    #[allow(non_upper_case_globals)]
    const S_word_list: i32 = 338; /* word_list  */

    #[allow(non_upper_case_globals)]
    const S_word: i32 = 339; /* word  */

    #[allow(non_upper_case_globals)]
    const S_symbols: i32 = 340; /* symbols  */

    #[allow(non_upper_case_globals)]
    const S_symbol_list: i32 = 341; /* symbol_list  */

    #[allow(non_upper_case_globals)]
    const S_qwords: i32 = 342; /* qwords  */

    #[allow(non_upper_case_globals)]
    const S_qsymbols: i32 = 343; /* qsymbols  */

    #[allow(non_upper_case_globals)]
    const S_qword_list: i32 = 344; /* qword_list  */

    #[allow(non_upper_case_globals)]
    const S_qsym_list: i32 = 345; /* qsym_list  */

    #[allow(non_upper_case_globals)]
    const S_string_contents: i32 = 346; /* string_contents  */

    #[allow(non_upper_case_globals)]
    const S_xstring_contents: i32 = 347; /* xstring_contents  */

    #[allow(non_upper_case_globals)]
    const S_regexp_contents: i32 = 348; /* regexp_contents  */

    #[allow(non_upper_case_globals)]
    const S_string_content: i32 = 349; /* string_content  */

    #[allow(non_upper_case_globals)]
    const S_350_35: i32 = 350; /* @35  */

    #[allow(non_upper_case_globals)]
    const S_351_36: i32 = 351; /* @36  */

    #[allow(non_upper_case_globals)]
    const S_352_37: i32 = 352; /* @37  */

    #[allow(non_upper_case_globals)]
    const S_353_38: i32 = 353; /* @38  */

    #[allow(non_upper_case_globals)]
    const S_354_39: i32 = 354; /* @39  */

    #[allow(non_upper_case_globals)]
    const S_355_40: i32 = 355; /* @40  */

    #[allow(non_upper_case_globals)]
    const S_string_dvar: i32 = 356; /* string_dvar  */

    #[allow(non_upper_case_globals)]
    const S_symbol: i32 = 357; /* symbol  */

    #[allow(non_upper_case_globals)]
    const S_ssym: i32 = 358; /* ssym  */

    #[allow(non_upper_case_globals)]
    const S_sym: i32 = 359; /* sym  */

    #[allow(non_upper_case_globals)]
    const S_dsym: i32 = 360; /* dsym  */

    #[allow(non_upper_case_globals)]
    const S_numeric: i32 = 361; /* numeric  */

    #[allow(non_upper_case_globals)]
    const S_simple_numeric: i32 = 362; /* simple_numeric  */

    #[allow(non_upper_case_globals)]
    const S_nonlocal_var: i32 = 363; /* nonlocal_var  */

    #[allow(non_upper_case_globals)]
    const S_user_variable: i32 = 364; /* user_variable  */

    #[allow(non_upper_case_globals)]
    const S_keyword_variable: i32 = 365; /* keyword_variable  */

    #[allow(non_upper_case_globals)]
    const S_var_ref: i32 = 366; /* var_ref  */

    #[allow(non_upper_case_globals)]
    const S_var_lhs: i32 = 367; /* var_lhs  */

    #[allow(non_upper_case_globals)]
    const S_backref: i32 = 368; /* backref  */

    #[allow(non_upper_case_globals)]
    const S_superclass: i32 = 369; /* superclass  */

    #[allow(non_upper_case_globals)]
    const S_370_41: i32 = 370; /* @41  */

    #[allow(non_upper_case_globals)]
    const S_f_opt_paren_args: i32 = 371; /* f_opt_paren_args  */

    #[allow(non_upper_case_globals)]
    const S_f_paren_args: i32 = 372; /* f_paren_args  */

    #[allow(non_upper_case_globals)]
    const S_f_arglist: i32 = 373; /* f_arglist  */

    #[allow(non_upper_case_globals)]
    const S_374_42: i32 = 374; /* @42  */

    #[allow(non_upper_case_globals)]
    const S_args_tail: i32 = 375; /* args_tail  */

    #[allow(non_upper_case_globals)]
    const S_opt_args_tail: i32 = 376; /* opt_args_tail  */

    #[allow(non_upper_case_globals)]
    const S_f_args: i32 = 377; /* f_args  */

    #[allow(non_upper_case_globals)]
    const S_args_forward: i32 = 378; /* args_forward  */

    #[allow(non_upper_case_globals)]
    const S_f_bad_arg: i32 = 379; /* f_bad_arg  */

    #[allow(non_upper_case_globals)]
    const S_f_norm_arg: i32 = 380; /* f_norm_arg  */

    #[allow(non_upper_case_globals)]
    const S_f_arg_asgn: i32 = 381; /* f_arg_asgn  */

    #[allow(non_upper_case_globals)]
    const S_f_arg_item: i32 = 382; /* f_arg_item  */

    #[allow(non_upper_case_globals)]
    const S_f_arg: i32 = 383; /* f_arg  */

    #[allow(non_upper_case_globals)]
    const S_f_label: i32 = 384; /* f_label  */

    #[allow(non_upper_case_globals)]
    const S_f_kw: i32 = 385; /* f_kw  */

    #[allow(non_upper_case_globals)]
    const S_f_block_kw: i32 = 386; /* f_block_kw  */

    #[allow(non_upper_case_globals)]
    const S_f_block_kwarg: i32 = 387; /* f_block_kwarg  */

    #[allow(non_upper_case_globals)]
    const S_f_kwarg: i32 = 388; /* f_kwarg  */

    #[allow(non_upper_case_globals)]
    const S_kwrest_mark: i32 = 389; /* kwrest_mark  */

    #[allow(non_upper_case_globals)]
    const S_f_no_kwarg: i32 = 390; /* f_no_kwarg  */

    #[allow(non_upper_case_globals)]
    const S_f_kwrest: i32 = 391; /* f_kwrest  */

    #[allow(non_upper_case_globals)]
    const S_f_opt: i32 = 392; /* f_opt  */

    #[allow(non_upper_case_globals)]
    const S_f_block_opt: i32 = 393; /* f_block_opt  */

    #[allow(non_upper_case_globals)]
    const S_f_block_optarg: i32 = 394; /* f_block_optarg  */

    #[allow(non_upper_case_globals)]
    const S_f_optarg: i32 = 395; /* f_optarg  */

    #[allow(non_upper_case_globals)]
    const S_restarg_mark: i32 = 396; /* restarg_mark  */

    #[allow(non_upper_case_globals)]
    const S_f_rest_arg: i32 = 397; /* f_rest_arg  */

    #[allow(non_upper_case_globals)]
    const S_blkarg_mark: i32 = 398; /* blkarg_mark  */

    #[allow(non_upper_case_globals)]
    const S_f_block_arg: i32 = 399; /* f_block_arg  */

    #[allow(non_upper_case_globals)]
    const S_opt_f_block_arg: i32 = 400; /* opt_f_block_arg  */

    #[allow(non_upper_case_globals)]
    const S_singleton: i32 = 401; /* singleton  */

    #[allow(non_upper_case_globals)]
    const S_402_43: i32 = 402; /* @43  */

    #[allow(non_upper_case_globals)]
    const S_assoc_list: i32 = 403; /* assoc_list  */

    #[allow(non_upper_case_globals)]
    const S_assocs: i32 = 404; /* assocs  */

    #[allow(non_upper_case_globals)]
    const S_assoc: i32 = 405; /* assoc  */

    #[allow(non_upper_case_globals)]
    const S_operation: i32 = 406; /* operation  */

    #[allow(non_upper_case_globals)]
    const S_operation2: i32 = 407; /* operation2  */

    #[allow(non_upper_case_globals)]
    const S_operation3: i32 = 408; /* operation3  */

    #[allow(non_upper_case_globals)]
    const S_dot_or_colon: i32 = 409; /* dot_or_colon  */

    #[allow(non_upper_case_globals)]
    const S_call_op: i32 = 410; /* call_op  */

    #[allow(non_upper_case_globals)]
    const S_call_op2: i32 = 411; /* call_op2  */

    #[allow(non_upper_case_globals)]
    const S_opt_terms: i32 = 412; /* opt_terms  */

    #[allow(non_upper_case_globals)]
    const S_opt_nl: i32 = 413; /* opt_nl  */

    #[allow(non_upper_case_globals)]
    const S_rparen: i32 = 414; /* rparen  */

    #[allow(non_upper_case_globals)]
    const S_rbracket: i32 = 415; /* rbracket  */

    #[allow(non_upper_case_globals)]
    const S_rbrace: i32 = 416; /* rbrace  */

    #[allow(non_upper_case_globals)]
    const S_trailer: i32 = 417; /* trailer  */

    #[allow(non_upper_case_globals)]
    const S_term: i32 = 418; /* term  */

    #[allow(non_upper_case_globals)]
    const S_terms: i32 = 419; /* terms  */

    #[allow(non_upper_case_globals)]
    const S_none: i32 = 420; /* none  */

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
            value: SymbolKind::S_lambda,
        },
        SymbolKind {
            value: SymbolKind::S_272_21,
        },
        SymbolKind {
            value: SymbolKind::S_273_22,
        },
        SymbolKind {
            value: SymbolKind::S_274_23,
        },
        SymbolKind {
            value: SymbolKind::S_f_larglist,
        },
        SymbolKind {
            value: SymbolKind::S_lambda_body,
        },
        SymbolKind {
            value: SymbolKind::S_277_24,
        },
        SymbolKind {
            value: SymbolKind::S_278_25,
        },
        SymbolKind {
            value: SymbolKind::S_do_block,
        },
        SymbolKind {
            value: SymbolKind::S_280_26,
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
            value: SymbolKind::S_284_27,
        },
        SymbolKind {
            value: SymbolKind::S_285_28,
        },
        SymbolKind {
            value: SymbolKind::S_brace_body,
        },
        SymbolKind {
            value: SymbolKind::S_287_29,
        },
        SymbolKind {
            value: SymbolKind::S_do_body,
        },
        SymbolKind {
            value: SymbolKind::S_289_30,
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
            value: SymbolKind::S_294_31,
        },
        SymbolKind {
            value: SymbolKind::S_295_32,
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
            value: SymbolKind::S_305_33,
        },
        SymbolKind {
            value: SymbolKind::S_306_34,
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
            value: SymbolKind::S_350_35,
        },
        SymbolKind {
            value: SymbolKind::S_351_36,
        },
        SymbolKind {
            value: SymbolKind::S_352_37,
        },
        SymbolKind {
            value: SymbolKind::S_353_38,
        },
        SymbolKind {
            value: SymbolKind::S_354_39,
        },
        SymbolKind {
            value: SymbolKind::S_355_40,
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
            value: SymbolKind::S_370_41,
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
            value: SymbolKind::S_374_42,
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
            value: SymbolKind::S_402_43,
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

#[derive(Debug)]
struct YYStackItem {
    state: i32,
    value: YYValue,
    loc: YYLoc,
}

#[derive(Debug)]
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
        self.stack.push(YYStackItem { state, value, loc });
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
  /* "src/parser/parse.y":344  */
                    {
                        self.yylexer.lex_state.set(EXPR_BEG);
                        self.current_arg_stack.push(None);
                        self.max_numparam_stack.push(true);

                        yyval = Value::None;
                    },


  3 =>  /* program: @1 top_compstmt  */
  /* "src/parser/parse.y":352  */
                    {
                        let top_compstmt =  MaybeNode::from(yystack.owned_value_at(0));
                        self.result = top_compstmt.map(Box::new);
                        yyval = Value::None;

                        self.current_arg_stack.pop();
                        self.max_numparam_stack.pop();
                    },


  4 =>  /* top_compstmt: top_stmts opt_terms  */
  /* "src/parser/parse.y":363  */
                    {
                        // TODO: run void_stmts
                        yyval = Value::MaybeNode(
                            self.builder.compstmt( NodeList::from(yystack.owned_value_at(1)))
                        );
                    },


  5 =>  /* top_stmts: none  */
  /* "src/parser/parse.y":372  */
                    {
                      yyval = Value::NodeList( Box::default() );
                    },


  6 =>  /* top_stmts: top_stmt  */
  /* "src/parser/parse.y":376  */
                    {
                      yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  7 =>  /* top_stmts: top_stmts terms top_stmt  */
  /* "src/parser/parse.y":380  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(2));
                        nodes.push(  Node::from(yystack.owned_value_at(0)) );
                        yyval = Value::NodeList( nodes );
                    },


  8 =>  /* top_stmts: error top_stmt  */
  /* "src/parser/parse.y":386  */
                    {
                      yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  9 =>  /* top_stmt: stmt  */
  /* "src/parser/parse.y":392  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  10 =>  /* top_stmt: "`BEGIN'" begin_block  */
  /* "src/parser/parse.y":396  */
                    {
                        let BeginBlock { begin_t, body, end_t } =  BeginBlock::from(yystack.owned_value_at(0));
                        yyval = Value::Node(
                            self.builder.preexe( Token::from(yystack.owned_value_at(1)), begin_t, body, end_t)
                        );
                    },


  11 =>  /* begin_block: "{ (tLCURLY)" top_compstmt "}"  */
  /* "src/parser/parse.y":405  */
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
  /* "src/parser/parse.y":420  */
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
  /* "src/parser/parse.y":443  */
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
  /* "src/parser/parse.y":465  */
                    {
                        // TODO: run void_stmts
                        yyval = Value::MaybeNode(
                            self.builder.compstmt( NodeList::from(yystack.owned_value_at(1)))
                        );
                    },


  15 =>  /* stmts: none  */
  /* "src/parser/parse.y":474  */
                    {
                        yyval = Value::NodeList( Box::default() );
                    },


  16 =>  /* stmts: stmt_or_begin  */
  /* "src/parser/parse.y":478  */
                    {
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  17 =>  /* stmts: stmts terms stmt_or_begin  */
  /* "src/parser/parse.y":482  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(2));
                        nodes.push(  Node::from(yystack.owned_value_at(0)) );
                        yyval = Value::NodeList(nodes);
                    },


  18 =>  /* stmts: error  */
  /* "src/parser/parse.y":488  */
                    {
                        yyval = Value::NodeList( Box::default() );
                    },


  19 =>  /* stmt_or_begin: stmt  */
  /* "src/parser/parse.y":494  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  20 =>  /* $@2: %empty  */
  /* "src/parser/parse.y":498  */
                    {
                        return self.yyerror(yystack.location_at (0), DiagnosticMessage::BeginNotAtTopLevel {});
                    },


  21 =>  /* stmt_or_begin: "`BEGIN'" $@2 begin_block  */
  /* "src/parser/parse.y":502  */
                    {
                        yyval = Value::None;
                    },


  22 =>  /* @3: %empty  */
  /* "src/parser/parse.y":508  */
                    {
                        self.yylexer.lex_state.set(EXPR_FNAME|EXPR_FITEM);
                        yyval = Value::None;
                    },


  23 =>  /* stmt: "`alias'" fitem @3 fitem  */
  /* "src/parser/parse.y":513  */
                    {
                        yyval = Value::Node(
                            self.builder.alias( Token::from(yystack.owned_value_at(3)),  BoxedNode::from(yystack.owned_value_at(2)),  BoxedNode::from(yystack.owned_value_at(0)))
                        );
                    },


  24 =>  /* stmt: "`alias'" "global variable" "global variable"  */
  /* "src/parser/parse.y":519  */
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
  /* "src/parser/parse.y":530  */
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
  /* "src/parser/parse.y":541  */
                    {
                        return self.yyerror(yystack.location_at (0), DiagnosticMessage::AliasNthRef {});
                    },


  27 =>  /* stmt: "`undef'" undef_list  */
  /* "src/parser/parse.y":545  */
                    {
                        yyval = Value::Node(
                            self.builder.undef_method(
                                 Token::from(yystack.owned_value_at(1)),
                                 NodeList::from(yystack.owned_value_at(0))
                            )
                        )
                    },


  28 =>  /* stmt: stmt "`if' modifier" expr_value  */
  /* "src/parser/parse.y":554  */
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
  /* "src/parser/parse.y":565  */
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
  /* "src/parser/parse.y":576  */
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
  /* "src/parser/parse.y":587  */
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
  /* "src/parser/parse.y":598  */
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
  /* "src/parser/parse.y":618  */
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
  /* "src/parser/parse.y":633  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  35 =>  /* stmt: mlhs "=" command_call  */
  /* "src/parser/parse.y":637  */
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
  /* "src/parser/parse.y":650  */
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
  /* "src/parser/parse.y":667  */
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
  /* "src/parser/parse.y":711  */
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
  /* "src/parser/parse.y":721  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  40 =>  /* command_asgn: lhs "=" command_rhs  */
  /* "src/parser/parse.y":727  */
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
  /* "src/parser/parse.y":737  */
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
  /* "src/parser/parse.y":747  */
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
  /* "src/parser/parse.y":762  */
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
  /* "src/parser/parse.y":779  */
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
  /* "src/parser/parse.y":796  */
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
  /* "src/parser/parse.y":813  */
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
  /* "src/parser/parse.y":830  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  48 =>  /* command_asgn: backref "operator-assignment" command_rhs  */
  /* "src/parser/parse.y":834  */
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
  /* "src/parser/parse.y":846  */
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
  /* "src/parser/parse.y":857  */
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
  /* "src/parser/parse.y":879  */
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
  /* "src/parser/parse.y":900  */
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
  /* "src/parser/parse.y":926  */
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
  /* "src/parser/parse.y":963  */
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
  /* "src/parser/parse.y":986  */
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
  /* "src/parser/parse.y":1027  */
                    {
                        let command_call =  BoxedNode::from(yystack.owned_value_at(0));
                        self.value_expr(&command_call)?;
                        yyval = Value::Node(command_call);
                    },


  57 =>  /* command_rhs: command_call "`rescue' modifier" stmt  */
  /* "src/parser/parse.y":1033  */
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
  /* "src/parser/parse.y":1056  */
                    {
                        let command_asgn =  BoxedNode::from(yystack.owned_value_at(0));
                        if matches!(*command_asgn, Node::OpAsgn(_) | Node::OrAsgn(_) | Node::AndAsgn(_)) {
                            self.builder.since(24, yystack.location_at (0))?;
                        }
                        yyval = Value::Node(command_asgn);
                    },


  59 =>  /* expr: command_call  */
  /* "src/parser/parse.y":1066  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  60 =>  /* expr: expr "`and'" expr  */
  /* "src/parser/parse.y":1070  */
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
  /* "src/parser/parse.y":1081  */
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
  /* "src/parser/parse.y":1092  */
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
  /* "src/parser/parse.y":1103  */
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
  /* "src/parser/parse.y":1114  */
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
  /* "src/parser/parse.y":1130  */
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
  /* "src/parser/parse.y":1147  */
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
  /* "src/parser/parse.y":1163  */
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
  /* "src/parser/parse.y":1180  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  69 =>  /* def_name: fname  */
  /* "src/parser/parse.y":1186  */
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
  /* "src/parser/parse.y":1204  */
                    {
                        yyval = Value::new_defn_head(
                            DefnHead {
                                def_t:  Token::from(yystack.owned_value_at(1)),
                                name_t:  TokenWithContext::from(yystack.owned_value_at(0))
                            }
                        );
                    },


  71 =>  /* @6: %empty  */
  /* "src/parser/parse.y":1215  */
                    {
                        self.yylexer.lex_state.set(EXPR_FNAME);
                        self.context.set_in_argdef(true);
                        yyval = Value::None;
                    },


  72 =>  /* defs_head: k_def singleton dot_or_colon @6 def_name  */
  /* "src/parser/parse.y":1221  */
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
  /* "src/parser/parse.y":1236  */
                    {
                        let expr =  BoxedNode::from(yystack.owned_value_at(0));
                        self.value_expr(&expr)?;
                        yyval = Value::Node(expr);
                    },


  74 =>  /* @7: %empty  */
  /* "src/parser/parse.y":1243  */
                    {
                        self.yylexer.cond.push(true);
                        yyval = Value::None;
                    },


  75 =>  /* expr_value_do: @7 expr_value do  */
  /* "src/parser/parse.y":1248  */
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
  /* "src/parser/parse.y":1262  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  77 =>  /* command_call: block_command  */
  /* "src/parser/parse.y":1266  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  78 =>  /* block_command: block_call  */
  /* "src/parser/parse.y":1272  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  79 =>  /* block_command: block_call call_op2 operation2 command_args  */
  /* "src/parser/parse.y":1276  */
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
  /* "src/parser/parse.y":1291  */
                    {
                        yyval = Value::Context(self.context.dump());
                        self.context.set_in_block(true);
                    },


  81 =>  /* cmd_brace_block: "{ arg" @8 brace_body "}"  */
  /* "src/parser/parse.y":1296  */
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
  /* "src/parser/parse.y":1311  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  83 =>  /* command: fcall command_args  */
  /* "src/parser/parse.y":1317  */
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
  /* "src/parser/parse.y":1330  */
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
  /* "src/parser/parse.y":1352  */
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
  /* "src/parser/parse.y":1365  */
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
  /* "src/parser/parse.y":1387  */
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
  /* "src/parser/parse.y":1400  */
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
  /* "src/parser/parse.y":1422  */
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
  /* "src/parser/parse.y":1434  */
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
  /* "src/parser/parse.y":1446  */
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
  /* "src/parser/parse.y":1458  */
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
  /* "src/parser/parse.y":1470  */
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
  /* "src/parser/parse.y":1484  */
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
  /* "src/parser/parse.y":1494  */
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
  /* "src/parser/parse.y":1506  */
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
  /* "src/parser/parse.y":1516  */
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
  /* "src/parser/parse.y":1528  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  99 =>  /* mlhs_basic: mlhs_head mlhs_item  */
  /* "src/parser/parse.y":1532  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(1));
                        nodes.push(  Node::from(yystack.owned_value_at(0)) );
                        yyval = Value::NodeList(nodes);
                    },


  100 =>  /* mlhs_basic: mlhs_head "*" mlhs_node  */
  /* "src/parser/parse.y":1538  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(2));
                        let mlhs_node = *self.builder.splat( Token::from(yystack.owned_value_at(1)), Some( BoxedNode::from(yystack.owned_value_at(0))));
                        nodes.push(mlhs_node);
                        yyval = Value::NodeList(nodes);
                    },


  101 =>  /* mlhs_basic: mlhs_head "*" mlhs_node "," mlhs_post  */
  /* "src/parser/parse.y":1545  */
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
  /* "src/parser/parse.y":1557  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(1));
                        let splat = *self.builder.splat( Token::from(yystack.owned_value_at(0)), None);
                        nodes.push(splat);
                        yyval = Value::NodeList(nodes);
                    },


  103 =>  /* mlhs_basic: mlhs_head "*" "," mlhs_post  */
  /* "src/parser/parse.y":1564  */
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
  /* "src/parser/parse.y":1576  */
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
  /* "src/parser/parse.y":1589  */
                    {
                        let splat = *self.builder.splat( Token::from(yystack.owned_value_at(3)), Some( BoxedNode::from(yystack.owned_value_at(2))));
                        let mut mlhs_post =  NodeList::from(yystack.owned_value_at(0));

                        let mut nodes = Box::new(Vec::with_capacity(1 + mlhs_post.len()));
                        nodes.push(splat);
                        nodes.append(&mut mlhs_post);

                        yyval = Value::NodeList(nodes);
                    },


  106 =>  /* mlhs_basic: "*"  */
  /* "src/parser/parse.y":1600  */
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
  /* "src/parser/parse.y":1613  */
                    {
                        let splat = *self.builder.splat( Token::from(yystack.owned_value_at(2)), None);
                        let mut mlhs_post =  NodeList::from(yystack.owned_value_at(0));

                        let mut nodes = Box::new(Vec::with_capacity(1 + mlhs_post.len()));
                        nodes.push(splat);
                        nodes.append(&mut mlhs_post);

                        yyval = Value::NodeList(nodes);
                    },


  108 =>  /* mlhs_item: mlhs_node  */
  /* "src/parser/parse.y":1626  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  109 =>  /* mlhs_item: "(" mlhs_inner rparen  */
  /* "src/parser/parse.y":1630  */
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
  /* "src/parser/parse.y":1642  */
                    {
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(1)) ]) );
                    },


  111 =>  /* mlhs_head: mlhs_head mlhs_item ","  */
  /* "src/parser/parse.y":1646  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(2));
                        nodes.push(  Node::from(yystack.owned_value_at(1)) );
                        yyval = Value::NodeList(nodes);
                    },


  112 =>  /* mlhs_post: mlhs_item  */
  /* "src/parser/parse.y":1654  */
                    {
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  113 =>  /* mlhs_post: mlhs_post "," mlhs_item  */
  /* "src/parser/parse.y":1658  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(2));
                        nodes.push(  Node::from(yystack.owned_value_at(0)) );
                        yyval = Value::NodeList(nodes);
                    },


  114 =>  /* mlhs_node: user_variable  */
  /* "src/parser/parse.y":1666  */
                    {
                        yyval = Value::Node(
                            self.builder.assignable( BoxedNode::from(yystack.owned_value_at(0)))?
                        );
                    },


  115 =>  /* mlhs_node: keyword_variable  */
  /* "src/parser/parse.y":1672  */
                    {
                        yyval = Value::Node(
                            self.builder.assignable( BoxedNode::from(yystack.owned_value_at(0)))?
                        );
                    },


  116 =>  /* mlhs_node: primary_value "[ (tLBRACK2)" opt_call_args rbracket  */
  /* "src/parser/parse.y":1678  */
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
  /* "src/parser/parse.y":1689  */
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
  /* "src/parser/parse.y":1704  */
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
  /* "src/parser/parse.y":1714  */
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
  /* "src/parser/parse.y":1729  */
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
  /* "src/parser/parse.y":1741  */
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
  /* "src/parser/parse.y":1752  */
                    {
                        yyval = Value::Node(
                            self.builder.assignable(
                                 BoxedNode::from(yystack.owned_value_at(0))
                            )?
                        );
                    },


  123 =>  /* lhs: user_variable  */
  /* "src/parser/parse.y":1762  */
                    {
                        yyval = Value::Node(
                            self.builder.assignable( BoxedNode::from(yystack.owned_value_at(0)))?
                        );
                    },


  124 =>  /* lhs: keyword_variable  */
  /* "src/parser/parse.y":1768  */
                    {
                        yyval = Value::Node(
                            self.builder.assignable( BoxedNode::from(yystack.owned_value_at(0)))?
                        );
                    },


  125 =>  /* lhs: primary_value "[ (tLBRACK2)" opt_call_args rbracket  */
  /* "src/parser/parse.y":1774  */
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
  /* "src/parser/parse.y":1785  */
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
  /* "src/parser/parse.y":1795  */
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
  /* "src/parser/parse.y":1805  */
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
  /* "src/parser/parse.y":1815  */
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
  /* "src/parser/parse.y":1827  */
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
  /* "src/parser/parse.y":1838  */
                    {
                        yyval = Value::Node(
                            self.builder.assignable(
                                 BoxedNode::from(yystack.owned_value_at(0))
                            )?
                        );
                    },


  132 =>  /* cname: "local variable or method"  */
  /* "src/parser/parse.y":1848  */
                    {
                        return self.yyerror(yystack.location_at (0), DiagnosticMessage::ClassOrModuleNameMustBeConstant {});
                    },


  133 =>  /* cname: "constant"  */
  /* "src/parser/parse.y":1852  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  134 =>  /* cpath: ":: at EXPR_BEG" cname  */
  /* "src/parser/parse.y":1858  */
                    {
                        yyval = Value::Node(
                            self.builder.const_global( Token::from(yystack.owned_value_at(1)),  Token::from(yystack.owned_value_at(0)))
                        );
                    },


  135 =>  /* cpath: cname  */
  /* "src/parser/parse.y":1864  */
                    {
                        yyval = Value::Node(
                            self.builder.const_( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  136 =>  /* cpath: primary_value "::" cname  */
  /* "src/parser/parse.y":1870  */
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
  /* "src/parser/parse.y":1882  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  138 =>  /* fname: "constant"  */
  /* "src/parser/parse.y":1886  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  139 =>  /* fname: "method"  */
  /* "src/parser/parse.y":1890  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  140 =>  /* fname: op  */
  /* "src/parser/parse.y":1894  */
                    {
                        self.yylexer.lex_state.set(EXPR_ENDFN);
                        yyval =  yystack.owned_value_at(0);
                    },


  141 =>  /* fname: reswords  */
  /* "src/parser/parse.y":1899  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  142 =>  /* fitem: fname  */
  /* "src/parser/parse.y":1905  */
                    {
                        yyval = Value::Node(
                            self.builder.symbol_internal( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  143 =>  /* fitem: symbol  */
  /* "src/parser/parse.y":1911  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  144 =>  /* undef_list: fitem  */
  /* "src/parser/parse.y":1917  */
                    {
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  145 =>  /* @9: %empty  */
  /* "src/parser/parse.y":1921  */
                    {
                        self.yylexer.lex_state.set(EXPR_FNAME|EXPR_FITEM);
                        yyval = Value::None;
                    },


  146 =>  /* undef_list: undef_list "," @9 fitem  */
  /* "src/parser/parse.y":1926  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(3));
                        nodes.push(  Node::from(yystack.owned_value_at(0)) );
                        yyval = Value::NodeList(nodes);
                    },


  147 =>  /* op: "|"  */
  /* "src/parser/parse.y":1933  */
                             { yyval =  yystack.owned_value_at(0); },


  148 =>  /* op: "^"  */
  /* "src/parser/parse.y":1934  */
                             { yyval =  yystack.owned_value_at(0); },


  149 =>  /* op: "& (tAMPER2)"  */
  /* "src/parser/parse.y":1935  */
                             { yyval =  yystack.owned_value_at(0); },


  150 =>  /* op: "<=>"  */
  /* "src/parser/parse.y":1936  */
                             { yyval =  yystack.owned_value_at(0); },


  151 =>  /* op: "=="  */
  /* "src/parser/parse.y":1937  */
                             { yyval =  yystack.owned_value_at(0); },


  152 =>  /* op: "==="  */
  /* "src/parser/parse.y":1938  */
                             { yyval =  yystack.owned_value_at(0); },


  153 =>  /* op: "=~"  */
  /* "src/parser/parse.y":1939  */
                             { yyval =  yystack.owned_value_at(0); },


  154 =>  /* op: "!~"  */
  /* "src/parser/parse.y":1940  */
                             { yyval =  yystack.owned_value_at(0); },


  155 =>  /* op: ">"  */
  /* "src/parser/parse.y":1941  */
                             { yyval =  yystack.owned_value_at(0); },


  156 =>  /* op: ">="  */
  /* "src/parser/parse.y":1942  */
                             { yyval =  yystack.owned_value_at(0); },


  157 =>  /* op: "<"  */
  /* "src/parser/parse.y":1943  */
                             { yyval =  yystack.owned_value_at(0); },


  158 =>  /* op: "<="  */
  /* "src/parser/parse.y":1944  */
                             { yyval =  yystack.owned_value_at(0); },


  159 =>  /* op: "!="  */
  /* "src/parser/parse.y":1945  */
                             { yyval =  yystack.owned_value_at(0); },


  160 =>  /* op: "<<"  */
  /* "src/parser/parse.y":1946  */
                             { yyval =  yystack.owned_value_at(0); },


  161 =>  /* op: ">>"  */
  /* "src/parser/parse.y":1947  */
                             { yyval =  yystack.owned_value_at(0); },


  162 =>  /* op: "+"  */
  /* "src/parser/parse.y":1948  */
                             { yyval =  yystack.owned_value_at(0); },


  163 =>  /* op: "-"  */
  /* "src/parser/parse.y":1949  */
                             { yyval =  yystack.owned_value_at(0); },


  164 =>  /* op: "* (tSTAR2)"  */
  /* "src/parser/parse.y":1950  */
                             { yyval =  yystack.owned_value_at(0); },


  165 =>  /* op: "*"  */
  /* "src/parser/parse.y":1951  */
                             { yyval =  yystack.owned_value_at(0); },


  166 =>  /* op: "/"  */
  /* "src/parser/parse.y":1952  */
                             { yyval =  yystack.owned_value_at(0); },


  167 =>  /* op: "%"  */
  /* "src/parser/parse.y":1953  */
                             { yyval =  yystack.owned_value_at(0); },


  168 =>  /* op: "**"  */
  /* "src/parser/parse.y":1954  */
                             { yyval =  yystack.owned_value_at(0); },


  169 =>  /* op: "**arg"  */
  /* "src/parser/parse.y":1955  */
                             { yyval =  yystack.owned_value_at(0); },


  170 =>  /* op: "!"  */
  /* "src/parser/parse.y":1956  */
                             { yyval =  yystack.owned_value_at(0); },


  171 =>  /* op: "~"  */
  /* "src/parser/parse.y":1957  */
                             { yyval =  yystack.owned_value_at(0); },


  172 =>  /* op: "unary+"  */
  /* "src/parser/parse.y":1958  */
                             { yyval =  yystack.owned_value_at(0); },


  173 =>  /* op: "unary-"  */
  /* "src/parser/parse.y":1959  */
                             { yyval =  yystack.owned_value_at(0); },


  174 =>  /* op: "[]"  */
  /* "src/parser/parse.y":1960  */
                             { yyval =  yystack.owned_value_at(0); },


  175 =>  /* op: "[]="  */
  /* "src/parser/parse.y":1961  */
                             { yyval =  yystack.owned_value_at(0); },


  176 =>  /* op: "`"  */
  /* "src/parser/parse.y":1962  */
                             { yyval =  yystack.owned_value_at(0); },


  177 =>  /* reswords: "`__LINE__'"  */
  /* "src/parser/parse.y":1965  */
                                { yyval =  yystack.owned_value_at(0); },


  178 =>  /* reswords: "`__FILE__'"  */
  /* "src/parser/parse.y":1966  */
                                { yyval =  yystack.owned_value_at(0); },


  179 =>  /* reswords: "`__ENCODING__'"  */
  /* "src/parser/parse.y":1967  */
                                { yyval =  yystack.owned_value_at(0); },


  180 =>  /* reswords: "`BEGIN'"  */
  /* "src/parser/parse.y":1968  */
                                { yyval =  yystack.owned_value_at(0); },


  181 =>  /* reswords: "`END'"  */
  /* "src/parser/parse.y":1969  */
                                { yyval =  yystack.owned_value_at(0); },


  182 =>  /* reswords: "`alias'"  */
  /* "src/parser/parse.y":1970  */
                                { yyval =  yystack.owned_value_at(0); },


  183 =>  /* reswords: "`and'"  */
  /* "src/parser/parse.y":1971  */
                                { yyval =  yystack.owned_value_at(0); },


  184 =>  /* reswords: "`begin'"  */
  /* "src/parser/parse.y":1972  */
                                { yyval =  yystack.owned_value_at(0); },


  185 =>  /* reswords: "`break'"  */
  /* "src/parser/parse.y":1973  */
                                { yyval =  yystack.owned_value_at(0); },


  186 =>  /* reswords: "`case'"  */
  /* "src/parser/parse.y":1974  */
                                { yyval =  yystack.owned_value_at(0); },


  187 =>  /* reswords: "`class'"  */
  /* "src/parser/parse.y":1975  */
                                { yyval =  yystack.owned_value_at(0); },


  188 =>  /* reswords: "`def'"  */
  /* "src/parser/parse.y":1976  */
                                { yyval =  yystack.owned_value_at(0); },


  189 =>  /* reswords: "`defined?'"  */
  /* "src/parser/parse.y":1977  */
                                { yyval =  yystack.owned_value_at(0); },


  190 =>  /* reswords: "`do'"  */
  /* "src/parser/parse.y":1978  */
                                { yyval =  yystack.owned_value_at(0); },


  191 =>  /* reswords: "`else'"  */
  /* "src/parser/parse.y":1979  */
                                { yyval =  yystack.owned_value_at(0); },


  192 =>  /* reswords: "`elsif'"  */
  /* "src/parser/parse.y":1980  */
                                { yyval =  yystack.owned_value_at(0); },


  193 =>  /* reswords: "`end'"  */
  /* "src/parser/parse.y":1981  */
                                { yyval =  yystack.owned_value_at(0); },


  194 =>  /* reswords: "`ensure'"  */
  /* "src/parser/parse.y":1982  */
                                { yyval =  yystack.owned_value_at(0); },


  195 =>  /* reswords: "`false'"  */
  /* "src/parser/parse.y":1983  */
                                { yyval =  yystack.owned_value_at(0); },


  196 =>  /* reswords: "`for'"  */
  /* "src/parser/parse.y":1984  */
                                { yyval =  yystack.owned_value_at(0); },


  197 =>  /* reswords: "`in'"  */
  /* "src/parser/parse.y":1985  */
                                { yyval =  yystack.owned_value_at(0); },


  198 =>  /* reswords: "`module'"  */
  /* "src/parser/parse.y":1986  */
                                { yyval =  yystack.owned_value_at(0); },


  199 =>  /* reswords: "`next'"  */
  /* "src/parser/parse.y":1987  */
                                { yyval =  yystack.owned_value_at(0); },


  200 =>  /* reswords: "`nil'"  */
  /* "src/parser/parse.y":1988  */
                                { yyval =  yystack.owned_value_at(0); },


  201 =>  /* reswords: "`not'"  */
  /* "src/parser/parse.y":1989  */
                                { yyval =  yystack.owned_value_at(0); },


  202 =>  /* reswords: "`or'"  */
  /* "src/parser/parse.y":1990  */
                                { yyval =  yystack.owned_value_at(0); },


  203 =>  /* reswords: "`redo'"  */
  /* "src/parser/parse.y":1991  */
                                { yyval =  yystack.owned_value_at(0); },


  204 =>  /* reswords: "`rescue'"  */
  /* "src/parser/parse.y":1992  */
                                { yyval =  yystack.owned_value_at(0); },


  205 =>  /* reswords: "`retry'"  */
  /* "src/parser/parse.y":1993  */
                                { yyval =  yystack.owned_value_at(0); },


  206 =>  /* reswords: "`return'"  */
  /* "src/parser/parse.y":1994  */
                                { yyval =  yystack.owned_value_at(0); },


  207 =>  /* reswords: "`self'"  */
  /* "src/parser/parse.y":1995  */
                                { yyval =  yystack.owned_value_at(0); },


  208 =>  /* reswords: "`super'"  */
  /* "src/parser/parse.y":1996  */
                                { yyval =  yystack.owned_value_at(0); },


  209 =>  /* reswords: "`then'"  */
  /* "src/parser/parse.y":1997  */
                                { yyval =  yystack.owned_value_at(0); },


  210 =>  /* reswords: "`true'"  */
  /* "src/parser/parse.y":1998  */
                                { yyval =  yystack.owned_value_at(0); },


  211 =>  /* reswords: "`undef'"  */
  /* "src/parser/parse.y":1999  */
                                { yyval =  yystack.owned_value_at(0); },


  212 =>  /* reswords: "`when'"  */
  /* "src/parser/parse.y":2000  */
                                { yyval =  yystack.owned_value_at(0); },


  213 =>  /* reswords: "`yield'"  */
  /* "src/parser/parse.y":2001  */
                                { yyval =  yystack.owned_value_at(0); },


  214 =>  /* reswords: "`if'"  */
  /* "src/parser/parse.y":2002  */
                                { yyval =  yystack.owned_value_at(0); },


  215 =>  /* reswords: "`unless'"  */
  /* "src/parser/parse.y":2003  */
                                { yyval =  yystack.owned_value_at(0); },


  216 =>  /* reswords: "`while'"  */
  /* "src/parser/parse.y":2004  */
                                { yyval =  yystack.owned_value_at(0); },


  217 =>  /* reswords: "`until'"  */
  /* "src/parser/parse.y":2005  */
                                { yyval =  yystack.owned_value_at(0); },


  218 =>  /* arg: lhs "=" arg_rhs  */
  /* "src/parser/parse.y":2009  */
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
  /* "src/parser/parse.y":2019  */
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
  /* "src/parser/parse.y":2029  */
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
  /* "src/parser/parse.y":2044  */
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
  /* "src/parser/parse.y":2061  */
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
  /* "src/parser/parse.y":2078  */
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
  /* "src/parser/parse.y":2095  */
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
  /* "src/parser/parse.y":2112  */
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
  /* "src/parser/parse.y":2128  */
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
  /* "src/parser/parse.y":2138  */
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
  /* "src/parser/parse.y":2154  */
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
  /* "src/parser/parse.y":2170  */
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
  /* "src/parser/parse.y":2184  */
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
  /* "src/parser/parse.y":2198  */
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
  /* "src/parser/parse.y":2211  */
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
  /* "src/parser/parse.y":2224  */
                    {
                        yyval = Value::Node(
                            self.builder.binary_op( BoxedNode::from(yystack.owned_value_at(2)),  Token::from(yystack.owned_value_at(1)),  BoxedNode::from(yystack.owned_value_at(0)))?
                        );
                    },


  234 =>  /* arg: arg "-" arg  */
  /* "src/parser/parse.y":2230  */
                    {
                        yyval = Value::Node(
                            self.builder.binary_op( BoxedNode::from(yystack.owned_value_at(2)),  Token::from(yystack.owned_value_at(1)),  BoxedNode::from(yystack.owned_value_at(0)))?
                        );
                    },


  235 =>  /* arg: arg "* (tSTAR2)" arg  */
  /* "src/parser/parse.y":2236  */
                    {
                        yyval = Value::Node(
                            self.builder.binary_op( BoxedNode::from(yystack.owned_value_at(2)),  Token::from(yystack.owned_value_at(1)),  BoxedNode::from(yystack.owned_value_at(0)))?
                        );
                    },


  236 =>  /* arg: arg "/" arg  */
  /* "src/parser/parse.y":2242  */
                    {
                        yyval = Value::Node(
                            self.builder.binary_op( BoxedNode::from(yystack.owned_value_at(2)),  Token::from(yystack.owned_value_at(1)),  BoxedNode::from(yystack.owned_value_at(0)))?
                        );
                    },


  237 =>  /* arg: arg "%" arg  */
  /* "src/parser/parse.y":2248  */
                    {
                        yyval = Value::Node(
                            self.builder.binary_op( BoxedNode::from(yystack.owned_value_at(2)),  Token::from(yystack.owned_value_at(1)),  BoxedNode::from(yystack.owned_value_at(0)))?
                        );
                    },


  238 =>  /* arg: arg "**" arg  */
  /* "src/parser/parse.y":2254  */
                    {
                        yyval = Value::Node(
                            self.builder.binary_op( BoxedNode::from(yystack.owned_value_at(2)),  Token::from(yystack.owned_value_at(1)),  BoxedNode::from(yystack.owned_value_at(0)))?
                        );
                    },


  239 =>  /* arg: tUMINUS_NUM simple_numeric "**" arg  */
  /* "src/parser/parse.y":2260  */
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
  /* "src/parser/parse.y":2273  */
                    {
                        yyval = Value::Node(
                            self.builder.unary_op(
                                 Token::from(yystack.owned_value_at(1)),
                                 BoxedNode::from(yystack.owned_value_at(0))
                            )?
                        );
                    },


  241 =>  /* arg: "unary-" arg  */
  /* "src/parser/parse.y":2282  */
                    {
                        yyval = Value::Node(
                            self.builder.unary_op(
                                 Token::from(yystack.owned_value_at(1)),
                                 BoxedNode::from(yystack.owned_value_at(0))
                            )?
                        );
                    },


  242 =>  /* arg: arg "|" arg  */
  /* "src/parser/parse.y":2291  */
                    {
                        yyval = Value::Node(
                            self.builder.binary_op( BoxedNode::from(yystack.owned_value_at(2)),  Token::from(yystack.owned_value_at(1)),  BoxedNode::from(yystack.owned_value_at(0)))?
                        );
                    },


  243 =>  /* arg: arg "^" arg  */
  /* "src/parser/parse.y":2297  */
                    {
                        yyval = Value::Node(
                            self.builder.binary_op( BoxedNode::from(yystack.owned_value_at(2)),  Token::from(yystack.owned_value_at(1)),  BoxedNode::from(yystack.owned_value_at(0)))?
                        );
                    },


  244 =>  /* arg: arg "& (tAMPER2)" arg  */
  /* "src/parser/parse.y":2303  */
                    {
                        yyval = Value::Node(
                            self.builder.binary_op( BoxedNode::from(yystack.owned_value_at(2)),  Token::from(yystack.owned_value_at(1)),  BoxedNode::from(yystack.owned_value_at(0)))?
                        );
                    },


  245 =>  /* arg: arg "<=>" arg  */
  /* "src/parser/parse.y":2309  */
                    {
                        yyval = Value::Node(
                            self.builder.binary_op( BoxedNode::from(yystack.owned_value_at(2)),  Token::from(yystack.owned_value_at(1)),  BoxedNode::from(yystack.owned_value_at(0)))?
                        );
                    },


  246 =>  /* arg: rel_expr  */
  /* "src/parser/parse.y":2315  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  247 =>  /* arg: arg "==" arg  */
  /* "src/parser/parse.y":2319  */
                    {
                        yyval = Value::Node(
                            self.builder.binary_op( BoxedNode::from(yystack.owned_value_at(2)),  Token::from(yystack.owned_value_at(1)),  BoxedNode::from(yystack.owned_value_at(0)))?
                        );
                    },


  248 =>  /* arg: arg "===" arg  */
  /* "src/parser/parse.y":2325  */
                    {
                        yyval = Value::Node(
                            self.builder.binary_op( BoxedNode::from(yystack.owned_value_at(2)),  Token::from(yystack.owned_value_at(1)),  BoxedNode::from(yystack.owned_value_at(0)))?
                        );
                    },


  249 =>  /* arg: arg "!=" arg  */
  /* "src/parser/parse.y":2331  */
                    {
                        yyval = Value::Node(
                            self.builder.binary_op( BoxedNode::from(yystack.owned_value_at(2)),  Token::from(yystack.owned_value_at(1)),  BoxedNode::from(yystack.owned_value_at(0)))?
                        );
                    },


  250 =>  /* arg: arg "=~" arg  */
  /* "src/parser/parse.y":2337  */
                    {
                        yyval = Value::Node(
                            self.builder.match_op( BoxedNode::from(yystack.owned_value_at(2)),  Token::from(yystack.owned_value_at(1)),  BoxedNode::from(yystack.owned_value_at(0)))?
                        );
                    },


  251 =>  /* arg: arg "!~" arg  */
  /* "src/parser/parse.y":2343  */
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
  /* "src/parser/parse.y":2353  */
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
  /* "src/parser/parse.y":2364  */
                    {
                        yyval = Value::Node(
                            self.builder.unary_op(
                                 Token::from(yystack.owned_value_at(1)),
                                 BoxedNode::from(yystack.owned_value_at(0))
                            )?
                        );
                    },


  254 =>  /* arg: arg "<<" arg  */
  /* "src/parser/parse.y":2373  */
                    {
                        yyval = Value::Node(
                            self.builder.binary_op( BoxedNode::from(yystack.owned_value_at(2)),  Token::from(yystack.owned_value_at(1)),  BoxedNode::from(yystack.owned_value_at(0)))?
                        );
                    },


  255 =>  /* arg: arg ">>" arg  */
  /* "src/parser/parse.y":2379  */
                    {
                        yyval = Value::Node(
                            self.builder.binary_op( BoxedNode::from(yystack.owned_value_at(2)),  Token::from(yystack.owned_value_at(1)),  BoxedNode::from(yystack.owned_value_at(0)))?
                        );
                    },


  256 =>  /* arg: arg "&&" arg  */
  /* "src/parser/parse.y":2385  */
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
  /* "src/parser/parse.y":2396  */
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
  /* "src/parser/parse.y":2407  */
                    {
                        self.context.set_in_defined(true);
                        yyval = Value::None;
                    },


  259 =>  /* arg: "`defined?'" opt_nl @10 arg  */
  /* "src/parser/parse.y":2412  */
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
  /* "src/parser/parse.y":2425  */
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
  /* "src/parser/parse.y":2440  */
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
  /* "src/parser/parse.y":2461  */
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
  /* "src/parser/parse.y":2482  */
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
  /* "src/parser/parse.y":2519  */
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
  /* "src/parser/parse.y":2542  */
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
  /* "src/parser/parse.y":2581  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  267 =>  /* relop: ">"  */
  /* "src/parser/parse.y":2587  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  268 =>  /* relop: "<"  */
  /* "src/parser/parse.y":2591  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  269 =>  /* relop: ">="  */
  /* "src/parser/parse.y":2595  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  270 =>  /* relop: "<="  */
  /* "src/parser/parse.y":2599  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  271 =>  /* rel_expr: arg relop arg  */
  /* "src/parser/parse.y":2605  */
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
  /* "src/parser/parse.y":2615  */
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
  /* "src/parser/parse.y":2632  */
                    {
                        let arg =  BoxedNode::from(yystack.owned_value_at(0));
                        self.value_expr(&arg)?;
                        yyval = Value::Node(arg);
                    },


  274 =>  /* aref_args: none  */
  /* "src/parser/parse.y":2640  */
                    {
                        yyval = Value::NodeList( Box::default() );
                    },


  275 =>  /* aref_args: args trailer  */
  /* "src/parser/parse.y":2644  */
                    {
                        yyval =  yystack.owned_value_at(1);
                    },


  276 =>  /* aref_args: args "," assocs trailer  */
  /* "src/parser/parse.y":2648  */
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
  /* "src/parser/parse.y":2660  */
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
  /* "src/parser/parse.y":2676  */
                    {
                        let arg =  BoxedNode::from(yystack.owned_value_at(0));
                        self.value_expr(&arg)?;
                        yyval = Value::Node(arg);
                    },


  279 =>  /* arg_rhs: arg "`rescue' modifier" arg  */
  /* "src/parser/parse.y":2682  */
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
  /* "src/parser/parse.y":2707  */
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
  /* "src/parser/parse.y":2717  */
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
  /* "src/parser/parse.y":2728  */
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
  /* "src/parser/parse.y":2749  */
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
  /* "src/parser/parse.y":2765  */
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
  /* "src/parser/parse.y":2775  */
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
  /* "src/parser/parse.y":2788  */
                    {
                        yyval = Value::NodeList( Box::default() );
                    },


  287 =>  /* opt_call_args: call_args  */
  /* "src/parser/parse.y":2792  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  288 =>  /* opt_call_args: args ","  */
  /* "src/parser/parse.y":2796  */
                    {
                        yyval =  yystack.owned_value_at(1);
                    },


  289 =>  /* opt_call_args: args "," assocs ","  */
  /* "src/parser/parse.y":2800  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(3));
                        let pair = *self.builder.associate(None,  NodeList::from(yystack.owned_value_at(1)), None);
                        nodes.push(pair);
                        yyval = Value::NodeList(nodes);
                    },


  290 =>  /* opt_call_args: assocs ","  */
  /* "src/parser/parse.y":2807  */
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
  /* "src/parser/parse.y":2823  */
                    {
                        let command =  Node::from(yystack.owned_value_at(0));
                        self.value_expr(&command)?;
                        yyval = Value::NodeList( Box::new(vec![ command ]) );
                    },


  292 =>  /* call_args: endless_command_def  */
  /* "src/parser/parse.y":2829  */
                    {
                        self.builder.since(40, yystack.location_at (0))?;
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  293 =>  /* call_args: args opt_block_arg  */
  /* "src/parser/parse.y":2834  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(1));
                        nodes.append(&mut  NodeList::from(yystack.owned_value_at(0)));

                        yyval = Value::NodeList(nodes);
                    },


  294 =>  /* call_args: assocs opt_block_arg  */
  /* "src/parser/parse.y":2841  */
                    {
                        let hash = *self.builder.associate(None,  NodeList::from(yystack.owned_value_at(1)), None);
                        let mut opt_block_arg =  NodeList::from(yystack.owned_value_at(0));

                        let mut nodes = Box::new(Vec::with_capacity(1 + opt_block_arg.len()));
                        nodes.push(hash);
                        nodes.append(&mut opt_block_arg);

                        yyval = Value::NodeList(nodes);
                    },


  295 =>  /* call_args: args "," assocs opt_block_arg  */
  /* "src/parser/parse.y":2852  */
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
  /* "src/parser/parse.y":2864  */
                    {
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  297 =>  /* @11: %empty  */
  /* "src/parser/parse.y":2869  */
                    {
                        let lookahead =
                            matches!(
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
                        yyval = Value::None;
                    },


  298 =>  /* command_args: @11 call_args  */
  /* "src/parser/parse.y":2886  */
                    {
                        let lookahead = matches!(self.last_token_type, Lexer::tLBRACE_ARG);

                        if lookahead { self.yylexer.cmdarg.pop() }
                        self.yylexer.cmdarg.pop();
                        if lookahead { self.yylexer.cmdarg.push(false) }

                        yyval =  yystack.owned_value_at(0);
                    },


  299 =>  /* block_arg: "&" arg_value  */
  /* "src/parser/parse.y":2898  */
                    {
                        yyval = Value::Node(
                            self.builder.block_pass(
                                 Token::from(yystack.owned_value_at(1)),
                                Some( BoxedNode::from(yystack.owned_value_at(0)))
                            )
                        );
                    },


  300 =>  /* block_arg: "&"  */
  /* "src/parser/parse.y":2907  */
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
  /* "src/parser/parse.y":2923  */
                    {
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  302 =>  /* opt_block_arg: none  */
  /* "src/parser/parse.y":2927  */
                    {
                        yyval = Value::NodeList( Box::default() );
                    },


  303 =>  /* args: arg_value  */
  /* "src/parser/parse.y":2933  */
                    {
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  304 =>  /* args: "*" arg_value  */
  /* "src/parser/parse.y":2937  */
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
  /* "src/parser/parse.y":2950  */
                    {
                        yyval = Value::NodeList(
                            Box::new(
                                vec![ *self.builder.forwarded_restarg( Token::from(yystack.owned_value_at(0)))? ]
                            )
                        );
                    },


  306 =>  /* args: args "," arg_value  */
  /* "src/parser/parse.y":2958  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(2));
                        nodes.push(  Node::from(yystack.owned_value_at(0)) );
                        yyval = Value::NodeList(nodes);
                    },


  307 =>  /* args: args "," "*" arg_value  */
  /* "src/parser/parse.y":2964  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(3));
                        let splat = *self.builder.splat( Token::from(yystack.owned_value_at(1)), Some( BoxedNode::from(yystack.owned_value_at(0))));
                        nodes.push(splat);
                        yyval = Value::NodeList(nodes);
                    },


  308 =>  /* args: args "," "*"  */
  /* "src/parser/parse.y":2971  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(2));
                        nodes.push(*self.builder.forwarded_restarg( Token::from(yystack.owned_value_at(0)))?);
                        yyval = Value::NodeList(nodes);
                    },


  309 =>  /* mrhs_arg: mrhs  */
  /* "src/parser/parse.y":2979  */
                    {
                        yyval = Value::Node(
                            self.builder.array(None,  NodeList::from(yystack.owned_value_at(0)), None)
                        );
                    },


  310 =>  /* mrhs_arg: arg_value  */
  /* "src/parser/parse.y":2985  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  311 =>  /* mrhs: args "," arg_value  */
  /* "src/parser/parse.y":2991  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(2));
                        nodes.push(  Node::from(yystack.owned_value_at(0)) );
                        yyval = Value::NodeList(nodes);
                    },


  312 =>  /* mrhs: args "," "*" arg_value  */
  /* "src/parser/parse.y":2997  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(3));
                        nodes.push(
                            *self.builder.splat( Token::from(yystack.owned_value_at(1)), Some( BoxedNode::from(yystack.owned_value_at(0))))
                        );
                        yyval = Value::NodeList(nodes);
                    },


  313 =>  /* mrhs: "*" arg_value  */
  /* "src/parser/parse.y":3005  */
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
  /* "src/parser/parse.y":3020  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  315 =>  /* primary: strings  */
  /* "src/parser/parse.y":3024  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  316 =>  /* primary: xstring  */
  /* "src/parser/parse.y":3028  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  317 =>  /* primary: regexp  */
  /* "src/parser/parse.y":3032  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  318 =>  /* primary: words  */
  /* "src/parser/parse.y":3036  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  319 =>  /* primary: qwords  */
  /* "src/parser/parse.y":3040  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  320 =>  /* primary: symbols  */
  /* "src/parser/parse.y":3044  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  321 =>  /* primary: qsymbols  */
  /* "src/parser/parse.y":3048  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  322 =>  /* primary: var_ref  */
  /* "src/parser/parse.y":3052  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  323 =>  /* primary: backref  */
  /* "src/parser/parse.y":3056  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  324 =>  /* primary: "method"  */
  /* "src/parser/parse.y":3060  */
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
  /* "src/parser/parse.y":3073  */
                    {
                        self.yylexer.cmdarg.push(false);
                        yyval = Value::None;
                    },


  326 =>  /* primary: k_begin @12 bodystmt k_end  */
  /* "src/parser/parse.y":3079  */
                    {
                        self.yylexer.cmdarg.pop();

                        yyval = Value::Node(
                            self.builder.begin_keyword( Token::from(yystack.owned_value_at(3)),  MaybeBoxedNode::from(yystack.owned_value_at(1)),  Token::from(yystack.owned_value_at(0)))
                        );
                    },


  327 =>  /* @13: %empty  */
  /* "src/parser/parse.y":3086  */
                                       { self.yylexer.lex_state.set(EXPR_ENDARG); yyval = Value::None; },


  328 =>  /* primary: "( arg" compstmt @13 ")"  */
  /* "src/parser/parse.y":3087  */
                    {
                        let stmt =  MaybeBoxedNode::from(yystack.owned_value_at(2));
                        if let Some(stmt) = &stmt {
                            self.builder.check_paren_arg(stmt)?;
                        }
                        if let Some(separator) = self.separator(&yystack.location_at (3), &stmt, &yystack.location_at (0)) {
                            self.builder.since(33, &separator)?;
                        }
                        yyval = Value::Node(
                            self.builder.begin(
                                 Token::from(yystack.owned_value_at(3)),
                                stmt,
                                 Token::from(yystack.owned_value_at(0))
                            )
                        );
                    },


  329 =>  /* primary: "(" compstmt ")"  */
  /* "src/parser/parse.y":3104  */
                    {
                        yyval = Value::Node(
                            self.builder.begin(
                                 Token::from(yystack.owned_value_at(2)),
                                 MaybeBoxedNode::from(yystack.owned_value_at(1)),
                                 Token::from(yystack.owned_value_at(0))
                            )
                        );
                    },


  330 =>  /* primary: primary_value "::" "constant"  */
  /* "src/parser/parse.y":3114  */
                    {
                        yyval = Value::Node(
                            self.builder.const_fetch(
                                 BoxedNode::from(yystack.owned_value_at(2)),
                                 Token::from(yystack.owned_value_at(1)),
                                 Token::from(yystack.owned_value_at(0)),
                            )
                        );
                    },


  331 =>  /* primary: ":: at EXPR_BEG" "constant"  */
  /* "src/parser/parse.y":3124  */
                    {
                        yyval = Value::Node(
                            self.builder.const_global( Token::from(yystack.owned_value_at(1)),  Token::from(yystack.owned_value_at(0)))
                        );
                    },


  332 =>  /* primary: "[" aref_args "]"  */
  /* "src/parser/parse.y":3130  */
                    {
                        yyval = Value::Node(
                            self.builder.array(
                                Some( Token::from(yystack.owned_value_at(2))),
                                 NodeList::from(yystack.owned_value_at(1)),
                                Some( Token::from(yystack.owned_value_at(0)))
                            )
                        );
                    },


  333 =>  /* primary: "{" assoc_list "}"  */
  /* "src/parser/parse.y":3140  */
                    {
                        yyval = Value::Node(
                            self.builder.associate(
                                Some( Token::from(yystack.owned_value_at(2))),
                                 NodeList::from(yystack.owned_value_at(1)),
                                Some( Token::from(yystack.owned_value_at(0)))
                            )
                        );
                    },


  334 =>  /* primary: k_return  */
  /* "src/parser/parse.y":3150  */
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


  335 =>  /* primary: "`yield'" "( (tLPAREN2)" call_args rparen  */
  /* "src/parser/parse.y":3162  */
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


  336 =>  /* primary: "`yield'" "( (tLPAREN2)" block_command rparen  */
  /* "src/parser/parse.y":3174  */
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


  337 =>  /* primary: "`yield'" "( (tLPAREN2)" rparen  */
  /* "src/parser/parse.y":3187  */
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


  338 =>  /* primary: "`yield'"  */
  /* "src/parser/parse.y":3199  */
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


  339 =>  /* @14: %empty  */
  /* "src/parser/parse.y":3211  */
                    {
                        self.context.set_in_defined(true);
                        yyval = Value::None;
                    },


  340 =>  /* primary: "`defined?'" opt_nl "( (tLPAREN2)" @14 expr rparen  */
  /* "src/parser/parse.y":3216  */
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


  341 =>  /* primary: "`not'" "( (tLPAREN2)" expr rparen  */
  /* "src/parser/parse.y":3229  */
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


  342 =>  /* primary: "`not'" "( (tLPAREN2)" rparen  */
  /* "src/parser/parse.y":3240  */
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


  343 =>  /* primary: fcall brace_block  */
  /* "src/parser/parse.y":3251  */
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


  344 =>  /* primary: method_call  */
  /* "src/parser/parse.y":3273  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  345 =>  /* primary: method_call brace_block  */
  /* "src/parser/parse.y":3277  */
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


  346 =>  /* primary: lambda  */
  /* "src/parser/parse.y":3294  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  347 =>  /* primary: k_if expr_value then compstmt if_tail k_end  */
  /* "src/parser/parse.y":3301  */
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


  348 =>  /* primary: k_unless expr_value then compstmt opt_else k_end  */
  /* "src/parser/parse.y":3320  */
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


  349 =>  /* primary: k_while expr_value_do compstmt k_end  */
  /* "src/parser/parse.y":3338  */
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


  350 =>  /* primary: k_until expr_value_do compstmt k_end  */
  /* "src/parser/parse.y":3354  */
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


  351 =>  /* @15: %empty  */
  /* "src/parser/parse.y":3368  */
                    {
                        // TODO: there's a warning that wq/parser doesn't trigger,
                        // search for `p->case_labels`
                        yyval = Value::None;
                    },


  352 =>  /* primary: k_case expr_value opt_terms @15 case_body k_end  */
  /* "src/parser/parse.y":3375  */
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


  353 =>  /* @16: %empty  */
  /* "src/parser/parse.y":3391  */
                    {
                        // TODO: there's a warning that wq/parser doesn't trigger,
                        // search for `p->case_labels`
                        yyval = Value::None;
                    },


  354 =>  /* primary: k_case opt_terms @16 case_body k_end  */
  /* "src/parser/parse.y":3398  */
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


  355 =>  /* primary: k_case expr_value opt_terms p_case_body k_end  */
  /* "src/parser/parse.y":3416  */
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


  356 =>  /* primary: k_for for_var "`in'" expr_value_do compstmt k_end  */
  /* "src/parser/parse.y":3434  */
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


  357 =>  /* @17: %empty  */
  /* "src/parser/parse.y":3449  */
                    {
                        self.local_push();
                        self.context.set_in_class(true);
                        yyval = Value::None;
                    },


  358 =>  /* primary: k_class cpath superclass @17 bodystmt k_end  */
  /* "src/parser/parse.y":3456  */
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


  359 =>  /* @18: %empty  */
  /* "src/parser/parse.y":3479  */
                    {
                        let in_class = self.version >= 34 && !self.context.in_def();
                        self.context.set_in_def(false);
                        self.context.set_in_class(in_class);
                        self.local_push();
                        yyval = Value::None;
                    },


  360 =>  /* primary: k_class "<<" expr @18 term bodystmt k_end  */
  /* "src/parser/parse.y":3489  */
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


  361 =>  /* @19: %empty  */
  /* "src/parser/parse.y":3506  */
                    {
                        self.local_push();
                        self.context.set_in_class(true);
                        yyval = Value::None;
                    },


  362 =>  /* primary: k_module cpath @19 bodystmt k_end  */
  /* "src/parser/parse.y":3513  */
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


  363 =>  /* primary: defn_head f_arglist bodystmt k_end  */
  /* "src/parser/parse.y":3532  */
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


  364 =>  /* primary: defs_head f_arglist bodystmt k_end  */
  /* "src/parser/parse.y":3551  */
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


  365 =>  /* primary: "`break'"  */
  /* "src/parser/parse.y":3572  */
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


  366 =>  /* primary: "`next'"  */
  /* "src/parser/parse.y":3584  */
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


  367 =>  /* primary: "`redo'"  */
  /* "src/parser/parse.y":3596  */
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


  368 =>  /* primary: "`retry'"  */
  /* "src/parser/parse.y":3608  */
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


  369 =>  /* primary_value: primary  */
  /* "src/parser/parse.y":3622  */
                    {
                        let primary =  BoxedNode::from(yystack.owned_value_at(0));
                        self.value_expr(&primary)?;
                        yyval = Value::Node(primary);
                    },


  370 =>  /* k_begin: "`begin'"  */
  /* "src/parser/parse.y":3630  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  371 =>  /* k_if: "`if'"  */
  /* "src/parser/parse.y":3636  */
                    {
                        self.warn_eol(yystack.location_at (0), "if");
                        yyval =  yystack.owned_value_at(0);
                    },


  372 =>  /* k_unless: "`unless'"  */
  /* "src/parser/parse.y":3643  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  373 =>  /* k_while: "`while'"  */
  /* "src/parser/parse.y":3649  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  374 =>  /* k_until: "`until'"  */
  /* "src/parser/parse.y":3655  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  375 =>  /* k_case: "`case'"  */
  /* "src/parser/parse.y":3661  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  376 =>  /* k_for: "`for'"  */
  /* "src/parser/parse.y":3667  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  377 =>  /* k_class: "`class'"  */
  /* "src/parser/parse.y":3673  */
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


  378 =>  /* k_module: "`module'"  */
  /* "src/parser/parse.y":3686  */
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


  379 =>  /* k_def: "`def'"  */
  /* "src/parser/parse.y":3699  */
                    {
                        yyval =  yystack.owned_value_at(0);
                        self.context.set_in_argdef(true);
                    },


  380 =>  /* k_do: "`do'"  */
  /* "src/parser/parse.y":3706  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  381 =>  /* k_do_block: "`do' for block"  */
  /* "src/parser/parse.y":3712  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  382 =>  /* k_rescue: "`rescue'"  */
  /* "src/parser/parse.y":3718  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  383 =>  /* k_ensure: "`ensure'"  */
  /* "src/parser/parse.y":3724  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  384 =>  /* k_when: "`when'"  */
  /* "src/parser/parse.y":3730  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  385 =>  /* k_else: "`else'"  */
  /* "src/parser/parse.y":3736  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  386 =>  /* k_elsif: "`elsif'"  */
  /* "src/parser/parse.y":3742  */
                    {
                        self.warn_eol(yystack.location_at (0), "elsif");
                        yyval =  yystack.owned_value_at(0);
                    },


  387 =>  /* k_end: "`end'"  */
  /* "src/parser/parse.y":3749  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  388 =>  /* k_return: "`return'"  */
  /* "src/parser/parse.y":3755  */
                    {
                        if self.version >= 25 && self.context.in_class() && !self.context.in_def() && !(self.context.in_block() || self.context.in_lambda()) {
                            return self.yyerror(yystack.location_at (0), DiagnosticMessage::InvalidReturnInClassOrModuleBody {});
                        }
                        yyval =  yystack.owned_value_at(0);
                    },


  389 =>  /* then: term  */
  /* "src/parser/parse.y":3764  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  390 =>  /* then: "`then'"  */
  /* "src/parser/parse.y":3768  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  391 =>  /* then: term "`then'"  */
  /* "src/parser/parse.y":3772  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  392 =>  /* do: term  */
  /* "src/parser/parse.y":3778  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  393 =>  /* do: "`do' for condition"  */
  /* "src/parser/parse.y":3782  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  394 =>  /* if_tail: opt_else  */
  /* "src/parser/parse.y":3788  */
                    {
                        let (keyword_t, body) =  OptElse::from(yystack.owned_value_at(0)).map(|else_| (Some(else_.else_t), else_.body)).unwrap_or_else(|| (None, None));
                        yyval = Value::new_if_tail(IfTail { keyword_t, body });
                    },


  395 =>  /* if_tail: k_elsif expr_value then compstmt if_tail  */
  /* "src/parser/parse.y":3795  */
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


  396 =>  /* opt_else: none  */
  /* "src/parser/parse.y":3820  */
                    {
                        yyval = Value::new_opt_else(None);
                    },


  397 =>  /* opt_else: k_else compstmt  */
  /* "src/parser/parse.y":3824  */
                    {
                        let else_t =  Token::from(yystack.owned_value_at(1));
                        let body   =  MaybeBoxedNode::from(yystack.owned_value_at(0));
                        yyval = Value::new_opt_else(Some(Else { else_t, body }));
                    },


  398 =>  /* for_var: lhs  */
  /* "src/parser/parse.y":3832  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  399 =>  /* for_var: mlhs  */
  /* "src/parser/parse.y":3836  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  400 =>  /* f_marg: f_norm_arg  */
  /* "src/parser/parse.y":3842  */
                    {
                        yyval = Value::Node(
                            self.builder.arg( Token::from(yystack.owned_value_at(0)))?
                        );
                    },


  401 =>  /* f_marg: "(" f_margs rparen  */
  /* "src/parser/parse.y":3848  */
                    {
                        yyval = Value::Node(
                            self.builder.multi_lhs(
                                Some( Token::from(yystack.owned_value_at(2))),
                                 NodeList::from(yystack.owned_value_at(1)),
                                Some( Token::from(yystack.owned_value_at(0)))
                            )
                        );
                    },


  402 =>  /* f_marg_list: f_marg  */
  /* "src/parser/parse.y":3860  */
                    {
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  403 =>  /* f_marg_list: f_marg_list "," f_marg  */
  /* "src/parser/parse.y":3864  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(2));
                        nodes.push(  Node::from(yystack.owned_value_at(0)) );
                        yyval = Value::NodeList(nodes);
                    },


  404 =>  /* f_margs: f_marg_list  */
  /* "src/parser/parse.y":3872  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  405 =>  /* f_margs: f_marg_list "," f_rest_marg  */
  /* "src/parser/parse.y":3876  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(2));
                        nodes.push(  Node::from(yystack.owned_value_at(0)) );
                        yyval = Value::NodeList(nodes);
                    },


  406 =>  /* f_margs: f_marg_list "," f_rest_marg "," f_marg_list  */
  /* "src/parser/parse.y":3882  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(4));
                        let f_rest_marg =  Node::from(yystack.owned_value_at(2));
                        let mut f_marg_list =  NodeList::from(yystack.owned_value_at(0));

                        nodes.reserve(1 + f_marg_list.len());
                        nodes.push(f_rest_marg);
                        nodes.append(&mut f_marg_list);

                        yyval = Value::NodeList(nodes);
                    },


  407 =>  /* f_margs: f_rest_marg  */
  /* "src/parser/parse.y":3894  */
                    {
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  408 =>  /* f_margs: f_rest_marg "," f_marg_list  */
  /* "src/parser/parse.y":3898  */
                    {
                        let f_rest_marg =  Node::from(yystack.owned_value_at(2));
                        let mut f_marg_list =  NodeList::from(yystack.owned_value_at(0));

                        let mut nodes = Box::new( Vec::with_capacity(1 + f_marg_list.len()) );
                        nodes.push(f_rest_marg);
                        nodes.append(&mut f_marg_list);

                        yyval = Value::NodeList(nodes);
                    },


  409 =>  /* f_rest_marg: "*" f_norm_arg  */
  /* "src/parser/parse.y":3911  */
                    {
                        yyval = Value::Node(
                            self.builder.restarg( Token::from(yystack.owned_value_at(1)), Some( Token::from(yystack.owned_value_at(0))))?
                        );
                    },


  410 =>  /* f_rest_marg: "*"  */
  /* "src/parser/parse.y":3917  */
                    {
                        yyval = Value::Node(
                            self.builder.restarg( Token::from(yystack.owned_value_at(0)), None)?
                        );
                    },


  411 =>  /* f_any_kwrest: f_kwrest  */
  /* "src/parser/parse.y":3925  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  412 =>  /* f_any_kwrest: f_no_kwarg  */
  /* "src/parser/parse.y":3929  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  413 =>  /* @20: %empty  */
  /* "src/parser/parse.y":3934  */
                    {
                        self.context.set_in_argdef(false);
                        yyval = Value::None;
                    },


  414 =>  /* f_eq: @20 "="  */
  /* "src/parser/parse.y":3939  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  415 =>  /* block_args_tail: f_block_kwarg "," f_kwrest opt_f_block_arg  */
  /* "src/parser/parse.y":3945  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(3));
                        let mut f_kwrest =  NodeList::from(yystack.owned_value_at(1));
                        let mut opt_f_block_arg =  NodeList::from(yystack.owned_value_at(0));

                        nodes.reserve(f_kwrest.len() + opt_f_block_arg.len());
                        nodes.append(&mut f_kwrest);
                        nodes.append(&mut opt_f_block_arg);

                        yyval = Value::NodeList(nodes);
                    },


  416 =>  /* block_args_tail: f_block_kwarg opt_f_block_arg  */
  /* "src/parser/parse.y":3957  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(1));
                        nodes.append(&mut  NodeList::from(yystack.owned_value_at(0)));

                        yyval = Value::NodeList(nodes);
                    },


  417 =>  /* block_args_tail: f_any_kwrest opt_f_block_arg  */
  /* "src/parser/parse.y":3964  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(1));
                        nodes.append(&mut  NodeList::from(yystack.owned_value_at(0)));

                        yyval = Value::NodeList(nodes);
                    },


  418 =>  /* block_args_tail: f_block_arg  */
  /* "src/parser/parse.y":3971  */
                    {
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  419 =>  /* opt_block_args_tail: "," block_args_tail  */
  /* "src/parser/parse.y":3978  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  420 =>  /* opt_block_args_tail: %empty  */
  /* "src/parser/parse.y":3982  */
                    {
                        yyval = Value::NodeList( Box::default() );
                    },


  421 =>  /* excessed_comma: ","  */
  /* "src/parser/parse.y":3988  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  422 =>  /* block_param: f_arg "," f_block_optarg "," f_rest_arg opt_block_args_tail  */
  /* "src/parser/parse.y":3994  */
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


  423 =>  /* block_param: f_arg "," f_block_optarg "," f_rest_arg "," f_arg opt_block_args_tail  */
  /* "src/parser/parse.y":4008  */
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


  424 =>  /* block_param: f_arg "," f_block_optarg opt_block_args_tail  */
  /* "src/parser/parse.y":4024  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(3));
                        let mut f_block_optarg =  NodeList::from(yystack.owned_value_at(1));
                        let mut opt_block_args_tail =  NodeList::from(yystack.owned_value_at(0));

                        nodes.reserve(f_block_optarg.len() + opt_block_args_tail.len());
                        nodes.append(&mut f_block_optarg);
                        nodes.append(&mut opt_block_args_tail);

                        yyval = Value::NodeList(nodes);
                    },


  425 =>  /* block_param: f_arg "," f_block_optarg "," f_arg opt_block_args_tail  */
  /* "src/parser/parse.y":4036  */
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


  426 =>  /* block_param: f_arg "," f_rest_arg opt_block_args_tail  */
  /* "src/parser/parse.y":4050  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(3));
                        let mut f_rest_arg =  NodeList::from(yystack.owned_value_at(1));
                        let mut opt_block_args_tail =  NodeList::from(yystack.owned_value_at(0));

                        nodes.reserve(f_rest_arg.len() + opt_block_args_tail.len());
                        nodes.append(&mut f_rest_arg);
                        nodes.append(&mut opt_block_args_tail);

                        yyval = Value::NodeList(nodes);
                    },


  427 =>  /* block_param: f_arg excessed_comma  */
  /* "src/parser/parse.y":4062  */
                    {
                        yyval =  yystack.owned_value_at(1);
                    },


  428 =>  /* block_param: f_arg "," f_rest_arg "," f_arg opt_block_args_tail  */
  /* "src/parser/parse.y":4066  */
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


  429 =>  /* block_param: f_arg opt_block_args_tail  */
  /* "src/parser/parse.y":4080  */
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


  430 =>  /* block_param: f_block_optarg "," f_rest_arg opt_block_args_tail  */
  /* "src/parser/parse.y":4098  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(3));
                        let mut f_rest_arg =  NodeList::from(yystack.owned_value_at(1));
                        let mut opt_block_args_tail =  NodeList::from(yystack.owned_value_at(0));

                        nodes.reserve(f_rest_arg.len() + opt_block_args_tail.len());
                        nodes.append(&mut f_rest_arg);
                        nodes.append(&mut opt_block_args_tail);

                        yyval = Value::NodeList(nodes);
                    },


  431 =>  /* block_param: f_block_optarg "," f_rest_arg "," f_arg opt_block_args_tail  */
  /* "src/parser/parse.y":4110  */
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


  432 =>  /* block_param: f_block_optarg opt_block_args_tail  */
  /* "src/parser/parse.y":4124  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(1));
                        nodes.append(&mut  NodeList::from(yystack.owned_value_at(0)));

                        yyval = Value::NodeList(nodes);
                    },


  433 =>  /* block_param: f_block_optarg "," f_arg opt_block_args_tail  */
  /* "src/parser/parse.y":4131  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(3));
                        let mut f_arg =  NodeList::from(yystack.owned_value_at(1));
                        let mut opt_block_args_tail =  NodeList::from(yystack.owned_value_at(0));

                        nodes.reserve(f_arg.len() + opt_block_args_tail.len());
                        nodes.append(&mut f_arg);
                        nodes.append(&mut opt_block_args_tail);

                        yyval = Value::NodeList(nodes);
                    },


  434 =>  /* block_param: f_rest_arg opt_block_args_tail  */
  /* "src/parser/parse.y":4143  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(1));
                        nodes.append(&mut  NodeList::from(yystack.owned_value_at(0)));

                        yyval = Value::NodeList(nodes);
                    },


  435 =>  /* block_param: f_rest_arg "," f_arg opt_block_args_tail  */
  /* "src/parser/parse.y":4150  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(3));
                        let mut f_arg =  NodeList::from(yystack.owned_value_at(1));
                        let mut opt_block_args_tail =  NodeList::from(yystack.owned_value_at(0));

                        nodes.reserve(f_arg.len() + opt_block_args_tail.len());
                        nodes.append(&mut f_arg);
                        nodes.append(&mut opt_block_args_tail);

                        yyval = Value::NodeList(nodes);
                    },


  436 =>  /* block_param: block_args_tail  */
  /* "src/parser/parse.y":4162  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  437 =>  /* opt_block_param: none  */
  /* "src/parser/parse.y":4168  */
                    {
                        yyval = Value::MaybeNode(
                            self.builder.args(None, vec![], None)
                        );
                    },


  438 =>  /* opt_block_param: block_param_def  */
  /* "src/parser/parse.y":4174  */
                    {
                        self.yylexer.command_start = true;
                        yyval =  yystack.owned_value_at(0);
                    },


  439 =>  /* block_param_def: "|" opt_bv_decl "|"  */
  /* "src/parser/parse.y":4181  */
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


  440 =>  /* block_param_def: "|" block_param opt_bv_decl "|"  */
  /* "src/parser/parse.y":4195  */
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


  441 =>  /* opt_bv_decl: opt_nl  */
  /* "src/parser/parse.y":4215  */
                    {
                        yyval = Value::NodeList( Box::default() );
                    },


  442 =>  /* opt_bv_decl: opt_nl ";" bv_decls opt_nl  */
  /* "src/parser/parse.y":4219  */
                    {
                        yyval =  yystack.owned_value_at(1);
                    },


  443 =>  /* bv_decls: bvar  */
  /* "src/parser/parse.y":4225  */
                    {
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  444 =>  /* bv_decls: bv_decls "," bvar  */
  /* "src/parser/parse.y":4229  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(2));
                        nodes.push(  Node::from(yystack.owned_value_at(0)) );
                        yyval = Value::NodeList(nodes);
                    },


  445 =>  /* bvar: "local variable or method"  */
  /* "src/parser/parse.y":4237  */
                    {
                        let ident_t =  Token::from(yystack.owned_value_at(0));
                        self.static_env.declare(clone_value(&ident_t).as_str());
                        yyval = Value::Node(
                            self.builder.shadowarg(ident_t)?
                        );
                    },


  446 =>  /* bvar: f_bad_arg  */
  /* "src/parser/parse.y":4245  */
                    {
                        yyval = Value::None;
                    },


  447 =>  /* @21: %empty  */
  /* "src/parser/parse.y":4251  */
                    {
                        self.static_env.extend_dynamic();
                        self.max_numparam_stack.push(false);
                        yyval = Value::Num(self.yylexer.lpar_beg);
                        self.yylexer.lpar_beg = self.yylexer.paren_nest;
                    },


  448 =>  /* @22: %empty  */
  /* "src/parser/parse.y":4257  */
                    {
                        yyval = Value::Context(self.context.dump());
                        self.context.set_in_lambda(true);
                    },


  449 =>  /* @23: %empty  */
  /* "src/parser/parse.y":4262  */
                    {
                        self.yylexer.cmdarg.push(false);
                        yyval = Value::None;
                    },


  450 =>  /* lambda: "->" @21 @22 f_larglist @23 lambda_body  */
  /* "src/parser/parse.y":4267  */
                    {
                        self.yylexer.lpar_beg =  Num::from(yystack.owned_value_at(4));

                        let lambda_call = self.builder.call_lambda( Token::from(yystack.owned_value_at(5)));
                        let args = self.max_numparam_stack.args_type( MaybeBoxedNode::from(yystack.owned_value_at(2)));
                        let LambdaBody { begin_t, body, end_t } =  LambdaBody::from(yystack.owned_value_at(0));

                        self.max_numparam_stack.pop();
                        self.static_env.unextend();
                        self.yylexer.cmdarg.pop();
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


  451 =>  /* f_larglist: "( (tLPAREN2)" f_args opt_bv_decl ")"  */
  /* "src/parser/parse.y":4292  */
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


  452 =>  /* f_larglist: f_args  */
  /* "src/parser/parse.y":4308  */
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


  453 =>  /* @24: %empty  */
  /* "src/parser/parse.y":4321  */
                    {
                        yyval = Value::Context(self.context.dump());
                        self.context.set_in_lambda(true);
                    },


  454 =>  /* lambda_body: tLAMBEG @24 compstmt "}"  */
  /* "src/parser/parse.y":4326  */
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


  455 =>  /* @25: %empty  */
  /* "src/parser/parse.y":4337  */
                    {
                        yyval = Value::Context(self.context.dump());
                        self.context.set_in_lambda(true);
                    },


  456 =>  /* lambda_body: "`do' for lambda" @25 bodystmt k_end  */
  /* "src/parser/parse.y":4342  */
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


  457 =>  /* @26: %empty  */
  /* "src/parser/parse.y":4356  */
                    {
                        yyval = Value::Context(self.context.dump());
                        self.context.set_in_block(true);
                    },


  458 =>  /* do_block: k_do_block @26 do_body k_end  */
  /* "src/parser/parse.y":4361  */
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


  459 =>  /* block_call: command do_block  */
  /* "src/parser/parse.y":4376  */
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


  460 =>  /* block_call: block_call call_op2 operation2 opt_paren_args  */
  /* "src/parser/parse.y":4389  */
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


  461 =>  /* block_call: block_call call_op2 paren_args  */
  /* "src/parser/parse.y":4403  */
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


  462 =>  /* block_call: block_call call_op2 operation2 opt_paren_args brace_block  */
  /* "src/parser/parse.y":4418  */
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


  463 =>  /* block_call: block_call call_op2 operation2 command_args do_block  */
  /* "src/parser/parse.y":4441  */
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


  464 =>  /* method_call: fcall paren_args  */
  /* "src/parser/parse.y":4465  */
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


  465 =>  /* method_call: primary_value call_op operation2 opt_paren_args  */
  /* "src/parser/parse.y":4480  */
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


  466 =>  /* method_call: primary_value "::" operation2 paren_args  */
  /* "src/parser/parse.y":4495  */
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


  467 =>  /* method_call: primary_value "::" operation3  */
  /* "src/parser/parse.y":4510  */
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


  468 =>  /* method_call: primary_value call_op paren_args  */
  /* "src/parser/parse.y":4523  */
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


  469 =>  /* method_call: primary_value "::" paren_args  */
  /* "src/parser/parse.y":4538  */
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


  470 =>  /* method_call: "`super'" paren_args  */
  /* "src/parser/parse.y":4553  */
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


  471 =>  /* method_call: "`super'"  */
  /* "src/parser/parse.y":4567  */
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


  472 =>  /* method_call: primary_value "[ (tLBRACK2)" block_command rbracket  */
  /* "src/parser/parse.y":4579  */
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


  473 =>  /* method_call: primary_value "[ (tLBRACK2)" opt_call_args rbracket  */
  /* "src/parser/parse.y":4591  */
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


  474 =>  /* @27: %empty  */
  /* "src/parser/parse.y":4604  */
                    {
                        yyval = Value::Context(self.context.dump());
                        self.context.set_in_block(true);
                    },


  475 =>  /* brace_block: "{ (tLCURLY)" @27 brace_body "}"  */
  /* "src/parser/parse.y":4609  */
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


  476 =>  /* @28: %empty  */
  /* "src/parser/parse.y":4623  */
                    {
                        yyval = Value::Context(self.context.dump());
                        self.context.set_in_block(true);
                    },


  477 =>  /* brace_block: k_do @28 do_body k_end  */
  /* "src/parser/parse.y":4628  */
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


  478 =>  /* @29: %empty  */
  /* "src/parser/parse.y":4643  */
                    {
                        self.static_env.extend_dynamic();
                        self.max_numparam_stack.push(false);
                        yyval = Value::None;
                    },


  479 =>  /* brace_body: @29 opt_block_param compstmt  */
  /* "src/parser/parse.y":4649  */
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


  480 =>  /* @30: %empty  */
  /* "src/parser/parse.y":4664  */
                    {
                        self.static_env.extend_dynamic();
                        self.max_numparam_stack.push(false);
                        self.yylexer.cmdarg.push(false);
                        yyval = Value::None;
                    },


  481 =>  /* do_body: @30 opt_block_param bodystmt  */
  /* "src/parser/parse.y":4671  */
                    {
                        self.check_plain_body(25)?;
                        let args_type = self.max_numparam_stack.args_type( MaybeBoxedNode::from(yystack.owned_value_at(1)));

                        self.max_numparam_stack.pop();
                        self.static_env.unextend();
                        self.yylexer.cmdarg.pop();

                        yyval = Value::new_do_body(
                            DoBody { args_type, body:  MaybeBoxedNode::from(yystack.owned_value_at(0)) }
                        );
                    },


  482 =>  /* case_args: arg_value  */
  /* "src/parser/parse.y":4686  */
                    {
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  483 =>  /* case_args: "*" arg_value  */
  /* "src/parser/parse.y":4690  */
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


  484 =>  /* case_args: case_args "," arg_value  */
  /* "src/parser/parse.y":4703  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(2));
                        nodes.push(  Node::from(yystack.owned_value_at(0)) );
                        yyval = Value::NodeList(nodes);
                    },


  485 =>  /* case_args: case_args "," "*" arg_value  */
  /* "src/parser/parse.y":4709  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(3));
                        let splat = *self.builder.splat( Token::from(yystack.owned_value_at(1)), Some( BoxedNode::from(yystack.owned_value_at(0))));
                        nodes.push(splat);
                        yyval = Value::NodeList(nodes);
                    },


  486 =>  /* case_body: k_when case_args then compstmt cases  */
  /* "src/parser/parse.y":4720  */
                    {
                        let when = *self.builder.when( Token::from(yystack.owned_value_at(4)),  NodeList::from(yystack.owned_value_at(3)),  Token::from(yystack.owned_value_at(2)),  MaybeBoxedNode::from(yystack.owned_value_at(1)));
                        let Cases { mut when_bodies, opt_else } =  Cases::from(yystack.owned_value_at(0));

                        let mut nodes = Vec::with_capacity(1 + when_bodies.len());
                        nodes.push(when);
                        nodes.append(&mut when_bodies);

                        yyval = Value::new_case_body(CaseBody { when_bodies: nodes, opt_else });
                    },


  487 =>  /* cases: opt_else  */
  /* "src/parser/parse.y":4733  */
                    {
                        yyval = Value::new_cases(Cases { when_bodies: vec![], opt_else:  OptElse::from(yystack.owned_value_at(0)) });
                    },


  488 =>  /* cases: case_body  */
  /* "src/parser/parse.y":4737  */
                    {
                        let CaseBody { when_bodies, opt_else } =  CaseBody::from(yystack.owned_value_at(0));
                        yyval = Value::new_cases(Cases { when_bodies, opt_else });
                    },


  489 =>  /* @31: %empty  */
  /* "src/parser/parse.y":4744  */
                    {
                        self.builder.since(27, yystack.location_at (0))?;
                        self.yylexer.lex_state.set(EXPR_BEG|EXPR_LABEL);
                        self.yylexer.command_start = false;
                        self.pattern_variables.push();
                        self.pattern_hash_keys.push();

                        yyval = Value::Bool(self.context.in_kwarg());
                        self.context.set_in_kwarg(true);
                    },


  490 =>  /* @32: %empty  */
  /* "src/parser/parse.y":4755  */
                    {
                        self.context.set_in_kwarg( Bool::from(yystack.owned_value_at(2)));
                        self.pattern_variables.pop();
                        self.pattern_hash_keys.pop();
                        yyval = Value::None;
                    },


  491 =>  /* p_case_body: "`in'" @31 p_top_expr then @32 compstmt p_cases  */
  /* "src/parser/parse.y":4763  */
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


  492 =>  /* p_cases: opt_else  */
  /* "src/parser/parse.y":4784  */
                    {
                        yyval = Value::new_p_cases(PCases { in_bodies: vec![], opt_else:  OptElse::from(yystack.owned_value_at(0)) });
                    },


  493 =>  /* p_cases: p_case_body  */
  /* "src/parser/parse.y":4788  */
                    {
                        let PCaseBody { in_bodies, opt_else } =  PCaseBody::from(yystack.owned_value_at(0));
                        yyval = Value::new_p_cases(PCases { in_bodies, opt_else });
                    },


  494 =>  /* p_top_expr: p_top_expr_body  */
  /* "src/parser/parse.y":4795  */
                    {
                        yyval = Value::new_p_top_expr(PTopExpr { pattern:  BoxedNode::from(yystack.owned_value_at(0)), guard: None });
                    },


  495 =>  /* p_top_expr: p_top_expr_body "`if' modifier" expr_value  */
  /* "src/parser/parse.y":4799  */
                    {
                        let guard = self.builder.if_guard( Token::from(yystack.owned_value_at(1)),  BoxedNode::from(yystack.owned_value_at(0)));
                        yyval = Value::new_p_top_expr(PTopExpr { pattern:  BoxedNode::from(yystack.owned_value_at(2)), guard: Some(guard) });
                    },


  496 =>  /* p_top_expr: p_top_expr_body "`unless' modifier" expr_value  */
  /* "src/parser/parse.y":4804  */
                    {
                        let guard = self.builder.unless_guard( Token::from(yystack.owned_value_at(1)),  BoxedNode::from(yystack.owned_value_at(0)));
                        yyval = Value::new_p_top_expr(PTopExpr { pattern:  BoxedNode::from(yystack.owned_value_at(2)), guard: Some(guard) });
                    },


  497 =>  /* p_top_expr_body: p_expr  */
  /* "src/parser/parse.y":4811  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  498 =>  /* p_top_expr_body: p_expr ","  */
  /* "src/parser/parse.y":4815  */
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


  499 =>  /* p_top_expr_body: p_expr "," p_args  */
  /* "src/parser/parse.y":4826  */
                    {
                        let MatchPatternWithTrailingComma { mut elements, trailing_comma } =  MatchPatternWithTrailingComma::from(yystack.owned_value_at(0));

                        let mut nodes = Vec::with_capacity(1 + elements.len());
                        nodes.push( Node::from(yystack.owned_value_at(2)));
                        nodes.append(&mut elements);

                        yyval = Value::Node(
                            self.builder.array_pattern(None, nodes, trailing_comma, None)
                        );
                    },


  500 =>  /* p_top_expr_body: p_find  */
  /* "src/parser/parse.y":4838  */
                    {
                        yyval = Value::Node(
                            self.builder.find_pattern(None,  NodeList::from(yystack.owned_value_at(0)), None)
                        );
                    },


  501 =>  /* p_top_expr_body: p_args_tail  */
  /* "src/parser/parse.y":4844  */
                    {
                        yyval = Value::Node(
                            self.builder.array_pattern(None,  NodeList::from(yystack.owned_value_at(0)), None, None)
                        );
                    },


  502 =>  /* p_top_expr_body: p_kwargs  */
  /* "src/parser/parse.y":4850  */
                    {
                        yyval = Value::Node(
                            self.builder.hash_pattern(None,  NodeList::from(yystack.owned_value_at(0)), None)
                        );
                    },


  503 =>  /* p_expr: p_as  */
  /* "src/parser/parse.y":4858  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  504 =>  /* p_as: p_expr "=>" p_variable  */
  /* "src/parser/parse.y":4864  */
                    {
                        yyval = Value::Node(
                            self.builder.match_as(
                                 BoxedNode::from(yystack.owned_value_at(2)),
                                 Token::from(yystack.owned_value_at(1)),
                                 BoxedNode::from(yystack.owned_value_at(0))
                            )
                        );
                    },


  505 =>  /* p_as: p_alt  */
  /* "src/parser/parse.y":4874  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  506 =>  /* p_alt: p_alt "|" p_expr_basic  */
  /* "src/parser/parse.y":4880  */
                    {
                        yyval = Value::Node(
                            self.builder.match_alt(
                                 BoxedNode::from(yystack.owned_value_at(2)),
                                 Token::from(yystack.owned_value_at(1)),
                                 BoxedNode::from(yystack.owned_value_at(0))
                            )
                        );
                    },


  507 =>  /* p_alt: p_expr_basic  */
  /* "src/parser/parse.y":4890  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  508 =>  /* p_lparen: "( (tLPAREN2)"  */
  /* "src/parser/parse.y":4896  */
                    {
                        yyval =  yystack.owned_value_at(0);
                        self.pattern_hash_keys.push();
                    },


  509 =>  /* p_lbracket: "[ (tLBRACK2)"  */
  /* "src/parser/parse.y":4903  */
                    {
                        yyval =  yystack.owned_value_at(0);
                        self.pattern_hash_keys.push();
                    },


  510 =>  /* p_expr_basic: p_value  */
  /* "src/parser/parse.y":4910  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  511 =>  /* p_expr_basic: p_variable  */
  /* "src/parser/parse.y":4914  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  512 =>  /* p_expr_basic: p_const p_lparen p_args rparen  */
  /* "src/parser/parse.y":4918  */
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


  513 =>  /* p_expr_basic: p_const p_lparen p_find rparen  */
  /* "src/parser/parse.y":4932  */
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


  514 =>  /* p_expr_basic: p_const p_lparen p_kwargs rparen  */
  /* "src/parser/parse.y":4945  */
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


  515 =>  /* p_expr_basic: p_const "( (tLPAREN2)" rparen  */
  /* "src/parser/parse.y":4958  */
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


  516 =>  /* p_expr_basic: p_const p_lbracket p_args rbracket  */
  /* "src/parser/parse.y":4977  */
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


  517 =>  /* p_expr_basic: p_const p_lbracket p_find rbracket  */
  /* "src/parser/parse.y":4991  */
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


  518 =>  /* p_expr_basic: p_const p_lbracket p_kwargs rbracket  */
  /* "src/parser/parse.y":5004  */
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


  519 =>  /* p_expr_basic: p_const "[ (tLBRACK2)" rbracket  */
  /* "src/parser/parse.y":5017  */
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


  520 =>  /* p_expr_basic: "[" p_args rbracket  */
  /* "src/parser/parse.y":5036  */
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


  521 =>  /* p_expr_basic: "[" p_find rbracket  */
  /* "src/parser/parse.y":5048  */
                    {
                        yyval = Value::Node(
                            self.builder.find_pattern(
                                Some( Token::from(yystack.owned_value_at(2))),
                                 NodeList::from(yystack.owned_value_at(1)),
                                Some( Token::from(yystack.owned_value_at(0)))
                            )
                        );
                    },


  522 =>  /* p_expr_basic: "[" rbracket  */
  /* "src/parser/parse.y":5058  */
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


  523 =>  /* @33: %empty  */
  /* "src/parser/parse.y":5069  */
                    {
                        self.pattern_hash_keys.push();
                        yyval = Value::Bool(self.context.in_kwarg());
                        self.context.set_in_kwarg(false);
                    },


  524 =>  /* p_expr_basic: "{" @33 p_kwargs rbrace  */
  /* "src/parser/parse.y":5075  */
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


  525 =>  /* p_expr_basic: "{" rbrace  */
  /* "src/parser/parse.y":5087  */
                    {
                        yyval = Value::Node(
                            self.builder.hash_pattern(
                                Some( Token::from(yystack.owned_value_at(1))),
                                vec![],
                                Some( Token::from(yystack.owned_value_at(0))),
                            )
                        );
                    },


  526 =>  /* @34: %empty  */
  /* "src/parser/parse.y":5097  */
                    {
                        self.pattern_hash_keys.push();
                        yyval = Value::None;
                    },


  527 =>  /* p_expr_basic: "(" @34 p_expr rparen  */
  /* "src/parser/parse.y":5102  */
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


  528 =>  /* p_args: p_expr  */
  /* "src/parser/parse.y":5115  */
                    {
                        yyval = Value::new_match_pattern_with_trailing_comma(
                            MatchPatternWithTrailingComma {
                                elements: vec![  Node::from(yystack.owned_value_at(0)) ],
                                trailing_comma: None
                            }
                        );
                    },


  529 =>  /* p_args: p_args_head  */
  /* "src/parser/parse.y":5124  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  530 =>  /* p_args: p_args_head p_arg  */
  /* "src/parser/parse.y":5128  */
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


  531 =>  /* p_args: p_args_head p_rest  */
  /* "src/parser/parse.y":5140  */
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


  532 =>  /* p_args: p_args_head p_rest "," p_args_post  */
  /* "src/parser/parse.y":5153  */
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


  533 =>  /* p_args: p_args_tail  */
  /* "src/parser/parse.y":5170  */
                    {
                        yyval = Value::new_match_pattern_with_trailing_comma(
                            MatchPatternWithTrailingComma {
                                elements:  NodeList::from(yystack.owned_value_at(0)),
                                trailing_comma: None
                            }
                        );
                    },


  534 =>  /* p_args_head: p_arg ","  */
  /* "src/parser/parse.y":5181  */
                    {
                        yyval = Value::new_match_pattern_with_trailing_comma(
                            MatchPatternWithTrailingComma {
                                elements: vec![ Node::from(yystack.owned_value_at(1))],
                                trailing_comma: Some( Token::from(yystack.owned_value_at(0))),
                            }
                        );
                    },


  535 =>  /* p_args_head: p_args_head p_arg ","  */
  /* "src/parser/parse.y":5190  */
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


  536 =>  /* p_args_tail: p_rest  */
  /* "src/parser/parse.y":5204  */
                    {
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  537 =>  /* p_args_tail: p_rest "," p_args_post  */
  /* "src/parser/parse.y":5208  */
                    {
                        let mut p_args_post =  NodeList::from(yystack.owned_value_at(0));
                        let mut nodes = Box::new(Vec::with_capacity(1 + p_args_post.len()));
                        nodes.push( Node::from(yystack.owned_value_at(2)));
                        nodes.append(&mut p_args_post);

                        yyval = Value::NodeList(nodes);
                    },


  538 =>  /* p_find: p_rest "," p_args_post "," p_rest  */
  /* "src/parser/parse.y":5219  */
                    {
                        self.builder.since(30, yystack.location_at (0))?;
                        let mut p_args_post =  NodeList::from(yystack.owned_value_at(2));
                        let mut nodes = Box::new(Vec::with_capacity(1 + p_args_post.len() + 1));
                        nodes.push( Node::from(yystack.owned_value_at(4)));
                        nodes.append(&mut p_args_post);
                        nodes.push( Node::from(yystack.owned_value_at(0)));

                        yyval = Value::NodeList(nodes);
                    },


  539 =>  /* p_rest: "*" "local variable or method"  */
  /* "src/parser/parse.y":5233  */
                    {
                        yyval = Value::Node(
                            self.builder.match_rest( Token::from(yystack.owned_value_at(1)), Some( Token::from(yystack.owned_value_at(0))))?
                        );
                    },


  540 =>  /* p_rest: "*"  */
  /* "src/parser/parse.y":5239  */
                    {
                        yyval = Value::Node(
                            self.builder.match_rest( Token::from(yystack.owned_value_at(0)), None)?
                        );
                    },


  541 =>  /* p_args_post: p_arg  */
  /* "src/parser/parse.y":5247  */
                    {
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  542 =>  /* p_args_post: p_args_post "," p_arg  */
  /* "src/parser/parse.y":5251  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(2));
                        nodes.push(  Node::from(yystack.owned_value_at(0)) );
                        yyval = Value::NodeList(nodes);
                    },


  543 =>  /* p_arg: p_expr  */
  /* "src/parser/parse.y":5259  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  544 =>  /* p_kwargs: p_kwarg "," p_any_kwrest  */
  /* "src/parser/parse.y":5265  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(2));
                        nodes.append(&mut  NodeList::from(yystack.owned_value_at(0)));

                        yyval = Value::NodeList(nodes);
                    },


  545 =>  /* p_kwargs: p_kwarg  */
  /* "src/parser/parse.y":5272  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  546 =>  /* p_kwargs: p_kwarg ","  */
  /* "src/parser/parse.y":5276  */
                    {
                        yyval =  yystack.owned_value_at(1);
                    },


  547 =>  /* p_kwargs: p_any_kwrest  */
  /* "src/parser/parse.y":5280  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  548 =>  /* p_kwarg: p_kw  */
  /* "src/parser/parse.y":5286  */
                    {
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  549 =>  /* p_kwarg: p_kwarg "," p_kw  */
  /* "src/parser/parse.y":5290  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(2));
                        nodes.push(  Node::from(yystack.owned_value_at(0)) );
                        yyval = Value::NodeList(nodes);
                    },


  550 =>  /* p_kw: p_kw_label p_expr  */
  /* "src/parser/parse.y":5298  */
                    {
                        yyval = Value::Node(
                            self.builder.match_pair(
                                 PKwLabel::from(yystack.owned_value_at(1)),
                                 BoxedNode::from(yystack.owned_value_at(0))
                            )?
                        );
                    },


  551 =>  /* p_kw: p_kw_label  */
  /* "src/parser/parse.y":5307  */
                    {
                        yyval = Value::Node(
                            self.builder.match_label(
                                 PKwLabel::from(yystack.owned_value_at(0)),
                            )?
                        );
                    },


  552 =>  /* p_kw_label: "label"  */
  /* "src/parser/parse.y":5317  */
                    {
                        yyval = Value::new_p_kw_label(
                            PKwLabel::PlainLabel( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  553 =>  /* p_kw_label: "string begin" string_contents tLABEL_END  */
  /* "src/parser/parse.y":5323  */
                    {
                        yyval = Value::new_p_kw_label(
                            PKwLabel::QuotedLabel( ( Token::from(yystack.owned_value_at(2)),  NodeList::from(yystack.owned_value_at(1)),  Token::from(yystack.owned_value_at(0))) )
                        );
                    },


  554 =>  /* p_kwrest: kwrest_mark "local variable or method"  */
  /* "src/parser/parse.y":5331  */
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


  555 =>  /* p_kwrest: kwrest_mark  */
  /* "src/parser/parse.y":5344  */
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


  556 =>  /* p_kwnorest: kwrest_mark "`nil'"  */
  /* "src/parser/parse.y":5359  */
                    {
                        yyval = Value::new_no_kw_rest(
                            NoKwRest {
                                kwrest_mark:  Token::from(yystack.owned_value_at(1)),
                                k_nil:  Token::from(yystack.owned_value_at(0))
                            }
                        );
                    },


  557 =>  /* p_any_kwrest: p_kwrest  */
  /* "src/parser/parse.y":5370  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  558 =>  /* p_any_kwrest: p_kwnorest  */
  /* "src/parser/parse.y":5374  */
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


  559 =>  /* p_value: p_primitive  */
  /* "src/parser/parse.y":5390  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  560 =>  /* p_value: p_primitive ".." p_primitive  */
  /* "src/parser/parse.y":5394  */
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


  561 =>  /* p_value: p_primitive "..." p_primitive  */
  /* "src/parser/parse.y":5410  */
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


  562 =>  /* p_value: p_primitive ".."  */
  /* "src/parser/parse.y":5426  */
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


  563 =>  /* p_value: p_primitive "..."  */
  /* "src/parser/parse.y":5439  */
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


  564 =>  /* p_value: p_var_ref  */
  /* "src/parser/parse.y":5452  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  565 =>  /* p_value: p_expr_ref  */
  /* "src/parser/parse.y":5456  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  566 =>  /* p_value: p_const  */
  /* "src/parser/parse.y":5460  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  567 =>  /* p_value: "(.." p_primitive  */
  /* "src/parser/parse.y":5464  */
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


  568 =>  /* p_value: "(..." p_primitive  */
  /* "src/parser/parse.y":5477  */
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


  569 =>  /* p_primitive: literal  */
  /* "src/parser/parse.y":5492  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  570 =>  /* p_primitive: strings  */
  /* "src/parser/parse.y":5496  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  571 =>  /* p_primitive: xstring  */
  /* "src/parser/parse.y":5500  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  572 =>  /* p_primitive: regexp  */
  /* "src/parser/parse.y":5504  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  573 =>  /* p_primitive: words  */
  /* "src/parser/parse.y":5508  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  574 =>  /* p_primitive: qwords  */
  /* "src/parser/parse.y":5512  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  575 =>  /* p_primitive: symbols  */
  /* "src/parser/parse.y":5516  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  576 =>  /* p_primitive: qsymbols  */
  /* "src/parser/parse.y":5520  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  577 =>  /* p_primitive: keyword_variable  */
  /* "src/parser/parse.y":5524  */
                    {
                        yyval = Value::Node(
                            self.builder.accessible( BoxedNode::from(yystack.owned_value_at(0)))
                        );
                    },


  578 =>  /* p_primitive: lambda  */
  /* "src/parser/parse.y":5530  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  579 =>  /* p_variable: "local variable or method"  */
  /* "src/parser/parse.y":5536  */
                    {
                        yyval = Value::Node(
                            self.builder.assignable(
                                self.builder.match_var( Token::from(yystack.owned_value_at(0)))?
                            )?
                        );
                    },


  580 =>  /* p_var_ref: "^" "local variable or method"  */
  /* "src/parser/parse.y":5546  */
                    {
                        let ident_t =  Token::from(yystack.owned_value_at(0));
                        let name = clone_value(&ident_t);
                        let implicit = self.version >= 34 && name == "it" && !self.max_numparam_stack.is_static();

                        if !implicit && !self.static_env.is_declared(name.as_str()) {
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


  581 =>  /* p_var_ref: "^" nonlocal_var  */
  /* "src/parser/parse.y":5564  */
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


  582 =>  /* p_expr_ref: "^" "(" expr_value rparen  */
  /* "src/parser/parse.y":5577  */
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


  583 =>  /* p_const: ":: at EXPR_BEG" cname  */
  /* "src/parser/parse.y":5597  */
                    {
                        yyval = Value::Node(
                            self.builder.const_global( Token::from(yystack.owned_value_at(1)),  Token::from(yystack.owned_value_at(0)))
                        );
                    },


  584 =>  /* p_const: p_const "::" cname  */
  /* "src/parser/parse.y":5603  */
                    {
                        yyval = Value::Node(
                            self.builder.const_fetch(
                                 BoxedNode::from(yystack.owned_value_at(2)),
                                 Token::from(yystack.owned_value_at(1)),
                                 Token::from(yystack.owned_value_at(0)),
                            )
                        );
                    },


  585 =>  /* p_const: "constant"  */
  /* "src/parser/parse.y":5613  */
                    {
                        yyval = Value::Node(self.builder.const_( Token::from(yystack.owned_value_at(0))));
                    },


  586 =>  /* opt_rescue: k_rescue exc_list exc_var then compstmt opt_rescue  */
  /* "src/parser/parse.y":5621  */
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


  587 =>  /* opt_rescue: none  */
  /* "src/parser/parse.y":5647  */
                    {
                        yyval = Value::NodeList( Box::default() );
                    },


  588 =>  /* exc_list: arg_value  */
  /* "src/parser/parse.y":5653  */
                    {
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  589 =>  /* exc_list: mrhs  */
  /* "src/parser/parse.y":5657  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  590 =>  /* exc_list: none  */
  /* "src/parser/parse.y":5661  */
                    {
                        yyval = Value::NodeList( Box::default() );
                    },


  591 =>  /* exc_var: "=>" lhs  */
  /* "src/parser/parse.y":5667  */
                    {
                        let assoc_t = Some( Token::from(yystack.owned_value_at(1)));
                        let exc_var = Some( BoxedNode::from(yystack.owned_value_at(0)));
                        yyval = Value::new_exc_var(ExcVar { assoc_t, exc_var });
                    },


  592 =>  /* exc_var: none  */
  /* "src/parser/parse.y":5673  */
                    {
                        yyval = Value::new_exc_var(ExcVar { assoc_t: None, exc_var: None });
                    },


  593 =>  /* opt_ensure: k_ensure compstmt  */
  /* "src/parser/parse.y":5679  */
                    {
                        let ensure_t =  Token::from(yystack.owned_value_at(1));
                        let body =  MaybeBoxedNode::from(yystack.owned_value_at(0));
                        yyval = Value::new_opt_ensure(Some(Ensure { ensure_t, body }));
                    },


  594 =>  /* opt_ensure: none  */
  /* "src/parser/parse.y":5685  */
                    {
                        yyval = Value::new_opt_ensure(None);
                    },


  595 =>  /* literal: numeric  */
  /* "src/parser/parse.y":5691  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  596 =>  /* literal: symbol  */
  /* "src/parser/parse.y":5695  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  597 =>  /* strings: string  */
  /* "src/parser/parse.y":5701  */
                    {
                        yyval = Value::Node(
                            self.builder.string_compose(
                                None,
                                 NodeList::from(yystack.owned_value_at(0)),
                                None
                            )
                        );
                    },


  598 =>  /* string: "char literal"  */
  /* "src/parser/parse.y":5713  */
                    {
                        yyval = Value::NodeList(
                            Box::new(
                                vec![
                                    *self.builder.character( Token::from(yystack.owned_value_at(0)))
                                ]
                            )
                        );
                    },


  599 =>  /* string: string1  */
  /* "src/parser/parse.y":5723  */
                    {
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  600 =>  /* string: string string1  */
  /* "src/parser/parse.y":5727  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(1));
                        nodes.push(  Node::from(yystack.owned_value_at(0)) );
                        yyval = Value::NodeList(nodes);
                    },


  601 =>  /* string1: "string begin" string_contents "string end"  */
  /* "src/parser/parse.y":5735  */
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


  602 =>  /* xstring: "backtick literal" xstring_contents "string end"  */
  /* "src/parser/parse.y":5749  */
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


  603 =>  /* regexp: "regexp literal" regexp_contents tREGEXP_END  */
  /* "src/parser/parse.y":5763  */
                    {
                        let regexp_end =  Token::from(yystack.owned_value_at(0));
                        let opts = self.builder.regexp_options(regexp_end.clone());
                        yyval = Value::Node(
                            self.builder.regexp_compose(
                                 Token::from(yystack.owned_value_at(2)),
                                 NodeList::from(yystack.owned_value_at(1)),
                                regexp_end,
                                opts
                            )
                        );
                    },


  604 =>  /* words: "word list" " " word_list "string end"  */
  /* "src/parser/parse.y":5778  */
                    {
                        yyval = Value::Node(
                            self.builder.words_compose(
                                 Token::from(yystack.owned_value_at(3)),
                                 NodeList::from(yystack.owned_value_at(1)),
                                 Token::from(yystack.owned_value_at(0))
                            )
                        );
                    },


  605 =>  /* word_list: %empty  */
  /* "src/parser/parse.y":5790  */
                    {
                        yyval = Value::NodeList( Box::default() );

                    },


  606 =>  /* word_list: word_list word " "  */
  /* "src/parser/parse.y":5795  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(2));
                        nodes.push(
                            *self.builder.word(  NodeList::from(yystack.owned_value_at(1)) )
                        );
                        yyval = Value::NodeList(nodes);
                    },


  607 =>  /* word: string_content  */
  /* "src/parser/parse.y":5805  */
                    {
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  608 =>  /* word: word string_content  */
  /* "src/parser/parse.y":5809  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(1));
                        nodes.push(  Node::from(yystack.owned_value_at(0)) );
                        yyval = Value::NodeList(nodes);
                    },


  609 =>  /* symbols: "symbol list" " " symbol_list "string end"  */
  /* "src/parser/parse.y":5817  */
                    {
                        yyval = Value::Node(
                            self.builder.symbols_compose(
                                 Token::from(yystack.owned_value_at(3)),
                                 NodeList::from(yystack.owned_value_at(1)),
                                 Token::from(yystack.owned_value_at(0))
                            )
                        );
                    },


  610 =>  /* symbol_list: %empty  */
  /* "src/parser/parse.y":5829  */
                    {
                        yyval = Value::NodeList( Box::default() );
                    },


  611 =>  /* symbol_list: symbol_list word " "  */
  /* "src/parser/parse.y":5833  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(2));
                        nodes.push(
                            *self.builder.word(  NodeList::from(yystack.owned_value_at(1)) )
                        );
                        yyval = Value::NodeList(nodes);
                    },


  612 =>  /* qwords: "verbatim word list" " " qword_list "string end"  */
  /* "src/parser/parse.y":5843  */
                    {
                        yyval = Value::Node(
                            self.builder.words_compose(
                                 Token::from(yystack.owned_value_at(3)),
                                 NodeList::from(yystack.owned_value_at(1)),
                                 Token::from(yystack.owned_value_at(0))
                            )
                        );
                    },


  613 =>  /* qsymbols: "verbatim symbol list" " " qsym_list "string end"  */
  /* "src/parser/parse.y":5855  */
                    {
                        yyval = Value::Node(
                            self.builder.symbols_compose(
                                 Token::from(yystack.owned_value_at(3)),
                                 NodeList::from(yystack.owned_value_at(1)),
                                 Token::from(yystack.owned_value_at(0))
                            )
                        );
                    },


  614 =>  /* qword_list: %empty  */
  /* "src/parser/parse.y":5867  */
                    {
                        yyval = Value::NodeList( Box::default() );
                    },


  615 =>  /* qword_list: qword_list "literal content" " "  */
  /* "src/parser/parse.y":5871  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(2));
                        nodes.push(
                            *self.builder.string_internal(  Token::from(yystack.owned_value_at(1)) )
                        );
                        yyval = Value::NodeList(nodes);
                    },


  616 =>  /* qsym_list: %empty  */
  /* "src/parser/parse.y":5881  */
                    {
                        yyval = Value::NodeList( Box::default() );
                    },


  617 =>  /* qsym_list: qsym_list "literal content" " "  */
  /* "src/parser/parse.y":5885  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(2));
                        nodes.push(
                            *self.builder.symbol_internal(  Token::from(yystack.owned_value_at(1)) )
                        );
                        yyval = Value::NodeList(nodes);
                    },


  618 =>  /* string_contents: %empty  */
  /* "src/parser/parse.y":5895  */
                    {
                        yyval = Value::NodeList( Box::default() );
                    },


  619 =>  /* string_contents: string_contents string_content  */
  /* "src/parser/parse.y":5899  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(1));
                        nodes.push( Node::from(yystack.owned_value_at(0)));
                        yyval = Value::NodeList(nodes);
                    },


  620 =>  /* xstring_contents: %empty  */
  /* "src/parser/parse.y":5907  */
                    {
                        yyval = Value::NodeList( Box::default() );
                    },


  621 =>  /* xstring_contents: xstring_contents string_content  */
  /* "src/parser/parse.y":5911  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(1));
                        nodes.push( Node::from(yystack.owned_value_at(0)));
                        yyval = Value::NodeList(nodes);
                    },


  622 =>  /* regexp_contents: %empty  */
  /* "src/parser/parse.y":5919  */
                    {
                        yyval = Value::NodeList( Box::default() );
                    },


  623 =>  /* regexp_contents: regexp_contents string_content  */
  /* "src/parser/parse.y":5923  */
                    {
                        let mut  nodes =  BoxedNodeList::from(yystack.owned_value_at(1));
                        nodes.push(  Node::from(yystack.owned_value_at(0)) );
                        yyval = Value::NodeList(nodes);
                    },


  624 =>  /* string_content: "literal content"  */
  /* "src/parser/parse.y":5931  */
                    {
                        yyval = Value::Node(
                            self.builder.string_internal( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  625 =>  /* @35: %empty  */
  /* "src/parser/parse.y":5937  */
                    {
                        yyval = Value::MaybeStrTerm(std::mem::take(&mut self.yylexer.strterm));
                        self.yylexer.lex_state.set(EXPR_BEG);
                    },


  626 =>  /* string_content: tSTRING_DVAR @35 string_dvar  */
  /* "src/parser/parse.y":5942  */
                    {
                        self.yylexer.strterm =  MaybeStrTerm::from(yystack.owned_value_at(1));
                        yyval =  yystack.owned_value_at(0);
                    },


  627 =>  /* @36: %empty  */
  /* "src/parser/parse.y":5947  */
                    {
                        self.yylexer.cmdarg.push(false);
                        self.yylexer.cond.push(false);
                        yyval = Value::None;
                    },


  628 =>  /* @37: %empty  */
  /* "src/parser/parse.y":5952  */
                    {
                        yyval = Value::MaybeStrTerm(std::mem::take(&mut self.yylexer.strterm));
                    },


  629 =>  /* @38: %empty  */
  /* "src/parser/parse.y":5955  */
                    {
                        yyval = Value::Num( self.yylexer.lex_state.get() );
                        self.yylexer.lex_state.set(EXPR_BEG);
                    },


  630 =>  /* @39: %empty  */
  /* "src/parser/parse.y":5959  */
                    {
                        yyval = Value::Num( self.yylexer.brace_nest );
                        self.yylexer.brace_nest = 0;
                    },


  631 =>  /* @40: %empty  */
  /* "src/parser/parse.y":5963  */
                    {
                        yyval = Value::Num( self.yylexer.buffer.heredoc_indent );
                        self.yylexer.buffer.heredoc_indent = 0;
                    },


  632 =>  /* string_content: tSTRING_DBEG @36 @37 @38 @39 @40 compstmt "tRCURLY"  */
  /* "src/parser/parse.y":5968  */
                    {
                        self.yylexer.cond.pop();
                        self.yylexer.cmdarg.pop();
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


  633 =>  /* string_dvar: "global variable"  */
  /* "src/parser/parse.y":5988  */
                    {
                        yyval = Value::Node(self.builder.gvar( Token::from(yystack.owned_value_at(0))));
                    },


  634 =>  /* string_dvar: "instance variable"  */
  /* "src/parser/parse.y":5992  */
                    {
                        yyval = Value::Node(self.builder.ivar( Token::from(yystack.owned_value_at(0))));

                    },


  635 =>  /* string_dvar: "class variable"  */
  /* "src/parser/parse.y":5997  */
                    {
                        yyval = Value::Node(self.builder.cvar( Token::from(yystack.owned_value_at(0))));
                    },


  636 =>  /* string_dvar: backref  */
  /* "src/parser/parse.y":6001  */
                    {
                        let node = match  Node::from(yystack.owned_value_at(0)) {
                            Node::BackRef(nodes::BackRef { name, expression_l }) if self.version < 33 => {
                                Node::Gvar(nodes::Gvar { name, expression_l })
                            }
                            node => node,
                        };
                        yyval = Value::Node(Box::new(node));
                    },


  637 =>  /* symbol: ssym  */
  /* "src/parser/parse.y":6012  */
                       { yyval =  yystack.owned_value_at(0); },


  638 =>  /* symbol: dsym  */
  /* "src/parser/parse.y":6013  */
                       { yyval =  yystack.owned_value_at(0); },


  639 =>  /* ssym: "symbol literal" sym  */
  /* "src/parser/parse.y":6017  */
                    {
                        self.yylexer.lex_state.set(EXPR_END);
                        yyval = Value::Node(
                            self.builder.symbol( Token::from(yystack.owned_value_at(1)),  Token::from(yystack.owned_value_at(0)))
                        );
                    },


  640 =>  /* sym: fname  */
  /* "src/parser/parse.y":6025  */
                        { yyval =  yystack.owned_value_at(0); },


  641 =>  /* sym: "instance variable"  */
  /* "src/parser/parse.y":6026  */
                        { yyval =  yystack.owned_value_at(0); },


  642 =>  /* sym: "global variable"  */
  /* "src/parser/parse.y":6027  */
                        { yyval =  yystack.owned_value_at(0); },


  643 =>  /* sym: "class variable"  */
  /* "src/parser/parse.y":6028  */
                        { yyval =  yystack.owned_value_at(0); },


  644 =>  /* dsym: "symbol literal" string_contents "string end"  */
  /* "src/parser/parse.y":6032  */
                    {
                        self.yylexer.lex_state.set(EXPR_END);
                        yyval = Value::Node(
                            self.builder.symbol_compose( Token::from(yystack.owned_value_at(2)),  NodeList::from(yystack.owned_value_at(1)),  Token::from(yystack.owned_value_at(0)))
                        );
                    },


  645 =>  /* numeric: simple_numeric  */
  /* "src/parser/parse.y":6041  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  646 =>  /* numeric: tUMINUS_NUM simple_numeric  */
  /* "src/parser/parse.y":6045  */
                    {
                        yyval = Value::Node(
                            self.builder.unary_num(
                                 Token::from(yystack.owned_value_at(1)),
                                 BoxedNode::from(yystack.owned_value_at(0))
                            )
                        );
                    },


  647 =>  /* simple_numeric: "integer literal"  */
  /* "src/parser/parse.y":6056  */
                    {
                        yyval = Value::Node(
                            self.builder.integer( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  648 =>  /* simple_numeric: "float literal"  */
  /* "src/parser/parse.y":6062  */
                    {
                        yyval = Value::Node(
                            self.builder.float( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  649 =>  /* simple_numeric: "rational literal"  */
  /* "src/parser/parse.y":6068  */
                    {
                        yyval = Value::Node(
                            self.builder.rational( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  650 =>  /* simple_numeric: "imaginary literal"  */
  /* "src/parser/parse.y":6074  */
                    {
                        yyval = Value::Node(
                            self.builder.complex( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  651 =>  /* nonlocal_var: "instance variable"  */
  /* "src/parser/parse.y":6082  */
                    {
                        yyval = Value::Node(
                            self.builder.ivar( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  652 =>  /* nonlocal_var: "global variable"  */
  /* "src/parser/parse.y":6088  */
                    {
                        yyval = Value::Node(
                            self.builder.gvar( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  653 =>  /* nonlocal_var: "class variable"  */
  /* "src/parser/parse.y":6094  */
                    {
                        yyval = Value::Node(
                            self.builder.cvar( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  654 =>  /* user_variable: "local variable or method"  */
  /* "src/parser/parse.y":6102  */
                    {
                        yyval = Value::Node(
                            self.builder.lvar( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  655 =>  /* user_variable: "instance variable"  */
  /* "src/parser/parse.y":6108  */
                    {
                        yyval = Value::Node(
                            self.builder.ivar( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  656 =>  /* user_variable: "global variable"  */
  /* "src/parser/parse.y":6114  */
                    {
                        yyval = Value::Node(
                            self.builder.gvar( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  657 =>  /* user_variable: "constant"  */
  /* "src/parser/parse.y":6120  */
                    {
                        yyval = Value::Node(
                            self.builder.const_( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  658 =>  /* user_variable: "class variable"  */
  /* "src/parser/parse.y":6126  */
                    {
                        yyval = Value::Node(
                            self.builder.cvar( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  659 =>  /* keyword_variable: "`nil'"  */
  /* "src/parser/parse.y":6134  */
                    {
                        yyval = Value::Node(
                            self.builder.nil( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  660 =>  /* keyword_variable: "`self'"  */
  /* "src/parser/parse.y":6140  */
                    {
                        yyval = Value::Node(
                            self.builder.self_( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  661 =>  /* keyword_variable: "`true'"  */
  /* "src/parser/parse.y":6146  */
                    {
                        yyval = Value::Node(
                            self.builder.true_( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  662 =>  /* keyword_variable: "`false'"  */
  /* "src/parser/parse.y":6152  */
                    {
                        yyval = Value::Node(
                            self.builder.false_( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  663 =>  /* keyword_variable: "`__FILE__'"  */
  /* "src/parser/parse.y":6158  */
                    {
                        yyval = Value::Node(
                            self.builder.__file__( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  664 =>  /* keyword_variable: "`__LINE__'"  */
  /* "src/parser/parse.y":6164  */
                    {
                        yyval = Value::Node(
                            self.builder.__line__( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  665 =>  /* keyword_variable: "`__ENCODING__'"  */
  /* "src/parser/parse.y":6170  */
                    {
                        yyval = Value::Node(
                            self.builder.__encoding__( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  666 =>  /* var_ref: user_variable  */
  /* "src/parser/parse.y":6178  */
                    {
                        yyval = Value::Node(
                            self.builder.accessible( BoxedNode::from(yystack.owned_value_at(0)))
                        );
                    },


  667 =>  /* var_ref: keyword_variable  */
  /* "src/parser/parse.y":6184  */
                    {
                        yyval = Value::Node(
                            self.builder.accessible( BoxedNode::from(yystack.owned_value_at(0)))
                        );
                    },


  668 =>  /* var_lhs: user_variable  */
  /* "src/parser/parse.y":6192  */
                    {
                        yyval = Value::Node(
                            self.builder.assignable( BoxedNode::from(yystack.owned_value_at(0)))?
                        );
                    },


  669 =>  /* var_lhs: keyword_variable  */
  /* "src/parser/parse.y":6198  */
                    {
                        yyval = Value::Node(
                            self.builder.assignable( BoxedNode::from(yystack.owned_value_at(0)))?
                        );
                    },


  670 =>  /* backref: "numbered reference"  */
  /* "src/parser/parse.y":6206  */
                    {
                        yyval = Value::Node(
                            self.builder.nth_ref( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  671 =>  /* backref: "back reference"  */
  /* "src/parser/parse.y":6212  */
                    {
                        yyval = Value::Node(
                            self.builder.back_ref( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  672 =>  /* @41: %empty  */
  /* "src/parser/parse.y":6220  */
                    {
                        self.yylexer.lex_state.set(EXPR_BEG);
                        self.yylexer.command_start = true;
                        yyval = Value::None;
                    },


  673 =>  /* superclass: "<" @41 expr_value term  */
  /* "src/parser/parse.y":6226  */
                    {
                        let lt_t  = Some( Token::from(yystack.owned_value_at(3)));
                        let value = Some( BoxedNode::from(yystack.owned_value_at(1)));
                        yyval = Value::new_superclass(
                            Superclass { lt_t, value }
                        );
                    },


  674 =>  /* superclass: %empty  */
  /* "src/parser/parse.y":6234  */
                    {
                        if self.version < 23 && !self.yylexer.is_before_term((yyloc).end) {
                            self.builder.since(23, &(yyloc))?;
                        }
                        yyval = Value::new_superclass(Superclass { lt_t: None, value: None });
                    },


  675 =>  /* f_opt_paren_args: f_paren_args  */
  /* "src/parser/parse.y":6243  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  676 =>  /* f_opt_paren_args: none  */
  /* "src/parser/parse.y":6247  */
                    {
                        self.context.set_in_argdef(false);
                        yyval = Value::MaybeNode(None);
                    },


  677 =>  /* f_paren_args: "( (tLPAREN2)" f_args rparen  */
  /* "src/parser/parse.y":6254  */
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


  678 =>  /* f_arglist: f_paren_args  */
  /* "src/parser/parse.y":6273  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  679 =>  /* @42: %empty  */
  /* "src/parser/parse.y":6276  */
                    {
                        yyval = Value::Context(self.context.dump());
                        self.context.set_in_kwarg(true);
                        self.context.set_in_argdef(true);
                        self.yylexer.lex_state.set(self.yylexer.lex_state.get()|EXPR_LABEL);
                    },


  680 =>  /* f_arglist: @42 f_args term  */
  /* "src/parser/parse.y":6283  */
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


  681 =>  /* args_tail: f_kwarg "," f_kwrest opt_f_block_arg  */
  /* "src/parser/parse.y":6297  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(3));
                        let mut f_kwrest =  NodeList::from(yystack.owned_value_at(1));
                        let mut opt_f_block_arg =  NodeList::from(yystack.owned_value_at(0));

                        nodes.reserve(f_kwrest.len() + opt_f_block_arg.len());
                        nodes.append(&mut f_kwrest);
                        nodes.append(&mut opt_f_block_arg);

                        yyval = Value::NodeList(nodes);
                    },


  682 =>  /* args_tail: f_kwarg opt_f_block_arg  */
  /* "src/parser/parse.y":6309  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(1));
                        nodes.append(&mut  NodeList::from(yystack.owned_value_at(0)));

                        yyval = Value::NodeList(nodes);
                    },


  683 =>  /* args_tail: f_any_kwrest opt_f_block_arg  */
  /* "src/parser/parse.y":6316  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(1));
                        nodes.append(&mut  NodeList::from(yystack.owned_value_at(0)));

                        yyval = Value::NodeList(nodes);
                    },


  684 =>  /* args_tail: f_block_arg  */
  /* "src/parser/parse.y":6323  */
                    {
                        yyval = Value::NodeList(
                            Box::new(
                                vec![  Node::from(yystack.owned_value_at(0)) ]
                            )
                        );
                    },


  685 =>  /* args_tail: args_forward  */
  /* "src/parser/parse.y":6331  */
                    {
                        let forward_arg = *self.builder.forward_arg( Token::from(yystack.owned_value_at(0)));
                        self.static_env.declare_forward_args();
                        yyval = Value::NodeList(
                            Box::new(
                                vec![ forward_arg ]
                            )
                        );
                    },


  686 =>  /* opt_args_tail: "," args_tail  */
  /* "src/parser/parse.y":6343  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  687 =>  /* opt_args_tail: %empty  */
  /* "src/parser/parse.y":6347  */
                    {
                        yyval = Value::NodeList( Box::default() );
                    },


  688 =>  /* f_args: f_arg "," f_optarg "," f_rest_arg opt_args_tail  */
  /* "src/parser/parse.y":6353  */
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


  689 =>  /* f_args: f_arg "," f_optarg "," f_rest_arg "," f_arg opt_args_tail  */
  /* "src/parser/parse.y":6367  */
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


  690 =>  /* f_args: f_arg "," f_optarg opt_args_tail  */
  /* "src/parser/parse.y":6383  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(3));
                        let mut f_optarg =  NodeList::from(yystack.owned_value_at(1));
                        let mut opt_args_tail =  NodeList::from(yystack.owned_value_at(0));

                        nodes.reserve(f_optarg.len() + opt_args_tail.len());
                        nodes.append(&mut f_optarg);
                        nodes.append(&mut opt_args_tail);

                        yyval = Value::NodeList(nodes);
                    },


  691 =>  /* f_args: f_arg "," f_optarg "," f_arg opt_args_tail  */
  /* "src/parser/parse.y":6395  */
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


  692 =>  /* f_args: f_arg "," f_rest_arg opt_args_tail  */
  /* "src/parser/parse.y":6409  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(3));
                        let mut f_rest_arg =  NodeList::from(yystack.owned_value_at(1));
                        let mut opt_args_tail =  NodeList::from(yystack.owned_value_at(0));

                        nodes.reserve(f_rest_arg.len() + opt_args_tail.len());
                        nodes.append(&mut f_rest_arg);
                        nodes.append(&mut opt_args_tail);

                        yyval = Value::NodeList(nodes);
                    },


  693 =>  /* f_args: f_arg "," f_rest_arg "," f_arg opt_args_tail  */
  /* "src/parser/parse.y":6421  */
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


  694 =>  /* f_args: f_arg opt_args_tail  */
  /* "src/parser/parse.y":6435  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(1));
                        nodes.append(&mut  NodeList::from(yystack.owned_value_at(0)));

                        yyval = Value::NodeList(nodes);
                    },


  695 =>  /* f_args: f_optarg "," f_rest_arg opt_args_tail  */
  /* "src/parser/parse.y":6442  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(3));
                        let mut f_rest_arg =  NodeList::from(yystack.owned_value_at(1));
                        let mut opt_args_tail =  NodeList::from(yystack.owned_value_at(0));

                        nodes.reserve(f_rest_arg.len() + opt_args_tail.len());
                        nodes.append(&mut f_rest_arg);
                        nodes.append(&mut opt_args_tail);

                        yyval = Value::NodeList(nodes);
                    },


  696 =>  /* f_args: f_optarg "," f_rest_arg "," f_arg opt_args_tail  */
  /* "src/parser/parse.y":6454  */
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


  697 =>  /* f_args: f_optarg opt_args_tail  */
  /* "src/parser/parse.y":6468  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(1));
                        nodes.append(&mut  NodeList::from(yystack.owned_value_at(0)));

                        yyval = Value::NodeList(nodes);
                    },


  698 =>  /* f_args: f_optarg "," f_arg opt_args_tail  */
  /* "src/parser/parse.y":6475  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(3));
                        let mut f_arg =  NodeList::from(yystack.owned_value_at(1));
                        let mut opt_args_tail =  NodeList::from(yystack.owned_value_at(0));

                        nodes.reserve(f_arg.len() + opt_args_tail.len());
                        nodes.append(&mut f_arg);
                        nodes.append(&mut opt_args_tail);

                        yyval = Value::NodeList(nodes);
                    },


  699 =>  /* f_args: f_rest_arg opt_args_tail  */
  /* "src/parser/parse.y":6487  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(1));
                        nodes.append(&mut  NodeList::from(yystack.owned_value_at(0)));

                        yyval = Value::NodeList(nodes);
                    },


  700 =>  /* f_args: f_rest_arg "," f_arg opt_args_tail  */
  /* "src/parser/parse.y":6494  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(3));
                        let mut f_arg =  NodeList::from(yystack.owned_value_at(1));
                        let mut opt_args_tail =  NodeList::from(yystack.owned_value_at(0));

                        nodes.reserve(f_arg.len() + opt_args_tail.len());
                        nodes.append(&mut f_arg);
                        nodes.append(&mut opt_args_tail);

                        yyval = Value::NodeList(nodes);
                    },


  701 =>  /* f_args: args_tail  */
  /* "src/parser/parse.y":6506  */
                    {
                        yyval = Value::NodeList( BoxedNodeList::from(yystack.owned_value_at(0)));
                    },


  702 =>  /* f_args: %empty  */
  /* "src/parser/parse.y":6510  */
                    {
                        yyval = Value::NodeList( Box::default() );
                    },


  703 =>  /* args_forward: "(..."  */
  /* "src/parser/parse.y":6516  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  704 =>  /* f_bad_arg: "constant"  */
  /* "src/parser/parse.y":6522  */
                    {
                        return self.yyerror(yystack.location_at (0), DiagnosticMessage::ConstArgument {});
                    },


  705 =>  /* f_bad_arg: "instance variable"  */
  /* "src/parser/parse.y":6526  */
                    {
                        return self.yyerror(yystack.location_at (0), DiagnosticMessage::IvarArgument {});
                    },


  706 =>  /* f_bad_arg: "global variable"  */
  /* "src/parser/parse.y":6530  */
                    {
                        return self.yyerror(yystack.location_at (0), DiagnosticMessage::GvarArgument {});
                    },


  707 =>  /* f_bad_arg: "class variable"  */
  /* "src/parser/parse.y":6534  */
                    {
                        return self.yyerror(yystack.location_at (0), DiagnosticMessage::CvarArgument {});
                    },


  708 =>  /* f_norm_arg: f_bad_arg  */
  /* "src/parser/parse.y":6540  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  709 =>  /* f_norm_arg: "local variable or method"  */
  /* "src/parser/parse.y":6544  */
                    {
                        let ident_t =  Token::from(yystack.owned_value_at(0));
                        let name = clone_value(&ident_t);
                        self.static_env.declare(name.as_str());
                        self.max_numparam_stack.set_has_ordinary_params();
                        yyval = Value::Token(ident_t);
                    },


  710 =>  /* f_arg_asgn: f_norm_arg  */
  /* "src/parser/parse.y":6554  */
                    {
                        let arg_t =  Token::from(yystack.owned_value_at(0));
                        let arg_name = clone_value(&arg_t);
                        self.current_arg_stack.set(Some(arg_name));
                        yyval = Value::Token(arg_t);
                    },


  711 =>  /* f_arg_item: f_arg_asgn  */
  /* "src/parser/parse.y":6563  */
                    {
                        self.current_arg_stack.set(None);
                        yyval = Value::Node(
                            self.builder.arg( Token::from(yystack.owned_value_at(0)))?
                        );
                    },


  712 =>  /* f_arg_item: "(" f_margs rparen  */
  /* "src/parser/parse.y":6570  */
                    {
                        yyval = Value::Node(
                            self.builder.multi_lhs(
                                Some( Token::from(yystack.owned_value_at(2))),
                                 NodeList::from(yystack.owned_value_at(1)),
                                Some( Token::from(yystack.owned_value_at(0)))
                            )
                        );
                    },


  713 =>  /* f_arg: f_arg_item  */
  /* "src/parser/parse.y":6582  */
                    {
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  714 =>  /* f_arg: f_arg "," f_arg_item  */
  /* "src/parser/parse.y":6586  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(2));
                        nodes.push(  Node::from(yystack.owned_value_at(0)) );
                        yyval = Value::NodeList(nodes);
                    },


  715 =>  /* f_label: "label"  */
  /* "src/parser/parse.y":6595  */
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


  716 =>  /* f_kw: f_label arg_value  */
  /* "src/parser/parse.y":6612  */
                    {
                        self.current_arg_stack.set(None);
                        self.context.set_in_argdef(true);
                        yyval = Value::Node(
                            self.builder.kwoptarg( Token::from(yystack.owned_value_at(1)),  BoxedNode::from(yystack.owned_value_at(0)))?
                        );
                    },


  717 =>  /* f_kw: f_label  */
  /* "src/parser/parse.y":6620  */
                    {
                        self.current_arg_stack.set(None);
                        self.context.set_in_argdef(true);
                        yyval = Value::Node(
                            self.builder.since_after(21, yystack.location_at (0)).and_then(|()| self.builder.kwarg( Token::from(yystack.owned_value_at(0))))?
                        );
                    },


  718 =>  /* f_block_kw: f_label primary_value  */
  /* "src/parser/parse.y":6630  */
                    {
                        self.context.set_in_argdef(true);
                        yyval = Value::Node(
                            self.builder.kwoptarg( Token::from(yystack.owned_value_at(1)),  BoxedNode::from(yystack.owned_value_at(0)))?
                        );
                    },


  719 =>  /* f_block_kw: f_label  */
  /* "src/parser/parse.y":6637  */
                    {
                        self.context.set_in_argdef(true);
                        yyval = Value::Node(
                            self.builder.since_after(21, yystack.location_at (0)).and_then(|()| self.builder.kwarg( Token::from(yystack.owned_value_at(0))))?
                        );
                    },


  720 =>  /* f_block_kwarg: f_block_kw  */
  /* "src/parser/parse.y":6646  */
                    {
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  721 =>  /* f_block_kwarg: f_block_kwarg "," f_block_kw  */
  /* "src/parser/parse.y":6650  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(2));
                        nodes.push(  Node::from(yystack.owned_value_at(0)) );
                        yyval = Value::NodeList(nodes);
                    },


  722 =>  /* f_kwarg: f_kw  */
  /* "src/parser/parse.y":6659  */
                    {
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  723 =>  /* f_kwarg: f_kwarg "," f_kw  */
  /* "src/parser/parse.y":6663  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(2));
                        nodes.push(  Node::from(yystack.owned_value_at(0)) );
                        yyval = Value::NodeList(nodes);
                    },


  724 =>  /* kwrest_mark: "**"  */
  /* "src/parser/parse.y":6671  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  725 =>  /* kwrest_mark: "**arg"  */
  /* "src/parser/parse.y":6675  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  726 =>  /* f_no_kwarg: p_kwnorest  */
  /* "src/parser/parse.y":6681  */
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


  727 =>  /* f_kwrest: kwrest_mark "local variable or method"  */
  /* "src/parser/parse.y":6698  */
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


  728 =>  /* f_kwrest: kwrest_mark  */
  /* "src/parser/parse.y":6710  */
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


  729 =>  /* f_opt: f_arg_asgn f_eq arg_value  */
  /* "src/parser/parse.y":6723  */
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


  730 =>  /* f_block_opt: f_arg_asgn f_eq primary_value  */
  /* "src/parser/parse.y":6737  */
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


  731 =>  /* f_block_optarg: f_block_opt  */
  /* "src/parser/parse.y":6751  */
                    {
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  732 =>  /* f_block_optarg: f_block_optarg "," f_block_opt  */
  /* "src/parser/parse.y":6755  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(2));
                        nodes.push(  Node::from(yystack.owned_value_at(0)) );
                        yyval = Value::NodeList(nodes);
                    },


  733 =>  /* f_optarg: f_opt  */
  /* "src/parser/parse.y":6763  */
                    {
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  734 =>  /* f_optarg: f_optarg "," f_opt  */
  /* "src/parser/parse.y":6767  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(2));
                        nodes.push(  Node::from(yystack.owned_value_at(0)) );
                        yyval = Value::NodeList(nodes);
                    },


  735 =>  /* restarg_mark: "* (tSTAR2)"  */
  /* "src/parser/parse.y":6775  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  736 =>  /* restarg_mark: "*"  */
  /* "src/parser/parse.y":6779  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  737 =>  /* f_rest_arg: restarg_mark "local variable or method"  */
  /* "src/parser/parse.y":6785  */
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


  738 =>  /* f_rest_arg: restarg_mark  */
  /* "src/parser/parse.y":6798  */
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


  739 =>  /* blkarg_mark: "& (tAMPER2)"  */
  /* "src/parser/parse.y":6811  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  740 =>  /* blkarg_mark: "&"  */
  /* "src/parser/parse.y":6815  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  741 =>  /* f_block_arg: blkarg_mark "local variable or method"  */
  /* "src/parser/parse.y":6821  */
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


  742 =>  /* f_block_arg: blkarg_mark  */
  /* "src/parser/parse.y":6832  */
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


  743 =>  /* opt_f_block_arg: "," f_block_arg  */
  /* "src/parser/parse.y":6845  */
                    {
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  744 =>  /* opt_f_block_arg: none  */
  /* "src/parser/parse.y":6849  */
                    {
                        yyval = Value::NodeList( Box::default() );
                    },


  745 =>  /* singleton: var_ref  */
  /* "src/parser/parse.y":6855  */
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


  746 =>  /* @43: %empty  */
  /* "src/parser/parse.y":6865  */
                           { self.yylexer.lex_state.set(EXPR_BEG); yyval = Value::None; },


  747 =>  /* singleton: "( (tLPAREN2)" @43 expr rparen  */
  /* "src/parser/parse.y":6866  */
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


  748 =>  /* assoc_list: none  */
  /* "src/parser/parse.y":6899  */
                    {
                        yyval = Value::NodeList( Box::default() );
                    },


  749 =>  /* assoc_list: assocs trailer  */
  /* "src/parser/parse.y":6903  */
                    {
                        yyval =  yystack.owned_value_at(1);
                    },


  750 =>  /* assocs: assoc  */
  /* "src/parser/parse.y":6909  */
                    {
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  751 =>  /* assocs: assocs "," assoc  */
  /* "src/parser/parse.y":6913  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(2));
                        nodes.push( Node::from(yystack.owned_value_at(0)));
                        yyval = Value::NodeList(nodes);
                    },


  752 =>  /* assoc: arg_value "=>" arg_value  */
  /* "src/parser/parse.y":6921  */
                    {
                        yyval = Value::Node(
                            self.builder.pair(
                                 BoxedNode::from(yystack.owned_value_at(2)),
                                 Token::from(yystack.owned_value_at(1)),
                                 BoxedNode::from(yystack.owned_value_at(0))
                            )
                        );
                    },


  753 =>  /* assoc: "label" arg_value  */
  /* "src/parser/parse.y":6931  */
                    {
                        yyval = Value::Node(
                            self.builder.pair_keyword(
                                 Token::from(yystack.owned_value_at(1)),
                                 BoxedNode::from(yystack.owned_value_at(0))
                            )
                        );
                    },


  754 =>  /* assoc: "label"  */
  /* "src/parser/parse.y":6940  */
                    {
                        self.builder.since_after(31, yystack.location_at (0))?;
                        yyval = Value::Node(
                            self.builder.pair_label( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  755 =>  /* assoc: "string begin" string_contents tLABEL_END arg_value  */
  /* "src/parser/parse.y":6947  */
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


  756 =>  /* assoc: "**arg" arg_value  */
  /* "src/parser/parse.y":6959  */
                    {
                        yyval = Value::Node(
                            self.builder.kwsplat( Token::from(yystack.owned_value_at(1)),  BoxedNode::from(yystack.owned_value_at(0)))
                        );
                    },


  757 =>  /* assoc: "**arg"  */
  /* "src/parser/parse.y":6965  */
                    {
                        yyval = Value::Node(
                            self.builder.forwarded_kwrestarg( Token::from(yystack.owned_value_at(0)))?
                        );
                    },


  758 =>  /* operation: "local variable or method"  */
  /* "src/parser/parse.y":6973  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  759 =>  /* operation: "constant"  */
  /* "src/parser/parse.y":6977  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  760 =>  /* operation: "method"  */
  /* "src/parser/parse.y":6981  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  761 =>  /* operation2: operation  */
  /* "src/parser/parse.y":6987  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  762 =>  /* operation2: op  */
  /* "src/parser/parse.y":6991  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  763 =>  /* operation3: "local variable or method"  */
  /* "src/parser/parse.y":6997  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  764 =>  /* operation3: "method"  */
  /* "src/parser/parse.y":7001  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  765 =>  /* operation3: op  */
  /* "src/parser/parse.y":7005  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  766 =>  /* dot_or_colon: tDOT  */
  /* "src/parser/parse.y":7011  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  767 =>  /* dot_or_colon: "::"  */
  /* "src/parser/parse.y":7015  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  768 =>  /* call_op: tDOT  */
  /* "src/parser/parse.y":7021  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  769 =>  /* call_op: "&."  */
  /* "src/parser/parse.y":7025  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  770 =>  /* call_op2: call_op  */
  /* "src/parser/parse.y":7031  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  771 =>  /* call_op2: "::"  */
  /* "src/parser/parse.y":7035  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  772 =>  /* opt_terms: %empty  */
  /* "src/parser/parse.y":7041  */
                    {
                        yyval = Value::None;
                    },


  773 =>  /* opt_terms: terms  */
  /* "src/parser/parse.y":7045  */
                    {
                        yyval = Value::None;
                    },


  774 =>  /* opt_nl: %empty  */
  /* "src/parser/parse.y":7051  */
                    {
                        yyval = Value::None;
                    },


  775 =>  /* opt_nl: "\n"  */
  /* "src/parser/parse.y":7055  */
                    {
                        yyval = Value::None;
                    },


  776 =>  /* rparen: opt_nl ")"  */
  /* "src/parser/parse.y":7061  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  777 =>  /* rbracket: opt_nl "]"  */
  /* "src/parser/parse.y":7067  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  778 =>  /* rbrace: opt_nl "}"  */
  /* "src/parser/parse.y":7073  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  779 =>  /* trailer: %empty  */
  /* "src/parser/parse.y":7079  */
                    {
                        yyval = Value::None;
                    },


  780 =>  /* trailer: "\n"  */
  /* "src/parser/parse.y":7083  */
                    {
                        yyval = Value::None;
                    },


  781 =>  /* trailer: ","  */
  /* "src/parser/parse.y":7087  */
                    {
                        yyval = Value::None;
                    },


  782 =>  /* term: ";"  */
  /* "src/parser/parse.y":7093  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  783 =>  /* term: "\n"  */
  /* "src/parser/parse.y":7097  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  784 =>  /* terms: term  */
  /* "src/parser/parse.y":7103  */
                    {
                        yyval = Value::None;
                    },


  785 =>  /* terms: terms ";"  */
  /* "src/parser/parse.y":7107  */
                    {
                        yyval = Value::None;
                    },


  786 =>  /* none: %empty  */
  /* "src/parser/parse.y":7113  */
                  {
                        yyval = Value::None;
                  },



/* "src/parser/parse.rs":11615  */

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

        yystack.pop_n(*yylen);
        *yylen = 0;
        /* Shift the result of the reduction.  */
        let yystate = self.yy_lr_goto_state(yystack.state_at(0), Self::yyr1_[i32_to_usize(yyn)]);
        yystack.push(yystate, yyval, yyloc);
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

        loop {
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

                    /* Read a lookahead token.  */
                    if yychar == Self::YYEMPTY_ {
                        self.yycdebug("Reading a token");
                        let token = self.next_token();
                        yychar = token.token_type;
                        yylloc = token.loc;
                        yylval = YYValue::from_token(token);
                    }

                    /* Convert token to internal form.  */
                    yytoken = Self::yytranslate_(yychar);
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
                            } else {
                                /* Shift the lookahead token.  */
                                self.yy_symbol_print("Shifting", yytoken, &yylval, &yylloc);

                                /* Discard the token being shifted.  */
                                yychar = Self::YYEMPTY_;

                                /* Count tokens shifted since error; after three, turn off error status.  */
                                if self.yyerrstatus_ > 0 {
                                    self.yyerrstatus_ -= 1;
                                }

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
                    /* If not already recovering from an error, report this error.  */
                    if self.yyerrstatus_ == 0 {
                        self.yynerrs += 1;
                        if yychar == Self::YYEMPTY_ {
                            yytoken = &DYMMY_SYMBOL_KIND;
                        }
                        self.report_syntax_error(&yystack, yytoken, yylloc);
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
                    /* Do not reclaim the symbols of the rule which action triggered
                    this YYERROR.  */
                    yystack.pop_n(yylen);
                    yylen = 0;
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
                                    if 0 < yyn {
                                        break;
                                    }
                                }
                            }
                        }

                        // Pop the current state because it cannot handle the error token.
                        if yystack.len() == 1 {
                            return false;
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

const YYPACT_NINF_: i32 = -1052;
const YYTABLE_NINF_: i32 = -787;

impl Parser {
    /* YYPACT[STATE-NUM] -- Index in YYTABLE of the portion describing
    STATE-NUM.  */
    #[allow(non_upper_case_globals)]
    const yypact_: &'static [i32] = &[
        -1052, 151, 4928, -1052, 8977, -1052, -1052, -1052, 13543, -1052, -1052, -1052, -1052,
        -1052, -1052, -1052, 9252, 9252, -1052, -1052, -1052, 7972, 7680, -1052, -1052, -1052,
        -1052, 593, 13398, 39, 58, 219, -1052, -1052, -1052, 6804, 7534, -1052, -1052, 6950, -1052,
        -1052, -1052, -1052, -1052, -1052, -1052, -1052, 11446, 11446, 11446, 11446, 327, 5979,
        6117, 9937, 10348, 3966, -1052, 13253, -1052, -1052, -1052, 293, 370, 382, 405, 11446,
        11583, 960, -1052, 359, -1052, 1349, -1052, -1052, 976, 413, 413, -1052, -1052, 89, 182,
        425, -1052, 450, 12131, -1052, 457, 2199, 478, 320, 529, -1052, 11720, 11720, -1052, -1052,
        10485, 12253, 12375, 12620, 13108, 9252, -1052, 706, 117, -1052, -1052, 511, -1052, -1052,
        -1052, -1052, -1052, -1052, -1052, -1052, -1052, -1052, -1052, -1052, 393, 499, -1052, 543,
        533, -1052, -1052, -1052, -1052, -1052, -1052, -1052, -1052, -1052, -1052, -1052, -1052,
        -1052, -1052, -1052, -1052, -1052, -1052, -1052, -1052, -1052, -1052, -1052, -1052, -1052,
        -1052, -1052, -1052, -1052, -1052, -1052, -1052, -1052, -1052, -1052, -1052, -1052, -1052,
        -1052, -1052, -1052, -1052, -1052, -1052, -1052, -1052, -1052, -1052, -1052, -1052, -1052,
        -1052, -1052, -1052, -1052, -1052, -1052, -1052, -1052, -1052, -1052, -1052, -1052, -1052,
        -1052, -1052, -1052, -1052, -1052, -1052, -1052, -1052, -1052, -1052, -1052, -1052, -1052,
        -1052, -1052, 523, -1052, -1052, -1052, 528, 11446, 624, 6117, 11446, 11446, 11446, -1052,
        11446, -1052, -1052, 581, 15051, 636, -1052, -1052, 599, 672, 108, 145, 619, 235, 621,
        -1052, -1052, 9114, -1052, 9252, 9389, -1052, -1052, 10623, -1052, 11720, 751, -1052, 615,
        6255, -1052, 6393, -1052, -1052, 627, 630, 413, 413, 89, -1052, 750, -1052, 719, 3594,
        3594, 583, -1052, -1052, 5979, 680, 359, -1052, 1349, 39, 675, -1052, -1052, 673, 30, 32,
        -1052, 636, 686, 32, -1052, 39, 768, 12742, 960, 694, 694, 712, -1052, 799, 834, 967, 977,
        -1052, -1052, -1052, -1052, -1052, 69, -1052, 906, 966, 363, -1052, -1052, -1052, -1052,
        -1052, -1052, -1052, 767, -1052, -1052, -1052, -1052, 8703, 11720, 11720, 11720, 11720,
        9526, 11720, 11720, 1305, 724, 729, 5127, 1305, -1052, 752, 5127, -1052, -1052, -1052, 781,
        -1052, -1052, -1052, -1052, -1052, 10761, -1052, 5979, 12497, 773, 10761, -1052, 11446,
        11446, 11446, 11446, 11446, -1052, -1052, 11446, 11446, 11446, 11446, 11446, 11446, 11446,
        11446, -1052, 11446, 11446, -1052, -1052, 11446, 11446, 11446, 11446, 11446, 11446, 11446,
        11446, 11446, -1052, -1052, 3436, 9252, 13997, 5127, 976, 150, 150, 6531, 11720, 6531, 359,
        -1052, 755, 844, -1052, -1052, 1001, 881, 142, 157, 162, 634, 758, 11720, 800, -1052, 775,
        1021, -1052, -1052, -1052, -1052, 488, 498, 534, 573, 591, 610, 618, 684, 717, -1052,
        -1052, -1052, -1052, 720, -1052, -1052, -1052, 14070, -1052, -1052, 11583, 11583, -1052,
        -1052, 276, -1052, -1052, -1052, 482, 11446, 11446, 9663, -1052, -1052, 14143, 9252, 14216,
        11446, 11446, 10074, -1052, 39, 182, 39, 817, -1052, -1052, 11446, 39, 39, -1052, 798, 39,
        808, -1052, 87, -1052, -1052, -1052, -1052, -1052, 13543, -1052, 11446, 822, 836, 832, 846,
        14143, 14216, 11446, 58, 39, -1052, -1052, 8840, 854, 878, -1052, 10211, -1052, -1052,
        10348, -1052, -1052, -1052, 615, 1041, -1052, 862, -1052, -1052, 12742, 14289, 9252, 14362,
        1172, -1052, -1052, -1052, -1052, -1052, -1052, -1052, -1052, -1052, -1052, 972, 73, 1013,
        79, 11446, -1052, -1052, -1052, -1052, -1052, -1052, -1052, -1052, -1052, -1052, -1052,
        -1052, -1052, -1052, -1052, -1052, -1052, 1486, -1052, -1052, -1052, -1052, -1052, 867,
        -1052, -1052, 39, -1052, -1052, -1052, 874, -1052, 884, 11446, -1052, 890, 171, -1052,
        -1052, -1052, 899, 982, 911, 991, -1052, 11857, 1037, 1082, 359, 11583, 1037, -1052, -1052,
        -1052, -1052, -1052, 11446, -1052, 924, 971, 1058, -1052, 39, 12742, 975, -1052, -1052,
        -1052, 1060, 979, 3132, -1052, -1052, -1052, 1055, 313, 13751, 719, 2481, 2481, 2481, 2481,
        4063, 2283, 2481, 2481, 3594, 3594, 774, 774, 13751, 797, 1069, 797, 369, 369, 719, 719,
        719, 14978, 1338, 1338, 8118, 7096, 8410, 7242, -1052, -1052, 630, -1052, 39, 39, 986, 628,
        -1052, 668, -1052, -1052, 7826, 1037, -1052, 5278, 1099, 5692, 1037, 101, 1037, 1090, 1096,
        175, 14435, 9252, 14508, -1052, 976, -1052, 1041, -1052, -1052, -1052, 14581, 9252, 14070,
        5127, 11720, -1052, -1052, -1052, -1052, -1052, -1052, 3037, -1052, 3669, -1052, -1052,
        -1052, 13543, 11446, -1052, 11446, 636, -1052, 621, 4661, 7388, 39, 323, 338, -1052, -1052,
        -1052, -1052, -1052, -1052, 9800, -1052, 10074, -1052, -1052, 11720, 15051, -1052, -1052,
        11994, 11446, 630, 630, -1052, -1052, 829, -1052, -1052, 32, 12742, 862, 740, 869, 39, 443,
        564, 1305, -1052, -1052, -1052, 1187, -1052, 55, -1052, 985, -1052, -1052, 437, 989, -1052,
        719, 1486, 1142, -1052, 1006, 39, 1015, -1052, 31, -1052, -1052, -1052, 11446, 1016, 1305,
        -1052, -1052, 541, -1052, -1052, -1052, 1305, -1052, -1052, 1583, -1052, -1052, 593, -1052,
        1109, 4751, -1052, -1052, -1052, 10898, 451, -1052, -1052, 1111, 13836, -1052, 1031, 1030,
        -1052, 1037, 1030, 1037, 1043, 11035, 9526, -1052, 862, 12742, 9526, 11583, 11446, 14654,
        9252, 14727, -1052, -1052, -1052, 1452, 1452, 921, -1052, 3809, 460, 1115, -1052, 1204,
        -1052, -1052, 300, -1052, 1040, -1052, -1052, -1052, 1046, -1052, 1051, -1052, 13838,
        -1052, -1052, -1052, -1052, 970, -1052, -1052, -1052, 399, -1052, -1052, -1052, -1052,
        -1052, -1052, -1052, -1052, -1052, 692, -1052, 1029, 11583, 11583, -1052, 781, 1044, -1052,
        778, 9663, 11583, 11583, -1052, -1052, 781, -1052, -1052, 1057, -1052, 1171, -1052, -1052,
        -1052, -1052, -1052, -1052, 1096, 1037, -1052, 11172, 1037, 104, 403, 39, 187, 222, 6531,
        359, 11720, 5127, 934, 869, -1052, 39, 1037, 87, 13688, 117, 182, -1052, -1052, -1052,
        -1052, 11446, 11446, 340, 11446, 11446, 39, 1063, 87, 593, -1052, -1052, 614, 39, 199,
        -1052, -1052, -1052, -1052, -1052, -1052, -1052, -1052, -1052, -1052, -1052, 39, -1052,
        1486, -1052, 1329, -1052, -1052, -1052, -1052, -1052, 1064, 1065, -1052, 1140, 867, 1068,
        -1052, 1079, -1052, 1068, 11583, 11446, 11446, 924, -1052, 1117, -1052, -1052, -1052, 6531,
        5841, -1052, -1052, 11446, 11446, -1052, 1699, 6393, -1052, -1052, 1092, -1052, 5127,
        -1052, 11446, 1084, -1052, 862, -1052, 15051, 8264, 8556, 39, 401, 435, -1052, -1052,
        -1052, -1052, 13838, 407, 39, 4506, -1052, 39, 1107, -1052, 876, 1113, -1052, -1052, 656,
        -1052, -1052, -1052, -1052, 11720, -1052, 1163, 4506, 13838, 13838, 876, 1148, 1452, 1452,
        921, 576, 57, 13751, 13751, -1052, 11446, -1052, -1052, -1052, -1052, -1052, -1052, 11583,
        -1052, -1052, -1052, -1052, -1052, -1052, 6531, 11720, 1037, -1052, -1052, 1037, 13751,
        1037, -1052, 11446, -1052, 140, -1052, 246, 1037, 5127, 359, 1037, -1052, -1052, -1052,
        -1052, -1052, -1052, 11446, -1052, 10074, -1052, 11446, 1147, 1116, -1052, -1052, -1052,
        -1052, -1052, -1052, 1130, 1132, 1305, -1052, 1583, -1052, -1052, 1583, -1052, 1583, -1052,
        -1052, -1052, 13913, 15051, 15051, 12864, 150, -1052, -1052, 1253, 15051, 15051, 867,
        -1052, 39, 1134, 874, 1141, 12986, -1052, 1143, -1052, 1145, 1149, -1052, -1052, -1052,
        -1052, 1151, 448, 56, -1052, 1148, 1153, 1165, -1052, -1052, -1052, 39, -1052, -1052, 39,
        -1052, -1052, 1166, -1052, 1168, -1052, -1052, -1052, -1052, -1052, -1052, -1052, -1052,
        39, 39, 39, 39, 39, 39, 15051, -1052, -1052, -1052, 150, -1052, -1052, 150, 1042, -1052,
        -1052, 11309, 5416, -1052, 1037, -1052, -1052, -1052, 1262, 5127, 6393, -1052, 1329, 1329,
        1068, 1170, 1068, 1068, 11446, 1216, -1052, 1088, 153, 156, 206, 5127, -1052, -1052, 1158,
        -1052, 12986, 1595, -1052, -1052, 1240, 1110, 541, -1052, 1595, -1052, 1899, -1052, -1052,
        13838, -1052, 823, -1052, -1052, 13838, 4506, -1052, -1052, -1052, -1052, -1052, -1052,
        5278, -1052, 11720, 11720, 11446, -1052, 849, -1052, -1052, 77, -1052, -1052, 1037, 1173,
        6669, 1132, -1052, 1583, -1052, -1052, -1052, 15051, 255, 14800, 9252, 14873, 1082, -1052,
        1110, -1052, 1174, 1182, -1052, 14946, -1052, 867, 1186, -1052, 1188, 1186, 1196, 1196,
        -1052, -1052, 1057, 5554, -1052, -1052, -1052, -1052, -1052, -1052, 1262, -1052, -1052,
        -1052, 1178, 1068, 68, 244, 39, 263, 270, -1052, 1595, -1052, 1899, -1052, 1176, 1189,
        -1052, 1899, -1052, 1899, -1052, -1052, 13838, -1052, 123, -1052, -1052, -1052, 295, 1186,
        1197, 1186, 1186, -1052, -1052, -1052, -1052, 1899, -1052, -1052, -1052, 1186, -1052,
    ];

    /* YYDEFACT[STATE-NUM] -- Default reduction number in state STATE-NUM.
    Performed when YYTABLE does not specify something else to do.  Zero
    means the default is an error.  */
    #[allow(non_upper_case_globals)]
    const yydefact_: &'static [i32] = &[
        2, 0, 0, 1, 0, 377, 378, 379, 0, 370, 371, 372, 375, 373, 374, 376, 365, 366, 367, 368,
        388, 297, 297, 660, 659, 661, 662, 774, 0, 774, 0, 0, 664, 663, 665, 758, 760, 656, 655,
        759, 658, 647, 648, 649, 650, 598, 670, 671, 0, 0, 0, 0, 0, 0, 0, 786, 786, 106, 447, 618,
        618, 620, 622, 0, 0, 0, 0, 0, 0, 0, 3, 772, 6, 9, 34, 47, 39, 679, 679, 59, 77, 297, 76, 0,
        94, 0, 98, 108, 0, 68, 246, 266, 0, 325, 0, 0, 74, 74, 772, 0, 0, 0, 0, 334, 346, 78, 344,
        314, 315, 597, 599, 316, 317, 318, 320, 319, 321, 596, 637, 638, 595, 645, 666, 667, 322,
        0, 323, 82, 5, 8, 187, 198, 188, 211, 184, 204, 194, 193, 214, 215, 209, 192, 191, 186,
        212, 216, 217, 196, 185, 199, 203, 205, 197, 190, 206, 213, 208, 207, 200, 210, 195, 183,
        202, 201, 182, 189, 180, 181, 177, 178, 179, 137, 139, 138, 172, 173, 168, 150, 151, 152,
        159, 156, 158, 153, 154, 174, 175, 160, 161, 165, 169, 147, 149, 155, 157, 176, 148, 162,
        163, 164, 166, 167, 171, 170, 142, 144, 27, 140, 141, 143, 0, 754, 0, 0, 305, 757, 300,
        618, 0, 292, 291, 0, 273, 303, 92, 296, 786, 0, 666, 667, 0, 323, 786, 750, 93, 774, 90, 0,
        786, 470, 89, 774, 775, 0, 0, 22, 258, 0, 10, 0, 365, 366, 338, 471, 679, 679, 0, 240, 0,
        334, 241, 231, 232, 331, 18, 20, 0, 0, 772, 16, 19, 774, 96, 15, 327, 0, 779, 779, 274, 0,
        0, 779, 748, 774, 0, 0, 0, 679, 679, 104, 369, 0, 114, 115, 122, 448, 642, 641, 643, 640,
        0, 639, 0, 0, 0, 605, 614, 610, 616, 253, 63, 252, 646, 782, 783, 4, 784, 773, 0, 0, 0, 0,
        0, 0, 0, 702, 0, 678, 0, 702, 676, 0, 0, 380, 474, 464, 83, 476, 343, 381, 457, 459, 0,
        110, 0, 102, 99, 0, 66, 0, 0, 0, 0, 0, 269, 270, 0, 0, 0, 0, 229, 230, 0, 0, 64, 0, 0, 267,
        268, 0, 0, 0, 0, 0, 0, 0, 0, 0, 768, 769, 0, 786, 0, 0, 73, 0, 0, 0, 0, 0, 772, 353, 773,
        0, 399, 398, 0, 0, 666, 667, 323, 132, 133, 0, 0, 135, 674, 0, 666, 667, 323, 361, 207,
        200, 210, 195, 177, 178, 179, 137, 138, 746, 70, 69, 745, 0, 91, 771, 770, 0, 345, 600, 0,
        0, 145, 753, 331, 304, 756, 299, 0, 0, 0, 0, 293, 302, 0, 786, 0, 0, 0, 0, 294, 774, 291,
        774, 0, 337, 298, 703, 774, 774, 287, 786, 774, 786, 286, 774, 342, 62, 24, 26, 25, 0, 339,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 774, 329, 14, 773, 95, 0, 332, 781, 780, 275, 781, 277, 333,
        749, 0, 121, 112, 107, 646, 678, 0, 0, 786, 0, 702, 624, 644, 627, 625, 619, 601, 602, 621,
        603, 623, 0, 0, 0, 0, 0, 785, 7, 28, 29, 30, 31, 32, 60, 61, 709, 706, 705, 704, 707, 715,
        724, 703, 0, 736, 725, 740, 739, 735, 786, 726, 701, 774, 685, 708, 710, 711, 713, 687,
        717, 722, 786, 728, 412, 411, 733, 687, 738, 687, 742, 684, 0, 0, 786, 0, 0, 0, 478, 80,
        84, 480, 480, 305, 35, 310, 0, 38, 309, 774, 0, 100, 111, 58, 40, 56, 0, 278, 303, 218, 36,
        0, 323, 0, 238, 245, 247, 248, 249, 256, 257, 250, 251, 227, 228, 254, 255, 0, 242, 244,
        243, 233, 234, 235, 236, 237, 774, 271, 272, 758, 760, 759, 762, 469, 761, 297, 467, 774,
        774, 786, 758, 760, 759, 762, 468, 297, 0, 390, 0, 389, 0, 0, 0, 0, 351, 0, 331, 0, 786, 0,
        74, 359, 132, 133, 134, 672, 357, 0, 786, 0, 0, 0, 766, 767, 71, 758, 759, 461, 297, 41,
        278, 219, 48, 226, 0, 0, 752, 308, 306, 301, 786, 758, 759, 774, 758, 759, 751, 336, 335,
        776, 281, 280, 288, 283, 290, 341, 23, 0, 259, 11, 33, 0, 0, 0, 786, 225, 21, 97, 17, 328,
        779, 0, 105, 763, 120, 774, 758, 759, 702, 449, 452, 628, 0, 604, 0, 607, 0, 612, 609, 0,
        0, 613, 239, 0, 410, 402, 404, 774, 407, 400, 0, 683, 744, 677, 0, 0, 0, 694, 716, 0, 682,
        556, 727, 0, 697, 737, 0, 699, 741, 774, 261, 51, 262, 387, 363, 382, 786, 786, 587, 680,
        54, 264, 364, 0, 786, 478, 0, 786, 0, 313, 0, 0, 109, 103, 0, 0, 0, 0, 0, 786, 0, 579, 585,
        552, 0, 0, 0, 526, 774, 523, 540, 618, 0, 578, 67, 497, 503, 505, 507, 501, 500, 536, 502,
        545, 548, 551, 557, 558, 547, 510, 559, 511, 564, 565, 566, 569, 570, 571, 572, 573, 575,
        574, 576, 577, 555, 65, 0, 0, 0, 466, 87, 0, 472, 473, 288, 0, 0, 285, 465, 85, 284, 326,
        786, 391, 786, 349, 393, 75, 392, 350, 489, 0, 0, 384, 0, 0, 763, 330, 774, 758, 759, 0, 0,
        0, 0, 132, 133, 136, 774, 0, 774, 0, 460, 79, 146, 755, 307, 295, 0, 0, 473, 0, 0, 774,
        786, 774, 774, 276, 113, 473, 774, 0, 629, 633, 634, 635, 626, 636, 606, 608, 615, 611,
        617, 774, 409, 0, 712, 0, 743, 729, 414, 686, 714, 687, 687, 723, 728, 786, 687, 734, 687,
        711, 687, 0, 0, 0, 588, 589, 786, 590, 383, 385, 0, 0, 13, 594, 0, 0, 475, 774, 0, 438,
        437, 0, 477, 0, 458, 308, 311, 37, 101, 57, 279, 758, 759, 774, 758, 759, 567, 568, 133,
        583, 0, 528, 774, 529, 533, 774, 0, 522, 0, 0, 525, 539, 0, 580, 652, 651, 653, 0, 581, 0,
        498, 0, 0, 546, 550, 562, 563, 0, 509, 508, 0, 0, 554, 0, 46, 223, 45, 224, 88, 777, 0, 43,
        221, 44, 222, 86, 386, 0, 0, 0, 394, 396, 0, 0, 0, 355, 0, 482, 0, 354, 473, 0, 0, 0, 0,
        473, 362, 747, 72, 462, 463, 0, 282, 289, 340, 0, 0, 441, 455, 453, 450, 630, 401, 403,
        405, 408, 0, 690, 0, 692, 681, 0, 698, 0, 695, 700, 52, 49, 53, 263, 0, 0, 592, 593, 786,
        55, 265, 786, 436, 774, 0, 711, 420, 719, 720, 786, 731, 420, 420, 418, 479, 81, 481, 312,
        473, 774, 520, 543, 531, 530, 521, 534, 618, 774, 778, 553, 774, 504, 499, 536, 506, 537,
        541, 549, 544, 560, 561, 584, 519, 515, 774, 774, 774, 774, 774, 774, 260, 42, 220, 397, 0,
        347, 348, 0, 494, 352, 483, 0, 0, 356, 0, 673, 358, 451, 0, 0, 0, 631, 0, 0, 687, 687, 687,
        687, 0, 0, 591, 0, 666, 667, 323, 0, 12, 417, 0, 439, 0, 421, 429, 427, 0, 718, 0, 416, 0,
        432, 0, 434, 527, 0, 535, 0, 524, 582, 0, 0, 512, 513, 514, 516, 517, 518, 0, 490, 0, 0, 0,
        484, 786, 360, 445, 774, 443, 446, 0, 0, 0, 406, 691, 0, 688, 693, 696, 50, 331, 0, 786, 0,
        786, 440, 730, 419, 420, 420, 331, 0, 721, 786, 420, 732, 420, 420, 532, 537, 538, 542,
        786, 0, 495, 496, 485, 487, 488, 486, 0, 442, 456, 454, 0, 687, 763, 330, 774, 758, 759,
        586, 0, 424, 0, 426, 763, 330, 415, 0, 433, 0, 430, 435, 0, 395, 786, 444, 632, 689, 473,
        420, 420, 420, 420, 492, 493, 491, 425, 0, 422, 428, 431, 420, 423,
    ];

    /* YYPGOTO[NTERM-NUM].  */
    #[allow(non_upper_case_globals)]
    const yypgoto_: &'static [i32] = &[
        -1052, -1052, -1052, 1081, -1052, 41, 843, -293, -28, -1052, 842, -1052, 80, -1052, -274,
        -1052, -4, -374, -60, -1052, -1052, 445, 2204, 2441, -1052, -1, -64, -1052, 18, -234, -407,
        -1052, 1229, 11, 1232, -135, 19, -63, -1052, -413, 17, 3308, -394, 1233, -40, 3, -1052,
        -1052, 9, -1052, 4070, -1052, 1246, -1052, 139, -1052, 1195, 45, 663, -352, 86, 63, -1052,
        -331, -210, 72, -1052, -326, -50, -1052, -1052, -1052, -1052, -1052, -1052, -1052, -1052,
        733, -1052, -1052, -1052, -1052, -1052, -1052, -1052, -1052, -1052, -1052, -1052, -1052,
        -1052, -1052, -1052, 566, -1052, 261, 1528, -366, -1052, 96, -784, -1052, -826, -876, 605,
        424, -645, 257, -1052, 392, 213, -1052, -1052, 568, -1052, -856, -1052, 97, 920, -1052,
        -1052, -1052, -1052, -1052, -1052, -1052, 463, -1052, -1052, -1052, -98, -1052, -1052, 582,
        -1052, 776, -1052, -1052, -850, -1052, 88, -1052, -1052, -1052, -1052, -568, -436, -1052,
        -1052, -1052, -1052, 365, -1052, -1052, -85, -1052, -557, -695, -863, -1047, -821, -611,
        -1052, 364, -1052, -1052, -127, 371, -1052, -668, 373, -1052, -1052, -1052, 148, -1052,
        -1052, 289, 988, 1056, -1052, 1268, 1318, 1599, 1660, -1052, 858, 1901, -1052, 1974, 2316,
        -1052, -1052, -44, -1052, -1052, -181, -1052, -1052, -1052, -1052, -1052, -1052, -1052, 16,
        -1052, -1052, -1052, -1052, 44, -1052, 3098, 7, 1285, 3445, 2682, -1052, -1052, 71, 819,
        14, -1052, -242, -524, -266, -208, -849, -399, -224, -721, -117, 84, 638, 214, -1052,
        -1052, -9, -1052, -709, -680, -1051, 221, 646, -1052, -567, -1052, 154, -553, -1052, -1052,
        -1052, 62, -396, -230, -377, -1052, -1052, -90, -1052, -42, 652, 239, -519, 290, -211, -57,
        -6, -2,
    ];

    /* YYDEFGOTO[NTERM-NUM].  */
    #[allow(non_upper_case_globals)]
    const yydefgoto_: &'static [i32] = &[
        0, 1, 2, 70, 71, 72, 248, 570, 571, 268, 269, 483, 270, 473, 74, 767, 75, 591, 76, 614,
        600, 422, 254, 255, 888, 385, 387, 388, 79, 80, 577, 782, 256, 82, 83, 271, 84, 85, 86,
        501, 87, 221, 405, 406, 204, 205, 206, 681, 629, 208, 89, 475, 376, 90, 223, 275, 596, 630,
        855, 461, 462, 236, 237, 225, 444, 636, 584, 585, 91, 383, 489, 704, 868, 652, 881, 879,
        667, 258, 93, 94, 95, 96, 97, 98, 99, 100, 101, 102, 337, 340, 773, 949, 871, 1026, 1027,
        771, 259, 645, 864, 1028, 1029, 397, 742, 743, 744, 745, 547, 751, 752, 1230, 1177, 1178,
        1088, 957, 958, 1055, 1210, 1211, 104, 295, 508, 908, 726, 1059, 1155, 1154, 341, 579, 105,
        106, 338, 575, 578, 780, 781, 783, 784, 1037, 872, 1252, 869, 1032, 1246, 1290, 1142, 811,
        1106, 813, 814, 1009, 1010, 815, 987, 979, 981, 982, 983, 817, 818, 1120, 985, 819, 820,
        821, 822, 823, 548, 825, 826, 827, 828, 829, 830, 831, 774, 945, 1080, 951, 107, 108, 109,
        110, 111, 112, 113, 519, 731, 114, 521, 115, 116, 520, 522, 300, 303, 304, 513, 729, 728,
        909, 1060, 1156, 1215, 913, 117, 118, 301, 119, 120, 121, 997, 228, 229, 124, 230, 231,
        663, 880, 326, 327, 328, 329, 928, 754, 550, 551, 552, 553, 938, 555, 556, 557, 558, 1093,
        1094, 559, 560, 561, 562, 563, 1095, 1096, 564, 565, 566, 567, 568, 748, 425, 668, 280,
        465, 233, 127, 710, 633, 671, 666, 429, 315, 456, 457, 849, 989, 493, 646, 392, 273,
    ];

    /* YYTABLE[YYPACT[STATE-NUM]] -- What to do in state STATE-NUM.  If
    positive, shift that token.  If negative, reduce the rule whose
    number is the opposite.  If YYTABLE_NINF, syntax error.  */
    #[allow(non_upper_case_globals)]
    const yytable_: &'static [i32] = &[
        128, 453, 382, 632, 460, 642, 757, 290, 430, 123, 661, 123, 219, 219, 316, 428, 302, 207,
        1033, 299, 647, 597, 452, 346, 209, 267, 274, 220, 220, 635, 464, 245, 929, 389, 384, 384,
        290, 207, 384, 574, 761, 316, 764, 816, 209, 129, 842, 934, 1064, 290, 290, 290, 675, 278,
        282, 693, 391, 816, 676, 679, 123, 123, 423, 572, 293, 317, 495, 239, 207, 632, 497, 642,
        272, 590, 289, 330, 330, 1031, 232, 232, 936, -127, 73, 549, 73, 240, 310, 549, 226, 226,
        643, 719, 332, 293, 386, 690, 1062, 390, 693, 219, 1089, 554, 224, 234, 711, 554, 399, 409,
        409, 409, 984, 207, 686, 312, 220, 333, 850, 277, 281, 1107, 686, 509, 516, 518, 323, 324,
        335, 276, 863, -127, 711, 484, 1238, 975, 976, 509, 1118, 448, 948, 733, 544, 1241, 746,
        333, 336, 737, 1242, 634, 867, 331, 631, 3, 631, 644, 722, 491, 998, 494, 590, 590, -774,
        1108, 545, 644, 812, 232, -123, -123, 481, -124, 492, 897, 492, 440, 790, 226, 511, 512,
        812, 242, 1121, 467, -124, 469, 247, 267, 931, -131, 510, 426, 511, 512, 734, 937, 915,
        279, 242, 242, 738, 631, -130, 507, 1253, 906, -758, 758, -127, -668, -127, 586, 339, 316,
        -126, 634, 1238, 334, 631, 242, 631, -131, 123, 477, 500, 759, 445, 238, 486, 242, 1057,
        -118, 445, 219, 1173, 219, 219, 290, 466, -123, 267, 313, -758, 314, 727, 334, -669, 128,
        454, -128, 220, 454, 631, 631, 330, 330, 123, 452, 123, -129, 384, 384, 384, 384, 487, 531,
        532, 1146, 549, -114, -130, 332, 884, -125, 634, 123, -124, 631, -126, 631, 313, 711, 314,
        1216, -115, -128, 554, 272, 986, -122, 313, 711, 314, -123, 293, -123, -124, 290, -124,
        232, 239, 232, -121, 335, 332, 875, 1212, 693, 656, 226, -125, 226, 463, 1086, -117, 885,
        1130, 1133, 267, 526, 527, 528, 529, 455, 1058, 458, 123, 478, 479, 73, 384, 123, 502,
        1243, 1062, 316, 450, 123, 1124, 1125, 732, 123, 732, 746, 921, 658, -131, 249, -131, -119,
        651, 929, 435, 123, 293, 437, 438, 439, 1039, 1251, 525, 648, 581, 650, 588, 272, -131,
        592, 1044, 1121, 686, 980, 686, -116, 1121, 1244, 886, 482, 1112, 219, 967, 466, -759,
        1069, -129, 263, -129, 936, 1003, 649, -369, 1097, 123, 640, 454, -130, 123, -130, 123, 73,
        1131, 1134, 998, -126, 530, -126, 1212, -130, 1066, 1068, -128, 978, -128, 1071, 433, 1073,
        583, 1074, -369, -369, 632, 583, 642, 634, 898, 1250, 631, 999, 631, 641, -129, 509, 517,
        634, 305, -125, 631, -125, 631, 899, 640, 1050, 1017, 500, -131, 219, 972, 466, 349, 944,
        -369, 1024, 592, 592, -126, 1103, 290, 929, 1244, 640, 454, 907, 947, 445, 1105, 445, 1143,
        1109, 948, -128, -117, -125, 1013, 1015, 1236, 824, 674, 816, 703, 894, 1020, 1022, 468,
        582, 207, 549, 511, 512, 595, 824, 1127, 209, 640, 900, -668, 641, 123, 1288, 1006, 313,
        1160, 314, 852, 554, 219, 509, 466, 687, 904, 998, 797, 306, 488, 293, 372, 373, 374, 776,
        640, 454, -114, 590, 686, 307, -123, 746, 500, 746, 641, 1007, -120, 554, -126, 1086, -543,
        1172, 853, 1008, 554, 290, 1086, -759, 1086, 1182, -786, 1104, 308, 749, -117, 1019, 509,
        325, 916, 929, 641, 717, 342, 916, -660, 749, 511, 512, 354, 355, 634, 980, -128, 631,
        -659, 631, -117, 775, 590, 590, -117, 980, 980, 343, 918, -125, 590, 590, 768, 683, 685,
        -117, 777, -660, 347, -774, 1043, -119, 279, 841, 865, 878, 293, -659, 812, 378, -669, 538,
        242, 514, -661, 511, 512, 841, 682, 840, 887, 1232, 367, 368, 1126, 1198, 1199, 1200, 1239,
        859, 539, 861, 1086, 840, 1086, 60, -115, 379, 380, 1086, -124, 1086, 685, -661, 433, 279,
        445, 1217, 1219, 1220, 1221, -116, 857, -662, 432, 935, 902, 1136, 939, 1086, 434, 543,
        544, 219, 123, 466, 123, 905, 693, 381, -122, -664, -758, 219, -131, 466, 241, 640, 454,
        -119, 290, 1101, -662, 1147, 545, 857, 123, 640, 454, 846, -663, 243, 436, 246, 482, 1271,
        891, 445, -665, 854, -664, -119, 207, 894, 694, -119, 695, 847, 755, 209, 1285, 697, 698,
        641, -654, 700, -119, 856, 702, -663, -121, 857, 441, 641, -130, -774, 1170, -665, 242,
        -116, 449, 786, 854, 686, 509, 714, 443, 293, 758, 852, 500, 241, -654, -654, 1090, 242,
        1282, 92, 442, 92, 890, -116, 378, 290, 1283, -116, 1011, 590, 451, 933, 1149, 227, 227,
        474, -654, -117, -116, 846, 854, -126, 746, 746, -758, 901, -654, 235, 991, -118, 238, 853,
        379, 446, -758, 946, 952, 1201, 378, 514, 1202, 511, 512, 959, 1114, -654, 959, 485, -759,
        -657, 92, 92, 669, 750, 291, 1048, 219, -119, 466, 123, 349, -128, 293, 123, 447, 227, 379,
        427, -94, 470, 640, 454, 840, 840, 490, 592, 840, 496, -657, 471, 472, 670, 378, 291, 384,
        892, 1041, 893, 499, 789, -657, 227, 227, 840, 325, 227, 396, 407, 407, 779, 227, 504, 685,
        1091, 279, 554, 641, -118, 523, 583, 379, 480, 423, 711, 1040, 349, 659, 569, -657, -657,
        660, 1030, -675, 1030, 824, 1213, 592, 592, 948, -118, 870, 378, 966, -118, 592, 592, 968,
        1261, 349, 824, -758, 1019, 447, 1042, -118, 573, 824, 824, -759, 123, -657, 576, 123, 509,
        926, 362, 363, 524, -759, 379, 505, 207, 589, 445, 653, 925, -666, -116, 858, 824, 657,
        -125, 662, 862, 925, 866, 943, 901, 1117, 370, 371, 372, 373, 374, 696, 1082, 1083, 699,
        1129, 1132, 965, 506, 366, 1099, -666, -666, 749, 701, 800, 498, 384, -330, 370, 371, 372,
        373, 374, 1081, 511, 512, 92, 1114, 1159, 706, 1161, 1075, 1090, 539, -109, 1162, 123, 123,
        -95, 1090, -763, 708, -666, 707, 123, -330, -330, 384, 227, 123, 227, 227, 509, 659, 227,
        709, 227, 977, 841, -109, 92, 716, 92, 923, 543, 1150, 840, 718, 1111, 840, 685, 634, 747,
        841, 631, 1115, 631, -330, 1138, 92, 841, 841, -763, -413, 631, -759, 840, 840, 840, 753,
        1036, 840, 840, 323, 324, 756, 840, 840, 291, 41, 42, 43, 44, 841, 760, 514, 1139, 511,
        512, 290, -763, -763, 509, 123, 762, -667, 763, 592, 509, 840, 1092, 1090, 290, 765, 961,
        -323, 963, 770, 123, -303, 92, 227, 227, 227, 227, 92, 227, 227, 1004, 1005, -763, 92,
        -763, -667, -667, 92, 1237, 1190, 1240, 378, -758, 1025, 948, -323, -323, 227, 1226, 92,
        291, 509, 598, 952, 1203, 1204, 749, 515, 1168, 511, 512, 378, 772, 730, 749, 511, 512,
        -667, 787, 379, 654, 409, 791, 1258, 788, 1102, 792, -323, 503, 503, 793, -331, 1098, 851,
        860, 870, 227, 867, 92, 379, 664, 1207, 92, 227, 92, 378, 917, 290, 1046, 1214, 919, 655,
        1034, 922, 735, 1038, 511, 512, 227, -331, -331, 1051, 924, 1053, 1227, 384, 384, 927, 349,
        1045, 1284, 665, 1286, 379, 795, 941, 123, 953, 378, 1287, 955, 1061, 956, 123, 123, 362,
        363, 598, 598, 990, -304, -331, 1000, 1001, 933, 1245, 1145, 1296, 1002, 123, 378, 1012,
        227, 1018, 409, 796, 379, 1224, 948, 1257, 1052, 1065, 1067, 279, 759, 1070, 533, 840, 534,
        535, 536, 537, 840, 840, 1247, 1248, 1072, 1030, 379, 1234, 123, -306, 370, 371, 372, 373,
        374, 798, 1225, 1079, 1279, 1100, 92, 219, 123, 466, 533, 775, 534, 535, 536, 537, 538, 81,
        1110, 81, 749, 640, 454, 291, 665, 227, 1113, 910, 911, 1030, 912, 81, 81, 1128, 998, 539,
        1152, 46, 47, 123, 1153, 1157, 992, 1158, 993, 994, 1092, 995, 947, 540, 1174, 1092, 1176,
        1092, 1181, 1092, 1183, 641, 1223, 541, 1185, 843, -307, 1030, 1188, 542, 543, 544, 81, 81,
        840, 1206, 848, 848, 1228, 1140, 1189, 1193, 1141, 1194, 1144, 1218, 1233, 81, 1281, 1265,
        1256, 1148, 227, 545, 1151, 996, 227, 1267, 725, 1184, 1186, 1272, -758, 1274, 1209, 546,
        534, 535, 536, 537, 291, 1277, 1292, 81, 81, -759, 713, 81, 476, 715, 1098, 394, 81, 1047,
        411, 925, 377, 1098, 889, 1098, 950, 1278, 848, 1187, 1249, 920, 1063, 1175, 1087, 1092,
        1280, 1092, 962, 1049, 1192, 785, 1092, 533, 1092, 534, 535, 536, 537, 538, 960, 1119,
        1122, 1289, 1195, 1196, 1197, 1116, 1171, 1123, 848, 1264, 1092, 431, 92, 736, 92, 533,
        539, 534, 535, 536, 537, 424, 227, 318, 319, 320, 321, 322, 932, 1235, 540, 1231, 227, 930,
        92, 227, 1191, 0, 0, 0, 541, 0, 0, 0, 1208, 0, 542, 543, 544, 349, 0, 0, 940, 1098, 0,
        1098, 0, 0, 0, 0, 1098, 0, 1098, 0, 740, 0, 362, 363, 0, 0, 545, 227, 0, 0, 0, 0, 81, 0,
        1266, 1268, 1098, 0, 546, 0, 1273, 291, 1275, 1276, 0, 0, 0, 848, 988, 0, 0, 0, 0, 0, 81,
        0, 81, 81, 365, 366, 81, 0, 81, 369, 1255, 0, 81, 0, 81, 370, 371, 372, 373, 374, 0, 23,
        24, 25, 26, 0, 0, 0, 0, 0, 0, 81, 0, 1291, 1293, 1294, 1295, 32, 33, 34, 0, 0, 0, 0, 0,
        1297, 0, 41, 42, 43, 44, 45, 0, 0, 0, 0, 810, 92, 0, 0, 291, 92, 598, 848, 0, 227, 103, 0,
        103, 0, 810, 0, 0, 848, 533, 0, 534, 535, 536, 537, 103, 103, 81, 81, 81, 81, 81, 81, 81,
        81, 0, 1054, 0, 81, 0, 1056, 0, 81, 58, 59, 60, 61, 62, 63, 64, 65, 66, 81, 0, 81, 0, 0,
        81, 598, 598, 0, 0, 103, 103, 0, 0, 598, 598, 740, 832, 0, 0, 0, 0, 741, 0, 0, 103, 0, 0,
        0, 0, 0, 832, 286, 0, 0, 0, 0, 1056, 0, 81, 92, 81, 227, 92, 0, 81, 81, 81, 0, 0, 0, 103,
        103, 848, 0, 103, 678, 680, 0, 0, 103, 81, 848, 0, 533, 848, 534, 535, 536, 537, 538, 0, 0,
        678, 680, 0, 533, 0, 534, 535, 536, 537, 538, 0, 0, 833, 0, 0, 848, 539, 81, 81, 0, 0, 0,
        0, 0, 0, 0, 833, 0, 539, 227, 540, 0, 81, 712, 0, 0, 0, 0, 92, 92, 541, 0, 0, 0, 0, 0, 92,
        543, 544, 0, 0, 92, 541, 0, 0, 0, 0, 0, 542, 543, 544, 0, 0, 0, 0, 0, 0, 0, 0, 0, 545, 0,
        81, 0, 0, 0, 0, 810, 810, 0, 0, 810, 545, 0, 0, 227, 0, 0, 0, 0, 0, 81, 0, 0, 546, 0, 1056,
        103, 810, 0, 0, 0, 0, 0, 0, 0, 0, 533, 598, 534, 535, 536, 537, 538, 0, 92, 227, 0, 0, 103,
        988, 103, 103, 0, 0, 103, 0, 103, 0, 0, 92, 103, 539, 103, 0, 0, 0, 0, 0, 0, 848, 848, 848,
        0, 0, 832, 832, 0, 0, 832, 103, 0, 0, 0, 81, 0, 541, 0, 81, 0, 0, 0, 542, 543, 544, 0, 832,
        0, 1166, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1180, 0, 0, 0, 0, 545, 0, 0, 0, 0, 0, 0, 0, 0,
        242, 0, 0, 546, 0, 0, 103, 103, 103, 103, 103, 103, 103, 103, 0, 0, 0, 103, 833, 833, 0,
        103, 833, 1254, 0, 0, 0, 0, 0, 0, 0, 103, 0, 103, 0, 81, 103, 81, 0, 833, 0, 92, 0, 0, 0,
        81, 0, 0, 92, 92, 0, 0, 0, 0, 0, 81, 0, 81, 81, 0, 810, 0, 0, 810, 92, 0, 0, 0, 0, 1229,
        103, 0, 103, 0, 848, 0, 103, 103, 103, 834, 810, 810, 810, 0, 0, 810, 810, 0, 0, 0, 810,
        810, 103, 834, 81, 92, 0, 227, 227, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 92, 0, 0, 533, 810, 534,
        535, 536, 537, 538, 227, 0, 103, 103, 0, 0, 0, 0, 0, 832, 0, 0, 832, 0, 0, 0, 0, 103, 539,
        0, 0, 92, 0, 0, 0, 0, 0, 0, 0, 832, 832, 832, 0, 0, 832, 832, 0, 0, 0, 832, 832, 0, 541, 0,
        0, 0, 0, 0, 0, 543, 544, 0, 0, 0, 0, 0, 0, 103, 0, 81, 0, 0, 832, 81, 81, 0, 0, 81, 0, 0,
        0, 0, 545, 0, 0, 0, 103, 833, 0, 0, 833, 1014, 1016, 0, 0, 0, 0, 0, 0, 1021, 1023, 0, 0, 0,
        0, 0, 0, 833, 833, 833, 0, 0, 833, 833, 0, 0, 0, 833, 833, 0, 0, 0, 0, 0, 0, 81, 81, 0, 0,
        0, 0, 0, 0, 81, 81, 0, 0, 0, 0, 0, 833, 0, 1014, 1016, 0, 1021, 1023, 0, 0, 103, 0, 0, 0,
        103, 0, 0, 0, 0, 0, 81, 810, 81, 81, 0, 0, 810, 810, 0, 0, 0, 0, 834, 834, 0, 0, 834, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 834, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 81, 0, 0, 0, 103, 0, 103, 832, 0, 81, 81, 0, 832,
        832, 103, 0, 0, 81, 0, 0, 0, 0, 81, 0, 103, 0, 103, 103, 810, 0, 835, 0, 0, 0, 0, 0, 0, 77,
        0, 77, 0, 0, 0, 0, 835, 1137, 0, 0, 0, 0, 0, 77, 77, 0, 0, 348, 81, 0, 0, 0, 0, 0, 0, 103,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 833, 1137, 0, 0, 81, 833, 833, 0, 0, 0, 0, 81, 81, 77, 77,
        0, 836, 287, 0, 0, 0, 832, 0, 0, 0, 0, 81, 0, 0, 0, 836, 0, 349, 350, 351, 352, 353, 354,
        355, 356, 357, 358, 359, 360, 361, 0, 287, 0, 0, 362, 363, 0, 0, 834, 0, 364, 834, 0, 0,
        287, 287, 287, 0, 77, 0, 0, 0, 0, 0, 0, 0, 0, 103, 834, 834, 834, 103, 103, 834, 834, 103,
        0, 0, 834, 834, 365, 366, 367, 368, 833, 369, 0, 0, 0, 0, 0, 370, 371, 372, 373, 374, 0, 0,
        0, 375, 0, 834, 0, 0, 0, 0, 0, 0, 0, 0, 0, 349, 350, 351, 352, 353, 354, 355, 356, 0, 358,
        359, 0, 103, 103, 0, 0, 81, 362, 363, 0, 103, 103, 0, 81, 81, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 81, 835, 835, 0, 0, 835, 0, 103, 0, 103, 103, 0, 0, 0, 365, 366, 367, 368, 77,
        369, 0, 0, 835, 0, 0, 370, 371, 372, 373, 374, 0, 81, 0, 81, 81, 0, 0, 0, 0, 0, 77, 0, 77,
        77, 78, 81, 78, 0, 0, 0, 0, 0, 77, 0, 77, 81, 0, 0, 78, 78, 0, 0, 836, 836, 0, 0, 836, 0,
        0, 103, 0, 77, 0, 0, 0, 0, 81, 0, 103, 103, 0, 0, 0, 836, 0, 0, 103, 0, 0, 0, 287, 103, 0,
        0, 0, 78, 78, 0, 0, 288, 0, 0, 837, 0, 0, 0, 0, 834, 0, 0, 0, 0, 834, 834, 0, 0, 837, 0, 0,
        0, 0, 0, 77, 0, 0, 103, 0, 77, 288, 0, 0, 0, 0, 77, 0, 0, 0, 77, 0, 0, 0, 288, 288, 288, 0,
        78, 0, 0, 103, 77, 287, 0, 77, 0, 0, 103, 103, 0, 0, 349, -787, -787, -787, -787, 354, 355,
        0, 0, -787, -787, 103, 0, 0, 0, 0, 838, 362, 363, 0, 835, 0, 0, 835, 0, 0, 0, 77, 0, 77,
        838, 0, 0, 77, 0, 77, 0, 834, 0, 0, 835, 835, 835, 0, 0, 835, 835, 0, 0, 0, 835, 835, 0,
        365, 366, 367, 368, 0, 369, 0, 0, 0, 0, 0, 370, 371, 372, 373, 374, 0, 0, 0, 0, 835, 0, 0,
        0, 0, 77, 77, 0, 836, 0, 0, 836, 0, 0, 0, 0, 0, 0, 0, 0, 77, 0, 0, 78, 0, 0, 0, 0, 836,
        836, 836, 0, 0, 836, 836, 0, 0, 0, 836, 836, 0, 0, 0, 0, 103, 78, 0, 78, 78, 0, 0, 103,
        103, 126, 0, 126, 0, 78, 0, 78, 77, 836, 0, 0, 0, 0, 0, 103, 0, 0, 0, 837, 837, 0, 0, 837,
        78, 287, 0, 77, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 837, 0, 0, 288, 0, 0, 103, 0, 103, 103,
        0, 0, 126, 126, 0, 0, 294, 0, 0, 0, 103, 0, 0, 0, 0, 0, 0, 0, 0, 0, 103, 0, 0, 0, 0, 78, 0,
        0, 0, 0, 78, 0, 0, 0, 0, 294, 78, 0, 0, 0, 78, 103, 838, 838, 0, 0, 838, 0, 400, 410, 410,
        0, 78, 288, 835, 78, 0, 0, 287, 835, 835, 0, 0, 838, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 78, 0, 78, 0, 0, 0, 78, 0, 78, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 836, 77, 0, 77, 0, 836, 836, 0, 0, 0, 0, 77, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 77, 0, 77, 0, 78, 78, 0, 835, 0, 0, 0, 837, 0, 0, 837, 0, 0, 0, 0, 78, 0, 0, 0, 0,
        0, 0, 126, 0, 0, 0, 0, 837, 837, 837, 0, 0, 837, 837, 0, 0, 0, 837, 837, 0, 0, 0, 0, 839,
        0, 0, 0, 0, 0, 287, 0, 0, 0, 0, 0, 78, 126, 839, 126, 0, 837, 0, 0, 0, 836, 0, 0, 0, 0, 0,
        0, 0, 288, 0, 78, 126, 0, 0, 0, 0, 838, 0, 0, 838, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 294, 0, 0,
        0, 0, 0, 838, 838, 838, 0, 0, 838, 838, 0, 0, 0, 838, 838, 0, 0, 0, 0, 0, 0, 0, 77, 0, 0,
        287, 77, 77, 0, 126, 77, 0, 0, 0, 126, 0, 838, 0, 0, 0, 126, 0, 0, 0, 126, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 126, 294, 288, 599, 0, 0, 0, 0, 0, 0, 0, -786, 0, 0, 0, 0, 0, 0, 0, -786,
        -786, -786, 77, 77, -786, -786, -786, 0, -786, 0, 77, 77, 0, 0, 0, 0, -786, -786, -786,
        126, 0, 0, 0, 126, 0, 126, 0, 0, -786, -786, 0, -786, -786, -786, -786, -786, 77, 0, 0, 77,
        78, 0, 78, 837, 0, 0, 0, 0, 837, 837, 78, 0, 0, 0, 122, 0, 122, 0, 0, -786, 78, 0, 78, 0,
        0, 0, 0, 0, 599, 599, 0, 839, 839, 0, 0, 839, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -786, -786,
        0, 0, 0, 839, 0, -786, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 122, 122, 77, 77, 292, 0, -786, 0,
        288, 0, 77, 838, -786, -786, 0, 77, 838, 838, 126, 0, 0, 0, 238, -786, -786, 794, -786,
        837, 0, 0, 0, 0, 0, 292, 0, 294, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 398, 408, 408, 408, 0, 0, 0,
        0, 0, 0, 0, 0, 349, 350, 351, 352, 353, 354, 355, 356, 357, 358, 359, 360, 361, 0, 77, 0,
        0, 362, 363, 0, 78, 77, 0, 288, 78, 78, 0, 0, 78, 0, 0, 0, 0, 0, 0, 0, 77, 0, 0, 0, 0, 0,
        838, 0, 0, 0, 0, 0, -273, 0, 0, 0, 0, 365, 366, 367, 368, 0, 369, 0, 294, 0, 0, 0, 370,
        371, 372, 373, 374, 0, 0, 0, 375, 0, 287, 0, 78, 78, 0, 0, 0, 0, 0, 0, 78, 78, 839, 287, 0,
        839, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 88, 122, 88, 0, 0, 839, 839, 839, 0, 78, 839, 839,
        78, 0, 0, 839, 839, 126, 0, 126, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 122, 0, 122,
        839, 126, 0, 77, 0, 0, 0, 0, 0, 0, 77, 77, 0, 88, 88, 0, 122, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        77, 0, 0, 0, 0, 287, 0, 0, 0, 292, 0, 0, 0, 0, 0, 0, 78, 78, 0, 0, 0, 0, 0, 0, 78, 0, 294,
        0, 0, 78, 0, 77, 0, 395, 0, 0, 0, 914, 0, 0, 0, 122, 0, 0, 0, 77, 122, 0, 0, 0, 0, 0, 122,
        0, 0, 77, 122, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 122, 292, 0, 0, 0, 125, 0, 125, 77, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 78, 0, 0, 0, 0, 0, 0, 78, 0, 0, 126, 0, 0, 294, 126, 599, 0, 0, 0, 0,
        0, 122, 78, 0, 0, 122, 0, 122, 626, 627, 0, 0, 628, 0, 0, 0, 0, 0, 125, 125, 0, 0, 0, 0,
        839, 0, 0, 0, 0, 839, 839, 174, 175, 176, 177, 178, 179, 180, 181, 182, 288, 88, 183, 184,
        0, 0, 599, 599, 185, 186, 187, 188, 0, 288, 599, 599, 0, 0, 0, 0, 0, 0, 0, 189, 190, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 88, 0, 88, 0, 0, 126, 0, 0, 126, 0, 0, 191, 192, 193, 194, 195,
        196, 238, 0, 88, 0, 0, 197, 198, 199, 200, 201, 202, 203, 0, 122, 0, 0, 78, 0, 0, 0, 0,
        839, 0, 78, 78, 0, 0, 0, 0, 0, 292, 0, 0, 0, 0, 0, 0, 0, 0, 78, 0, 0, 0, 0, 288, 0, 0, 0,
        0, 0, 0, 0, 0, 88, 0, 0, 0, 0, 88, 126, 126, 0, 0, 0, 88, 0, 0, 126, 88, 0, 78, 0, 126, 0,
        0, 0, 0, 0, 0, 0, 88, 0, 0, 593, 78, 0, 125, 0, 0, 0, 0, 0, 0, 0, 78, 0, 0, 0, 0, 349, 350,
        351, 352, 353, 354, 355, 356, 357, 358, 359, -787, -787, 0, 292, 0, 78, 362, 363, 0, 88,
        125, 0, 125, 88, 0, 88, 0, 0, 0, 599, 0, 0, 0, 0, 0, 0, 126, 0, 0, 125, 0, 794, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 126, 365, 366, 367, 368, 0, 369, 0, 0, 0, 0, 0, 370, 371, 372, 373, 374,
        593, 593, 0, 122, 0, 122, 349, 350, 351, 352, 353, 354, 355, 356, 357, 358, 359, 360, 361,
        0, 0, 1169, 125, 362, 363, 122, 0, 125, 0, 0, 0, 0, 0, 125, 410, 0, 0, 125, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 125, 0, 0, 125, 0, 0, 88, 0, 0, 0, 365, 366, 367, 368, 0, 369, 0, 0, 0,
        0, 0, 370, 371, 372, 373, 374, 0, 292, 0, 375, 0, 0, 0, 0, 0, 0, 0, 0, 0, 125, 126, 0, 0,
        125, 0, 125, 0, 126, 126, 0, 0, 0, 0, 23, 24, 25, 26, 0, 0, 0, 0, 0, 0, 126, 0, 0, 0, 0,
        410, 32, 33, 34, 798, 0, 0, 0, 799, 0, 0, 41, 42, 43, 44, 45, 0, 0, 0, 0, 125, 125, 0, 0,
        0, 0, 126, 0, 0, 122, 0, 0, 292, 122, 0, 0, 0, 0, 0, 0, 126, 0, 801, 802, 0, 0, 0, 0, 0, 0,
        803, 0, 0, 804, 0, 0, 805, 806, 0, 807, 0, 0, 58, 59, 60, 61, 62, 63, 64, 65, 66, 126, 0,
        0, 0, 125, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 809, 0, 0, 0, 0, 242, 0, 0, 0, 88, 0, 88, 0, 0,
        0, 0, 286, 0, 0, 0, 0, 0, 0, 0, 0, 5, 6, 7, 0, 9, 0, 88, 122, 10, 11, 122, 0, 0, 12, 0, 13,
        14, 15, 250, 251, 18, 19, 0, 0, 0, 0, 0, 20, 252, 253, 23, 24, 25, 26, 0, 0, 210, 0, 0, 0,
        0, 0, 0, 283, 0, 0, 32, 33, 34, 35, 36, 37, 38, 39, 40, 0, 41, 42, 43, 44, 45, 46, 47, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 122, 122, 0, 0, 0, 0, 0, 0, 122, 0, 0, 0, 0, 122,
        0, 0, 0, 284, 0, 0, 213, 54, 0, 55, 56, 0, 0, 0, 0, 58, 59, 60, 61, 62, 63, 64, 65, 66, 0,
        222, 222, 0, 0, 125, 285, 125, 0, 0, 0, 88, 0, 0, 0, 88, 593, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        125, 0, 0, 0, 0, 286, 257, 260, 261, 262, 0, 0, 122, 222, 222, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 309, 311, 122, 349, 350, 351, 352, 353, 354, 355, 0, 0, 358, 359, 0, 593, 593, 0, 0, 0,
        362, 363, 0, 593, 593, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 222, 0, 0, 0, 1167, 0, 0, 0, 0, 0,
        0, 0, 0, 88, 0, 0, 88, 408, 0, 0, 365, 366, 367, 368, 0, 369, 0, 0, 0, 0, 0, 370, 371, 372,
        373, 374, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 125, 0,
        0, 0, 125, 125, 0, 0, 0, 0, 0, 0, 122, 0, 0, 0, 0, 0, 0, 122, 122, 0, 0, 0, 88, 88, 0, 0,
        0, 0, 0, 0, 88, 0, 0, 122, 0, 88, 0, 0, 408, 0, 0, 0, 0, 0, 0, 0, 222, 0, 0, 222, 222, 222,
        0, 311, 125, 125, 0, 0, 0, 0, 0, 0, 125, 125, 122, 0, 0, 0, 0, 0, 222, 0, 222, 222, 0, 0,
        0, 0, 122, 0, 0, 0, 0, 0, 0, 0, 0, 0, 125, 0, 0, 125, 593, 0, 0, 0, 0, 0, 0, 88, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 122, 0, 0, 0, 0, 88, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1165, 0, 0, 0, 0, 0, 0, 125,
        125, 0, 0, 0, 0, 0, 0, 125, 0, 0, 0, 0, 125, 0, 0, 0, 0, 222, 0, 0, 0, 0, 594, 0, 601, 602,
        603, 604, 605, 0, 0, 606, 607, 608, 609, 610, 611, 612, 613, 0, 615, 616, 0, 0, 617, 618,
        619, 620, 621, 622, 623, 624, 625, 0, 0, 0, 222, 0, 0, 0, 88, 0, 0, 0, 0, 0, 0, 88, 88,
        125, 0, 0, 0, 0, 0, 0, 125, 0, 0, 0, 0, 0, 0, 88, 0, 0, 0, 0, 0, 0, 0, 125, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 677, 677, 0, 0, 0, 0, 0, 88, 0, 677, 222, 222, 0, 0, 0, 222,
        0, 677, 677, 222, 0, 88, 0, 0, 0, 0, 0, 262, 0, 0, 0, 0, 0, 0, 0, 0, 0, 23, 24, 25, 26, 0,
        0, 705, 0, 0, 0, 0, 0, 0, 677, 0, 88, 32, 33, 34, 798, 0, 0, 222, 799, 0, 222, 41, 42, 43,
        44, 45, 0, 0, 0, 0, 0, 0, 222, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 125, 739, 0, 0,
        801, 802, 0, 125, 125, 0, 0, 0, 803, 0, 0, 804, 0, 0, 805, 806, 0, 807, 0, 125, 58, 59, 60,
        61, 62, 63, 64, 65, 66, 0, 0, 222, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 769, 0, 809, 0, 778, 0,
        0, 125, 0, 0, 0, 222, 0, 0, 0, 0, 0, 0, 286, 0, 0, 125, -763, 0, 0, 0, 0, 0, 0, 0, -763,
        -763, -763, 0, 0, -763, -763, -763, 0, -763, 0, 0, 0, 0, 0, 0, 0, -763, -763, -763, -763,
        -763, 125, 0, 0, 0, 0, 0, 0, -763, -763, 0, -763, -763, -763, -763, -763, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 222, 0, 0, 0, -763, 0, 0, 0, 0, 0, 222, 0, 0, -763,
        -763, -763, -763, -763, -763, -763, -763, -763, -763, -763, -763, -763, 0, 222, 0, 222,
        -763, -763, -763, -763, 0, 895, -763, 0, 0, -763, 0, 0, -763, 0, 222, 0, 222, 0, 0, 0, 0,
        0, 0, 769, 778, 0, -763, 0, 0, -763, 0, -763, -763, -763, -763, -127, -763, -763, -763,
        -763, 942, -763, 0, -763, -763, 0, -763, -763, -763, -763, -763, -763, 0, 0, 0, -763, -763,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 222, 0, 0, 0, 0, 0, 0, 349, 350, 351, 352, 353, 354, 355, 356,
        357, 358, 359, 360, 361, 0, 0, 222, 0, 362, 363, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 222, 0, 0,
        0, 0, 0, 677, 969, 0, 222, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 365, 366, 367, 368, 0,
        369, 0, 0, 0, 0, 0, 370, 371, 372, 373, 374, 0, 0, 0, 375, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 677, 677, 0, 0, 0, 0, 0, 222, 677, 677, 0, 0, 0, 0, -786, 4, 0, 5, 6, 7, 8, 9, 0, 0,
        0, 10, 11, 222, 0, 0, 12, 0, 13, 14, 15, 16, 17, 18, 19, 0, 0, 0, 0, 0, 20, 21, 22, 23, 24,
        25, 26, 677, 677, 27, 677, 677, 0, 0, 0, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39,
        40, 0, 41, 42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 48, 49, 0, 0, 0, 0, 0, 1076,
        1077, 1078, 0, 0, 0, 0, 0, 50, 51, 0, 0, 0, 1084, 1085, 0, 52, 0, 0, 53, 54, 0, 55, 56,
        222, 57, 0, 0, 58, 59, 60, 61, 62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, -786, 0, -786, 0, 0, 0, 0, 0, 67, 68, 0, 0, 0, 69, 0, 0, 1135, 0, 0, 0,
        0, 0, 0, 677, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 222, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 677, 0, 222, 0, 1076, 0, 0, 0, 264, 0, 5, 6, 7, 8, 9, -786, -786, -786, 10,
        11, 0, 0, -786, 12, 0, 13, 14, 15, 16, 17, 18, 19, 0, 0, 0, 0, 0, 20, 21, 22, 23, 24, 25,
        26, 0, 0, 27, 0, 0, 0, 0, 0, 28, 29, 265, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 0, 41,
        42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 48, 49, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 222, 50, 51, 0, 0, 0, 0, 0, 0, 52, 0, 0, 53, 54, 0, 55, 56, 1222, 57, 0, 0, 58, 59, 60,
        61, 62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -786, 0,
        -786, 0, 0, 0, 0, 0, 67, 68, 222, 0, 0, 69, 264, 0, 5, 6, 7, 8, 9, 0, 0, -786, 10, 11, 0,
        -786, -786, 12, 222, 13, 14, 15, 16, 17, 18, 19, 0, 0, 0, 0, 0, 20, 21, 22, 23, 24, 25, 26,
        0, 0, 27, 0, 0, 0, 0, 0, 28, 29, 265, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 0, 41, 42,
        43, 44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 48, 49, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 50, 51, 0, 0, 0, 0, 0, 0, 52, 0, 0, 53, 54, 0, 55, 56, 0, 57, 0, 0, 58, 59, 60, 61, 62,
        63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -786, 264, -786,
        5, 6, 7, 8, 9, 67, 68, -786, 10, 11, 69, 0, -786, 12, -786, 13, 14, 15, 16, 17, 18, 19, 0,
        0, 0, 0, 0, 20, 21, 22, 23, 24, 25, 26, 0, 0, 27, 0, 0, 0, 0, 0, 28, 29, 265, 31, 32, 33,
        34, 35, 36, 37, 38, 39, 40, 0, 41, 42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 48,
        49, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 50, 51, 0, 0, 0, 0, 0, 0, 52, 0, 0, 53, 54, 0,
        55, 56, 0, 57, 0, 0, 58, 59, 60, 61, 62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, -786, 264, -786, 5, 6, 7, 8, 9, 67, 68, -786, 10, 11, 69, 0, -786,
        12, 0, 13, 14, 15, 16, 17, 18, 19, -786, 0, 0, 0, 0, 20, 21, 22, 23, 24, 25, 26, 0, 0, 27,
        0, 0, 0, 0, 0, 28, 29, 265, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 0, 41, 42, 43, 44, 45,
        46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 48, 49, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 50, 51,
        0, 0, 0, 0, 0, 0, 52, 0, 0, 53, 54, 0, 55, 56, 0, 57, 0, 0, 58, 59, 60, 61, 62, 63, 64, 65,
        66, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -786, 264, -786, 5, 6, 7, 8,
        9, 67, 68, -786, 10, 11, 69, 0, -786, 12, 0, 13, 14, 15, 16, 17, 18, 19, 0, 0, 0, 0, 0, 20,
        21, 22, 23, 24, 25, 26, 0, 0, 27, 0, 0, 0, 0, 0, 28, 29, 265, 31, 32, 33, 34, 35, 36, 37,
        38, 39, 40, 0, 41, 42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 48, 49, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 50, 51, 0, 0, 0, 0, 0, 0, 52, 0, 0, 53, 54, 0, 55, 56, 0, 57, 0,
        0, 58, 59, 60, 61, 62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, -786, 0, -786, 0, 0, 0, 0, 0, 67, 68, 0, 0, 264, 69, 5, 6, 7, 8, 9, 0, -786, -786,
        10, 11, 0, 0, 0, 12, 0, 13, 14, 15, 16, 17, 18, 19, 0, 0, 0, 0, 0, 20, 21, 22, 23, 24, 25,
        26, 0, 0, 27, 0, 0, 0, 0, 0, 28, 29, 265, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 0, 41,
        42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 48, 49, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 50, 51, 0, 0, 0, 0, 0, 0, 52, 0, 0, 53, 54, 0, 55, 56, 0, 57, 0, 0, 58, 59, 60, 61,
        62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -786, 264,
        -786, 5, 6, 7, 8, 9, 67, 68, 0, 10, 11, 69, 0, 0, 12, 0, 13, 14, 15, 16, 17, 18, 19, 0, 0,
        0, 0, 0, 20, 21, 22, 23, 24, 25, 26, 0, 0, 27, 0, 0, 0, 0, 0, 28, 29, 265, 31, 32, 33, 34,
        35, 36, 37, 38, 39, 40, 0, 41, 42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 48, 49,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 50, 51, 0, 0, 0, 0, 0, 0, 52, 0, 0, 266, 54, -786,
        55, 56, 0, 57, 0, 0, 58, 59, 60, 61, 62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, -786, 264, -786, 5, 6, 7, 8, 9, 67, 68, 0, 10, 11, 69, 0, 0, 12, 0,
        13, 14, 15, 16, 17, 18, 19, 0, 0, 0, 0, 0, 20, 21, 22, 23, 24, 25, 26, 0, 0, 27, 0, 0, 0,
        0, 0, 28, 29, 265, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 0, 41, 42, 43, 44, 45, 46, 47,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 48, 49, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 50, 51, 0, 0, 0,
        0, 0, 0, 52, 0, 0, 53, 54, -786, 55, 56, 0, 57, 0, 0, 58, 59, 60, 61, 62, 63, 64, 65, 66,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -786, 4, -786, 5, 6, 7, 8, 9, 67,
        68, 0, 10, 11, 69, 0, 0, 12, 0, 13, 14, 15, 16, 17, 18, 19, 0, 0, 0, 0, 0, 20, 21, 22, 23,
        24, 25, 26, 0, 0, 27, 0, 0, 0, 0, 0, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 0,
        41, 42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 48, 49, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 50, 51, 0, 0, 0, 0, 0, 0, 52, 0, 0, 53, 54, 0, 55, 56, 0, 57, 0, 0, 58, 59, 60,
        61, 62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 0, 0, -786, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -786,
        264, -786, 5, 6, 7, 8, 9, 67, 68, 0, 10, 11, 69, 0, 0, 12, 0, 13, 14, 15, 16, 17, 18, 19,
        0, 0, 0, 0, 0, 20, 21, 22, 23, 24, 25, 26, 0, 0, 27, 0, 0, 0, 0, 0, 28, 29, 265, 31, 32,
        33, 34, 35, 36, 37, 38, 39, 40, 0, 41, 42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        48, 49, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 50, 51, 0, 0, 0, 0, 0, 0, 52, 0, 0, 53, 54,
        0, 55, 56, 0, 57, 0, 0, 58, 59, 60, 61, 62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 0, 0, -786,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -786, 264, -786, 5, 6, 7, 8, 9, 67, 68, -786, 10, 11, 69, 0,
        0, 12, 0, 13, 14, 15, 16, 17, 18, 19, 0, 0, 0, 0, 0, 20, 21, 22, 23, 24, 25, 26, 0, 0, 27,
        0, 0, 0, 0, 0, 28, 29, 265, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 0, 41, 42, 43, 44, 45,
        46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 48, 49, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 50, 51,
        0, 0, 0, 0, 0, 0, 52, 0, 0, 53, 54, 0, 55, 56, 0, 57, 0, 0, 58, 59, 60, 61, 62, 63, 64, 65,
        66, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -786, 264, -786, 5, 6, 7, 8,
        9, 67, 68, 0, 10, 11, 69, 0, 0, 12, 0, 13, 14, 15, 16, 17, 18, 19, 0, 0, 0, 0, 0, 20, 21,
        22, 23, 24, 25, 26, 0, 0, 27, 0, 0, 0, 0, 0, 28, 29, 265, 31, 32, 33, 34, 35, 36, 37, 38,
        39, 40, 0, 41, 42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 48, 49, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 50, 51, 0, 0, 0, 0, 0, 0, 52, 0, 0, 53, 54, 0, 55, 56, 0, 57, 0, 0,
        58, 59, 60, 61, 62, 63, 64, 65, 66, 0, -786, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        -654, 0, 0, -786, 0, -786, 0, 0, -654, -654, -654, 67, 68, -654, -654, -654, 69, -654, 0,
        0, 0, 0, 0, 0, 0, -654, 0, -654, -654, -654, 0, 0, 0, 0, 0, 0, 0, -654, -654, 0, -654,
        -654, -654, -654, -654, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, -654, 0, 0, 0, 0, 0, 0, 0, 0, -654, -654, -654, -654, -654, -654, -654, -654, -654,
        -654, -654, -654, -654, 0, 0, 0, 0, -654, -654, -654, -654, 0, -654, -654, 0, 0, -654, 0,
        0, -654, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -654, 0, 0, -654, 0, -654, 0, -654, -654,
        -654, -654, -654, -654, -654, 0, -654, 0, -654, -654, 0, -654, -654, -654, -654, -654,
        -654, -657, 0, 0, -654, -654, 0, 0, 0, -657, -657, -657, 0, 0, -657, -657, -657, 0, -657,
        0, 0, 0, 0, 0, 0, 0, -657, 0, -657, -657, -657, 0, 0, 0, 0, 0, 0, 0, -657, -657, 0, -657,
        -657, -657, -657, -657, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, -657, 0, 0, 0, 0, 0, 0, 0, 0, -657, -657, -657, -657, -657, -657, -657, -657, -657,
        -657, -657, -657, -657, 0, 0, 0, 0, -657, -657, -657, -657, 0, -657, -657, 0, 0, -657, 0,
        0, -657, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -657, 0, 0, -657, 0, -657, 0, -657, -657,
        -657, -657, -657, -657, -657, 0, -657, 0, -657, -657, 0, -657, -657, -657, -657, -657,
        -657, -764, 0, 0, -657, -657, 0, 0, 0, -764, -764, -764, 0, 0, -764, -764, -764, 0, -764,
        0, 0, 0, 0, 0, 0, 0, -764, -764, -764, -764, -764, 0, 0, 0, 0, 0, 0, 0, -764, -764, 0,
        -764, -764, -764, -764, -764, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, -764, 0, 0, 0, 0, 0, 0, 0, 0, -764, -764, -764, -764, -764, -764, -764, -764,
        -764, -764, -764, -764, -764, 0, 0, 0, 0, -764, -764, -764, -764, 0, 0, -764, 0, 0, -764,
        0, 0, -764, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -764, 0, 0, -764, 0, -764, -764, -764,
        -764, 0, -764, -764, -764, -764, 0, -764, 0, -764, -764, 0, -764, -764, -764, -764, -764,
        -764, -765, 0, 0, -764, -764, 0, 0, 0, -765, -765, -765, 0, 0, -765, -765, -765, 0, -765,
        0, 0, 0, 0, 0, 0, 0, -765, -765, -765, -765, -765, 0, 0, 0, 0, 0, 0, 0, -765, -765, 0,
        -765, -765, -765, -765, -765, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, -765, 0, 0, 0, 0, 0, 0, 0, 0, -765, -765, -765, -765, -765, -765, -765, -765,
        -765, -765, -765, -765, -765, 0, 0, 0, 0, -765, -765, -765, -765, 0, 0, -765, 0, 0, -765,
        0, 0, -765, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -765, 0, 0, -765, 0, -765, -765, -765,
        -765, 0, -765, -765, -765, -765, 0, -765, 0, -765, -765, 0, -765, -765, -765, -765, -765,
        -765, -330, 0, 0, -765, -765, 0, 0, 0, -330, -330, -330, 0, 0, -330, -330, -330, 0, -330,
        0, 0, 0, 0, 0, 0, 0, -330, 0, -330, -330, -330, 0, 0, 0, 0, 0, 0, 0, -330, -330, 0, -330,
        -330, -330, -330, -330, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, -330, 0, 0, 0, 0, 0, 0, 0, 0, -330, -330, -330, -330, -330, -330, -330, -330, -330,
        -330, -330, -330, -330, 0, 0, 0, 0, -330, -330, -330, -330, 0, 896, -330, 0, 0, -330, 0, 0,
        -330, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -330, 0, 0, -330, 0, -330, 0, -330, -330,
        -129, -330, -330, -330, -330, 0, -330, 0, -330, -330, 0, -330, -330, -330, -330, -330,
        -330, -324, 0, 0, -330, -330, 0, 0, 0, -324, -324, -324, 0, 0, -324, -324, -324, 0, -324,
        0, 0, 0, 0, 0, 0, 0, -324, 0, -324, -324, -324, 0, 0, 0, 0, 0, 0, 0, -324, -324, 0, -324,
        -324, -324, -324, -324, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, -324, 0, 0, 0, 0, 0, 0, 0, 0, -324, -324, -324, -324, -324, -324, -324, -324, -324,
        -324, -324, -324, -324, 0, 0, 0, 0, -324, -324, -324, -324, 0, 0, -324, 0, 0, -324, 0, 0,
        -324, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -324, 0, 0, -324, 0, -324, 0, -324, -324, 0,
        -324, -324, -324, -324, 0, -324, 0, -324, -324, 0, -324, -324, -324, -324, -324, -324,
        -471, 0, 0, -324, -324, 0, 0, 0, -471, -471, -471, 0, 0, -471, -471, -471, 0, -471, 0, 0,
        0, 0, 0, 0, 0, -471, -471, -471, -471, 0, 0, 0, 0, 0, 0, 0, 0, -471, -471, 0, -471, -471,
        -471, -471, -471, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        -471, 0, 0, 0, 0, 0, 0, 0, 0, -471, -471, -471, -471, -471, -471, -471, -471, -471, -471,
        -471, -471, -471, 0, 0, 0, 0, -471, -471, -471, -471, 0, 0, -471, 0, 0, -471, 0, 0, -471,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -471, 0, 0, 0, 0, -471, -471, -471, -471, 0, -471,
        -471, -471, -471, 0, -471, 238, -471, -471, 0, -471, -471, -471, -471, -471, -471, -786, 0,
        0, -471, 0, 0, 0, 0, -786, -786, -786, 0, 0, -786, -786, -786, 0, -786, 0, 0, 0, 0, 0, 0,
        0, -786, -786, -786, -786, 0, 0, 0, 0, 0, 0, 0, 0, -786, -786, 0, -786, -786, -786, -786,
        -786, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -786, 0, 0, 0,
        0, 0, 0, 0, 0, -786, -786, -786, -786, -786, -786, -786, -786, -786, -786, -786, -786,
        -786, 0, 0, 0, 0, -786, -786, -786, -786, 0, 0, -786, 0, 0, -786, 0, 0, -786, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, -786, 0, 0, 0, 0, -786, -786, -786, -786, 0, -786, -786, -786,
        -786, 0, -786, 238, -786, -786, 0, -786, -786, -786, -786, -786, -786, -338, 0, 0, -786, 0,
        0, 0, 0, -338, -338, -338, 0, 0, -338, -338, -338, 0, -338, 0, 0, 0, 0, 0, 0, 0, -338, 0,
        -338, -338, 0, 0, 0, 0, 0, 0, 0, 0, -338, -338, 0, -338, -338, -338, -338, -338, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -338, 0, 0, 0, 0, 0, 0, 0, 0,
        -338, -338, -338, -338, -338, -338, -338, -338, -338, -338, -338, -338, -338, 0, 0, 0, 0,
        -338, -338, -338, -338, 0, 0, -338, 0, 0, -338, 0, 0, -338, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, -338, 0, 0, 0, 0, -338, 0, -338, -338, 0, -338, -338, -338, -338, 0, -338, 235,
        -338, -338, 0, -338, -338, -338, -338, -338, -338, -763, 0, 0, -338, 0, 0, 0, 0, -763,
        -763, -763, 0, 0, 0, -763, -763, 0, -763, 0, 0, 0, 0, 0, 0, 0, -763, -763, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, -763, -763, 0, -763, -763, -763, -763, -763, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -763, 0, 0, 0, 0, 0, 0, 0, 0, -763, -763, -763,
        -763, -763, -763, -763, -763, -763, -763, -763, -763, -763, 0, 0, 0, 0, -763, -763, -763,
        -763, 0, 844, -763, 0, 0, -763, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -763, 0, 0,
        0, 0, -118, -763, -763, -763, -127, -763, -763, -763, -763, 0, -763, 0, 0, -763, 0, -763,
        -763, -763, -763, -763, -763, -763, 0, 0, -763, 0, 0, 0, 0, -763, -763, -763, 0, 0, 0,
        -763, -763, 0, -763, 0, 0, 0, 0, 0, 0, 0, -763, -763, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -763,
        -763, 0, -763, -763, -763, -763, -763, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, -763, 0, 0, 0, 0, 0, 0, 0, 0, -763, -763, -763, -763, -763, -763, -763,
        -763, -763, -763, -763, -763, -763, 0, 0, 0, 0, -763, -763, -763, -763, 0, 844, -763, 0, 0,
        -763, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -763, 0, 0, 0, 0, -763, -763, -763,
        -763, -127, -763, -763, -763, -763, 0, -763, 0, 0, -763, 0, -763, -763, -763, -763, -763,
        -763, -330, 0, 0, -763, 0, 0, 0, 0, -330, -330, -330, 0, 0, 0, -330, -330, 0, -330, 0, 0,
        0, 0, 0, 0, 0, -330, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -330, -330, 0, -330, -330, -330,
        -330, -330, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -330, 0,
        0, 0, 0, 0, 0, 0, 0, -330, -330, -330, -330, -330, -330, -330, -330, -330, -330, -330,
        -330, -330, 0, 0, 0, 0, -330, -330, -330, -330, 0, 845, -330, 0, 0, -330, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -330, 0, 0, 0, 0, -120, 0, -330, -330, -129, -330, -330,
        -330, -330, 0, -330, 0, 0, -330, 0, -330, -330, -330, -330, -330, -330, -330, 0, 0, -330,
        0, 0, 0, 0, -330, -330, -330, 0, 0, 0, -330, -330, 0, -330, 0, 0, 0, 0, 0, 0, 0, -330, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -330, -330, 0, -330, -330, -330, -330, -330, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -330, 0, 0, 0, 0, 0, 0, 0, 0, -330,
        -330, -330, -330, -330, -330, -330, -330, -330, -330, -330, -330, -330, 0, 0, 0, 0, -330,
        -330, -330, -330, 0, 845, -330, 0, 0, -330, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        -330, 0, 0, 0, 0, -330, 0, -330, -330, -129, -330, -330, -330, -330, 0, -330, 0, 0, -330,
        0, -330, -330, -330, -330, -330, -330, 0, 0, 0, -330, 5, 6, 7, 8, 9, 0, 0, 0, 10, 11, 0, 0,
        0, 12, 0, 13, 14, 15, 16, 17, 18, 19, 0, 0, 0, 0, 0, 20, 21, 22, 23, 24, 25, 26, 0, 0, 27,
        0, 0, 0, 0, 0, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 0, 41, 42, 43, 44, 45,
        46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 48, 49, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 50, 51,
        0, 0, 0, 0, 0, 0, 52, 0, 0, 53, 54, 0, 55, 56, 0, 57, 0, 0, 58, 59, 60, 61, 62, 63, 64, 65,
        66, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 524, 0, 5, 6, 7, 8, 9, 0, 67,
        68, 10, 11, 0, 69, 0, 12, 0, 13, 14, 15, 16, 17, 18, 19, 0, 0, 0, 0, 0, 20, 21, 22, 23, 24,
        25, 26, 0, 0, 27, 0, 0, 0, 0, 0, 28, 29, 265, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 0,
        41, 42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 48, 49, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 50, 51, 0, 0, 0, 0, 0, 0, 52, 0, 0, 53, 54, 0, 55, 56, 0, 57, 0, 0, 58, 59, 60,
        61, 62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 524, 0, 5,
        6, 7, 8, 9, 0, 67, 68, 10, 11, 0, 69, 0, 12, 0, 13, 14, 15, 16, 17, 18, 19, 0, 0, 0, 0, 0,
        20, 21, 22, 23, 24, 25, 26, 0, 0, 27, 0, 0, 0, 0, 0, 28, 29, 30, 31, 32, 33, 34, 35, 36,
        37, 38, 39, 40, 0, 41, 42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 48, 49, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 50, 51, 0, 0, 0, 0, 0, 0, 52, 0, 0, 53, 54, 0, 55, 56, 0, 57,
        0, 0, 58, 59, 60, 61, 62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 5, 6, 7, 0, 9, 0, 67, 68, 10, 11, 0, 69, 0, 12, 0, 13, 14, 15, 16, 17, 18,
        19, 0, 0, 0, 0, 0, 20, 21, 22, 23, 24, 25, 26, 0, 0, 210, 0, 0, 0, 0, 0, 0, 29, 0, 0, 32,
        33, 34, 35, 36, 37, 38, 39, 40, 211, 41, 42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        48, 49, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 50, 51, 0, 0, 0, 0, 0, 0, 212, 0, 0, 213,
        54, 0, 55, 56, 0, 214, 215, 216, 58, 59, 217, 61, 62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 242, 5, 6, 7, 0, 9, 67, 218, 0, 10, 11, 69, 0, 0,
        12, 0, 13, 14, 15, 16, 17, 18, 19, 0, 0, 0, 0, 0, 20, 21, 22, 23, 24, 25, 26, 0, 0, 210, 0,
        0, 0, 0, 0, 0, 29, 0, 0, 32, 33, 34, 35, 36, 37, 38, 39, 40, 211, 41, 42, 43, 44, 45, 46,
        47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 48, 49, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 50, 51, 0, 0,
        0, 0, 0, 0, 212, 0, 0, 213, 54, 0, 55, 56, 0, 214, 215, 216, 58, 59, 217, 61, 62, 63, 64,
        65, 66, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 6, 7, 0, 9, 0,
        67, 218, 10, 11, 0, 69, 0, 12, 0, 13, 14, 15, 16, 17, 18, 19, 0, 0, 0, 0, 0, 20, 21, 22,
        23, 24, 25, 26, 0, 0, 210, 0, 0, 0, 0, 0, 0, 29, 0, 0, 32, 33, 34, 35, 36, 37, 38, 39, 40,
        211, 41, 42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 48, 49, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 50, 459, 0, 0, 0, 0, 0, 0, 212, 0, 0, 213, 54, 0, 55, 56, 0, 214, 215, 216,
        58, 59, 217, 61, 62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 5, 6, 7, 8, 9, 0, 67, 218, 10, 11, 0, 69, 0, 12, 0, 13, 14, 15, 16, 17, 18, 19, 0,
        0, 0, 0, 0, 20, 21, 22, 23, 24, 25, 26, 0, 0, 27, 0, 0, 0, 0, 0, 28, 29, 0, 31, 32, 33, 34,
        35, 36, 37, 38, 39, 40, 0, 41, 42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 48, 49,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 50, 51, 0, 0, 0, 0, 0, 0, 52, 0, 0, 53, 54, 0, 55,
        56, 0, 57, 0, 0, 58, 59, 60, 61, 62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 5, 6, 7, 0, 9, 0, 67, 68, 10, 11, 0, 69, 0, 12, 0, 13, 14, 15, 250,
        251, 18, 19, 0, 0, 0, 0, 0, 20, 252, 253, 23, 24, 25, 26, 0, 0, 210, 0, 0, 0, 0, 0, 0, 29,
        0, 0, 32, 33, 34, 35, 36, 37, 38, 39, 40, 211, 41, 42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 48, 49, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 50, 51, 0, 0, 0, 0, 0, 0, 212,
        0, 0, 213, 54, 0, 55, 56, 0, 684, 215, 216, 58, 59, 217, 61, 62, 63, 64, 65, 66, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 6, 7, 0, 9, 0, 67, 218, 10, 11, 0,
        69, 0, 12, 0, 13, 14, 15, 250, 251, 18, 19, 0, 0, 0, 0, 0, 20, 252, 253, 23, 24, 25, 26, 0,
        0, 210, 0, 0, 0, 0, 0, 0, 29, 0, 0, 32, 33, 34, 35, 36, 37, 38, 39, 40, 211, 41, 42, 43,
        44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 48, 49, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        50, 459, 0, 0, 0, 0, 0, 0, 212, 0, 0, 213, 54, 0, 55, 56, 0, 684, 215, 216, 58, 59, 217,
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
        50, 51, 0, 0, 0, 0, 0, 0, 212, 0, 0, 213, 54, 0, 55, 56, 0, 684, 215, 0, 58, 59, 217, 61,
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
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 313, 0, 314, 5, 6, 7, 0, 9, 67, 68, 0, 10, 11, 69, 0, 0, 12,
        0, 13, 14, 15, 16, 17, 18, 19, 0, 0, 0, 0, 0, 20, 21, 22, 23, 24, 25, 26, 0, 0, 27, 0, 0,
        0, 0, 0, 0, 29, 0, 0, 32, 33, 34, 35, 36, 37, 38, 39, 40, 0, 41, 42, 43, 44, 45, 46, 47, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 48, 49, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 50, 51, 0, 0, 0, 0,
        0, 0, 212, 0, 0, 213, 54, 0, 55, 56, 0, 0, 0, 0, 58, 59, 60, 61, 62, 63, 64, 65, 66, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 242, 5, 6, 7, 0, 9, 67, 68, 0, 10,
        11, 69, 0, 0, 12, 0, 13, 14, 15, 16, 17, 18, 19, 0, 0, 0, 0, 0, 20, 21, 22, 23, 24, 25, 26,
        0, 0, 210, 0, 0, 0, 0, 0, 0, 29, 0, 0, 32, 33, 34, 35, 36, 37, 38, 39, 40, 0, 41, 42, 43,
        44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 48, 49, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        50, 51, 0, 0, 0, 0, 0, 0, 212, 0, 0, 213, 54, 0, 55, 56, 0, 580, 0, 0, 58, 59, 60, 61, 62,
        63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 6, 7, 0,
        9, 0, 67, 218, 10, 11, 0, 69, 0, 12, 0, 13, 14, 15, 250, 251, 18, 19, 0, 0, 0, 0, 0, 20,
        252, 253, 23, 24, 25, 26, 0, 0, 210, 0, 0, 0, 0, 0, 0, 29, 0, 0, 32, 33, 34, 35, 36, 37,
        38, 39, 40, 0, 41, 42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 48, 49, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 50, 51, 0, 0, 0, 0, 0, 0, 212, 0, 0, 213, 54, 0, 55, 56, 0, 580,
        0, 0, 58, 59, 60, 61, 62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 5, 6, 7, 0, 9, 0, 67, 218, 10, 11, 0, 69, 0, 12, 0, 13, 14, 15, 250, 251,
        18, 19, 0, 0, 0, 0, 0, 20, 252, 253, 23, 24, 25, 26, 0, 0, 210, 0, 0, 0, 0, 0, 0, 29, 0, 0,
        32, 33, 34, 35, 36, 37, 38, 39, 40, 0, 41, 42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 48, 49, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 50, 51, 0, 0, 0, 0, 0, 0, 212, 0, 0, 213,
        54, 0, 55, 56, 0, 964, 0, 0, 58, 59, 60, 61, 62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 6, 7, 0, 9, 0, 67, 218, 10, 11, 0, 69, 0, 12, 0, 13,
        14, 15, 250, 251, 18, 19, 0, 0, 0, 0, 0, 20, 252, 253, 23, 24, 25, 26, 0, 0, 210, 0, 0, 0,
        0, 0, 0, 29, 0, 0, 32, 33, 34, 35, 36, 37, 38, 39, 40, 0, 41, 42, 43, 44, 45, 46, 47, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 48, 49, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 50, 51, 0, 0, 0, 0, 0,
        0, 212, 0, 0, 213, 54, 0, 55, 56, 0, 1035, 0, 0, 58, 59, 60, 61, 62, 63, 64, 65, 66, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 6, 7, 0, 9, 0, 67, 218, 10, 11,
        0, 69, 0, 12, 0, 13, 14, 15, 250, 251, 18, 19, 0, 0, 0, 0, 0, 20, 252, 253, 23, 24, 25, 26,
        0, 0, 210, 0, 0, 0, 0, 0, 0, 29, 0, 0, 32, 33, 34, 35, 36, 37, 38, 39, 40, 0, 41, 42, 43,
        44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 48, 49, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        50, 51, 0, 0, 0, 0, 0, 0, 212, 0, 0, 213, 54, 0, 55, 56, 0, 1205, 0, 0, 58, 59, 60, 61, 62,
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
        0, 12, 0, 13, 14, 15, 16, 17, 18, 19, 0, 0, 0, 0, 0, 20, 21, 22, 23, 24, 25, 26, 0, 0, 766,
        0, 0, 0, 0, 0, 0, 29, 0, 0, 32, 33, 34, 35, 36, 37, 38, 39, 40, 0, 41, 42, 43, 44, 45, 46,
        47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 48, 49, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 50, 51, 0, 0,
        0, 0, 0, 0, 212, 0, 0, 213, 54, 0, 55, 56, 0, 0, 0, 0, 58, 59, 60, 61, 62, 63, 64, 65, 66,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 6, 7, 0, 9, 0, 67, 218,
        10, 11, 0, 69, 0, 12, 0, 13, 14, 15, 250, 251, 18, 19, 0, 0, 0, 0, 0, 20, 252, 253, 23, 24,
        25, 26, 0, 0, 903, 0, 0, 0, 0, 0, 0, 29, 0, 0, 32, 33, 34, 35, 36, 37, 38, 39, 40, 0, 41,
        42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 48, 49, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 50, 51, 0, 0, 0, 0, 0, 0, 212, 0, 0, 213, 54, 0, 55, 56, 0, 0, 0, 0, 58, 59, 60, 61,
        62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 6, 7,
        0, 9, 0, 67, 218, 10, 11, 0, 69, 0, 12, 0, 13, 14, 15, 250, 251, 18, 19, 0, 0, 0, 0, 0, 20,
        252, 253, 23, 24, 25, 26, 0, 0, 210, 0, 0, 0, 0, 0, 0, 283, 0, 0, 32, 33, 34, 35, 36, 37,
        38, 39, 40, 0, 41, 42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 284, 0, 0, 344, 54, 0, 55, 56, 0, 345, 0,
        0, 58, 59, 60, 61, 62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 5, 6, 7, 0, 9, 0, 0, 0, 10, 11, 0,
        0, 0, 12, 0, 13, 14, 15, 250, 251, 18, 19, 0, 0, 0, 0, 286, 20, 252, 253, 23, 24, 25, 26,
        0, 0, 210, 0, 0, 0, 0, 0, 0, 283, 0, 0, 32, 33, 34, 35, 36, 37, 38, 39, 40, 0, 41, 42, 43,
        44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 393, 0, 0, 53, 54, 0, 55, 56, 0, 57, 0, 0, 58, 59, 60, 61, 62, 63, 64,
        65, 66, 0, 0, 0, 0, 0, 0, 5, 6, 7, 0, 9, 0, 0, 0, 10, 11, 0, 0, 0, 12, 0, 13, 14, 15, 250,
        251, 18, 19, 0, 0, 0, 0, 286, 20, 252, 253, 23, 24, 25, 26, 0, 0, 210, 0, 0, 0, 0, 0, 0,
        283, 0, 0, 32, 33, 34, 401, 36, 37, 38, 402, 40, 0, 41, 42, 43, 44, 45, 46, 47, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 403, 0, 0, 0, 404,
        0, 0, 213, 54, 0, 55, 56, 0, 0, 0, 0, 58, 59, 60, 61, 62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0,
        5, 6, 7, 0, 9, 0, 0, 0, 10, 11, 0, 0, 0, 12, 0, 13, 14, 15, 250, 251, 18, 19, 0, 0, 0, 0,
        286, 20, 252, 253, 23, 24, 25, 26, 0, 0, 210, 0, 0, 0, 0, 0, 0, 283, 0, 0, 32, 33, 34, 35,
        36, 37, 38, 39, 40, 0, 41, 42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 284, 0, 0, 213, 54, 0, 55, 56, 0,
        0, 0, 0, 58, 59, 60, 61, 62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 587, 5, 6, 7, 0, 9, 0, 0, 0,
        10, 11, 0, 0, 0, 12, 0, 13, 14, 15, 250, 251, 18, 19, 0, 0, 0, 286, 0, 20, 252, 253, 23,
        24, 25, 26, 0, 0, 210, 0, 0, 0, 0, 0, 0, 283, 0, 0, 32, 33, 34, 401, 36, 37, 38, 402, 40,
        0, 41, 42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 404, 0, 0, 213, 54, 0, 55, 56, 0, 0, 0, 0, 58, 59, 60,
        61, 62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 5, 6, 7, 0, 9, 0, 0, 0, 10, 11, 0, 0, 0, 12, 0,
        13, 14, 15, 250, 251, 18, 19, 0, 0, 0, 0, 286, 20, 252, 253, 23, 24, 25, 26, 0, 0, 210, 0,
        0, 0, 0, 0, 0, 283, 0, 0, 32, 33, 34, 35, 36, 37, 38, 39, 40, 0, 41, 42, 43, 44, 45, 46,
        47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 284, 0, 0, 344, 54, 0, 55, 56, 0, 0, 0, 0, 58, 59, 60, 61, 62, 63, 64, 65, 66, 0,
        0, 0, 0, 0, 0, 5, 6, 7, 0, 9, 0, 0, 0, 10, 11, 0, 0, 0, 12, 0, 13, 14, 15, 250, 251, 18,
        19, 0, 0, 0, 0, 286, 20, 252, 253, 23, 24, 25, 26, 0, 0, 210, 0, 0, 0, 0, 0, 0, 283, 0, 0,
        32, 33, 34, 35, 36, 37, 38, 39, 40, 0, 41, 42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1164, 0, 0, 213,
        54, 0, 55, 56, 0, 0, 0, 0, 58, 59, 60, 61, 62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 5, 6, 7,
        0, 9, 0, 0, 0, 10, 11, 0, 0, 0, 12, 0, 13, 14, 15, 250, 251, 18, 19, 0, 0, 0, 0, 286, 20,
        252, 253, 23, 24, 25, 26, 0, 0, 210, 0, 0, 0, 0, 0, 0, 283, 0, 0, 32, 33, 34, 35, 36, 37,
        38, 39, 40, 0, 41, 42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1179, 0, 0, 213, 54, 0, 55, 56, 0, 0, 0, 0,
        58, 59, 60, 61, 62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 130, 131, 132, 133, 134, 135, 136,
        137, 138, 139, 140, 141, 142, 143, 144, 145, 146, 147, 148, 149, 150, 151, 152, 153, 0, 0,
        286, 154, 155, 156, 412, 413, 414, 415, 161, 162, 163, 0, 0, 0, 0, 0, 164, 165, 166, 167,
        416, 417, 418, 419, 172, 37, 38, 420, 40, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 174, 175, 176, 177, 178, 179, 180, 181, 182, 0, 0, 183, 184, 0, 0, 0, 0, 185, 186, 187,
        188, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 189, 190, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 191, 192, 193, 194, 195, 196, 421, 0, 0, 0, 0, 197, 198, 199, 200,
        201, 202, 203, 130, 131, 132, 133, 134, 135, 136, 137, 138, 139, 140, 141, 142, 143, 144,
        145, 146, 147, 148, 149, 150, 151, 152, 153, 0, 0, 0, 154, 155, 156, 157, 158, 159, 160,
        161, 162, 163, 0, 0, 0, 0, 0, 164, 165, 166, 167, 168, 169, 170, 171, 172, 296, 297, 173,
        298, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 174, 175, 176, 177, 178, 179, 180,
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
        187, 188, 23, 24, 25, 26, 0, 0, 0, 0, 0, 0, 0, 189, 190, 0, 0, 0, 32, 33, 34, 798, 0, 0, 0,
        799, 0, 800, 41, 42, 43, 44, 45, 0, 0, 0, 191, 192, 193, 194, 195, 196, 0, 0, 0, 0, 539,
        197, 198, 199, 200, 201, 202, 203, 0, 0, 0, 0, 0, 801, 802, 0, 0, 0, 0, 0, 0, 803, 0, 0,
        804, 0, 0, 805, 806, 0, 807, 543, 0, 58, 59, 808, 61, 62, 63, 64, 65, 66, 0, 23, 24, 25,
        26, 0, 0, 0, 0, 0, 954, 0, 0, 0, 0, 0, 809, 32, 33, 34, 798, 0, 0, 0, 799, 0, 0, 41, 42,
        43, 44, 45, 286, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 349, 350, 351, 352, 353, 354, 355, 356, 357,
        358, 359, 360, 361, 0, 0, 801, 802, 362, 363, 0, 0, 0, 0, 803, 0, 0, 804, 0, 0, 805, 806,
        0, 0, 0, 0, 58, 59, 60, 61, 62, 63, 64, 65, 66, 1163, 0, 0, 0, 0, 0, 0, 0, 0, 365, 366,
        367, 368, 0, 369, 0, 809, 0, 0, 0, 370, 371, 372, 373, 374, 0, 0, 0, 375, 0, 0, 0, 286,
        349, 350, 351, 352, 353, 354, 355, 356, 357, 358, 359, 360, 361, 0, 0, 0, 0, 362, 363, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 365, 366, 367, 368, 0, 369, 637, 638, 0, 0, 639, 370, 371, 372, 373, 374, 0, 0, 0,
        375, 0, 0, 0, 0, 0, 0, 0, 0, 0, 174, 175, 176, 177, 178, 179, 180, 181, 182, 0, 0, 183,
        184, 0, 0, 0, 0, 185, 186, 187, 188, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 189, 190, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 672, 638, 0, 0, 673, 191, 192, 193, 194, 195, 196, 238,
        0, 0, 0, 0, 197, 198, 199, 200, 201, 202, 203, 174, 175, 176, 177, 178, 179, 180, 181, 182,
        0, 0, 183, 184, 0, 0, 0, 0, 185, 186, 187, 188, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 189, 190,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 688, 627, 0, 0, 689, 191, 192, 193, 194,
        195, 196, 238, 0, 0, 0, 0, 197, 198, 199, 200, 201, 202, 203, 174, 175, 176, 177, 178, 179,
        180, 181, 182, 0, 0, 183, 184, 0, 0, 0, 0, 185, 186, 187, 188, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 189, 190, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 691, 638, 0, 0, 692, 191,
        192, 193, 194, 195, 196, 238, 0, 0, 0, 0, 197, 198, 199, 200, 201, 202, 203, 174, 175, 176,
        177, 178, 179, 180, 181, 182, 0, 0, 183, 184, 0, 0, 0, 0, 185, 186, 187, 188, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 189, 190, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 720, 627, 0,
        0, 721, 191, 192, 193, 194, 195, 196, 238, 0, 0, 0, 0, 197, 198, 199, 200, 201, 202, 203,
        174, 175, 176, 177, 178, 179, 180, 181, 182, 0, 0, 183, 184, 0, 0, 0, 0, 185, 186, 187,
        188, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 189, 190, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 723, 638, 0, 0, 724, 191, 192, 193, 194, 195, 196, 238, 0, 0, 0, 0, 197, 198, 199,
        200, 201, 202, 203, 174, 175, 176, 177, 178, 179, 180, 181, 182, 0, 0, 183, 184, 0, 0, 0,
        0, 185, 186, 187, 188, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 189, 190, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 873, 627, 0, 0, 874, 191, 192, 193, 194, 195, 196, 238, 0, 0, 0, 0,
        197, 198, 199, 200, 201, 202, 203, 174, 175, 176, 177, 178, 179, 180, 181, 182, 0, 0, 183,
        184, 0, 0, 0, 0, 185, 186, 187, 188, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 189, 190, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 876, 638, 0, 0, 877, 191, 192, 193, 194, 195, 196, 238,
        0, 0, 0, 0, 197, 198, 199, 200, 201, 202, 203, 174, 175, 176, 177, 178, 179, 180, 181, 182,
        0, 0, 183, 184, 0, 0, 0, 0, 185, 186, 187, 188, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 189, 190,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 882, 627, 0, 0, 883, 191, 192, 193, 194,
        195, 196, 238, 0, 0, 0, 0, 197, 198, 199, 200, 201, 202, 203, 174, 175, 176, 177, 178, 179,
        180, 181, 182, 0, 0, 183, 184, 0, 0, 0, 0, 185, 186, 187, 188, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 189, 190, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 970, 627, 0, 0, 971, 191,
        192, 193, 194, 195, 196, 238, 0, 0, 0, 0, 197, 198, 199, 200, 201, 202, 203, 174, 175, 176,
        177, 178, 179, 180, 181, 182, 0, 0, 183, 184, 0, 0, 0, 0, 185, 186, 187, 188, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 189, 190, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 973, 638, 0,
        0, 974, 191, 192, 193, 194, 195, 196, 238, 0, 0, 0, 0, 197, 198, 199, 200, 201, 202, 203,
        174, 175, 176, 177, 178, 179, 180, 181, 182, 0, 0, 183, 184, 0, 0, 0, 0, 185, 186, 187,
        188, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 189, 190, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 1259, 627, 0, 0, 1260, 191, 192, 193, 194, 195, 196, 238, 0, 0, 0, 0, 197, 198, 199,
        200, 201, 202, 203, 174, 175, 176, 177, 178, 179, 180, 181, 182, 0, 0, 183, 184, 0, 0, 0,
        0, 185, 186, 187, 188, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 189, 190, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 1262, 638, 0, 0, 1263, 191, 192, 193, 194, 195, 196, 238, 0, 0, 0,
        0, 197, 198, 199, 200, 201, 202, 203, 174, 175, 176, 177, 178, 179, 180, 181, 182, 0, 0,
        183, 184, 0, 0, 0, 0, 185, 186, 187, 188, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 189, 190, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1269, 627, 0, 0, 1270, 191, 192, 193, 194, 195,
        196, 238, 0, 0, 0, 0, 197, 198, 199, 200, 201, 202, 203, 174, 175, 176, 177, 178, 179, 180,
        181, 182, 0, 0, 183, 184, 0, 0, 0, 0, 185, 186, 187, 188, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        189, 190, 349, 350, 351, 352, 353, 354, 355, 356, 357, 358, 359, 360, 361, 0, 0, 0, 0, 362,
        363, 0, 0, 191, 192, 193, 194, 195, 196, 238, 0, 0, 0, 0, 197, 198, 199, 200, 201, 202,
        203, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 365, 366, 367, 368, 0, 369, 0, 0, 0, 0, 242,
        370, 371, 372, 373, 374, 0, 0, 0, 375, 349, 350, 351, 352, 353, 354, 355, 356, 357, 358,
        359, 360, 361, 0, 0, 0, 0, 362, 363, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 365, 366, 367, 368, 0, 369, 0, 0, 0, 0, 0,
        370, 371, 372, 373, 374, 0, 0, 0, 375,
    ];

    #[allow(non_upper_case_globals)]
    const yycheck_: &'static [i32] = &[
        2, 235, 92, 380, 238, 382, 559, 57, 106, 2, 404, 4, 16, 17, 71, 105, 60, 8, 868, 59, 386,
        347, 232, 86, 8, 53, 54, 16, 17, 381, 238, 28, 753, 97, 94, 95, 86, 28, 98, 332, 564, 98,
        566, 600, 28, 4, 614, 756, 924, 99, 100, 101, 429, 55, 56, 451, 98, 614, 432, 433, 53, 54,
        102, 329, 57, 71, 277, 22, 59, 446, 281, 448, 53, 347, 57, 77, 78, 861, 16, 17, 760, 13, 2,
        325, 4, 22, 68, 329, 16, 17, 383, 504, 78, 86, 95, 447, 922, 98, 494, 103, 956, 325, 16,
        17, 481, 329, 99, 100, 101, 102, 805, 102, 443, 69, 103, 26, 635, 55, 56, 982, 451, 66,
        303, 304, 37, 38, 81, 55, 27, 25, 507, 266, 1183, 801, 802, 66, 999, 227, 15, 66, 109,
        1188, 541, 26, 81, 66, 1193, 381, 25, 78, 380, 0, 382, 13, 506, 125, 100, 125, 432, 433,
        103, 982, 131, 13, 600, 103, 13, 25, 258, 13, 140, 690, 140, 217, 587, 103, 121, 122, 614,
        140, 1001, 241, 25, 243, 126, 213, 753, 25, 119, 103, 121, 122, 119, 760, 139, 56, 140,
        140, 119, 429, 25, 291, 125, 722, 136, 34, 138, 99, 140, 344, 28, 268, 25, 447, 1265, 126,
        446, 140, 448, 13, 213, 249, 285, 52, 226, 136, 268, 140, 29, 125, 232, 235, 1088, 237,
        238, 285, 238, 129, 266, 138, 136, 140, 508, 126, 99, 247, 235, 25, 237, 238, 480, 481,
        254, 255, 247, 465, 249, 13, 318, 319, 320, 321, 268, 323, 324, 125, 508, 125, 13, 255,
        664, 25, 506, 266, 129, 505, 13, 507, 138, 656, 140, 1157, 125, 13, 508, 266, 805, 125,
        138, 666, 140, 138, 285, 140, 138, 345, 140, 235, 253, 237, 125, 256, 288, 655, 1153, 701,
        396, 235, 13, 237, 238, 956, 125, 665, 1009, 1010, 344, 318, 319, 320, 321, 235, 123, 237,
        317, 254, 255, 247, 388, 322, 286, 1194, 1158, 390, 99, 328, 1004, 1005, 519, 332, 521,
        740, 741, 403, 138, 126, 140, 125, 390, 1070, 211, 344, 345, 214, 215, 216, 875, 1207, 317,
        387, 342, 389, 345, 344, 129, 347, 885, 1188, 699, 805, 701, 125, 1193, 1194, 667, 99, 987,
        381, 791, 381, 136, 934, 138, 56, 140, 1065, 822, 388, 68, 956, 383, 382, 381, 138, 387,
        140, 389, 317, 1009, 1010, 100, 138, 322, 140, 1253, 129, 930, 931, 138, 803, 140, 935, 99,
        937, 342, 939, 96, 97, 795, 347, 797, 655, 99, 1207, 654, 125, 656, 382, 25, 66, 67, 665,
        139, 138, 664, 140, 666, 99, 429, 99, 847, 504, 129, 447, 796, 447, 77, 773, 128, 856, 432,
        433, 129, 972, 504, 1176, 1277, 448, 447, 725, 9, 463, 981, 465, 1032, 984, 15, 129, 25,
        129, 844, 845, 1181, 600, 429, 1032, 473, 687, 852, 853, 241, 342, 473, 725, 121, 122, 347,
        614, 1007, 473, 481, 699, 99, 448, 487, 1279, 97, 138, 1065, 140, 99, 725, 506, 66, 506,
        443, 717, 100, 598, 139, 271, 504, 143, 144, 145, 572, 507, 506, 125, 793, 851, 139, 129,
        922, 587, 924, 481, 128, 125, 753, 129, 1176, 125, 1086, 99, 136, 760, 587, 1183, 136,
        1185, 1094, 129, 979, 139, 547, 103, 99, 66, 136, 731, 1272, 507, 491, 129, 736, 68, 559,
        121, 122, 82, 83, 796, 999, 129, 795, 68, 797, 125, 571, 844, 845, 129, 1009, 1010, 125,
        139, 129, 852, 853, 569, 442, 443, 140, 573, 97, 129, 127, 881, 25, 451, 600, 649, 657,
        587, 97, 1032, 68, 99, 58, 140, 119, 68, 121, 122, 614, 124, 600, 668, 1176, 132, 133,
        1006, 1132, 1133, 1134, 1183, 645, 77, 647, 1265, 614, 1267, 112, 125, 96, 97, 1272, 129,
        1274, 491, 97, 99, 494, 636, 1159, 1160, 1161, 1162, 25, 642, 68, 99, 760, 704, 1019, 763,
        1292, 125, 108, 109, 655, 645, 655, 647, 718, 1052, 128, 125, 68, 26, 665, 129, 665, 136,
        656, 655, 103, 718, 962, 97, 1037, 131, 675, 667, 666, 665, 632, 68, 27, 56, 29, 99, 1236,
        681, 687, 68, 642, 97, 125, 681, 901, 453, 129, 455, 632, 557, 681, 1265, 460, 461, 656,
        68, 464, 140, 642, 467, 97, 125, 711, 129, 666, 129, 137, 1080, 97, 140, 103, 99, 580, 675,
        1052, 66, 484, 125, 718, 34, 99, 791, 136, 96, 97, 956, 140, 1258, 2, 100, 4, 675, 125, 68,
        791, 1261, 129, 52, 1019, 125, 756, 1041, 16, 17, 136, 68, 125, 140, 710, 711, 129, 1157,
        1158, 126, 699, 128, 136, 808, 25, 136, 99, 96, 97, 136, 773, 774, 1139, 68, 119, 1142,
        121, 122, 781, 124, 97, 784, 103, 26, 68, 53, 54, 68, 550, 57, 889, 796, 125, 796, 788, 77,
        129, 791, 792, 128, 68, 96, 97, 129, 54, 797, 796, 801, 802, 137, 793, 805, 127, 97, 64,
        65, 97, 68, 86, 880, 682, 879, 684, 56, 586, 68, 94, 95, 822, 136, 98, 99, 100, 101, 574,
        103, 125, 699, 956, 701, 1065, 797, 103, 77, 773, 96, 97, 888, 1226, 878, 77, 52, 129, 96,
        97, 56, 859, 129, 861, 987, 1154, 844, 845, 15, 125, 17, 68, 788, 129, 852, 853, 792, 1225,
        77, 1002, 136, 99, 128, 880, 140, 129, 1009, 1010, 126, 878, 128, 106, 881, 66, 751, 94,
        95, 138, 136, 96, 97, 888, 125, 901, 56, 747, 68, 125, 643, 1032, 25, 129, 133, 648, 756,
        650, 773, 851, 999, 141, 142, 143, 144, 145, 103, 949, 950, 125, 1009, 1010, 787, 128, 131,
        957, 96, 97, 934, 125, 58, 283, 996, 68, 141, 142, 143, 144, 145, 945, 121, 122, 213, 124,
        1065, 127, 1067, 940, 1176, 77, 125, 1072, 949, 950, 129, 1183, 26, 129, 128, 127, 957, 96,
        97, 1027, 235, 962, 237, 238, 66, 52, 241, 129, 243, 56, 987, 125, 247, 103, 249, 744, 108,
        1042, 979, 125, 112, 982, 851, 1225, 125, 1002, 1224, 996, 1226, 128, 1026, 266, 1009,
        1010, 68, 129, 1234, 136, 999, 1000, 1001, 125, 871, 1004, 1005, 37, 38, 125, 1009, 1010,
        285, 59, 60, 61, 62, 1032, 125, 119, 1027, 121, 122, 1079, 96, 97, 66, 1026, 52, 68, 125,
        1019, 66, 1032, 956, 1265, 1092, 52, 783, 68, 785, 10, 1041, 125, 317, 318, 319, 320, 321,
        322, 323, 324, 88, 89, 126, 328, 128, 96, 97, 332, 1183, 1111, 1185, 68, 136, 14, 15, 96,
        97, 342, 1166, 344, 345, 66, 347, 1083, 40, 41, 1086, 119, 1079, 121, 122, 68, 8, 119,
        1094, 121, 122, 128, 125, 96, 97, 1092, 125, 1218, 44, 964, 44, 128, 287, 288, 129, 68,
        956, 125, 13, 17, 381, 25, 383, 96, 97, 1147, 387, 388, 389, 68, 139, 1175, 887, 1155, 139,
        128, 869, 125, 119, 872, 121, 122, 403, 96, 97, 900, 125, 902, 1170, 1203, 1204, 129, 77,
        886, 1265, 128, 1267, 96, 97, 44, 1147, 44, 68, 1274, 127, 920, 130, 1154, 1155, 94, 95,
        432, 433, 52, 125, 128, 130, 125, 1181, 1201, 1035, 1292, 125, 1170, 68, 150, 447, 137,
        1175, 128, 96, 97, 15, 1215, 125, 125, 125, 1052, 52, 125, 52, 1188, 54, 55, 56, 57, 1193,
        1194, 1203, 1204, 125, 1207, 96, 97, 1201, 125, 141, 142, 143, 144, 145, 52, 128, 100,
        1246, 127, 487, 1225, 1215, 1225, 52, 1227, 54, 55, 56, 57, 58, 2, 125, 4, 1236, 1226,
        1225, 504, 128, 506, 127, 54, 55, 1245, 57, 16, 17, 1008, 100, 77, 103, 64, 65, 1246, 138,
        125, 52, 125, 54, 55, 1176, 57, 9, 91, 130, 1181, 125, 1183, 125, 1185, 125, 1226, 56, 101,
        125, 623, 125, 1279, 125, 107, 108, 109, 53, 54, 1277, 1146, 634, 635, 130, 1028, 125, 125,
        1031, 125, 1033, 125, 56, 68, 120, 125, 127, 1040, 569, 131, 1043, 101, 573, 125, 136,
        1096, 1097, 125, 136, 125, 52, 143, 54, 55, 56, 57, 587, 125, 125, 94, 95, 136, 483, 98,
        247, 487, 1176, 99, 103, 888, 101, 1181, 90, 1183, 675, 1185, 774, 1245, 690, 1104, 1205,
        740, 922, 1090, 956, 1265, 1253, 1267, 784, 890, 1115, 579, 1272, 52, 1274, 54, 55, 56, 57,
        58, 782, 1000, 1002, 1279, 1129, 1130, 1131, 998, 1083, 1002, 722, 1227, 1292, 109, 645,
        521, 647, 52, 77, 54, 55, 56, 57, 102, 655, 40, 41, 42, 43, 44, 756, 1181, 91, 1176, 665,
        753, 667, 668, 1112, -1, -1, -1, 101, -1, -1, -1, 1149, -1, 107, 108, 109, 77, -1, -1, 766,
        1265, -1, 1267, -1, -1, -1, -1, 1272, -1, 1274, -1, 101, -1, 94, 95, -1, -1, 131, 704, -1,
        -1, -1, -1, 213, -1, 1231, 1232, 1292, -1, 143, -1, 1237, 718, 1239, 1240, -1, -1, -1, 805,
        806, -1, -1, -1, -1, -1, 235, -1, 237, 238, 130, 131, 241, -1, 243, 135, 1213, -1, 247, -1,
        249, 141, 142, 143, 144, 145, -1, 33, 34, 35, 36, -1, -1, -1, -1, -1, -1, 266, -1, 1284,
        1285, 1286, 1287, 49, 50, 51, -1, -1, -1, -1, -1, 1296, -1, 59, 60, 61, 62, 63, -1, -1, -1,
        -1, 600, 788, -1, -1, 791, 792, 793, 875, -1, 796, 2, -1, 4, -1, 614, -1, -1, 885, 52, -1,
        54, 55, 56, 57, 16, 17, 317, 318, 319, 320, 321, 322, 323, 324, -1, 903, -1, 328, -1, 907,
        -1, 332, 110, 111, 112, 113, 114, 115, 116, 117, 118, 342, -1, 344, -1, -1, 347, 844, 845,
        -1, -1, 53, 54, -1, -1, 852, 853, 101, 600, -1, -1, -1, -1, 107, -1, -1, 68, -1, -1, -1,
        -1, -1, 614, 151, -1, -1, -1, -1, 956, -1, 381, 878, 383, 880, 881, -1, 387, 388, 389, -1,
        -1, -1, 94, 95, 972, -1, 98, 432, 433, -1, -1, 103, 403, 981, -1, 52, 984, 54, 55, 56, 57,
        58, -1, -1, 449, 450, -1, 52, -1, 54, 55, 56, 57, 58, -1, -1, 600, -1, -1, 1007, 77, 432,
        433, -1, -1, -1, -1, -1, -1, -1, 614, -1, 77, 940, 91, -1, 447, 482, -1, -1, -1, -1, 949,
        950, 101, -1, -1, -1, -1, -1, 957, 108, 109, -1, -1, 962, 101, -1, -1, -1, -1, -1, 107,
        108, 109, -1, -1, -1, -1, -1, -1, -1, -1, -1, 131, -1, 487, -1, -1, -1, -1, 801, 802, -1,
        -1, 805, 131, -1, -1, 996, -1, -1, -1, -1, -1, 506, -1, -1, 143, -1, 1088, 213, 822, -1,
        -1, -1, -1, -1, -1, -1, -1, 52, 1019, 54, 55, 56, 57, 58, -1, 1026, 1027, -1, -1, 235,
        1112, 237, 238, -1, -1, 241, -1, 243, -1, -1, 1041, 247, 77, 249, -1, -1, -1, -1, -1, -1,
        1132, 1133, 1134, -1, -1, 801, 802, -1, -1, 805, 266, -1, -1, -1, 569, -1, 101, -1, 573,
        -1, -1, -1, 107, 108, 109, -1, 822, -1, 1079, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, 1092, -1, -1, -1, -1, 131, -1, -1, -1, -1, -1, -1, -1, -1, 140, -1, -1, 143, -1, -1,
        317, 318, 319, 320, 321, 322, 323, 324, -1, -1, -1, 328, 801, 802, -1, 332, 805, 1210, -1,
        -1, -1, -1, -1, -1, -1, 342, -1, 344, -1, 645, 347, 647, -1, 822, -1, 1147, -1, -1, -1,
        655, -1, -1, 1154, 1155, -1, -1, -1, -1, -1, 665, -1, 667, 668, -1, 979, -1, -1, 982, 1170,
        -1, -1, -1, -1, 1175, 381, -1, 383, -1, 1261, -1, 387, 388, 389, 600, 999, 1000, 1001, -1,
        -1, 1004, 1005, -1, -1, -1, 1009, 1010, 403, 614, 704, 1201, -1, 1203, 1204, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, 1215, -1, -1, 52, 1032, 54, 55, 56, 57, 58, 1225, -1, 432, 433,
        -1, -1, -1, -1, -1, 979, -1, -1, 982, -1, -1, -1, -1, 447, 77, -1, -1, 1246, -1, -1, -1,
        -1, -1, -1, -1, 999, 1000, 1001, -1, -1, 1004, 1005, -1, -1, -1, 1009, 1010, -1, 101, -1,
        -1, -1, -1, -1, -1, 108, 109, -1, -1, -1, -1, -1, -1, 487, -1, 788, -1, -1, 1032, 792, 793,
        -1, -1, 796, -1, -1, -1, -1, 131, -1, -1, -1, 506, 979, -1, -1, 982, 844, 845, -1, -1, -1,
        -1, -1, -1, 852, 853, -1, -1, -1, -1, -1, -1, 999, 1000, 1001, -1, -1, 1004, 1005, -1, -1,
        -1, 1009, 1010, -1, -1, -1, -1, -1, -1, 844, 845, -1, -1, -1, -1, -1, -1, 852, 853, -1, -1,
        -1, -1, -1, 1032, -1, 895, 896, -1, 898, 899, -1, -1, 569, -1, -1, -1, 573, -1, -1, -1, -1,
        -1, 878, 1188, 880, 881, -1, -1, 1193, 1194, -1, -1, -1, -1, 801, 802, -1, -1, 805, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 822, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 940,
        -1, -1, -1, 645, -1, 647, 1188, -1, 949, 950, -1, 1193, 1194, 655, -1, -1, 957, -1, -1, -1,
        -1, 962, -1, 665, -1, 667, 668, 1277, -1, 600, -1, -1, -1, -1, -1, -1, 2, -1, 4, -1, -1,
        -1, -1, 614, 1019, -1, -1, -1, -1, -1, 16, 17, -1, -1, 25, 996, -1, -1, -1, -1, -1, -1,
        704, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 1188, 1050, -1, -1, 1019, 1193, 1194, -1,
        -1, -1, -1, 1026, 1027, 53, 54, -1, 600, 57, -1, -1, -1, 1277, -1, -1, -1, -1, 1041, -1,
        -1, -1, 614, -1, 77, 78, 79, 80, 81, 82, 83, 84, 85, 86, 87, 88, 89, -1, 86, -1, -1, 94,
        95, -1, -1, 979, -1, 100, 982, -1, -1, 99, 100, 101, -1, 103, -1, -1, -1, -1, -1, -1, -1,
        -1, 788, 999, 1000, 1001, 792, 793, 1004, 1005, 796, -1, -1, 1009, 1010, 130, 131, 132,
        133, 1277, 135, -1, -1, -1, -1, -1, 141, 142, 143, 144, 145, -1, -1, -1, 149, -1, 1032, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, 77, 78, 79, 80, 81, 82, 83, 84, -1, 86, 87, -1, 844, 845,
        -1, -1, 1147, 94, 95, -1, 852, 853, -1, 1154, 1155, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, 1170, 801, 802, -1, -1, 805, -1, 878, -1, 880, 881, -1, -1, -1, 130, 131,
        132, 133, 213, 135, -1, -1, 822, -1, -1, 141, 142, 143, 144, 145, -1, 1201, -1, 1203, 1204,
        -1, -1, -1, -1, -1, 235, -1, 237, 238, 2, 1215, 4, -1, -1, -1, -1, -1, 247, -1, 249, 1225,
        -1, -1, 16, 17, -1, -1, 801, 802, -1, -1, 805, -1, -1, 940, -1, 266, -1, -1, -1, -1, 1246,
        -1, 949, 950, -1, -1, -1, 822, -1, -1, 957, -1, -1, -1, 285, 962, -1, -1, -1, 53, 54, -1,
        -1, 57, -1, -1, 600, -1, -1, -1, -1, 1188, -1, -1, -1, -1, 1193, 1194, -1, -1, 614, -1, -1,
        -1, -1, -1, 317, -1, -1, 996, -1, 322, 86, -1, -1, -1, -1, 328, -1, -1, -1, 332, -1, -1,
        -1, 99, 100, 101, -1, 103, -1, -1, 1019, 344, 345, -1, 347, -1, -1, 1026, 1027, -1, -1, 77,
        78, 79, 80, 81, 82, 83, -1, -1, 86, 87, 1041, -1, -1, -1, -1, 600, 94, 95, -1, 979, -1, -1,
        982, -1, -1, -1, 381, -1, 383, 614, -1, -1, 387, -1, 389, -1, 1277, -1, -1, 999, 1000,
        1001, -1, -1, 1004, 1005, -1, -1, -1, 1009, 1010, -1, 130, 131, 132, 133, -1, 135, -1, -1,
        -1, -1, -1, 141, 142, 143, 144, 145, -1, -1, -1, -1, 1032, -1, -1, -1, -1, 432, 433, -1,
        979, -1, -1, 982, -1, -1, -1, -1, -1, -1, -1, -1, 447, -1, -1, 213, -1, -1, -1, -1, 999,
        1000, 1001, -1, -1, 1004, 1005, -1, -1, -1, 1009, 1010, -1, -1, -1, -1, 1147, 235, -1, 237,
        238, -1, -1, 1154, 1155, 2, -1, 4, -1, 247, -1, 249, 487, 1032, -1, -1, -1, -1, -1, 1170,
        -1, -1, -1, 801, 802, -1, -1, 805, 266, 504, -1, 506, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, 822, -1, -1, 285, -1, -1, 1201, -1, 1203, 1204, -1, -1, 53, 54, -1, -1, 57, -1,
        -1, -1, 1215, -1, -1, -1, -1, -1, -1, -1, -1, -1, 1225, -1, -1, -1, -1, 317, -1, -1, -1,
        -1, 322, -1, -1, -1, -1, 86, 328, -1, -1, -1, 332, 1246, 801, 802, -1, -1, 805, -1, 99,
        100, 101, -1, 344, 345, 1188, 347, -1, -1, 587, 1193, 1194, -1, -1, 822, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 381,
        -1, 383, -1, -1, -1, 387, -1, 389, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, 1188, 645, -1, 647, -1, 1193, 1194, -1, -1, -1, -1, 655, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, 665, -1, 667, -1, 432, 433, -1, 1277, -1, -1, -1, 979, -1, -1, 982, -1, -1,
        -1, -1, 447, -1, -1, -1, -1, -1, -1, 213, -1, -1, -1, -1, 999, 1000, 1001, -1, -1, 1004,
        1005, -1, -1, -1, 1009, 1010, -1, -1, -1, -1, 600, -1, -1, -1, -1, -1, 718, -1, -1, -1, -1,
        -1, 487, 247, 614, 249, -1, 1032, -1, -1, -1, 1277, -1, -1, -1, -1, -1, -1, -1, 504, -1,
        506, 266, -1, -1, -1, -1, 979, -1, -1, 982, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 285,
        -1, -1, -1, -1, -1, 999, 1000, 1001, -1, -1, 1004, 1005, -1, -1, -1, 1009, 1010, -1, -1,
        -1, -1, -1, -1, -1, 788, -1, -1, 791, 792, 793, -1, 317, 796, -1, -1, -1, 322, -1, 1032,
        -1, -1, -1, 328, -1, -1, -1, 332, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 344, 345,
        587, 347, -1, -1, -1, -1, -1, -1, -1, 0, -1, -1, -1, -1, -1, -1, -1, 8, 9, 10, 844, 845,
        13, 14, 15, -1, 17, -1, 852, 853, -1, -1, -1, -1, 25, 26, 27, 383, -1, -1, -1, 387, -1,
        389, -1, -1, 37, 38, -1, 40, 41, 42, 43, 44, 878, -1, -1, 881, 645, -1, 647, 1188, -1, -1,
        -1, -1, 1193, 1194, 655, -1, -1, -1, 2, -1, 4, -1, -1, 68, 665, -1, 667, -1, -1, -1, -1,
        -1, 432, 433, -1, 801, 802, -1, -1, 805, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 96,
        97, -1, -1, -1, 822, -1, 103, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 53, 54, 949, 950, 57,
        -1, 120, -1, 718, -1, 957, 1188, 126, 127, -1, 962, 1193, 1194, 487, -1, -1, -1, 136, 137,
        138, 44, 140, 1277, -1, -1, -1, -1, -1, 86, -1, 504, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, 99, 100, 101, 102, -1, -1, -1, -1, -1, -1, -1, -1, 77, 78, 79, 80, 81, 82, 83, 84, 85,
        86, 87, 88, 89, -1, 1019, -1, -1, 94, 95, -1, 788, 1026, -1, 791, 792, 793, -1, -1, 796,
        -1, -1, -1, -1, -1, -1, -1, 1041, -1, -1, -1, -1, -1, 1277, -1, -1, -1, -1, -1, 125, -1,
        -1, -1, -1, 130, 131, 132, 133, -1, 135, -1, 587, -1, -1, -1, 141, 142, 143, 144, 145, -1,
        -1, -1, 149, -1, 1079, -1, 844, 845, -1, -1, -1, -1, -1, -1, 852, 853, 979, 1092, -1, 982,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 2, 213, 4, -1, -1, 999, 1000, 1001, -1, 878,
        1004, 1005, 881, -1, -1, 1009, 1010, 645, -1, 647, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, 247, -1, 249, 1032, 667, -1, 1147, -1, -1, -1, -1, -1, -1, 1154, 1155,
        -1, 53, 54, -1, 266, -1, -1, -1, -1, -1, -1, -1, -1, -1, 1170, -1, -1, -1, -1, 1175, -1,
        -1, -1, 285, -1, -1, -1, -1, -1, -1, 949, 950, -1, -1, -1, -1, -1, -1, 957, -1, 718, -1,
        -1, 962, -1, 1201, -1, 99, -1, -1, -1, 729, -1, -1, -1, 317, -1, -1, -1, 1215, 322, -1, -1,
        -1, -1, -1, 328, -1, -1, 1225, 332, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 344, 345,
        -1, -1, -1, 2, -1, 4, 1246, -1, -1, -1, -1, -1, -1, -1, -1, -1, 1019, -1, -1, -1, -1, -1,
        -1, 1026, -1, -1, 788, -1, -1, 791, 792, 793, -1, -1, -1, -1, -1, 383, 1041, -1, -1, 387,
        -1, 389, 52, 53, -1, -1, 56, -1, -1, -1, -1, -1, 53, 54, -1, -1, -1, -1, 1188, -1, -1, -1,
        -1, 1193, 1194, 75, 76, 77, 78, 79, 80, 81, 82, 83, 1079, 213, 86, 87, -1, -1, 844, 845,
        92, 93, 94, 95, -1, 1092, 852, 853, -1, -1, -1, -1, -1, -1, -1, 107, 108, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, 247, -1, 249, -1, -1, 878, -1, -1, 881, -1, -1, 130, 131, 132, 133,
        134, 135, 136, -1, 266, -1, -1, 141, 142, 143, 144, 145, 146, 147, -1, 487, -1, -1, 1147,
        -1, -1, -1, -1, 1277, -1, 1154, 1155, -1, -1, -1, -1, -1, 504, -1, -1, -1, -1, -1, -1, -1,
        -1, 1170, -1, -1, -1, -1, 1175, -1, -1, -1, -1, -1, -1, -1, -1, 317, -1, -1, -1, -1, 322,
        949, 950, -1, -1, -1, 328, -1, -1, 957, 332, -1, 1201, -1, 962, -1, -1, -1, -1, -1, -1, -1,
        344, -1, -1, 347, 1215, -1, 213, -1, -1, -1, -1, -1, -1, -1, 1225, -1, -1, -1, -1, 77, 78,
        79, 80, 81, 82, 83, 84, 85, 86, 87, 88, 89, -1, 587, -1, 1246, 94, 95, -1, 383, 247, -1,
        249, 387, -1, 389, -1, -1, -1, 1019, -1, -1, -1, -1, -1, -1, 1026, -1, -1, 266, -1, 44, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, 1041, 130, 131, 132, 133, -1, 135, -1, -1, -1, -1, -1, 141,
        142, 143, 144, 145, 432, 433, -1, 645, -1, 647, 77, 78, 79, 80, 81, 82, 83, 84, 85, 86, 87,
        88, 89, -1, -1, 1079, 317, 94, 95, 667, -1, 322, -1, -1, -1, -1, -1, 328, 1092, -1, -1,
        332, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 344, -1, -1, 347, -1, -1, 487, -1, -1, -1,
        130, 131, 132, 133, -1, 135, -1, -1, -1, -1, -1, 141, 142, 143, 144, 145, -1, 718, -1, 149,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, 383, 1147, -1, -1, 387, -1, 389, -1, 1154, 1155, -1,
        -1, -1, -1, 33, 34, 35, 36, -1, -1, -1, -1, -1, -1, 1170, -1, -1, -1, -1, 1175, 49, 50, 51,
        52, -1, -1, -1, 56, -1, -1, 59, 60, 61, 62, 63, -1, -1, -1, -1, 432, 433, -1, -1, -1, -1,
        1201, -1, -1, 788, -1, -1, 791, 792, -1, -1, -1, -1, -1, -1, 1215, -1, 90, 91, -1, -1, -1,
        -1, -1, -1, 98, -1, -1, 101, -1, -1, 104, 105, -1, 107, -1, -1, 110, 111, 112, 113, 114,
        115, 116, 117, 118, 1246, -1, -1, -1, 487, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 135,
        -1, -1, -1, -1, 140, -1, -1, -1, 645, -1, 647, -1, -1, -1, -1, 151, -1, -1, -1, -1, -1, -1,
        -1, -1, 3, 4, 5, -1, 7, -1, 667, 878, 11, 12, 881, -1, -1, 16, -1, 18, 19, 20, 21, 22, 23,
        24, -1, -1, -1, -1, -1, 30, 31, 32, 33, 34, 35, 36, -1, -1, 39, -1, -1, -1, -1, -1, -1, 46,
        -1, -1, 49, 50, 51, 52, 53, 54, 55, 56, 57, -1, 59, 60, 61, 62, 63, 64, 65, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 949, 950, -1, -1, -1, -1, -1, -1, 957, -1, -1,
        -1, -1, 962, -1, -1, -1, 98, -1, -1, 101, 102, -1, 104, 105, -1, -1, -1, -1, 110, 111, 112,
        113, 114, 115, 116, 117, 118, -1, 16, 17, -1, -1, 645, 125, 647, -1, -1, -1, 788, -1, -1,
        -1, 792, 793, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 667, -1, -1, -1, -1, 151, 48, 49, 50,
        51, -1, -1, 1026, 55, 56, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 67, 68, 1041, 77, 78, 79,
        80, 81, 82, 83, -1, -1, 86, 87, -1, 844, 845, -1, -1, -1, 94, 95, -1, 852, 853, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, 103, -1, -1, -1, 1079, -1, -1, -1, -1, -1, -1, -1, -1, 878,
        -1, -1, 881, 1092, -1, -1, 130, 131, 132, 133, -1, 135, -1, -1, -1, -1, -1, 141, 142, 143,
        144, 145, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, 788, -1, -1, -1, 792, 793, -1, -1, -1, -1, -1, -1, 1147, -1, -1, -1, -1,
        -1, -1, 1154, 1155, -1, -1, -1, 949, 950, -1, -1, -1, -1, -1, -1, 957, -1, -1, 1170, -1,
        962, -1, -1, 1175, -1, -1, -1, -1, -1, -1, -1, 211, -1, -1, 214, 215, 216, -1, 218, 844,
        845, -1, -1, -1, -1, -1, -1, 852, 853, 1201, -1, -1, -1, -1, -1, 235, -1, 237, 238, -1, -1,
        -1, -1, 1215, -1, -1, -1, -1, -1, -1, -1, -1, -1, 878, -1, -1, 881, 1019, -1, -1, -1, -1,
        -1, -1, 1026, -1, -1, -1, -1, -1, -1, -1, -1, -1, 1246, -1, -1, -1, -1, 1041, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 1079, -1, -1, -1, -1, -1, -1, 949, 950, -1, -1,
        -1, -1, -1, -1, 957, -1, -1, -1, -1, 962, -1, -1, -1, -1, 342, -1, -1, -1, -1, 347, -1,
        349, 350, 351, 352, 353, -1, -1, 356, 357, 358, 359, 360, 361, 362, 363, -1, 365, 366, -1,
        -1, 369, 370, 371, 372, 373, 374, 375, 376, 377, -1, -1, -1, 381, -1, -1, -1, 1147, -1, -1,
        -1, -1, -1, -1, 1154, 1155, 1019, -1, -1, -1, -1, -1, -1, 1026, -1, -1, -1, -1, -1, -1,
        1170, -1, -1, -1, -1, -1, -1, -1, 1041, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, 432, 433, -1, -1, -1, -1, -1, 1201, -1, 441, 442, 443, -1, -1, -1, 447, -1, 449,
        450, 451, -1, 1215, -1, -1, -1, -1, -1, 459, -1, -1, -1, -1, -1, -1, -1, -1, -1, 33, 34,
        35, 36, -1, -1, 475, -1, -1, -1, -1, -1, -1, 482, -1, 1246, 49, 50, 51, 52, -1, -1, 491,
        56, -1, 494, 59, 60, 61, 62, 63, -1, -1, -1, -1, -1, -1, 506, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, 1147, 523, -1, -1, 90, 91, -1, 1154, 1155, -1, -1, -1, 98,
        -1, -1, 101, -1, -1, 104, 105, -1, 107, -1, 1170, 110, 111, 112, 113, 114, 115, 116, 117,
        118, -1, -1, 557, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 569, -1, 135, -1, 573, -1,
        -1, 1201, -1, -1, -1, 580, -1, -1, -1, -1, -1, -1, 151, -1, -1, 1215, 0, -1, -1, -1, -1,
        -1, -1, -1, 8, 9, 10, -1, -1, 13, 14, 15, -1, 17, -1, -1, -1, -1, -1, -1, -1, 25, 26, 27,
        28, 29, 1246, -1, -1, -1, -1, -1, -1, 37, 38, -1, 40, 41, 42, 43, 44, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 655, -1, -1, -1, 68, -1, -1, -1,
        -1, -1, 665, -1, -1, 77, 78, 79, 80, 81, 82, 83, 84, 85, 86, 87, 88, 89, -1, 682, -1, 684,
        94, 95, 96, 97, -1, 99, 100, -1, -1, 103, -1, -1, 106, -1, 699, -1, 701, -1, -1, -1, -1,
        -1, -1, 708, 709, -1, 120, -1, -1, 123, -1, 125, 126, 127, 128, 129, 130, 131, 132, 133,
        44, 135, -1, 137, 138, -1, 140, 141, 142, 143, 144, 145, -1, -1, -1, 149, 150, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, 751, -1, -1, -1, -1, -1, -1, 77, 78, 79, 80, 81, 82, 83, 84, 85,
        86, 87, 88, 89, -1, -1, 773, -1, 94, 95, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 787, -1,
        -1, -1, -1, -1, 793, 794, -1, 796, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        130, 131, 132, 133, -1, 135, -1, -1, -1, -1, -1, 141, 142, 143, 144, 145, -1, -1, -1, 149,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 844, 845, -1, -1, -1, -1, -1, 851, 852,
        853, -1, -1, -1, -1, 0, 1, -1, 3, 4, 5, 6, 7, -1, -1, -1, 11, 12, 871, -1, -1, 16, -1, 18,
        19, 20, 21, 22, 23, 24, -1, -1, -1, -1, -1, 30, 31, 32, 33, 34, 35, 36, 895, 896, 39, 898,
        899, -1, -1, -1, 45, 46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, -1, 59, 60, 61, 62,
        63, 64, 65, -1, -1, -1, -1, -1, -1, -1, -1, -1, 75, 76, -1, -1, -1, -1, -1, 940, 941, 942,
        -1, -1, -1, -1, -1, 90, 91, -1, -1, -1, 953, 954, -1, 98, -1, -1, 101, 102, -1, 104, 105,
        964, 107, -1, -1, 110, 111, 112, 113, 114, 115, 116, 117, 118, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 138, -1, 140, -1, -1, -1, -1, -1, 146, 147,
        -1, -1, -1, 151, -1, -1, 1012, -1, -1, -1, -1, -1, -1, 1019, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, 1035, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, 1050, -1, 1052, -1, 1054, -1, -1, -1, 1, -1, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, -1, -1,
        15, 16, -1, 18, 19, 20, 21, 22, 23, 24, -1, -1, -1, -1, -1, 30, 31, 32, 33, 34, 35, 36, -1,
        -1, 39, -1, -1, -1, -1, -1, 45, 46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, -1, 59, 60,
        61, 62, 63, 64, 65, -1, -1, -1, -1, -1, -1, -1, -1, -1, 75, 76, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, 1146, 90, 91, -1, -1, -1, -1, -1, -1, 98, -1, -1, 101, 102, -1, 104,
        105, 1163, 107, -1, -1, 110, 111, 112, 113, 114, 115, 116, 117, 118, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 138, -1, 140, -1, -1, -1, -1, -1,
        146, 147, 1205, -1, -1, 151, 1, -1, 3, 4, 5, 6, 7, -1, -1, 10, 11, 12, -1, 14, 15, 16,
        1225, 18, 19, 20, 21, 22, 23, 24, -1, -1, -1, -1, -1, 30, 31, 32, 33, 34, 35, 36, -1, -1,
        39, -1, -1, -1, -1, -1, 45, 46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, -1, 59, 60, 61,
        62, 63, 64, 65, -1, -1, -1, -1, -1, -1, -1, -1, -1, 75, 76, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, 90, 91, -1, -1, -1, -1, -1, -1, 98, -1, -1, 101, 102, -1, 104, 105, -1,
        107, -1, -1, 110, 111, 112, 113, 114, 115, 116, 117, 118, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 138, 1, 140, 3, 4, 5, 6, 7, 146, 147, 10, 11,
        12, 151, -1, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, -1, -1, -1, -1, -1, 30, 31, 32, 33,
        34, 35, 36, -1, -1, 39, -1, -1, -1, -1, -1, 45, 46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56,
        57, -1, 59, 60, 61, 62, 63, 64, 65, -1, -1, -1, -1, -1, -1, -1, -1, -1, 75, 76, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 90, 91, -1, -1, -1, -1, -1, -1, 98, -1, -1, 101,
        102, -1, 104, 105, -1, 107, -1, -1, 110, 111, 112, 113, 114, 115, 116, 117, 118, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 138, 1, 140, 3, 4, 5,
        6, 7, 146, 147, 10, 11, 12, 151, -1, 15, 16, -1, 18, 19, 20, 21, 22, 23, 24, 25, -1, -1,
        -1, -1, 30, 31, 32, 33, 34, 35, 36, -1, -1, 39, -1, -1, -1, -1, -1, 45, 46, 47, 48, 49, 50,
        51, 52, 53, 54, 55, 56, 57, -1, 59, 60, 61, 62, 63, 64, 65, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, 75, 76, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 90, 91, -1, -1, -1, -1, -1,
        -1, 98, -1, -1, 101, 102, -1, 104, 105, -1, 107, -1, -1, 110, 111, 112, 113, 114, 115, 116,
        117, 118, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 138,
        1, 140, 3, 4, 5, 6, 7, 146, 147, 10, 11, 12, 151, -1, 15, 16, -1, 18, 19, 20, 21, 22, 23,
        24, -1, -1, -1, -1, -1, 30, 31, 32, 33, 34, 35, 36, -1, -1, 39, -1, -1, -1, -1, -1, 45, 46,
        47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, -1, 59, 60, 61, 62, 63, 64, 65, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, 75, 76, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 90, 91, -1,
        -1, -1, -1, -1, -1, 98, -1, -1, 101, 102, -1, 104, 105, -1, 107, -1, -1, 110, 111, 112,
        113, 114, 115, 116, 117, 118, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, 138, -1, 140, -1, -1, -1, -1, -1, 146, 147, -1, -1, 1, 151, 3, 4, 5, 6, 7,
        -1, 9, 10, 11, 12, -1, -1, -1, 16, -1, 18, 19, 20, 21, 22, 23, 24, -1, -1, -1, -1, -1, 30,
        31, 32, 33, 34, 35, 36, -1, -1, 39, -1, -1, -1, -1, -1, 45, 46, 47, 48, 49, 50, 51, 52, 53,
        54, 55, 56, 57, -1, 59, 60, 61, 62, 63, 64, 65, -1, -1, -1, -1, -1, -1, -1, -1, -1, 75, 76,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 90, 91, -1, -1, -1, -1, -1, -1, 98, -1,
        -1, 101, 102, -1, 104, 105, -1, 107, -1, -1, 110, 111, 112, 113, 114, 115, 116, 117, 118,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 138, 1, 140, 3,
        4, 5, 6, 7, 146, 147, -1, 11, 12, 151, -1, -1, 16, -1, 18, 19, 20, 21, 22, 23, 24, -1, -1,
        -1, -1, -1, 30, 31, 32, 33, 34, 35, 36, -1, -1, 39, -1, -1, -1, -1, -1, 45, 46, 47, 48, 49,
        50, 51, 52, 53, 54, 55, 56, 57, -1, 59, 60, 61, 62, 63, 64, 65, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, 75, 76, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 90, 91, -1, -1, -1, -1,
        -1, -1, 98, -1, -1, 101, 102, 103, 104, 105, -1, 107, -1, -1, 110, 111, 112, 113, 114, 115,
        116, 117, 118, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        138, 1, 140, 3, 4, 5, 6, 7, 146, 147, -1, 11, 12, 151, -1, -1, 16, -1, 18, 19, 20, 21, 22,
        23, 24, -1, -1, -1, -1, -1, 30, 31, 32, 33, 34, 35, 36, -1, -1, 39, -1, -1, -1, -1, -1, 45,
        46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, -1, 59, 60, 61, 62, 63, 64, 65, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, 75, 76, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 90, 91,
        -1, -1, -1, -1, -1, -1, 98, -1, -1, 101, 102, 103, 104, 105, -1, 107, -1, -1, 110, 111,
        112, 113, 114, 115, 116, 117, 118, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, 138, 1, 140, 3, 4, 5, 6, 7, 146, 147, -1, 11, 12, 151, -1, -1, 16, -1,
        18, 19, 20, 21, 22, 23, 24, -1, -1, -1, -1, -1, 30, 31, 32, 33, 34, 35, 36, -1, -1, 39, -1,
        -1, -1, -1, -1, 45, 46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, -1, 59, 60, 61, 62, 63,
        64, 65, -1, -1, -1, -1, -1, -1, -1, -1, -1, 75, 76, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, 90, 91, -1, -1, -1, -1, -1, -1, 98, -1, -1, 101, 102, -1, 104, 105, -1, 107,
        -1, -1, 110, 111, 112, 113, 114, 115, 116, 117, 118, -1, -1, -1, -1, -1, -1, -1, -1, 127,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 138, 1, 140, 3, 4, 5, 6, 7, 146, 147, -1, 11, 12,
        151, -1, -1, 16, -1, 18, 19, 20, 21, 22, 23, 24, -1, -1, -1, -1, -1, 30, 31, 32, 33, 34,
        35, 36, -1, -1, 39, -1, -1, -1, -1, -1, 45, 46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57,
        -1, 59, 60, 61, 62, 63, 64, 65, -1, -1, -1, -1, -1, -1, -1, -1, -1, 75, 76, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, 90, 91, -1, -1, -1, -1, -1, -1, 98, -1, -1, 101, 102,
        -1, 104, 105, -1, 107, -1, -1, 110, 111, 112, 113, 114, 115, 116, 117, 118, -1, -1, -1, -1,
        -1, -1, -1, -1, 127, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 138, 1, 140, 3, 4, 5, 6, 7,
        146, 147, 10, 11, 12, 151, -1, -1, 16, -1, 18, 19, 20, 21, 22, 23, 24, -1, -1, -1, -1, -1,
        30, 31, 32, 33, 34, 35, 36, -1, -1, 39, -1, -1, -1, -1, -1, 45, 46, 47, 48, 49, 50, 51, 52,
        53, 54, 55, 56, 57, -1, 59, 60, 61, 62, 63, 64, 65, -1, -1, -1, -1, -1, -1, -1, -1, -1, 75,
        76, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 90, 91, -1, -1, -1, -1, -1, -1, 98,
        -1, -1, 101, 102, -1, 104, 105, -1, 107, -1, -1, 110, 111, 112, 113, 114, 115, 116, 117,
        118, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 138, 1,
        140, 3, 4, 5, 6, 7, 146, 147, -1, 11, 12, 151, -1, -1, 16, -1, 18, 19, 20, 21, 22, 23, 24,
        -1, -1, -1, -1, -1, 30, 31, 32, 33, 34, 35, 36, -1, -1, 39, -1, -1, -1, -1, -1, 45, 46, 47,
        48, 49, 50, 51, 52, 53, 54, 55, 56, 57, -1, 59, 60, 61, 62, 63, 64, 65, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, 75, 76, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 90, 91, -1, -1,
        -1, -1, -1, -1, 98, -1, -1, 101, 102, -1, 104, 105, -1, 107, -1, -1, 110, 111, 112, 113,
        114, 115, 116, 117, 118, -1, 120, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        0, -1, -1, 138, -1, 140, -1, -1, 8, 9, 10, 146, 147, 13, 14, 15, 151, 17, -1, -1, -1, -1,
        -1, -1, -1, 25, -1, 27, 28, 29, -1, -1, -1, -1, -1, -1, -1, 37, 38, -1, 40, 41, 42, 43, 44,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        68, -1, -1, -1, -1, -1, -1, -1, -1, 77, 78, 79, 80, 81, 82, 83, 84, 85, 86, 87, 88, 89, -1,
        -1, -1, -1, 94, 95, 96, 97, -1, 99, 100, -1, -1, 103, -1, -1, 106, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, 120, -1, -1, 123, -1, 125, -1, 127, 128, 129, 130, 131, 132,
        133, -1, 135, -1, 137, 138, -1, 140, 141, 142, 143, 144, 145, 0, -1, -1, 149, 150, -1, -1,
        -1, 8, 9, 10, -1, -1, 13, 14, 15, -1, 17, -1, -1, -1, -1, -1, -1, -1, 25, -1, 27, 28, 29,
        -1, -1, -1, -1, -1, -1, -1, 37, 38, -1, 40, 41, 42, 43, 44, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 68, -1, -1, -1, -1, -1, -1, -1,
        -1, 77, 78, 79, 80, 81, 82, 83, 84, 85, 86, 87, 88, 89, -1, -1, -1, -1, 94, 95, 96, 97, -1,
        99, 100, -1, -1, 103, -1, -1, 106, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 120,
        -1, -1, 123, -1, 125, -1, 127, 128, 129, 130, 131, 132, 133, -1, 135, -1, 137, 138, -1,
        140, 141, 142, 143, 144, 145, 0, -1, -1, 149, 150, -1, -1, -1, 8, 9, 10, -1, -1, 13, 14,
        15, -1, 17, -1, -1, -1, -1, -1, -1, -1, 25, 26, 27, 28, 29, -1, -1, -1, -1, -1, -1, -1, 37,
        38, -1, 40, 41, 42, 43, 44, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, 68, -1, -1, -1, -1, -1, -1, -1, -1, 77, 78, 79, 80, 81, 82, 83,
        84, 85, 86, 87, 88, 89, -1, -1, -1, -1, 94, 95, 96, 97, -1, -1, 100, -1, -1, 103, -1, -1,
        106, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 120, -1, -1, 123, -1, 125, 126,
        127, 128, -1, 130, 131, 132, 133, -1, 135, -1, 137, 138, -1, 140, 141, 142, 143, 144, 145,
        0, -1, -1, 149, 150, -1, -1, -1, 8, 9, 10, -1, -1, 13, 14, 15, -1, 17, -1, -1, -1, -1, -1,
        -1, -1, 25, 26, 27, 28, 29, -1, -1, -1, -1, -1, -1, -1, 37, 38, -1, 40, 41, 42, 43, 44, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 68,
        -1, -1, -1, -1, -1, -1, -1, -1, 77, 78, 79, 80, 81, 82, 83, 84, 85, 86, 87, 88, 89, -1, -1,
        -1, -1, 94, 95, 96, 97, -1, -1, 100, -1, -1, 103, -1, -1, 106, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, 120, -1, -1, 123, -1, 125, 126, 127, 128, -1, 130, 131, 132, 133,
        -1, 135, -1, 137, 138, -1, 140, 141, 142, 143, 144, 145, 0, -1, -1, 149, 150, -1, -1, -1,
        8, 9, 10, -1, -1, 13, 14, 15, -1, 17, -1, -1, -1, -1, -1, -1, -1, 25, -1, 27, 28, 29, -1,
        -1, -1, -1, -1, -1, -1, 37, 38, -1, 40, 41, 42, 43, 44, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 68, -1, -1, -1, -1, -1, -1, -1, -1,
        77, 78, 79, 80, 81, 82, 83, 84, 85, 86, 87, 88, 89, -1, -1, -1, -1, 94, 95, 96, 97, -1, 99,
        100, -1, -1, 103, -1, -1, 106, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 120, -1,
        -1, 123, -1, 125, -1, 127, 128, 129, 130, 131, 132, 133, -1, 135, -1, 137, 138, -1, 140,
        141, 142, 143, 144, 145, 0, -1, -1, 149, 150, -1, -1, -1, 8, 9, 10, -1, -1, 13, 14, 15, -1,
        17, -1, -1, -1, -1, -1, -1, -1, 25, -1, 27, 28, 29, -1, -1, -1, -1, -1, -1, -1, 37, 38, -1,
        40, 41, 42, 43, 44, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, 68, -1, -1, -1, -1, -1, -1, -1, -1, 77, 78, 79, 80, 81, 82, 83, 84, 85,
        86, 87, 88, 89, -1, -1, -1, -1, 94, 95, 96, 97, -1, -1, 100, -1, -1, 103, -1, -1, 106, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 120, -1, -1, 123, -1, 125, -1, 127, 128,
        -1, 130, 131, 132, 133, -1, 135, -1, 137, 138, -1, 140, 141, 142, 143, 144, 145, 0, -1, -1,
        149, 150, -1, -1, -1, 8, 9, 10, -1, -1, 13, 14, 15, -1, 17, -1, -1, -1, -1, -1, -1, -1, 25,
        26, 27, 28, -1, -1, -1, -1, -1, -1, -1, -1, 37, 38, -1, 40, 41, 42, 43, 44, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 68, -1, -1, -1,
        -1, -1, -1, -1, -1, 77, 78, 79, 80, 81, 82, 83, 84, 85, 86, 87, 88, 89, -1, -1, -1, -1, 94,
        95, 96, 97, -1, -1, 100, -1, -1, 103, -1, -1, 106, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, 120, -1, -1, -1, -1, 125, 126, 127, 128, -1, 130, 131, 132, 133, -1, 135, 136,
        137, 138, -1, 140, 141, 142, 143, 144, 145, 0, -1, -1, 149, -1, -1, -1, -1, 8, 9, 10, -1,
        -1, 13, 14, 15, -1, 17, -1, -1, -1, -1, -1, -1, -1, 25, 26, 27, 28, -1, -1, -1, -1, -1, -1,
        -1, -1, 37, 38, -1, 40, 41, 42, 43, 44, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 68, -1, -1, -1, -1, -1, -1, -1, -1, 77, 78, 79, 80,
        81, 82, 83, 84, 85, 86, 87, 88, 89, -1, -1, -1, -1, 94, 95, 96, 97, -1, -1, 100, -1, -1,
        103, -1, -1, 106, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 120, -1, -1, -1, -1,
        125, 126, 127, 128, -1, 130, 131, 132, 133, -1, 135, 136, 137, 138, -1, 140, 141, 142, 143,
        144, 145, 0, -1, -1, 149, -1, -1, -1, -1, 8, 9, 10, -1, -1, 13, 14, 15, -1, 17, -1, -1, -1,
        -1, -1, -1, -1, 25, -1, 27, 28, -1, -1, -1, -1, -1, -1, -1, -1, 37, 38, -1, 40, 41, 42, 43,
        44, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, 68, -1, -1, -1, -1, -1, -1, -1, -1, 77, 78, 79, 80, 81, 82, 83, 84, 85, 86, 87, 88, 89,
        -1, -1, -1, -1, 94, 95, 96, 97, -1, -1, 100, -1, -1, 103, -1, -1, 106, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, 120, -1, -1, -1, -1, 125, -1, 127, 128, -1, 130, 131, 132,
        133, -1, 135, 136, 137, 138, -1, 140, 141, 142, 143, 144, 145, 0, -1, -1, 149, -1, -1, -1,
        -1, 8, 9, 10, -1, -1, -1, 14, 15, -1, 17, -1, -1, -1, -1, -1, -1, -1, 25, 26, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, 37, 38, -1, 40, 41, 42, 43, 44, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 68, -1, -1, -1, -1, -1, -1, -1,
        -1, 77, 78, 79, 80, 81, 82, 83, 84, 85, 86, 87, 88, 89, -1, -1, -1, -1, 94, 95, 96, 97, -1,
        99, 100, -1, -1, 103, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 120,
        -1, -1, -1, -1, 125, 126, 127, 128, 129, 130, 131, 132, 133, -1, 135, -1, -1, 138, -1, 140,
        141, 142, 143, 144, 145, 0, -1, -1, 149, -1, -1, -1, -1, 8, 9, 10, -1, -1, -1, 14, 15, -1,
        17, -1, -1, -1, -1, -1, -1, -1, 25, 26, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 37, 38, -1,
        40, 41, 42, 43, 44, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, 68, -1, -1, -1, -1, -1, -1, -1, -1, 77, 78, 79, 80, 81, 82, 83, 84, 85,
        86, 87, 88, 89, -1, -1, -1, -1, 94, 95, 96, 97, -1, 99, 100, -1, -1, 103, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 120, -1, -1, -1, -1, 125, 126, 127, 128,
        129, 130, 131, 132, 133, -1, 135, -1, -1, 138, -1, 140, 141, 142, 143, 144, 145, 0, -1, -1,
        149, -1, -1, -1, -1, 8, 9, 10, -1, -1, -1, 14, 15, -1, 17, -1, -1, -1, -1, -1, -1, -1, 25,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 37, 38, -1, 40, 41, 42, 43, 44, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 68, -1, -1, -1,
        -1, -1, -1, -1, -1, 77, 78, 79, 80, 81, 82, 83, 84, 85, 86, 87, 88, 89, -1, -1, -1, -1, 94,
        95, 96, 97, -1, 99, 100, -1, -1, 103, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, 120, -1, -1, -1, -1, 125, -1, 127, 128, 129, 130, 131, 132, 133, -1, 135, -1,
        -1, 138, -1, 140, 141, 142, 143, 144, 145, 0, -1, -1, 149, -1, -1, -1, -1, 8, 9, 10, -1,
        -1, -1, 14, 15, -1, 17, -1, -1, -1, -1, -1, -1, -1, 25, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, 37, 38, -1, 40, 41, 42, 43, 44, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 68, -1, -1, -1, -1, -1, -1, -1, -1, 77, 78, 79, 80,
        81, 82, 83, 84, 85, 86, 87, 88, 89, -1, -1, -1, -1, 94, 95, 96, 97, -1, 99, 100, -1, -1,
        103, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 120, -1, -1, -1, -1,
        125, -1, 127, 128, 129, 130, 131, 132, 133, -1, 135, -1, -1, 138, -1, 140, 141, 142, 143,
        144, 145, -1, -1, -1, 149, 3, 4, 5, 6, 7, -1, -1, -1, 11, 12, -1, -1, -1, 16, -1, 18, 19,
        20, 21, 22, 23, 24, -1, -1, -1, -1, -1, 30, 31, 32, 33, 34, 35, 36, -1, -1, 39, -1, -1, -1,
        -1, -1, 45, 46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, -1, 59, 60, 61, 62, 63, 64, 65,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, 75, 76, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, 90, 91, -1, -1, -1, -1, -1, -1, 98, -1, -1, 101, 102, -1, 104, 105, -1, 107, -1, -1,
        110, 111, 112, 113, 114, 115, 116, 117, 118, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, 138, -1, 3, 4, 5, 6, 7, -1, 146, 147, 11, 12, -1, 151, -1,
        16, -1, 18, 19, 20, 21, 22, 23, 24, -1, -1, -1, -1, -1, 30, 31, 32, 33, 34, 35, 36, -1, -1,
        39, -1, -1, -1, -1, -1, 45, 46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, -1, 59, 60, 61,
        62, 63, 64, 65, -1, -1, -1, -1, -1, -1, -1, -1, -1, 75, 76, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, 90, 91, -1, -1, -1, -1, -1, -1, 98, -1, -1, 101, 102, -1, 104, 105, -1,
        107, -1, -1, 110, 111, 112, 113, 114, 115, 116, 117, 118, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 138, -1, 3, 4, 5, 6, 7, -1, 146, 147, 11, 12,
        -1, 151, -1, 16, -1, 18, 19, 20, 21, 22, 23, 24, -1, -1, -1, -1, -1, 30, 31, 32, 33, 34,
        35, 36, -1, -1, 39, -1, -1, -1, -1, -1, 45, 46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57,
        -1, 59, 60, 61, 62, 63, 64, 65, -1, -1, -1, -1, -1, -1, -1, -1, -1, 75, 76, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, 90, 91, -1, -1, -1, -1, -1, -1, 98, -1, -1, 101, 102,
        -1, 104, 105, -1, 107, -1, -1, 110, 111, 112, 113, 114, 115, 116, 117, 118, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 3, 4, 5, -1, 7, -1,
        146, 147, 11, 12, -1, 151, -1, 16, -1, 18, 19, 20, 21, 22, 23, 24, -1, -1, -1, -1, -1, 30,
        31, 32, 33, 34, 35, 36, -1, -1, 39, -1, -1, -1, -1, -1, -1, 46, -1, -1, 49, 50, 51, 52, 53,
        54, 55, 56, 57, 58, 59, 60, 61, 62, 63, 64, 65, -1, -1, -1, -1, -1, -1, -1, -1, -1, 75, 76,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 90, 91, -1, -1, -1, -1, -1, -1, 98, -1,
        -1, 101, 102, -1, 104, 105, -1, 107, 108, 109, 110, 111, 112, 113, 114, 115, 116, 117, 118,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 140, 3,
        4, 5, -1, 7, 146, 147, -1, 11, 12, 151, -1, -1, 16, -1, 18, 19, 20, 21, 22, 23, 24, -1, -1,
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
        -1, -1, -1, -1, -1, -1, -1, 3, 4, 5, 6, 7, -1, 146, 147, 11, 12, -1, 151, -1, 16, -1, 18,
        19, 20, 21, 22, 23, 24, -1, -1, -1, -1, -1, 30, 31, 32, 33, 34, 35, 36, -1, -1, 39, -1, -1,
        -1, -1, -1, 45, 46, -1, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, -1, 59, 60, 61, 62, 63, 64,
        65, -1, -1, -1, -1, -1, -1, -1, -1, -1, 75, 76, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, 90, 91, -1, -1, -1, -1, -1, -1, 98, -1, -1, 101, 102, -1, 104, 105, -1, 107, -1,
        -1, 110, 111, 112, 113, 114, 115, 116, 117, 118, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 3, 4, 5, -1, 7, -1, 146, 147, 11, 12, -1, 151,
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
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 3, 4, 5, -1, 7,
        -1, 146, 147, 11, 12, -1, 151, -1, 16, -1, 18, 19, 20, 21, 22, 23, 24, -1, -1, -1, -1, -1,
        30, 31, 32, 33, 34, 35, 36, -1, -1, 39, -1, -1, -1, -1, -1, -1, 46, -1, -1, 49, 50, 51, 52,
        53, 54, 55, 56, 57, 58, 59, 60, 61, 62, 63, 64, 65, -1, -1, -1, -1, -1, -1, -1, -1, -1, 75,
        76, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 90, 91, -1, -1, -1, -1, -1, -1, 98,
        -1, -1, 101, 102, -1, 104, 105, -1, 107, 108, -1, 110, 111, 112, 113, 114, 115, 116, 117,
        118, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 3,
        4, 5, -1, 7, -1, 146, 147, 11, 12, -1, 151, -1, 16, -1, 18, 19, 20, 21, 22, 23, 24, -1, -1,
        -1, -1, -1, 30, 31, 32, 33, 34, 35, 36, -1, -1, 39, -1, -1, -1, -1, -1, -1, 46, -1, -1, 49,
        50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62, 63, 64, 65, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, 75, 76, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 90, 91, -1, -1, -1, -1,
        -1, -1, 98, -1, -1, 101, 102, -1, 104, 105, -1, -1, 108, 109, 110, 111, 112, 113, 114, 115,
        116, 117, 118, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, 3, 4, 5, -1, 7, -1, 146, 147, 11, 12, -1, 151, -1, 16, -1, 18, 19, 20, 21, 22, 23,
        24, -1, -1, -1, -1, -1, 30, 31, 32, 33, 34, 35, 36, -1, -1, 39, -1, -1, -1, -1, -1, -1, 46,
        -1, -1, 49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62, 63, 64, 65, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, 75, 76, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 90, 91, -1,
        -1, -1, -1, -1, -1, 98, -1, -1, 101, 102, -1, 104, 105, -1, 107, 108, -1, 110, 111, 112,
        113, 114, 115, 116, 117, 118, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, 3, 4, 5, -1, 7, -1, 146, 147, 11, 12, -1, 151, -1, 16, -1, 18, 19,
        20, 21, 22, 23, 24, -1, -1, -1, -1, -1, 30, 31, 32, 33, 34, 35, 36, -1, -1, 39, -1, -1, -1,
        -1, -1, -1, 46, -1, -1, 49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62, 63, 64, 65,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, 75, 76, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, 90, 91, -1, -1, -1, -1, -1, -1, 98, -1, -1, 101, 102, -1, 104, 105, -1, -1, 108, -1,
        110, 111, 112, 113, 114, 115, 116, 117, 118, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 3, 4, 5, -1, 7, -1, 146, 147, 11, 12, -1, 151, -1,
        16, -1, 18, 19, 20, 21, 22, 23, 24, -1, -1, -1, -1, -1, 30, 31, 32, 33, 34, 35, 36, -1, -1,
        39, -1, -1, -1, -1, -1, -1, 46, -1, -1, 49, 50, 51, 52, 53, 54, 55, 56, 57, -1, 59, 60, 61,
        62, 63, 64, 65, -1, -1, -1, -1, -1, -1, -1, -1, -1, 75, 76, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, 90, 91, -1, -1, -1, -1, -1, -1, 98, -1, -1, 101, 102, -1, 104, 105, -1,
        -1, -1, -1, 110, 111, 112, 113, 114, 115, 116, 117, 118, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 138, -1, 140, 3, 4, 5, -1, 7, 146, 147, -1, 11,
        12, 151, -1, -1, 16, -1, 18, 19, 20, 21, 22, 23, 24, -1, -1, -1, -1, -1, 30, 31, 32, 33,
        34, 35, 36, -1, -1, 39, -1, -1, -1, -1, -1, -1, 46, -1, -1, 49, 50, 51, 52, 53, 54, 55, 56,
        57, -1, 59, 60, 61, 62, 63, 64, 65, -1, -1, -1, -1, -1, -1, -1, -1, -1, 75, 76, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 90, 91, -1, -1, -1, -1, -1, -1, 98, -1, -1, 101,
        102, -1, 104, 105, -1, -1, -1, -1, 110, 111, 112, 113, 114, 115, 116, 117, 118, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 140, 3, 4, 5, -1,
        7, 146, 147, -1, 11, 12, 151, -1, -1, 16, -1, 18, 19, 20, 21, 22, 23, 24, -1, -1, -1, -1,
        -1, 30, 31, 32, 33, 34, 35, 36, -1, -1, 39, -1, -1, -1, -1, -1, -1, 46, -1, -1, 49, 50, 51,
        52, 53, 54, 55, 56, 57, -1, 59, 60, 61, 62, 63, 64, 65, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        75, 76, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 90, 91, -1, -1, -1, -1, -1, -1,
        98, -1, -1, 101, 102, -1, 104, 105, -1, 107, -1, -1, 110, 111, 112, 113, 114, 115, 116,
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
        90, 91, -1, -1, -1, -1, -1, -1, 98, -1, -1, 101, 102, -1, 104, 105, -1, 107, -1, -1, 110,
        111, 112, 113, 114, 115, 116, 117, 118, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, 3, 4, 5, -1, 7, -1, 146, 147, 11, 12, -1, 151, -1, 16, -1,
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
        101, 102, -1, 104, 105, -1, -1, -1, -1, 110, 111, 112, 113, 114, 115, 116, 117, 118, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 3, 4, 5,
        -1, 7, -1, 146, 147, 11, 12, -1, 151, -1, 16, -1, 18, 19, 20, 21, 22, 23, 24, -1, -1, -1,
        -1, -1, 30, 31, 32, 33, 34, 35, 36, -1, -1, 39, -1, -1, -1, -1, -1, -1, 46, -1, -1, 49, 50,
        51, 52, 53, 54, 55, 56, 57, -1, 59, 60, 61, 62, 63, 64, 65, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, 75, 76, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 90, 91, -1, -1, -1, -1, -1,
        -1, 98, -1, -1, 101, 102, -1, 104, 105, -1, -1, -1, -1, 110, 111, 112, 113, 114, 115, 116,
        117, 118, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, 3, 4, 5, -1, 7, -1, 146, 147, 11, 12, -1, 151, -1, 16, -1, 18, 19, 20, 21, 22, 23, 24,
        -1, -1, -1, -1, -1, 30, 31, 32, 33, 34, 35, 36, -1, -1, 39, -1, -1, -1, -1, -1, -1, 46, -1,
        -1, 49, 50, 51, 52, 53, 54, 55, 56, 57, -1, 59, 60, 61, 62, 63, 64, 65, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, 75, 76, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 90, 91, -1, -1,
        -1, -1, -1, -1, 98, -1, -1, 101, 102, -1, 104, 105, -1, -1, -1, -1, 110, 111, 112, 113,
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
        61, 62, 63, 64, 65, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 98, -1, -1, 101, 102, -1, 104, 105,
        -1, 107, -1, -1, 110, 111, 112, 113, 114, 115, 116, 117, 118, -1, -1, -1, -1, -1, -1, 3, 4,
        5, -1, 7, -1, -1, -1, 11, 12, -1, -1, -1, 16, -1, 18, 19, 20, 21, 22, 23, 24, -1, -1, -1,
        -1, 151, 30, 31, 32, 33, 34, 35, 36, -1, -1, 39, -1, -1, -1, -1, -1, -1, 46, -1, -1, 49,
        50, 51, 52, 53, 54, 55, 56, 57, -1, 59, 60, 61, 62, 63, 64, 65, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, 98, -1, -1, 101, 102, -1, 104, 105, -1, 107, -1, -1, 110, 111, 112, 113, 114, 115,
        116, 117, 118, -1, -1, -1, -1, -1, -1, 3, 4, 5, -1, 7, -1, -1, -1, 11, 12, -1, -1, -1, 16,
        -1, 18, 19, 20, 21, 22, 23, 24, -1, -1, -1, -1, 151, 30, 31, 32, 33, 34, 35, 36, -1, -1,
        39, -1, -1, -1, -1, -1, -1, 46, -1, -1, 49, 50, 51, 52, 53, 54, 55, 56, 57, -1, 59, 60, 61,
        62, 63, 64, 65, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, 94, -1, -1, -1, 98, -1, -1, 101, 102, -1, 104, 105, -1,
        -1, -1, -1, 110, 111, 112, 113, 114, 115, 116, 117, 118, -1, -1, -1, -1, -1, -1, 3, 4, 5,
        -1, 7, -1, -1, -1, 11, 12, -1, -1, -1, 16, -1, 18, 19, 20, 21, 22, 23, 24, -1, -1, -1, -1,
        151, 30, 31, 32, 33, 34, 35, 36, -1, -1, 39, -1, -1, -1, -1, -1, -1, 46, -1, -1, 49, 50,
        51, 52, 53, 54, 55, 56, 57, -1, 59, 60, 61, 62, 63, 64, 65, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, 98, -1, -1, 101, 102, -1, 104, 105, -1, -1, -1, -1, 110, 111, 112, 113, 114, 115, 116,
        117, 118, -1, -1, -1, -1, -1, -1, 125, 3, 4, 5, -1, 7, -1, -1, -1, 11, 12, -1, -1, -1, 16,
        -1, 18, 19, 20, 21, 22, 23, 24, -1, -1, -1, 151, -1, 30, 31, 32, 33, 34, 35, 36, -1, -1,
        39, -1, -1, -1, -1, -1, -1, 46, -1, -1, 49, 50, 51, 52, 53, 54, 55, 56, 57, -1, 59, 60, 61,
        62, 63, 64, 65, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 98, -1, -1, 101, 102, -1, 104, 105, -1,
        -1, -1, -1, 110, 111, 112, 113, 114, 115, 116, 117, 118, -1, -1, -1, -1, -1, -1, 3, 4, 5,
        -1, 7, -1, -1, -1, 11, 12, -1, -1, -1, 16, -1, 18, 19, 20, 21, 22, 23, 24, -1, -1, -1, -1,
        151, 30, 31, 32, 33, 34, 35, 36, -1, -1, 39, -1, -1, -1, -1, -1, -1, 46, -1, -1, 49, 50,
        51, 52, 53, 54, 55, 56, 57, -1, 59, 60, 61, 62, 63, 64, 65, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, 98, -1, -1, 101, 102, -1, 104, 105, -1, -1, -1, -1, 110, 111, 112, 113, 114, 115, 116,
        117, 118, -1, -1, -1, -1, -1, -1, 3, 4, 5, -1, 7, -1, -1, -1, 11, 12, -1, -1, -1, 16, -1,
        18, 19, 20, 21, 22, 23, 24, -1, -1, -1, -1, 151, 30, 31, 32, 33, 34, 35, 36, -1, -1, 39,
        -1, -1, -1, -1, -1, -1, 46, -1, -1, 49, 50, 51, 52, 53, 54, 55, 56, 57, -1, 59, 60, 61, 62,
        63, 64, 65, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 98, -1, -1, 101, 102, -1, 104, 105, -1, -1,
        -1, -1, 110, 111, 112, 113, 114, 115, 116, 117, 118, -1, -1, -1, -1, -1, -1, 3, 4, 5, -1,
        7, -1, -1, -1, 11, 12, -1, -1, -1, 16, -1, 18, 19, 20, 21, 22, 23, 24, -1, -1, -1, -1, 151,
        30, 31, 32, 33, 34, 35, 36, -1, -1, 39, -1, -1, -1, -1, -1, -1, 46, -1, -1, 49, 50, 51, 52,
        53, 54, 55, 56, 57, -1, 59, 60, 61, 62, 63, 64, 65, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 98,
        -1, -1, 101, 102, -1, 104, 105, -1, -1, -1, -1, 110, 111, 112, 113, 114, 115, 116, 117,
        118, -1, -1, -1, -1, -1, -1, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19,
        20, 21, 22, 23, 24, 25, 26, -1, -1, 151, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, -1, -1,
        -1, -1, -1, 45, 46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 75, 76, 77, 78, 79, 80, 81, 82, 83, -1, -1, 86, 87,
        -1, -1, -1, -1, 92, 93, 94, 95, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 107, 108, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 130, 131,
        132, 133, 134, 135, 136, -1, -1, -1, -1, 141, 142, 143, 144, 145, 146, 147, 3, 4, 5, 6, 7,
        8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, -1, -1, -1, 30,
        31, 32, 33, 34, 35, 36, 37, 38, 39, -1, -1, -1, -1, -1, 45, 46, 47, 48, 49, 50, 51, 52, 53,
        54, 55, 56, 57, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 75, 76,
        77, 78, 79, 80, 81, 82, 83, -1, -1, 86, 87, -1, -1, -1, -1, 92, 93, 94, 95, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, 107, 108, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, 130, 131, 132, 133, 134, 135, -1, -1, -1, -1, -1, 141, 142,
        143, 144, 145, 146, 147, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20,
        21, 22, 23, 24, 25, 26, -1, -1, -1, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, -1, -1, -1, -1,
        -1, 45, 46, 47, 48, 49, 50, 51, 52, 53, 54, -1, 56, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, 75, 76, 77, 78, 79, 80, 81, 82, 83, -1, -1, 86, 87, -1, -1,
        -1, -1, 92, 93, 94, 95, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 107, 108, -1, -1, 111,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 130, 131, 132, 133,
        134, 135, -1, -1, -1, -1, -1, 141, 142, 143, 144, 145, 146, 147, 3, 4, 5, 6, 7, 8, 9, 10,
        11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, -1, -1, -1, 30, 31, 32, 33,
        34, 35, 36, 37, 38, 39, -1, -1, -1, -1, -1, 45, 46, 47, 48, 49, 50, 51, 52, 53, -1, -1, 56,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 75, 76, 77, 78, 79,
        80, 81, 82, 83, -1, -1, 86, 87, -1, -1, -1, -1, 92, 93, 94, 95, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, 107, 108, -1, -1, 111, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, 130, 131, 132, 133, 134, 135, -1, -1, -1, -1, -1, 141, 142, 143, 144,
        145, 146, 147, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23,
        24, 25, 26, -1, -1, -1, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, -1, -1, -1, -1, -1, 45, 46,
        47, 48, 49, 50, 51, 52, 53, -1, -1, 56, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, 75, 76, 77, 78, 79, 80, 81, 82, 83, -1, -1, 86, 87, -1, -1, -1, -1, 92,
        93, 94, 95, 33, 34, 35, 36, -1, -1, -1, -1, -1, -1, -1, 107, 108, -1, -1, -1, 49, 50, 51,
        52, -1, -1, -1, 56, -1, 58, 59, 60, 61, 62, 63, -1, -1, -1, 130, 131, 132, 133, 134, 135,
        -1, -1, -1, -1, 77, 141, 142, 143, 144, 145, 146, 147, -1, -1, -1, -1, -1, 90, 91, -1, -1,
        -1, -1, -1, -1, 98, -1, -1, 101, -1, -1, 104, 105, -1, 107, 108, -1, 110, 111, 112, 113,
        114, 115, 116, 117, 118, -1, 33, 34, 35, 36, -1, -1, -1, -1, -1, 44, -1, -1, -1, -1, -1,
        135, 49, 50, 51, 52, -1, -1, -1, 56, -1, -1, 59, 60, 61, 62, 63, 151, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, 77, 78, 79, 80, 81, 82, 83, 84, 85, 86, 87, 88, 89, -1, -1, 90, 91, 94,
        95, -1, -1, -1, -1, 98, -1, -1, 101, -1, -1, 104, 105, -1, -1, -1, -1, 110, 111, 112, 113,
        114, 115, 116, 117, 118, 44, -1, -1, -1, -1, -1, -1, -1, -1, 130, 131, 132, 133, -1, 135,
        -1, 135, -1, -1, -1, 141, 142, 143, 144, 145, -1, -1, -1, 149, -1, -1, -1, 151, 77, 78, 79,
        80, 81, 82, 83, 84, 85, 86, 87, 88, 89, -1, -1, -1, -1, 94, 95, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, 130, 131, 132, 133, -1, 135, 52, 53, -1, -1, 56, 141, 142, 143, 144, 145,
        -1, -1, -1, 149, -1, -1, -1, -1, -1, -1, -1, -1, -1, 75, 76, 77, 78, 79, 80, 81, 82, 83,
        -1, -1, 86, 87, -1, -1, -1, -1, 92, 93, 94, 95, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        107, 108, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 52, 53, -1, -1,
        56, 130, 131, 132, 133, 134, 135, 136, -1, -1, -1, -1, 141, 142, 143, 144, 145, 146, 147,
        75, 76, 77, 78, 79, 80, 81, 82, 83, -1, -1, 86, 87, -1, -1, -1, -1, 92, 93, 94, 95, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, 107, 108, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, 52, 53, -1, -1, 56, 130, 131, 132, 133, 134, 135, 136, -1, -1, -1, -1,
        141, 142, 143, 144, 145, 146, 147, 75, 76, 77, 78, 79, 80, 81, 82, 83, -1, -1, 86, 87, -1,
        -1, -1, -1, 92, 93, 94, 95, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 107, 108, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 52, 53, -1, -1, 56, 130, 131, 132,
        133, 134, 135, 136, -1, -1, -1, -1, 141, 142, 143, 144, 145, 146, 147, 75, 76, 77, 78, 79,
        80, 81, 82, 83, -1, -1, 86, 87, -1, -1, -1, -1, 92, 93, 94, 95, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, 107, 108, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        52, 53, -1, -1, 56, 130, 131, 132, 133, 134, 135, 136, -1, -1, -1, -1, 141, 142, 143, 144,
        145, 146, 147, 75, 76, 77, 78, 79, 80, 81, 82, 83, -1, -1, 86, 87, -1, -1, -1, -1, 92, 93,
        94, 95, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 107, 108, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, 52, 53, -1, -1, 56, 130, 131, 132, 133, 134, 135, 136,
        -1, -1, -1, -1, 141, 142, 143, 144, 145, 146, 147, 75, 76, 77, 78, 79, 80, 81, 82, 83, -1,
        -1, 86, 87, -1, -1, -1, -1, 92, 93, 94, 95, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        107, 108, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 52, 53, -1, -1,
        56, 130, 131, 132, 133, 134, 135, 136, -1, -1, -1, -1, 141, 142, 143, 144, 145, 146, 147,
        75, 76, 77, 78, 79, 80, 81, 82, 83, -1, -1, 86, 87, -1, -1, -1, -1, 92, 93, 94, 95, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, 107, 108, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, 52, 53, -1, -1, 56, 130, 131, 132, 133, 134, 135, 136, -1, -1, -1, -1,
        141, 142, 143, 144, 145, 146, 147, 75, 76, 77, 78, 79, 80, 81, 82, 83, -1, -1, 86, 87, -1,
        -1, -1, -1, 92, 93, 94, 95, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 107, 108, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 52, 53, -1, -1, 56, 130, 131, 132,
        133, 134, 135, 136, -1, -1, -1, -1, 141, 142, 143, 144, 145, 146, 147, 75, 76, 77, 78, 79,
        80, 81, 82, 83, -1, -1, 86, 87, -1, -1, -1, -1, 92, 93, 94, 95, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, 107, 108, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        52, 53, -1, -1, 56, 130, 131, 132, 133, 134, 135, 136, -1, -1, -1, -1, 141, 142, 143, 144,
        145, 146, 147, 75, 76, 77, 78, 79, 80, 81, 82, 83, -1, -1, 86, 87, -1, -1, -1, -1, 92, 93,
        94, 95, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 107, 108, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, 52, 53, -1, -1, 56, 130, 131, 132, 133, 134, 135, 136,
        -1, -1, -1, -1, 141, 142, 143, 144, 145, 146, 147, 75, 76, 77, 78, 79, 80, 81, 82, 83, -1,
        -1, 86, 87, -1, -1, -1, -1, 92, 93, 94, 95, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        107, 108, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 52, 53, -1, -1,
        56, 130, 131, 132, 133, 134, 135, 136, -1, -1, -1, -1, 141, 142, 143, 144, 145, 146, 147,
        75, 76, 77, 78, 79, 80, 81, 82, 83, -1, -1, 86, 87, -1, -1, -1, -1, 92, 93, 94, 95, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, 107, 108, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, 52, 53, -1, -1, 56, 130, 131, 132, 133, 134, 135, 136, -1, -1, -1, -1,
        141, 142, 143, 144, 145, 146, 147, 75, 76, 77, 78, 79, 80, 81, 82, 83, -1, -1, 86, 87, -1,
        -1, -1, -1, 92, 93, 94, 95, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 107, 108, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 52, 53, -1, -1, 56, 130, 131, 132,
        133, 134, 135, 136, -1, -1, -1, -1, 141, 142, 143, 144, 145, 146, 147, 75, 76, 77, 78, 79,
        80, 81, 82, 83, -1, -1, 86, 87, -1, -1, -1, -1, 92, 93, 94, 95, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, 107, 108, 77, 78, 79, 80, 81, 82, 83, 84, 85, 86, 87, 88, 89, -1, -1, -1,
        -1, 94, 95, -1, -1, 130, 131, 132, 133, 134, 135, 136, -1, -1, -1, -1, 141, 142, 143, 144,
        145, 146, 147, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 130, 131, 132, 133,
        -1, 135, -1, -1, -1, -1, 140, 141, 142, 143, 144, 145, -1, -1, -1, 149, 77, 78, 79, 80, 81,
        82, 83, 84, 85, 86, 87, 88, 89, -1, -1, -1, -1, 94, 95, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, 130, 131, 132, 133, -1, 135, -1, -1, -1, -1, -1, 141, 142, 143, 144, 145, -1, -1,
        -1, 149,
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
        240, 249, 271, 281, 282, 331, 332, 333, 334, 335, 336, 337, 340, 342, 343, 357, 358, 360,
        361, 362, 364, 365, 366, 367, 368, 406, 420, 158, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14,
        15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 45,
        46, 47, 48, 49, 50, 51, 52, 53, 56, 75, 76, 77, 78, 79, 80, 81, 82, 83, 86, 87, 92, 93, 94,
        95, 107, 108, 130, 131, 132, 133, 134, 135, 141, 142, 143, 144, 145, 146, 147, 197, 198,
        199, 201, 202, 357, 39, 58, 98, 101, 107, 108, 109, 112, 147, 169, 186, 194, 203, 207, 213,
        216, 218, 230, 364, 365, 367, 368, 404, 405, 213, 136, 214, 215, 136, 210, 214, 136, 140,
        413, 54, 198, 413, 126, 159, 126, 21, 22, 31, 32, 175, 176, 185, 203, 230, 249, 203, 203,
        203, 56, 1, 47, 101, 161, 162, 163, 165, 188, 189, 420, 161, 208, 218, 404, 420, 207, 403,
        404, 420, 46, 98, 125, 151, 175, 176, 193, 221, 230, 364, 365, 368, 272, 54, 55, 57, 197,
        346, 359, 346, 347, 348, 139, 139, 139, 139, 203, 181, 203, 362, 138, 140, 412, 418, 419,
        40, 41, 42, 43, 44, 37, 38, 136, 371, 372, 373, 374, 420, 371, 373, 26, 126, 210, 214, 241,
        283, 28, 242, 279, 129, 125, 101, 107, 190, 129, 25, 77, 78, 79, 80, 81, 82, 83, 84, 85,
        86, 87, 88, 89, 94, 95, 100, 130, 131, 132, 133, 135, 141, 142, 143, 144, 145, 149, 205,
        205, 68, 96, 97, 128, 410, 222, 171, 178, 178, 179, 180, 179, 178, 412, 419, 98, 187, 194,
        230, 254, 364, 365, 368, 52, 56, 94, 98, 195, 196, 230, 364, 365, 368, 196, 33, 34, 35, 36,
        49, 50, 51, 52, 56, 136, 174, 197, 366, 401, 213, 97, 410, 411, 283, 334, 99, 99, 125, 207,
        56, 207, 207, 207, 346, 129, 100, 125, 217, 420, 97, 128, 410, 99, 99, 125, 217, 182, 186,
        213, 413, 414, 213, 91, 182, 212, 213, 218, 378, 404, 420, 171, 414, 171, 54, 64, 65, 166,
        136, 204, 156, 161, 371, 371, 97, 410, 99, 164, 188, 103, 412, 419, 414, 223, 137, 125,
        140, 417, 125, 417, 127, 417, 413, 56, 190, 192, 362, 372, 125, 97, 128, 410, 273, 66, 119,
        121, 122, 349, 119, 119, 349, 67, 349, 338, 344, 341, 345, 77, 138, 158, 178, 178, 178,
        178, 165, 171, 171, 52, 54, 55, 56, 57, 58, 77, 91, 101, 107, 108, 109, 131, 143, 259, 319,
        375, 377, 378, 379, 380, 381, 382, 383, 384, 385, 388, 389, 390, 391, 392, 395, 396, 397,
        398, 399, 129, 160, 161, 377, 129, 160, 284, 106, 183, 285, 280, 107, 181, 207, 218, 219,
        220, 188, 125, 193, 125, 167, 170, 181, 194, 203, 207, 209, 220, 230, 368, 173, 203, 203,
        203, 203, 203, 203, 203, 203, 203, 203, 203, 203, 203, 172, 203, 203, 203, 203, 203, 203,
        203, 203, 203, 203, 203, 52, 53, 56, 201, 210, 406, 407, 408, 182, 212, 218, 52, 53, 56,
        201, 210, 407, 160, 13, 250, 418, 250, 161, 178, 161, 412, 226, 56, 97, 128, 410, 25, 171,
        52, 56, 195, 133, 369, 97, 128, 410, 229, 402, 68, 97, 409, 52, 56, 210, 407, 170, 203,
        209, 170, 209, 200, 124, 207, 107, 207, 216, 404, 52, 56, 212, 52, 56, 405, 414, 414, 103,
        414, 414, 125, 414, 125, 414, 198, 224, 203, 127, 127, 129, 129, 407, 407, 209, 159, 414,
        163, 103, 404, 125, 192, 52, 56, 212, 52, 56, 136, 275, 377, 351, 350, 119, 339, 349, 66,
        119, 119, 339, 66, 119, 203, 101, 107, 255, 256, 257, 258, 380, 125, 400, 420, 414, 260,
        261, 125, 376, 207, 125, 400, 34, 52, 125, 376, 52, 125, 376, 52, 39, 168, 186, 203, 10,
        248, 8, 243, 327, 420, 418, 186, 203, 248, 286, 287, 184, 288, 289, 288, 207, 125, 44, 414,
        192, 125, 44, 129, 44, 97, 128, 410, 52, 56, 58, 90, 91, 98, 101, 104, 105, 107, 112, 135,
        271, 298, 299, 300, 301, 304, 309, 310, 311, 314, 315, 316, 317, 318, 319, 320, 321, 322,
        323, 324, 325, 326, 331, 332, 335, 336, 337, 340, 342, 343, 365, 389, 298, 413, 99, 99,
        210, 214, 413, 415, 415, 125, 99, 99, 210, 211, 214, 420, 248, 161, 13, 161, 248, 27, 251,
        418, 248, 25, 225, 293, 17, 245, 291, 52, 56, 212, 52, 56, 179, 228, 370, 227, 52, 56, 195,
        212, 160, 171, 177, 211, 214, 198, 207, 207, 217, 99, 99, 415, 99, 99, 378, 404, 171, 39,
        417, 190, 415, 377, 274, 352, 54, 55, 57, 356, 368, 139, 349, 139, 139, 139, 257, 380, 125,
        414, 125, 399, 207, 129, 375, 382, 395, 397, 385, 389, 391, 383, 392, 397, 381, 383, 413,
        44, 44, 207, 220, 328, 420, 9, 15, 244, 246, 330, 420, 44, 44, 127, 130, 266, 267, 420,
        286, 248, 266, 248, 107, 207, 165, 192, 165, 203, 52, 56, 212, 52, 56, 322, 322, 56, 195,
        306, 299, 307, 308, 309, 310, 313, 415, 305, 413, 416, 52, 346, 52, 54, 55, 57, 101, 363,
        100, 125, 130, 125, 125, 299, 88, 89, 97, 128, 136, 302, 303, 52, 150, 170, 209, 170, 209,
        183, 137, 99, 170, 209, 170, 209, 183, 14, 246, 247, 252, 253, 420, 253, 294, 291, 248,
        107, 207, 290, 248, 415, 161, 418, 178, 160, 415, 248, 414, 174, 283, 279, 99, 414, 125,
        414, 413, 268, 413, 29, 123, 276, 353, 414, 255, 258, 256, 125, 376, 125, 376, 400, 125,
        376, 125, 376, 376, 186, 203, 203, 203, 100, 329, 420, 161, 161, 203, 203, 259, 262, 265,
        268, 381, 383, 384, 386, 387, 393, 394, 397, 399, 161, 127, 160, 207, 415, 299, 415, 299,
        311, 313, 415, 125, 112, 314, 127, 124, 178, 323, 307, 311, 304, 312, 313, 316, 320, 322,
        322, 195, 415, 414, 307, 310, 314, 307, 310, 314, 203, 170, 209, 161, 178, 248, 248, 297,
        298, 248, 207, 125, 250, 248, 160, 418, 248, 103, 138, 278, 277, 354, 125, 125, 383, 397,
        383, 383, 44, 98, 194, 230, 364, 365, 368, 250, 330, 400, 268, 130, 260, 125, 263, 264, 98,
        230, 125, 400, 125, 263, 125, 263, 414, 125, 125, 346, 416, 414, 125, 125, 414, 414, 414,
        415, 415, 415, 250, 250, 40, 41, 107, 207, 161, 248, 52, 269, 270, 379, 160, 161, 355, 256,
        376, 125, 376, 376, 376, 203, 56, 97, 128, 410, 161, 130, 230, 262, 394, 397, 56, 97, 386,
        391, 383, 393, 397, 383, 312, 312, 311, 313, 161, 295, 178, 178, 207, 253, 291, 292, 125,
        413, 248, 127, 161, 383, 52, 56, 212, 52, 56, 327, 125, 263, 125, 263, 52, 56, 400, 125,
        263, 125, 263, 263, 125, 252, 161, 270, 120, 376, 415, 383, 397, 383, 383, 253, 293, 296,
        263, 125, 263, 263, 263, 383, 263,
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
        221, 222, 221, 223, 221, 221, 221, 221, 221, 221, 221, 221, 221, 221, 221, 224, 221, 221,
        221, 221, 221, 221, 221, 221, 221, 221, 221, 225, 221, 226, 221, 221, 221, 227, 221, 228,
        221, 229, 221, 221, 221, 221, 221, 221, 221, 230, 231, 232, 233, 234, 235, 236, 237, 238,
        239, 240, 241, 242, 243, 244, 245, 246, 247, 248, 249, 250, 250, 250, 251, 251, 252, 252,
        253, 253, 254, 254, 255, 255, 256, 256, 257, 257, 257, 257, 257, 258, 258, 259, 259, 261,
        260, 262, 262, 262, 262, 263, 263, 264, 265, 265, 265, 265, 265, 265, 265, 265, 265, 265,
        265, 265, 265, 265, 265, 266, 266, 267, 267, 268, 268, 269, 269, 270, 270, 272, 273, 274,
        271, 275, 275, 277, 276, 278, 276, 280, 279, 281, 281, 281, 281, 281, 282, 282, 282, 282,
        282, 282, 282, 282, 282, 282, 284, 283, 285, 283, 287, 286, 289, 288, 290, 290, 290, 290,
        291, 292, 292, 294, 295, 293, 296, 296, 297, 297, 297, 298, 298, 298, 298, 298, 298, 299,
        300, 300, 301, 301, 302, 303, 304, 304, 304, 304, 304, 304, 304, 304, 304, 304, 304, 304,
        304, 305, 304, 304, 306, 304, 307, 307, 307, 307, 307, 307, 308, 308, 309, 309, 310, 311,
        311, 312, 312, 313, 314, 314, 314, 314, 315, 315, 316, 316, 317, 317, 318, 318, 319, 320,
        320, 321, 321, 321, 321, 321, 321, 321, 321, 321, 321, 322, 322, 322, 322, 322, 322, 322,
        322, 322, 322, 323, 324, 324, 325, 326, 326, 326, 327, 327, 328, 328, 328, 329, 329, 330,
        330, 331, 331, 332, 333, 333, 333, 334, 335, 336, 337, 338, 338, 339, 339, 340, 341, 341,
        342, 343, 344, 344, 345, 345, 346, 346, 347, 347, 348, 348, 349, 350, 349, 351, 352, 353,
        354, 355, 349, 356, 356, 356, 356, 357, 357, 358, 359, 359, 359, 359, 360, 361, 361, 362,
        362, 362, 362, 363, 363, 363, 364, 364, 364, 364, 364, 365, 365, 365, 365, 365, 365, 365,
        366, 366, 367, 367, 368, 368, 370, 369, 369, 371, 371, 372, 373, 374, 373, 375, 375, 375,
        375, 375, 376, 376, 377, 377, 377, 377, 377, 377, 377, 377, 377, 377, 377, 377, 377, 377,
        377, 378, 379, 379, 379, 379, 380, 380, 381, 382, 382, 383, 383, 384, 385, 385, 386, 386,
        387, 387, 388, 388, 389, 389, 390, 391, 391, 392, 393, 394, 394, 395, 395, 396, 396, 397,
        397, 398, 398, 399, 399, 400, 400, 401, 402, 401, 403, 403, 404, 404, 405, 405, 405, 405,
        405, 405, 406, 406, 406, 407, 407, 408, 408, 408, 409, 409, 410, 410, 411, 411, 412, 412,
        413, 413, 414, 415, 416, 417, 417, 417, 418, 418, 419, 419, 420,
    ];

    /* YYR2[RULE-NUM] -- Number of symbols on the right-hand side of rule RULE-NUM.  */
    #[allow(non_upper_case_globals)]
    const yyr2_: &'static [i32] = &[
        0, 2, 0, 2, 2, 1, 1, 3, 2, 1, 2, 3, 5, 3, 2, 1, 1, 3, 1, 1, 0, 3, 0, 4, 3, 3, 3, 2, 3, 3,
        3, 3, 3, 4, 1, 3, 3, 5, 3, 1, 3, 3, 6, 5, 5, 5, 5, 1, 3, 3, 5, 4, 6, 6, 4, 6, 1, 3, 1, 1,
        3, 3, 3, 2, 0, 4, 0, 4, 1, 1, 2, 0, 5, 1, 0, 3, 1, 1, 1, 4, 0, 4, 1, 2, 3, 4, 5, 4, 5, 2,
        2, 2, 2, 2, 1, 3, 1, 3, 1, 2, 3, 5, 2, 4, 2, 4, 1, 3, 1, 3, 2, 3, 1, 3, 1, 1, 4, 3, 3, 3,
        3, 2, 1, 1, 1, 4, 3, 3, 3, 3, 2, 1, 1, 1, 2, 1, 3, 1, 1, 1, 1, 1, 1, 1, 1, 0, 4, 1, 1, 1,
        1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
        1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
        1, 1, 1, 1, 1, 1, 1, 1, 3, 3, 6, 5, 5, 5, 5, 4, 3, 3, 3, 2, 2, 2, 2, 3, 3, 3, 3, 3, 3, 4,
        2, 2, 3, 3, 3, 3, 1, 3, 3, 3, 3, 3, 2, 2, 3, 3, 3, 3, 0, 4, 6, 4, 4, 6, 4, 6, 1, 1, 1, 1,
        1, 3, 3, 1, 1, 2, 4, 2, 1, 3, 3, 3, 5, 3, 1, 1, 1, 1, 2, 4, 2, 1, 1, 2, 2, 4, 1, 0, 2, 2,
        1, 2, 1, 1, 2, 1, 3, 4, 3, 1, 1, 3, 4, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 4, 0, 4, 3,
        3, 2, 3, 3, 1, 4, 4, 3, 1, 0, 6, 4, 3, 2, 1, 2, 1, 6, 6, 4, 4, 0, 6, 0, 5, 5, 6, 0, 6, 0,
        7, 0, 5, 4, 4, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
        1, 2, 1, 1, 1, 5, 1, 2, 1, 1, 1, 3, 1, 3, 1, 3, 5, 1, 3, 2, 1, 1, 1, 0, 2, 4, 2, 2, 1, 2,
        0, 1, 6, 8, 4, 6, 4, 2, 6, 2, 4, 6, 2, 4, 2, 4, 1, 1, 1, 3, 4, 1, 4, 1, 3, 1, 1, 0, 0, 0,
        6, 4, 1, 0, 4, 0, 4, 0, 4, 2, 4, 3, 5, 5, 2, 4, 4, 3, 3, 3, 2, 1, 4, 4, 0, 4, 0, 4, 0, 3,
        0, 3, 1, 2, 3, 4, 5, 1, 1, 0, 0, 7, 1, 1, 1, 3, 3, 1, 2, 3, 1, 1, 1, 1, 3, 1, 3, 1, 1, 1,
        1, 1, 4, 4, 4, 3, 4, 4, 4, 3, 3, 3, 2, 0, 4, 2, 0, 4, 1, 1, 2, 2, 4, 1, 2, 3, 1, 3, 5, 2,
        1, 1, 3, 1, 3, 1, 2, 1, 1, 3, 2, 1, 1, 3, 2, 1, 2, 1, 1, 1, 3, 3, 2, 2, 1, 1, 1, 2, 2, 1,
        1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 2, 2, 4, 2, 3, 1, 6, 1, 1, 1, 1, 2, 1, 2, 1, 1, 1, 1, 1, 1,
        2, 3, 3, 3, 4, 0, 3, 1, 2, 4, 0, 3, 4, 4, 0, 3, 0, 3, 0, 2, 0, 2, 0, 2, 1, 0, 3, 0, 0, 0,
        0, 0, 8, 1, 1, 1, 1, 1, 1, 2, 1, 1, 1, 1, 3, 1, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
        1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 4, 0, 1, 1, 3, 1, 0, 3, 4, 2, 2, 1, 1, 2, 0, 6, 8,
        4, 6, 4, 6, 2, 4, 6, 2, 4, 2, 4, 1, 0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 3, 1, 3, 1, 2, 1, 2, 1,
        1, 3, 1, 3, 1, 1, 1, 2, 1, 3, 3, 1, 3, 1, 3, 1, 1, 2, 1, 1, 1, 2, 1, 2, 1, 1, 0, 4, 1, 2,
        1, 3, 3, 2, 1, 4, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 1, 0, 1, 2, 2, 2, 0,
        1, 1, 1, 1, 1, 2, 0,
    ];

    /* YYRLINE[YYN] -- Source line where rule number YYN was defined.  */
    #[allow(non_upper_case_globals)]
    const yyrline_: &'static [i32] = &[
        0, 344, 344, 344, 362, 371, 375, 379, 385, 391, 395, 404, 416, 440, 464, 473, 477, 481,
        487, 493, 498, 497, 508, 507, 518, 529, 540, 544, 553, 564, 575, 586, 597, 617, 632, 636,
        649, 666, 710, 720, 726, 736, 746, 761, 778, 795, 812, 829, 833, 845, 856, 878, 899, 925,
        962, 985, 1026, 1032, 1055, 1065, 1069, 1080, 1091, 1102, 1114, 1113, 1147, 1146, 1179,
        1185, 1203, 1215, 1214, 1235, 1243, 1243, 1261, 1265, 1271, 1275, 1291, 1290, 1310, 1316,
        1329, 1351, 1364, 1386, 1399, 1421, 1433, 1445, 1457, 1469, 1483, 1493, 1505, 1515, 1527,
        1531, 1537, 1544, 1556, 1563, 1575, 1588, 1599, 1612, 1625, 1629, 1641, 1645, 1653, 1657,
        1665, 1671, 1677, 1688, 1703, 1713, 1728, 1740, 1751, 1761, 1767, 1773, 1784, 1794, 1804,
        1814, 1826, 1837, 1847, 1851, 1857, 1863, 1869, 1881, 1885, 1889, 1893, 1898, 1904, 1910,
        1916, 1921, 1920, 1933, 1934, 1935, 1936, 1937, 1938, 1939, 1940, 1941, 1942, 1943, 1944,
        1945, 1946, 1947, 1948, 1949, 1950, 1951, 1952, 1953, 1954, 1955, 1956, 1957, 1958, 1959,
        1960, 1961, 1962, 1965, 1966, 1967, 1968, 1969, 1970, 1971, 1972, 1973, 1974, 1975, 1976,
        1977, 1978, 1979, 1980, 1981, 1982, 1983, 1984, 1985, 1986, 1987, 1988, 1989, 1990, 1991,
        1992, 1993, 1994, 1995, 1996, 1997, 1998, 1999, 2000, 2001, 2002, 2003, 2004, 2005, 2008,
        2018, 2028, 2043, 2060, 2077, 2094, 2111, 2127, 2137, 2153, 2169, 2183, 2197, 2210, 2223,
        2229, 2235, 2241, 2247, 2253, 2259, 2272, 2281, 2290, 2296, 2302, 2308, 2314, 2318, 2324,
        2330, 2336, 2342, 2352, 2363, 2372, 2378, 2384, 2395, 2407, 2406, 2424, 2439, 2460, 2481,
        2518, 2541, 2580, 2586, 2590, 2594, 2598, 2604, 2614, 2631, 2639, 2643, 2647, 2659, 2675,
        2681, 2706, 2716, 2727, 2748, 2764, 2774, 2787, 2791, 2795, 2799, 2806, 2822, 2828, 2833,
        2840, 2851, 2863, 2869, 2869, 2897, 2906, 2922, 2926, 2932, 2936, 2949, 2957, 2963, 2970,
        2978, 2984, 2990, 2996, 3004, 3019, 3023, 3027, 3031, 3035, 3039, 3043, 3047, 3051, 3055,
        3059, 3073, 3072, 3086, 3086, 3103, 3113, 3123, 3129, 3139, 3149, 3161, 3173, 3186, 3198,
        3211, 3210, 3228, 3239, 3250, 3272, 3276, 3293, 3297, 3316, 3335, 3351, 3368, 3367, 3391,
        3390, 3413, 3431, 3449, 3448, 3479, 3478, 3506, 3505, 3531, 3550, 3571, 3583, 3595, 3607,
        3621, 3629, 3635, 3642, 3648, 3654, 3660, 3666, 3672, 3685, 3698, 3705, 3711, 3717, 3723,
        3729, 3735, 3741, 3748, 3754, 3763, 3767, 3771, 3777, 3781, 3787, 3792, 3819, 3823, 3831,
        3835, 3841, 3847, 3859, 3863, 3871, 3875, 3881, 3893, 3897, 3910, 3916, 3924, 3928, 3934,
        3934, 3944, 3956, 3963, 3970, 3977, 3982, 3987, 3993, 4007, 4023, 4035, 4049, 4061, 4065,
        4079, 4097, 4109, 4123, 4130, 4142, 4149, 4161, 4167, 4173, 4180, 4194, 4214, 4218, 4224,
        4228, 4236, 4244, 4251, 4257, 4262, 4250, 4291, 4307, 4321, 4320, 4337, 4336, 4356, 4355,
        4375, 4388, 4402, 4417, 4440, 4464, 4479, 4494, 4509, 4522, 4537, 4552, 4566, 4578, 4590,
        4604, 4603, 4623, 4622, 4643, 4643, 4664, 4664, 4685, 4689, 4702, 4708, 4717, 4732, 4736,
        4744, 4755, 4743, 4783, 4787, 4794, 4798, 4803, 4810, 4814, 4825, 4837, 4843, 4849, 4857,
        4863, 4873, 4879, 4889, 4895, 4902, 4909, 4913, 4917, 4931, 4944, 4957, 4976, 4990, 5003,
        5016, 5035, 5047, 5057, 5069, 5068, 5086, 5097, 5096, 5114, 5123, 5127, 5139, 5152, 5169,
        5180, 5189, 5203, 5207, 5218, 5232, 5238, 5246, 5250, 5258, 5264, 5271, 5275, 5279, 5285,
        5289, 5297, 5306, 5316, 5322, 5330, 5343, 5358, 5369, 5373, 5389, 5393, 5409, 5425, 5438,
        5451, 5455, 5459, 5463, 5476, 5491, 5495, 5499, 5503, 5507, 5511, 5515, 5519, 5523, 5529,
        5535, 5545, 5563, 5576, 5596, 5602, 5612, 5618, 5646, 5652, 5656, 5660, 5666, 5672, 5678,
        5684, 5690, 5694, 5700, 5712, 5722, 5726, 5734, 5748, 5762, 5777, 5790, 5794, 5804, 5808,
        5816, 5829, 5832, 5842, 5854, 5867, 5870, 5881, 5884, 5895, 5898, 5907, 5910, 5919, 5922,
        5930, 5937, 5936, 5947, 5952, 5955, 5959, 5963, 5946, 5987, 5991, 5996, 6000, 6012, 6013,
        6016, 6025, 6026, 6027, 6028, 6031, 6040, 6044, 6055, 6061, 6067, 6073, 6081, 6087, 6093,
        6101, 6107, 6113, 6119, 6125, 6133, 6139, 6145, 6151, 6157, 6163, 6169, 6177, 6183, 6191,
        6197, 6205, 6211, 6220, 6219, 6234, 6242, 6246, 6253, 6272, 6276, 6276, 6296, 6308, 6315,
        6322, 6330, 6342, 6347, 6352, 6366, 6382, 6394, 6408, 6420, 6434, 6441, 6453, 6467, 6474,
        6486, 6493, 6505, 6510, 6515, 6521, 6525, 6529, 6533, 6539, 6543, 6553, 6562, 6569, 6581,
        6585, 6594, 6611, 6619, 6629, 6636, 6645, 6649, 6658, 6662, 6670, 6674, 6680, 6697, 6709,
        6722, 6736, 6750, 6754, 6762, 6766, 6774, 6778, 6784, 6797, 6810, 6814, 6820, 6831, 6844,
        6848, 6854, 6865, 6865, 6898, 6902, 6908, 6912, 6920, 6930, 6939, 6946, 6958, 6964, 6972,
        6976, 6980, 6986, 6990, 6996, 7000, 7004, 7010, 7014, 7020, 7024, 7030, 7034, 7041, 7044,
        7051, 7054, 7060, 7066, 7072, 7079, 7082, 7086, 7092, 7096, 7102, 7106, 7113,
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

    const YYLAST_: i32 = 15200;
    const YYEMPTY_: i32 = -2;
    const YYFINAL_: i32 = 3;
    const YYNTOKENS_: i32 = 153;
}

/* Unqualified %code blocks.  */
/* "src/parser/parse.y":71  */

// pre-code

/* "src/parser/parse.rs":15775  */

/* "src/parser/parse.y":7118  */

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
        lexer.command_start = true;

        let builder = Builder::new(
            static_env.clone(),
            context.clone(),
            current_arg_stack.clone(),
            max_numparam_stack.clone(),
            pattern_variables.clone(),
            pattern_hash_keys.clone(),
            diagnostics.clone(),
            version,
        );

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
        self.parse();

        ParserResult {
            ast: self.result,
            tokens: self.tokens,
            diagnostics: self.diagnostics.take_inner(),
            comments: self.yylexer.comments,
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

    fn next_token(&mut self) -> Box<Token> {
        let token = self.yylex();

        self.last_token_type = token.token_type;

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
        if let Some(Node::Begin(crate::nodes::Begin {
            begin_l: None,
            statements,
            ..
        })) = statements.as_deref()
        {
            let end = statements.first()?.expression().end;
            return Some(Loc { begin: end, end });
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
