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
  /* "src/parser/parse.y":346  */
                    {
                        self.yylexer.lex_state.set(EXPR_BEG);
                        self.current_arg_stack.push(None);
                        self.max_numparam_stack.push(true);

                        yyval = Value::None;
                    },


  3 =>  /* program: @1 top_compstmt  */
  /* "src/parser/parse.y":354  */
                    {
                        let top_compstmt =  MaybeNode::from(yystack.owned_value_at(0));
                        self.result = top_compstmt.map(Box::new);
                        yyval = Value::None;

                        self.current_arg_stack.pop();
                        self.max_numparam_stack.pop();
                    },


  4 =>  /* top_compstmt: top_stmts opt_terms  */
  /* "src/parser/parse.y":365  */
                    {
                        // TODO: run void_stmts
                        yyval = Value::MaybeNode(
                            self.builder.compstmt( NodeList::from(yystack.owned_value_at(1)))
                        );
                    },


  5 =>  /* top_stmts: none  */
  /* "src/parser/parse.y":374  */
                    {
                      yyval = Value::NodeList( Box::default() );
                    },


  6 =>  /* top_stmts: top_stmt  */
  /* "src/parser/parse.y":378  */
                    {
                      yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  7 =>  /* top_stmts: top_stmts terms top_stmt  */
  /* "src/parser/parse.y":382  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(2));
                        nodes.push(  Node::from(yystack.owned_value_at(0)) );
                        yyval = Value::NodeList( nodes );
                    },


  8 =>  /* top_stmts: error top_stmt  */
  /* "src/parser/parse.y":388  */
                    {
                      yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  9 =>  /* top_stmt: stmt  */
  /* "src/parser/parse.y":394  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  10 =>  /* top_stmt: "`BEGIN'" begin_block  */
  /* "src/parser/parse.y":398  */
                    {
                        let BeginBlock { begin_t, body, end_t } =  BeginBlock::from(yystack.owned_value_at(0));
                        yyval = Value::Node(
                            self.builder.preexe( Token::from(yystack.owned_value_at(1)), begin_t, body, end_t)
                        );
                    },


  11 =>  /* begin_block: "{ (tLCURLY)" top_compstmt "}"  */
  /* "src/parser/parse.y":407  */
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
  /* "src/parser/parse.y":422  */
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
  /* "src/parser/parse.y":445  */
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
  /* "src/parser/parse.y":467  */
                    {
                        // TODO: run void_stmts
                        yyval = Value::MaybeNode(
                            self.builder.compstmt( NodeList::from(yystack.owned_value_at(1)))
                        );
                    },


  15 =>  /* stmts: none  */
  /* "src/parser/parse.y":476  */
                    {
                        yyval = Value::NodeList( Box::default() );
                    },


  16 =>  /* stmts: stmt_or_begin  */
  /* "src/parser/parse.y":480  */
                    {
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  17 =>  /* stmts: stmts terms stmt_or_begin  */
  /* "src/parser/parse.y":484  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(2));
                        nodes.push(  Node::from(yystack.owned_value_at(0)) );
                        yyval = Value::NodeList(nodes);
                    },


  18 =>  /* stmts: error  */
  /* "src/parser/parse.y":490  */
                    {
                        yyval = Value::NodeList( Box::default() );
                    },


  19 =>  /* stmt_or_begin: stmt  */
  /* "src/parser/parse.y":496  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  20 =>  /* $@2: %empty  */
  /* "src/parser/parse.y":500  */
                    {
                        return self.yyerror(yystack.location_at (0), DiagnosticMessage::BeginNotAtTopLevel {});
                    },


  21 =>  /* stmt_or_begin: "`BEGIN'" $@2 begin_block  */
  /* "src/parser/parse.y":504  */
                    {
                        yyval = Value::None;
                    },


  22 =>  /* @3: %empty  */
  /* "src/parser/parse.y":510  */
                    {
                        self.yylexer.lex_state.set(EXPR_FNAME|EXPR_FITEM);
                        yyval = Value::None;
                    },


  23 =>  /* stmt: "`alias'" fitem @3 fitem  */
  /* "src/parser/parse.y":515  */
                    {
                        yyval = Value::Node(
                            self.builder.alias( Token::from(yystack.owned_value_at(3)),  BoxedNode::from(yystack.owned_value_at(2)),  BoxedNode::from(yystack.owned_value_at(0)))
                        );
                    },


  24 =>  /* stmt: "`alias'" "global variable" "global variable"  */
  /* "src/parser/parse.y":521  */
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
  /* "src/parser/parse.y":532  */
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
  /* "src/parser/parse.y":543  */
                    {
                        return self.yyerror(yystack.location_at (0), DiagnosticMessage::AliasNthRef {});
                    },


  27 =>  /* stmt: "`undef'" undef_list  */
  /* "src/parser/parse.y":547  */
                    {
                        yyval = Value::Node(
                            self.builder.undef_method(
                                 Token::from(yystack.owned_value_at(1)),
                                 NodeList::from(yystack.owned_value_at(0))
                            )
                        )
                    },


  28 =>  /* stmt: stmt "`if' modifier" expr_value  */
  /* "src/parser/parse.y":556  */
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
  /* "src/parser/parse.y":567  */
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
  /* "src/parser/parse.y":578  */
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
  /* "src/parser/parse.y":589  */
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
  /* "src/parser/parse.y":600  */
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
  /* "src/parser/parse.y":620  */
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
  /* "src/parser/parse.y":635  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  35 =>  /* stmt: mlhs "=" command_call  */
  /* "src/parser/parse.y":639  */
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
  /* "src/parser/parse.y":652  */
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
  /* "src/parser/parse.y":669  */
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
  /* "src/parser/parse.y":713  */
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
  /* "src/parser/parse.y":723  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  40 =>  /* command_asgn: lhs "=" command_rhs  */
  /* "src/parser/parse.y":729  */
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
  /* "src/parser/parse.y":739  */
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
  /* "src/parser/parse.y":749  */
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
  /* "src/parser/parse.y":764  */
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
  /* "src/parser/parse.y":781  */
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
  /* "src/parser/parse.y":798  */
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
  /* "src/parser/parse.y":815  */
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
  /* "src/parser/parse.y":832  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  48 =>  /* command_asgn: backref "operator-assignment" command_rhs  */
  /* "src/parser/parse.y":836  */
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
  /* "src/parser/parse.y":848  */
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
  /* "src/parser/parse.y":859  */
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
  /* "src/parser/parse.y":881  */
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
  /* "src/parser/parse.y":902  */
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
  /* "src/parser/parse.y":928  */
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
  /* "src/parser/parse.y":965  */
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
  /* "src/parser/parse.y":988  */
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
  /* "src/parser/parse.y":1029  */
                    {
                        let command_call =  BoxedNode::from(yystack.owned_value_at(0));
                        self.value_expr(&command_call)?;
                        yyval = Value::Node(command_call);
                    },


  57 =>  /* command_rhs: command_call "`rescue' modifier" stmt  */
  /* "src/parser/parse.y":1035  */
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
  /* "src/parser/parse.y":1058  */
                    {
                        let command_asgn =  BoxedNode::from(yystack.owned_value_at(0));
                        if matches!(*command_asgn, Node::OpAsgn(_) | Node::OrAsgn(_) | Node::AndAsgn(_)) {
                            self.builder.since(24, yystack.location_at (0))?;
                        }
                        yyval = Value::Node(command_asgn);
                    },


  59 =>  /* expr: command_call  */
  /* "src/parser/parse.y":1068  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  60 =>  /* expr: expr "`and'" expr  */
  /* "src/parser/parse.y":1072  */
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
  /* "src/parser/parse.y":1083  */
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
  /* "src/parser/parse.y":1094  */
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
  /* "src/parser/parse.y":1105  */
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
  /* "src/parser/parse.y":1116  */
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
  /* "src/parser/parse.y":1132  */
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
  /* "src/parser/parse.y":1149  */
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
  /* "src/parser/parse.y":1165  */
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
  /* "src/parser/parse.y":1182  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  69 =>  /* def_name: fname  */
  /* "src/parser/parse.y":1188  */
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
  /* "src/parser/parse.y":1206  */
                    {
                        yyval = Value::new_defn_head(
                            DefnHead {
                                def_t:  Token::from(yystack.owned_value_at(1)),
                                name_t:  TokenWithContext::from(yystack.owned_value_at(0))
                            }
                        );
                    },


  71 =>  /* @6: %empty  */
  /* "src/parser/parse.y":1217  */
                    {
                        self.yylexer.lex_state.set(EXPR_FNAME);
                        self.context.set_in_argdef(true);
                        yyval = Value::None;
                    },


  72 =>  /* defs_head: k_def singleton dot_or_colon @6 def_name  */
  /* "src/parser/parse.y":1223  */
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
  /* "src/parser/parse.y":1238  */
                    {
                        let expr =  BoxedNode::from(yystack.owned_value_at(0));
                        self.value_expr(&expr)?;
                        yyval = Value::Node(expr);
                    },


  74 =>  /* @7: %empty  */
  /* "src/parser/parse.y":1245  */
                    {
                        self.yylexer.cond.push(true);
                        yyval = Value::None;
                    },


  75 =>  /* expr_value_do: @7 expr_value do  */
  /* "src/parser/parse.y":1250  */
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
  /* "src/parser/parse.y":1264  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  77 =>  /* command_call: block_command  */
  /* "src/parser/parse.y":1268  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  78 =>  /* block_command: block_call  */
  /* "src/parser/parse.y":1274  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  79 =>  /* block_command: block_call call_op2 operation2 command_args  */
  /* "src/parser/parse.y":1278  */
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
  /* "src/parser/parse.y":1293  */
                    {
                        yyval = Value::Context(self.context.dump());
                        self.context.set_in_block(true);
                    },


  81 =>  /* cmd_brace_block: "{ arg" @8 brace_body "}"  */
  /* "src/parser/parse.y":1298  */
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
  /* "src/parser/parse.y":1313  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  83 =>  /* command: fcall command_args  */
  /* "src/parser/parse.y":1319  */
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
  /* "src/parser/parse.y":1332  */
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
  /* "src/parser/parse.y":1354  */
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
  /* "src/parser/parse.y":1367  */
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
  /* "src/parser/parse.y":1389  */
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
  /* "src/parser/parse.y":1402  */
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
  /* "src/parser/parse.y":1424  */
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
  /* "src/parser/parse.y":1436  */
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
  /* "src/parser/parse.y":1448  */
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
  /* "src/parser/parse.y":1460  */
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
  /* "src/parser/parse.y":1472  */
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
  /* "src/parser/parse.y":1486  */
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
  /* "src/parser/parse.y":1496  */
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
  /* "src/parser/parse.y":1508  */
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
  /* "src/parser/parse.y":1518  */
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
  /* "src/parser/parse.y":1530  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  99 =>  /* mlhs_basic: mlhs_head mlhs_item  */
  /* "src/parser/parse.y":1534  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(1));
                        nodes.push(  Node::from(yystack.owned_value_at(0)) );
                        yyval = Value::NodeList(nodes);
                    },


  100 =>  /* mlhs_basic: mlhs_head "*" mlhs_node  */
  /* "src/parser/parse.y":1540  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(2));
                        let mlhs_node = *self.builder.splat( Token::from(yystack.owned_value_at(1)), Some( BoxedNode::from(yystack.owned_value_at(0))));
                        nodes.push(mlhs_node);
                        yyval = Value::NodeList(nodes);
                    },


  101 =>  /* mlhs_basic: mlhs_head "*" mlhs_node "," mlhs_post  */
  /* "src/parser/parse.y":1547  */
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
  /* "src/parser/parse.y":1559  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(1));
                        let splat = *self.builder.splat( Token::from(yystack.owned_value_at(0)), None);
                        nodes.push(splat);
                        yyval = Value::NodeList(nodes);
                    },


  103 =>  /* mlhs_basic: mlhs_head "*" "," mlhs_post  */
  /* "src/parser/parse.y":1566  */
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
  /* "src/parser/parse.y":1578  */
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
  /* "src/parser/parse.y":1591  */
                    {
                        let splat = *self.builder.splat( Token::from(yystack.owned_value_at(3)), Some( BoxedNode::from(yystack.owned_value_at(2))));
                        let mut mlhs_post =  NodeList::from(yystack.owned_value_at(0));

                        let mut nodes = Box::new(Vec::with_capacity(1 + mlhs_post.len()));
                        nodes.push(splat);
                        nodes.append(&mut mlhs_post);

                        yyval = Value::NodeList(nodes);
                    },


  106 =>  /* mlhs_basic: "*"  */
  /* "src/parser/parse.y":1602  */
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
  /* "src/parser/parse.y":1615  */
                    {
                        let splat = *self.builder.splat( Token::from(yystack.owned_value_at(2)), None);
                        let mut mlhs_post =  NodeList::from(yystack.owned_value_at(0));

                        let mut nodes = Box::new(Vec::with_capacity(1 + mlhs_post.len()));
                        nodes.push(splat);
                        nodes.append(&mut mlhs_post);

                        yyval = Value::NodeList(nodes);
                    },


  108 =>  /* mlhs_item: mlhs_node  */
  /* "src/parser/parse.y":1628  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  109 =>  /* mlhs_item: "(" mlhs_inner rparen  */
  /* "src/parser/parse.y":1632  */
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
  /* "src/parser/parse.y":1644  */
                    {
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(1)) ]) );
                    },


  111 =>  /* mlhs_head: mlhs_head mlhs_item ","  */
  /* "src/parser/parse.y":1648  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(2));
                        nodes.push(  Node::from(yystack.owned_value_at(1)) );
                        yyval = Value::NodeList(nodes);
                    },


  112 =>  /* mlhs_post: mlhs_item  */
  /* "src/parser/parse.y":1656  */
                    {
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  113 =>  /* mlhs_post: mlhs_post "," mlhs_item  */
  /* "src/parser/parse.y":1660  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(2));
                        nodes.push(  Node::from(yystack.owned_value_at(0)) );
                        yyval = Value::NodeList(nodes);
                    },


  114 =>  /* mlhs_node: user_variable  */
  /* "src/parser/parse.y":1668  */
                    {
                        yyval = Value::Node(
                            self.builder.assignable( BoxedNode::from(yystack.owned_value_at(0)))?
                        );
                    },


  115 =>  /* mlhs_node: keyword_variable  */
  /* "src/parser/parse.y":1674  */
                    {
                        yyval = Value::Node(
                            self.builder.assignable( BoxedNode::from(yystack.owned_value_at(0)))?
                        );
                    },


  116 =>  /* mlhs_node: primary_value "[ (tLBRACK2)" opt_call_args rbracket  */
  /* "src/parser/parse.y":1680  */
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
  /* "src/parser/parse.y":1691  */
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
  /* "src/parser/parse.y":1706  */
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
  /* "src/parser/parse.y":1716  */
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
  /* "src/parser/parse.y":1731  */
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
  /* "src/parser/parse.y":1743  */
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
  /* "src/parser/parse.y":1754  */
                    {
                        yyval = Value::Node(
                            self.builder.assignable(
                                 BoxedNode::from(yystack.owned_value_at(0))
                            )?
                        );
                    },


  123 =>  /* lhs: user_variable  */
  /* "src/parser/parse.y":1764  */
                    {
                        yyval = Value::Node(
                            self.builder.assignable( BoxedNode::from(yystack.owned_value_at(0)))?
                        );
                    },


  124 =>  /* lhs: keyword_variable  */
  /* "src/parser/parse.y":1770  */
                    {
                        yyval = Value::Node(
                            self.builder.assignable( BoxedNode::from(yystack.owned_value_at(0)))?
                        );
                    },


  125 =>  /* lhs: primary_value "[ (tLBRACK2)" opt_call_args rbracket  */
  /* "src/parser/parse.y":1776  */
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
  /* "src/parser/parse.y":1787  */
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
  /* "src/parser/parse.y":1797  */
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
  /* "src/parser/parse.y":1807  */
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
  /* "src/parser/parse.y":1817  */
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
  /* "src/parser/parse.y":1829  */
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
  /* "src/parser/parse.y":1840  */
                    {
                        yyval = Value::Node(
                            self.builder.assignable(
                                 BoxedNode::from(yystack.owned_value_at(0))
                            )?
                        );
                    },


  132 =>  /* cname: "local variable or method"  */
  /* "src/parser/parse.y":1850  */
                    {
                        return self.yyerror(yystack.location_at (0), DiagnosticMessage::ClassOrModuleNameMustBeConstant {});
                    },


  133 =>  /* cname: "constant"  */
  /* "src/parser/parse.y":1854  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  134 =>  /* cpath: ":: at EXPR_BEG" cname  */
  /* "src/parser/parse.y":1860  */
                    {
                        yyval = Value::Node(
                            self.builder.const_global( Token::from(yystack.owned_value_at(1)),  Token::from(yystack.owned_value_at(0)))
                        );
                    },


  135 =>  /* cpath: cname  */
  /* "src/parser/parse.y":1866  */
                    {
                        yyval = Value::Node(
                            self.builder.const_( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  136 =>  /* cpath: primary_value "::" cname  */
  /* "src/parser/parse.y":1872  */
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
  /* "src/parser/parse.y":1884  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  138 =>  /* fname: "constant"  */
  /* "src/parser/parse.y":1888  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  139 =>  /* fname: "method"  */
  /* "src/parser/parse.y":1892  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  140 =>  /* fname: op  */
  /* "src/parser/parse.y":1896  */
                    {
                        self.yylexer.lex_state.set(EXPR_ENDFN);
                        yyval =  yystack.owned_value_at(0);
                    },


  141 =>  /* fname: reswords  */
  /* "src/parser/parse.y":1901  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  142 =>  /* fitem: fname  */
  /* "src/parser/parse.y":1907  */
                    {
                        yyval = Value::Node(
                            self.builder.symbol_internal( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  143 =>  /* fitem: symbol  */
  /* "src/parser/parse.y":1913  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  144 =>  /* undef_list: fitem  */
  /* "src/parser/parse.y":1919  */
                    {
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  145 =>  /* @9: %empty  */
  /* "src/parser/parse.y":1923  */
                    {
                        self.yylexer.lex_state.set(EXPR_FNAME|EXPR_FITEM);
                        yyval = Value::None;
                    },


  146 =>  /* undef_list: undef_list "," @9 fitem  */
  /* "src/parser/parse.y":1928  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(3));
                        nodes.push(  Node::from(yystack.owned_value_at(0)) );
                        yyval = Value::NodeList(nodes);
                    },


  147 =>  /* op: "|"  */
  /* "src/parser/parse.y":1935  */
                             { yyval =  yystack.owned_value_at(0); },


  148 =>  /* op: "^"  */
  /* "src/parser/parse.y":1936  */
                             { yyval =  yystack.owned_value_at(0); },


  149 =>  /* op: "& (tAMPER2)"  */
  /* "src/parser/parse.y":1937  */
                             { yyval =  yystack.owned_value_at(0); },


  150 =>  /* op: "<=>"  */
  /* "src/parser/parse.y":1938  */
                             { yyval =  yystack.owned_value_at(0); },


  151 =>  /* op: "=="  */
  /* "src/parser/parse.y":1939  */
                             { yyval =  yystack.owned_value_at(0); },


  152 =>  /* op: "==="  */
  /* "src/parser/parse.y":1940  */
                             { yyval =  yystack.owned_value_at(0); },


  153 =>  /* op: "=~"  */
  /* "src/parser/parse.y":1941  */
                             { yyval =  yystack.owned_value_at(0); },


  154 =>  /* op: "!~"  */
  /* "src/parser/parse.y":1942  */
                             { yyval =  yystack.owned_value_at(0); },


  155 =>  /* op: ">"  */
  /* "src/parser/parse.y":1943  */
                             { yyval =  yystack.owned_value_at(0); },


  156 =>  /* op: ">="  */
  /* "src/parser/parse.y":1944  */
                             { yyval =  yystack.owned_value_at(0); },


  157 =>  /* op: "<"  */
  /* "src/parser/parse.y":1945  */
                             { yyval =  yystack.owned_value_at(0); },


  158 =>  /* op: "<="  */
  /* "src/parser/parse.y":1946  */
                             { yyval =  yystack.owned_value_at(0); },


  159 =>  /* op: "!="  */
  /* "src/parser/parse.y":1947  */
                             { yyval =  yystack.owned_value_at(0); },


  160 =>  /* op: "<<"  */
  /* "src/parser/parse.y":1948  */
                             { yyval =  yystack.owned_value_at(0); },


  161 =>  /* op: ">>"  */
  /* "src/parser/parse.y":1949  */
                             { yyval =  yystack.owned_value_at(0); },


  162 =>  /* op: "+"  */
  /* "src/parser/parse.y":1950  */
                             { yyval =  yystack.owned_value_at(0); },


  163 =>  /* op: "-"  */
  /* "src/parser/parse.y":1951  */
                             { yyval =  yystack.owned_value_at(0); },


  164 =>  /* op: "* (tSTAR2)"  */
  /* "src/parser/parse.y":1952  */
                             { yyval =  yystack.owned_value_at(0); },


  165 =>  /* op: "*"  */
  /* "src/parser/parse.y":1953  */
                             { yyval =  yystack.owned_value_at(0); },


  166 =>  /* op: "/"  */
  /* "src/parser/parse.y":1954  */
                             { yyval =  yystack.owned_value_at(0); },


  167 =>  /* op: "%"  */
  /* "src/parser/parse.y":1955  */
                             { yyval =  yystack.owned_value_at(0); },


  168 =>  /* op: "**"  */
  /* "src/parser/parse.y":1956  */
                             { yyval =  yystack.owned_value_at(0); },


  169 =>  /* op: "**arg"  */
  /* "src/parser/parse.y":1957  */
                             { yyval =  yystack.owned_value_at(0); },


  170 =>  /* op: "!"  */
  /* "src/parser/parse.y":1958  */
                             { yyval =  yystack.owned_value_at(0); },


  171 =>  /* op: "~"  */
  /* "src/parser/parse.y":1959  */
                             { yyval =  yystack.owned_value_at(0); },


  172 =>  /* op: "unary+"  */
  /* "src/parser/parse.y":1960  */
                             { yyval =  yystack.owned_value_at(0); },


  173 =>  /* op: "unary-"  */
  /* "src/parser/parse.y":1961  */
                             { yyval =  yystack.owned_value_at(0); },


  174 =>  /* op: "[]"  */
  /* "src/parser/parse.y":1962  */
                             { yyval =  yystack.owned_value_at(0); },


  175 =>  /* op: "[]="  */
  /* "src/parser/parse.y":1963  */
                             { yyval =  yystack.owned_value_at(0); },


  176 =>  /* op: "`"  */
  /* "src/parser/parse.y":1964  */
                             { yyval =  yystack.owned_value_at(0); },


  177 =>  /* reswords: "`__LINE__'"  */
  /* "src/parser/parse.y":1967  */
                                { yyval =  yystack.owned_value_at(0); },


  178 =>  /* reswords: "`__FILE__'"  */
  /* "src/parser/parse.y":1968  */
                                { yyval =  yystack.owned_value_at(0); },


  179 =>  /* reswords: "`__ENCODING__'"  */
  /* "src/parser/parse.y":1969  */
                                { yyval =  yystack.owned_value_at(0); },


  180 =>  /* reswords: "`BEGIN'"  */
  /* "src/parser/parse.y":1970  */
                                { yyval =  yystack.owned_value_at(0); },


  181 =>  /* reswords: "`END'"  */
  /* "src/parser/parse.y":1971  */
                                { yyval =  yystack.owned_value_at(0); },


  182 =>  /* reswords: "`alias'"  */
  /* "src/parser/parse.y":1972  */
                                { yyval =  yystack.owned_value_at(0); },


  183 =>  /* reswords: "`and'"  */
  /* "src/parser/parse.y":1973  */
                                { yyval =  yystack.owned_value_at(0); },


  184 =>  /* reswords: "`begin'"  */
  /* "src/parser/parse.y":1974  */
                                { yyval =  yystack.owned_value_at(0); },


  185 =>  /* reswords: "`break'"  */
  /* "src/parser/parse.y":1975  */
                                { yyval =  yystack.owned_value_at(0); },


  186 =>  /* reswords: "`case'"  */
  /* "src/parser/parse.y":1976  */
                                { yyval =  yystack.owned_value_at(0); },


  187 =>  /* reswords: "`class'"  */
  /* "src/parser/parse.y":1977  */
                                { yyval =  yystack.owned_value_at(0); },


  188 =>  /* reswords: "`def'"  */
  /* "src/parser/parse.y":1978  */
                                { yyval =  yystack.owned_value_at(0); },


  189 =>  /* reswords: "`defined?'"  */
  /* "src/parser/parse.y":1979  */
                                { yyval =  yystack.owned_value_at(0); },


  190 =>  /* reswords: "`do'"  */
  /* "src/parser/parse.y":1980  */
                                { yyval =  yystack.owned_value_at(0); },


  191 =>  /* reswords: "`else'"  */
  /* "src/parser/parse.y":1981  */
                                { yyval =  yystack.owned_value_at(0); },


  192 =>  /* reswords: "`elsif'"  */
  /* "src/parser/parse.y":1982  */
                                { yyval =  yystack.owned_value_at(0); },


  193 =>  /* reswords: "`end'"  */
  /* "src/parser/parse.y":1983  */
                                { yyval =  yystack.owned_value_at(0); },


  194 =>  /* reswords: "`ensure'"  */
  /* "src/parser/parse.y":1984  */
                                { yyval =  yystack.owned_value_at(0); },


  195 =>  /* reswords: "`false'"  */
  /* "src/parser/parse.y":1985  */
                                { yyval =  yystack.owned_value_at(0); },


  196 =>  /* reswords: "`for'"  */
  /* "src/parser/parse.y":1986  */
                                { yyval =  yystack.owned_value_at(0); },


  197 =>  /* reswords: "`in'"  */
  /* "src/parser/parse.y":1987  */
                                { yyval =  yystack.owned_value_at(0); },


  198 =>  /* reswords: "`module'"  */
  /* "src/parser/parse.y":1988  */
                                { yyval =  yystack.owned_value_at(0); },


  199 =>  /* reswords: "`next'"  */
  /* "src/parser/parse.y":1989  */
                                { yyval =  yystack.owned_value_at(0); },


  200 =>  /* reswords: "`nil'"  */
  /* "src/parser/parse.y":1990  */
                                { yyval =  yystack.owned_value_at(0); },


  201 =>  /* reswords: "`not'"  */
  /* "src/parser/parse.y":1991  */
                                { yyval =  yystack.owned_value_at(0); },


  202 =>  /* reswords: "`or'"  */
  /* "src/parser/parse.y":1992  */
                                { yyval =  yystack.owned_value_at(0); },


  203 =>  /* reswords: "`redo'"  */
  /* "src/parser/parse.y":1993  */
                                { yyval =  yystack.owned_value_at(0); },


  204 =>  /* reswords: "`rescue'"  */
  /* "src/parser/parse.y":1994  */
                                { yyval =  yystack.owned_value_at(0); },


  205 =>  /* reswords: "`retry'"  */
  /* "src/parser/parse.y":1995  */
                                { yyval =  yystack.owned_value_at(0); },


  206 =>  /* reswords: "`return'"  */
  /* "src/parser/parse.y":1996  */
                                { yyval =  yystack.owned_value_at(0); },


  207 =>  /* reswords: "`self'"  */
  /* "src/parser/parse.y":1997  */
                                { yyval =  yystack.owned_value_at(0); },


  208 =>  /* reswords: "`super'"  */
  /* "src/parser/parse.y":1998  */
                                { yyval =  yystack.owned_value_at(0); },


  209 =>  /* reswords: "`then'"  */
  /* "src/parser/parse.y":1999  */
                                { yyval =  yystack.owned_value_at(0); },


  210 =>  /* reswords: "`true'"  */
  /* "src/parser/parse.y":2000  */
                                { yyval =  yystack.owned_value_at(0); },


  211 =>  /* reswords: "`undef'"  */
  /* "src/parser/parse.y":2001  */
                                { yyval =  yystack.owned_value_at(0); },


  212 =>  /* reswords: "`when'"  */
  /* "src/parser/parse.y":2002  */
                                { yyval =  yystack.owned_value_at(0); },


  213 =>  /* reswords: "`yield'"  */
  /* "src/parser/parse.y":2003  */
                                { yyval =  yystack.owned_value_at(0); },


  214 =>  /* reswords: "`if'"  */
  /* "src/parser/parse.y":2004  */
                                { yyval =  yystack.owned_value_at(0); },


  215 =>  /* reswords: "`unless'"  */
  /* "src/parser/parse.y":2005  */
                                { yyval =  yystack.owned_value_at(0); },


  216 =>  /* reswords: "`while'"  */
  /* "src/parser/parse.y":2006  */
                                { yyval =  yystack.owned_value_at(0); },


  217 =>  /* reswords: "`until'"  */
  /* "src/parser/parse.y":2007  */
                                { yyval =  yystack.owned_value_at(0); },


  218 =>  /* arg: lhs "=" arg_rhs  */
  /* "src/parser/parse.y":2011  */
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
  /* "src/parser/parse.y":2021  */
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
  /* "src/parser/parse.y":2031  */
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
  /* "src/parser/parse.y":2046  */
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
  /* "src/parser/parse.y":2063  */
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
  /* "src/parser/parse.y":2080  */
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
  /* "src/parser/parse.y":2097  */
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
  /* "src/parser/parse.y":2114  */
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
  /* "src/parser/parse.y":2130  */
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
  /* "src/parser/parse.y":2140  */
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
  /* "src/parser/parse.y":2156  */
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
  /* "src/parser/parse.y":2172  */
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
  /* "src/parser/parse.y":2186  */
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
  /* "src/parser/parse.y":2200  */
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
  /* "src/parser/parse.y":2213  */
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
  /* "src/parser/parse.y":2226  */
                    {
                        yyval = Value::Node(
                            self.builder.binary_op( BoxedNode::from(yystack.owned_value_at(2)),  Token::from(yystack.owned_value_at(1)),  BoxedNode::from(yystack.owned_value_at(0)))?
                        );
                    },


  234 =>  /* arg: arg "-" arg  */
  /* "src/parser/parse.y":2232  */
                    {
                        yyval = Value::Node(
                            self.builder.binary_op( BoxedNode::from(yystack.owned_value_at(2)),  Token::from(yystack.owned_value_at(1)),  BoxedNode::from(yystack.owned_value_at(0)))?
                        );
                    },


  235 =>  /* arg: arg "* (tSTAR2)" arg  */
  /* "src/parser/parse.y":2238  */
                    {
                        yyval = Value::Node(
                            self.builder.binary_op( BoxedNode::from(yystack.owned_value_at(2)),  Token::from(yystack.owned_value_at(1)),  BoxedNode::from(yystack.owned_value_at(0)))?
                        );
                    },


  236 =>  /* arg: arg "/" arg  */
  /* "src/parser/parse.y":2244  */
                    {
                        yyval = Value::Node(
                            self.builder.binary_op( BoxedNode::from(yystack.owned_value_at(2)),  Token::from(yystack.owned_value_at(1)),  BoxedNode::from(yystack.owned_value_at(0)))?
                        );
                    },


  237 =>  /* arg: arg "%" arg  */
  /* "src/parser/parse.y":2250  */
                    {
                        yyval = Value::Node(
                            self.builder.binary_op( BoxedNode::from(yystack.owned_value_at(2)),  Token::from(yystack.owned_value_at(1)),  BoxedNode::from(yystack.owned_value_at(0)))?
                        );
                    },


  238 =>  /* arg: arg "**" arg  */
  /* "src/parser/parse.y":2256  */
                    {
                        yyval = Value::Node(
                            self.builder.binary_op( BoxedNode::from(yystack.owned_value_at(2)),  Token::from(yystack.owned_value_at(1)),  BoxedNode::from(yystack.owned_value_at(0)))?
                        );
                    },


  239 =>  /* arg: tUMINUS_NUM simple_numeric "**" arg  */
  /* "src/parser/parse.y":2262  */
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
  /* "src/parser/parse.y":2275  */
                    {
                        yyval = Value::Node(
                            self.builder.unary_op(
                                 Token::from(yystack.owned_value_at(1)),
                                 BoxedNode::from(yystack.owned_value_at(0))
                            )?
                        );
                    },


  241 =>  /* arg: "unary-" arg  */
  /* "src/parser/parse.y":2284  */
                    {
                        yyval = Value::Node(
                            self.builder.unary_op(
                                 Token::from(yystack.owned_value_at(1)),
                                 BoxedNode::from(yystack.owned_value_at(0))
                            )?
                        );
                    },


  242 =>  /* arg: arg "|" arg  */
  /* "src/parser/parse.y":2293  */
                    {
                        yyval = Value::Node(
                            self.builder.binary_op( BoxedNode::from(yystack.owned_value_at(2)),  Token::from(yystack.owned_value_at(1)),  BoxedNode::from(yystack.owned_value_at(0)))?
                        );
                    },


  243 =>  /* arg: arg "^" arg  */
  /* "src/parser/parse.y":2299  */
                    {
                        yyval = Value::Node(
                            self.builder.binary_op( BoxedNode::from(yystack.owned_value_at(2)),  Token::from(yystack.owned_value_at(1)),  BoxedNode::from(yystack.owned_value_at(0)))?
                        );
                    },


  244 =>  /* arg: arg "& (tAMPER2)" arg  */
  /* "src/parser/parse.y":2305  */
                    {
                        yyval = Value::Node(
                            self.builder.binary_op( BoxedNode::from(yystack.owned_value_at(2)),  Token::from(yystack.owned_value_at(1)),  BoxedNode::from(yystack.owned_value_at(0)))?
                        );
                    },


  245 =>  /* arg: arg "<=>" arg  */
  /* "src/parser/parse.y":2311  */
                    {
                        yyval = Value::Node(
                            self.builder.binary_op( BoxedNode::from(yystack.owned_value_at(2)),  Token::from(yystack.owned_value_at(1)),  BoxedNode::from(yystack.owned_value_at(0)))?
                        );
                    },


  246 =>  /* arg: rel_expr  */
  /* "src/parser/parse.y":2317  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  247 =>  /* arg: arg "==" arg  */
  /* "src/parser/parse.y":2321  */
                    {
                        yyval = Value::Node(
                            self.builder.binary_op( BoxedNode::from(yystack.owned_value_at(2)),  Token::from(yystack.owned_value_at(1)),  BoxedNode::from(yystack.owned_value_at(0)))?
                        );
                    },


  248 =>  /* arg: arg "===" arg  */
  /* "src/parser/parse.y":2327  */
                    {
                        yyval = Value::Node(
                            self.builder.binary_op( BoxedNode::from(yystack.owned_value_at(2)),  Token::from(yystack.owned_value_at(1)),  BoxedNode::from(yystack.owned_value_at(0)))?
                        );
                    },


  249 =>  /* arg: arg "!=" arg  */
  /* "src/parser/parse.y":2333  */
                    {
                        yyval = Value::Node(
                            self.builder.binary_op( BoxedNode::from(yystack.owned_value_at(2)),  Token::from(yystack.owned_value_at(1)),  BoxedNode::from(yystack.owned_value_at(0)))?
                        );
                    },


  250 =>  /* arg: arg "=~" arg  */
  /* "src/parser/parse.y":2339  */
                    {
                        yyval = Value::Node(
                            self.builder.match_op( BoxedNode::from(yystack.owned_value_at(2)),  Token::from(yystack.owned_value_at(1)),  BoxedNode::from(yystack.owned_value_at(0)))?
                        );
                    },


  251 =>  /* arg: arg "!~" arg  */
  /* "src/parser/parse.y":2345  */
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
  /* "src/parser/parse.y":2355  */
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
  /* "src/parser/parse.y":2366  */
                    {
                        yyval = Value::Node(
                            self.builder.unary_op(
                                 Token::from(yystack.owned_value_at(1)),
                                 BoxedNode::from(yystack.owned_value_at(0))
                            )?
                        );
                    },


  254 =>  /* arg: arg "<<" arg  */
  /* "src/parser/parse.y":2375  */
                    {
                        yyval = Value::Node(
                            self.builder.binary_op( BoxedNode::from(yystack.owned_value_at(2)),  Token::from(yystack.owned_value_at(1)),  BoxedNode::from(yystack.owned_value_at(0)))?
                        );
                    },


  255 =>  /* arg: arg ">>" arg  */
  /* "src/parser/parse.y":2381  */
                    {
                        yyval = Value::Node(
                            self.builder.binary_op( BoxedNode::from(yystack.owned_value_at(2)),  Token::from(yystack.owned_value_at(1)),  BoxedNode::from(yystack.owned_value_at(0)))?
                        );
                    },


  256 =>  /* arg: arg "&&" arg  */
  /* "src/parser/parse.y":2387  */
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
  /* "src/parser/parse.y":2398  */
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
  /* "src/parser/parse.y":2409  */
                    {
                        self.context.set_in_defined(true);
                        yyval = Value::None;
                    },


  259 =>  /* arg: "`defined?'" opt_nl @10 arg  */
  /* "src/parser/parse.y":2414  */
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
  /* "src/parser/parse.y":2427  */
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
  /* "src/parser/parse.y":2442  */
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
  /* "src/parser/parse.y":2463  */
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
  /* "src/parser/parse.y":2484  */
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
  /* "src/parser/parse.y":2521  */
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
  /* "src/parser/parse.y":2544  */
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
  /* "src/parser/parse.y":2583  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  267 =>  /* relop: ">"  */
  /* "src/parser/parse.y":2589  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  268 =>  /* relop: "<"  */
  /* "src/parser/parse.y":2593  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  269 =>  /* relop: ">="  */
  /* "src/parser/parse.y":2597  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  270 =>  /* relop: "<="  */
  /* "src/parser/parse.y":2601  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  271 =>  /* rel_expr: arg relop arg  */
  /* "src/parser/parse.y":2607  */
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
  /* "src/parser/parse.y":2617  */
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
  /* "src/parser/parse.y":2634  */
                    {
                        let arg =  BoxedNode::from(yystack.owned_value_at(0));
                        self.value_expr(&arg)?;
                        yyval = Value::Node(arg);
                    },


  274 =>  /* aref_args: none  */
  /* "src/parser/parse.y":2642  */
                    {
                        yyval = Value::NodeList( Box::default() );
                    },


  275 =>  /* aref_args: args trailer  */
  /* "src/parser/parse.y":2646  */
                    {
                        yyval =  yystack.owned_value_at(1);
                    },


  276 =>  /* aref_args: args "," assocs trailer  */
  /* "src/parser/parse.y":2650  */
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
  /* "src/parser/parse.y":2662  */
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
  /* "src/parser/parse.y":2678  */
                    {
                        let arg =  BoxedNode::from(yystack.owned_value_at(0));
                        self.value_expr(&arg)?;
                        yyval = Value::Node(arg);
                    },


  279 =>  /* arg_rhs: arg "`rescue' modifier" arg  */
  /* "src/parser/parse.y":2684  */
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
  /* "src/parser/parse.y":2709  */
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
  /* "src/parser/parse.y":2719  */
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
  /* "src/parser/parse.y":2730  */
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
  /* "src/parser/parse.y":2751  */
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
  /* "src/parser/parse.y":2767  */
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
  /* "src/parser/parse.y":2777  */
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
  /* "src/parser/parse.y":2790  */
                    {
                        yyval = Value::NodeList( Box::default() );
                    },


  287 =>  /* opt_call_args: call_args  */
  /* "src/parser/parse.y":2794  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  288 =>  /* opt_call_args: args ","  */
  /* "src/parser/parse.y":2798  */
                    {
                        yyval =  yystack.owned_value_at(1);
                    },


  289 =>  /* opt_call_args: args "," assocs ","  */
  /* "src/parser/parse.y":2802  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(3));
                        let pair = *self.builder.associate(None,  NodeList::from(yystack.owned_value_at(1)), None);
                        nodes.push(pair);
                        yyval = Value::NodeList(nodes);
                    },


  290 =>  /* opt_call_args: assocs ","  */
  /* "src/parser/parse.y":2809  */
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
  /* "src/parser/parse.y":2825  */
                    {
                        let command =  Node::from(yystack.owned_value_at(0));
                        self.value_expr(&command)?;
                        yyval = Value::NodeList( Box::new(vec![ command ]) );
                    },


  292 =>  /* call_args: endless_command_def  */
  /* "src/parser/parse.y":2831  */
                    {
                        self.builder.since(40, yystack.location_at (0))?;
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  293 =>  /* call_args: args opt_block_arg  */
  /* "src/parser/parse.y":2836  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(1));
                        nodes.append(&mut  NodeList::from(yystack.owned_value_at(0)));

                        yyval = Value::NodeList(nodes);
                    },


  294 =>  /* call_args: assocs opt_block_arg  */
  /* "src/parser/parse.y":2843  */
                    {
                        let hash = *self.builder.associate(None,  NodeList::from(yystack.owned_value_at(1)), None);
                        let mut opt_block_arg =  NodeList::from(yystack.owned_value_at(0));

                        let mut nodes = Box::new(Vec::with_capacity(1 + opt_block_arg.len()));
                        nodes.push(hash);
                        nodes.append(&mut opt_block_arg);

                        yyval = Value::NodeList(nodes);
                    },


  295 =>  /* call_args: args "," assocs opt_block_arg  */
  /* "src/parser/parse.y":2854  */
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
  /* "src/parser/parse.y":2866  */
                    {
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  297 =>  /* @11: %empty  */
  /* "src/parser/parse.y":2871  */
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
  /* "src/parser/parse.y":2888  */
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
  /* "src/parser/parse.y":2904  */
                    {
                        yyval = Value::Node(
                            self.builder.block_pass(
                                 Token::from(yystack.owned_value_at(1)),
                                Some( BoxedNode::from(yystack.owned_value_at(0)))
                            )
                        );
                    },


  300 =>  /* block_arg: "&"  */
  /* "src/parser/parse.y":2913  */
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
  /* "src/parser/parse.y":2929  */
                    {
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  302 =>  /* opt_block_arg: none  */
  /* "src/parser/parse.y":2933  */
                    {
                        yyval = Value::NodeList( Box::default() );
                    },


  303 =>  /* args: arg_value  */
  /* "src/parser/parse.y":2939  */
                    {
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  304 =>  /* args: "*" arg_value  */
  /* "src/parser/parse.y":2943  */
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
  /* "src/parser/parse.y":2956  */
                    {
                        yyval = Value::NodeList(
                            Box::new(
                                vec![ *self.builder.forwarded_restarg( Token::from(yystack.owned_value_at(0)))? ]
                            )
                        );
                    },


  306 =>  /* args: args "," arg_value  */
  /* "src/parser/parse.y":2964  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(2));
                        nodes.push(  Node::from(yystack.owned_value_at(0)) );
                        yyval = Value::NodeList(nodes);
                    },


  307 =>  /* args: args "," "*" arg_value  */
  /* "src/parser/parse.y":2970  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(3));
                        let splat = *self.builder.splat( Token::from(yystack.owned_value_at(1)), Some( BoxedNode::from(yystack.owned_value_at(0))));
                        nodes.push(splat);
                        yyval = Value::NodeList(nodes);
                    },


  308 =>  /* args: args "," "*"  */
  /* "src/parser/parse.y":2977  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(2));
                        nodes.push(*self.builder.forwarded_restarg( Token::from(yystack.owned_value_at(0)))?);
                        yyval = Value::NodeList(nodes);
                    },


  309 =>  /* mrhs_arg: mrhs  */
  /* "src/parser/parse.y":2985  */
                    {
                        yyval = Value::Node(
                            self.builder.array(None,  NodeList::from(yystack.owned_value_at(0)), None)
                        );
                    },


  310 =>  /* mrhs_arg: arg_value  */
  /* "src/parser/parse.y":2991  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  311 =>  /* mrhs: args "," arg_value  */
  /* "src/parser/parse.y":2997  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(2));
                        nodes.push(  Node::from(yystack.owned_value_at(0)) );
                        yyval = Value::NodeList(nodes);
                    },


  312 =>  /* mrhs: args "," "*" arg_value  */
  /* "src/parser/parse.y":3003  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(3));
                        nodes.push(
                            *self.builder.splat( Token::from(yystack.owned_value_at(1)), Some( BoxedNode::from(yystack.owned_value_at(0))))
                        );
                        yyval = Value::NodeList(nodes);
                    },


  313 =>  /* mrhs: "*" arg_value  */
  /* "src/parser/parse.y":3011  */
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
  /* "src/parser/parse.y":3026  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  315 =>  /* primary: strings  */
  /* "src/parser/parse.y":3030  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  316 =>  /* primary: xstring  */
  /* "src/parser/parse.y":3034  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  317 =>  /* primary: regexp  */
  /* "src/parser/parse.y":3038  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  318 =>  /* primary: words  */
  /* "src/parser/parse.y":3042  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  319 =>  /* primary: qwords  */
  /* "src/parser/parse.y":3046  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  320 =>  /* primary: symbols  */
  /* "src/parser/parse.y":3050  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  321 =>  /* primary: qsymbols  */
  /* "src/parser/parse.y":3054  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  322 =>  /* primary: var_ref  */
  /* "src/parser/parse.y":3058  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  323 =>  /* primary: backref  */
  /* "src/parser/parse.y":3062  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  324 =>  /* primary: "method"  */
  /* "src/parser/parse.y":3066  */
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
  /* "src/parser/parse.y":3079  */
                    {
                        yyval = Value::Cmdarg(self.yylexer.enter_cmdarg());
                    },


  326 =>  /* primary: k_begin @12 bodystmt k_end  */
  /* "src/parser/parse.y":3084  */
                    {
                        self.yylexer.leave_cmdarg( Cmdarg::from(yystack.owned_value_at(2)));

                        yyval = Value::Node(
                            self.builder.begin_keyword( Token::from(yystack.owned_value_at(3)),  MaybeBoxedNode::from(yystack.owned_value_at(1)),  Token::from(yystack.owned_value_at(0)))
                        );
                    },


  327 =>  /* primary: "( arg" ")"  */
  /* "src/parser/parse.y":3092  */
                    {
                        self.yylexer.lex_state.set(EXPR_ENDARG);
                        yyval = Value::Node(self.builder.begin( Token::from(yystack.owned_value_at(1)), None,  Token::from(yystack.owned_value_at(0))));
                    },


  328 =>  /* @13: %empty  */
  /* "src/parser/parse.y":3096  */
                                                       { self.yylexer.lex_state.set(EXPR_ENDARG); yyval = Value::None; },


  329 =>  /* primary: "( arg" paren_arg_start compstmt @13 ")"  */
  /* "src/parser/parse.y":3097  */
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
  /* "src/parser/parse.y":3117  */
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
  /* "src/parser/parse.y":3127  */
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
  /* "src/parser/parse.y":3137  */
                    {
                        yyval = Value::Node(
                            self.builder.const_global( Token::from(yystack.owned_value_at(1)),  Token::from(yystack.owned_value_at(0)))
                        );
                    },


  333 =>  /* primary: "[" aref_args "]"  */
  /* "src/parser/parse.y":3143  */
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
  /* "src/parser/parse.y":3153  */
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
  /* "src/parser/parse.y":3163  */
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
  /* "src/parser/parse.y":3175  */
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
  /* "src/parser/parse.y":3187  */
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
  /* "src/parser/parse.y":3200  */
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
  /* "src/parser/parse.y":3212  */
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
  /* "src/parser/parse.y":3224  */
                    {
                        self.context.set_in_defined(true);
                        yyval = Value::None;
                    },


  341 =>  /* primary: "`defined?'" opt_nl "( (tLPAREN2)" @14 expr rparen  */
  /* "src/parser/parse.y":3229  */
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
  /* "src/parser/parse.y":3242  */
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
  /* "src/parser/parse.y":3253  */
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
  /* "src/parser/parse.y":3264  */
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
  /* "src/parser/parse.y":3286  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  346 =>  /* primary: method_call brace_block  */
  /* "src/parser/parse.y":3290  */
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
  /* "src/parser/parse.y":3307  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  348 =>  /* primary: k_if expr_value then compstmt if_tail k_end  */
  /* "src/parser/parse.y":3314  */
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
  /* "src/parser/parse.y":3333  */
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
  /* "src/parser/parse.y":3351  */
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
  /* "src/parser/parse.y":3367  */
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
  /* "src/parser/parse.y":3381  */
                    {
                        // TODO: there's a warning that wq/parser doesn't trigger,
                        // search for `p->case_labels`
                        yyval = Value::None;
                    },


  353 =>  /* primary: k_case expr_value opt_terms @15 case_body k_end  */
  /* "src/parser/parse.y":3388  */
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
  /* "src/parser/parse.y":3404  */
                    {
                        // TODO: there's a warning that wq/parser doesn't trigger,
                        // search for `p->case_labels`
                        yyval = Value::None;
                    },


  355 =>  /* primary: k_case opt_terms @16 case_body k_end  */
  /* "src/parser/parse.y":3411  */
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
  /* "src/parser/parse.y":3429  */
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
  /* "src/parser/parse.y":3447  */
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
  /* "src/parser/parse.y":3462  */
                    {
                        self.local_push();
                        self.context.set_in_class(true);
                        yyval = Value::None;
                    },


  359 =>  /* primary: k_class cpath superclass @17 bodystmt k_end  */
  /* "src/parser/parse.y":3469  */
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
  /* "src/parser/parse.y":3492  */
                    {
                        let in_class = self.version >= 34 && !self.context.in_def();
                        self.context.set_in_def(false);
                        self.context.set_in_class(in_class);
                        self.local_push();
                        yyval = Value::None;
                    },


  361 =>  /* primary: k_class "<<" expr @18 term bodystmt k_end  */
  /* "src/parser/parse.y":3502  */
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
  /* "src/parser/parse.y":3519  */
                    {
                        self.local_push();
                        self.context.set_in_class(true);
                        yyval = Value::None;
                    },


  363 =>  /* primary: k_module cpath @19 bodystmt k_end  */
  /* "src/parser/parse.y":3526  */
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
  /* "src/parser/parse.y":3545  */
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
  /* "src/parser/parse.y":3564  */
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
  /* "src/parser/parse.y":3585  */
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
  /* "src/parser/parse.y":3597  */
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
  /* "src/parser/parse.y":3609  */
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
  /* "src/parser/parse.y":3621  */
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
  /* "src/parser/parse.y":3635  */
                    {
                        let primary =  BoxedNode::from(yystack.owned_value_at(0));
                        self.value_expr(&primary)?;
                        yyval = Value::Node(primary);
                    },


  371 =>  /* k_begin: "`begin'"  */
  /* "src/parser/parse.y":3643  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  372 =>  /* k_if: "`if'"  */
  /* "src/parser/parse.y":3649  */
                    {
                        self.warn_eol(yystack.location_at (0), "if");
                        yyval =  yystack.owned_value_at(0);
                    },


  373 =>  /* k_unless: "`unless'"  */
  /* "src/parser/parse.y":3656  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  374 =>  /* k_while: "`while'"  */
  /* "src/parser/parse.y":3662  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  375 =>  /* k_until: "`until'"  */
  /* "src/parser/parse.y":3668  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  376 =>  /* k_case: "`case'"  */
  /* "src/parser/parse.y":3674  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  377 =>  /* k_for: "`for'"  */
  /* "src/parser/parse.y":3680  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  378 =>  /* k_class: "`class'"  */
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


  379 =>  /* k_module: "`module'"  */
  /* "src/parser/parse.y":3699  */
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
  /* "src/parser/parse.y":3712  */
                    {
                        yyval =  yystack.owned_value_at(0);
                        self.context.set_in_argdef(true);
                    },


  381 =>  /* k_do: "`do'"  */
  /* "src/parser/parse.y":3719  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  382 =>  /* k_do_block: "`do' for block"  */
  /* "src/parser/parse.y":3725  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  383 =>  /* k_rescue: "`rescue'"  */
  /* "src/parser/parse.y":3731  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  384 =>  /* k_ensure: "`ensure'"  */
  /* "src/parser/parse.y":3737  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  385 =>  /* k_when: "`when'"  */
  /* "src/parser/parse.y":3743  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  386 =>  /* k_else: "`else'"  */
  /* "src/parser/parse.y":3749  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  387 =>  /* k_elsif: "`elsif'"  */
  /* "src/parser/parse.y":3755  */
                    {
                        self.warn_eol(yystack.location_at (0), "elsif");
                        yyval =  yystack.owned_value_at(0);
                    },


  388 =>  /* k_end: "`end'"  */
  /* "src/parser/parse.y":3762  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  389 =>  /* k_return: "`return'"  */
  /* "src/parser/parse.y":3768  */
                    {
                        if self.version >= 25 && self.context.in_class() && !self.context.in_def() && !(self.context.in_block() || self.context.in_lambda()) {
                            return self.yyerror(yystack.location_at (0), DiagnosticMessage::InvalidReturnInClassOrModuleBody {});
                        }
                        yyval =  yystack.owned_value_at(0);
                    },


  390 =>  /* then: term  */
  /* "src/parser/parse.y":3777  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  391 =>  /* then: "`then'"  */
  /* "src/parser/parse.y":3781  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  392 =>  /* then: term "`then'"  */
  /* "src/parser/parse.y":3785  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  393 =>  /* do: term  */
  /* "src/parser/parse.y":3791  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  394 =>  /* do: "`do' for condition"  */
  /* "src/parser/parse.y":3795  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  395 =>  /* if_tail: opt_else  */
  /* "src/parser/parse.y":3801  */
                    {
                        let (keyword_t, body) =  OptElse::from(yystack.owned_value_at(0)).map(|else_| (Some(else_.else_t), else_.body)).unwrap_or_else(|| (None, None));
                        yyval = Value::new_if_tail(IfTail { keyword_t, body });
                    },


  396 =>  /* if_tail: k_elsif expr_value then compstmt if_tail  */
  /* "src/parser/parse.y":3808  */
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
  /* "src/parser/parse.y":3833  */
                    {
                        yyval = Value::new_opt_else(None);
                    },


  398 =>  /* opt_else: k_else compstmt  */
  /* "src/parser/parse.y":3837  */
                    {
                        let else_t =  Token::from(yystack.owned_value_at(1));
                        let body   =  MaybeBoxedNode::from(yystack.owned_value_at(0));
                        yyval = Value::new_opt_else(Some(Else { else_t, body }));
                    },


  399 =>  /* for_var: lhs  */
  /* "src/parser/parse.y":3845  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  400 =>  /* for_var: mlhs  */
  /* "src/parser/parse.y":3849  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  401 =>  /* f_marg: f_norm_arg  */
  /* "src/parser/parse.y":3855  */
                    {
                        yyval = Value::Node(
                            self.builder.arg( Token::from(yystack.owned_value_at(0)))?
                        );
                    },


  402 =>  /* f_marg: "(" f_margs rparen  */
  /* "src/parser/parse.y":3861  */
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
  /* "src/parser/parse.y":3873  */
                    {
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  404 =>  /* f_marg_list: f_marg_list "," f_marg  */
  /* "src/parser/parse.y":3877  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(2));
                        nodes.push(  Node::from(yystack.owned_value_at(0)) );
                        yyval = Value::NodeList(nodes);
                    },


  405 =>  /* f_margs: f_marg_list  */
  /* "src/parser/parse.y":3885  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  406 =>  /* f_margs: f_marg_list "," f_rest_marg  */
  /* "src/parser/parse.y":3889  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(2));
                        nodes.push(  Node::from(yystack.owned_value_at(0)) );
                        yyval = Value::NodeList(nodes);
                    },


  407 =>  /* f_margs: f_marg_list "," f_rest_marg "," f_marg_list  */
  /* "src/parser/parse.y":3895  */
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
  /* "src/parser/parse.y":3907  */
                    {
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  409 =>  /* f_margs: f_rest_marg "," f_marg_list  */
  /* "src/parser/parse.y":3911  */
                    {
                        let f_rest_marg =  Node::from(yystack.owned_value_at(2));
                        let mut f_marg_list =  NodeList::from(yystack.owned_value_at(0));

                        let mut nodes = Box::new( Vec::with_capacity(1 + f_marg_list.len()) );
                        nodes.push(f_rest_marg);
                        nodes.append(&mut f_marg_list);

                        yyval = Value::NodeList(nodes);
                    },


  410 =>  /* f_rest_marg: "*" f_norm_arg  */
  /* "src/parser/parse.y":3924  */
                    {
                        yyval = Value::Node(
                            self.builder.restarg( Token::from(yystack.owned_value_at(1)), Some( Token::from(yystack.owned_value_at(0))))?
                        );
                    },


  411 =>  /* f_rest_marg: "*"  */
  /* "src/parser/parse.y":3930  */
                    {
                        yyval = Value::Node(
                            self.builder.restarg( Token::from(yystack.owned_value_at(0)), None)?
                        );
                    },


  412 =>  /* f_any_kwrest: f_kwrest  */
  /* "src/parser/parse.y":3938  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  413 =>  /* f_any_kwrest: f_no_kwarg  */
  /* "src/parser/parse.y":3942  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  414 =>  /* @20: %empty  */
  /* "src/parser/parse.y":3947  */
                    {
                        self.context.set_in_argdef(false);
                        yyval = Value::None;
                    },


  415 =>  /* f_eq: @20 "="  */
  /* "src/parser/parse.y":3952  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  416 =>  /* block_args_tail: f_block_kwarg "," f_kwrest opt_f_block_arg  */
  /* "src/parser/parse.y":3958  */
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
  /* "src/parser/parse.y":3970  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(1));
                        nodes.append(&mut  NodeList::from(yystack.owned_value_at(0)));

                        yyval = Value::NodeList(nodes);
                    },


  418 =>  /* block_args_tail: f_any_kwrest opt_f_block_arg  */
  /* "src/parser/parse.y":3977  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(1));
                        nodes.append(&mut  NodeList::from(yystack.owned_value_at(0)));

                        yyval = Value::NodeList(nodes);
                    },


  419 =>  /* block_args_tail: f_block_arg  */
  /* "src/parser/parse.y":3984  */
                    {
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  420 =>  /* opt_block_args_tail: "," block_args_tail  */
  /* "src/parser/parse.y":3991  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  421 =>  /* opt_block_args_tail: %empty  */
  /* "src/parser/parse.y":3995  */
                    {
                        yyval = Value::NodeList( Box::default() );
                    },


  422 =>  /* excessed_comma: ","  */
  /* "src/parser/parse.y":4001  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  423 =>  /* block_param: f_arg "," f_block_optarg "," f_rest_arg opt_block_args_tail  */
  /* "src/parser/parse.y":4007  */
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
  /* "src/parser/parse.y":4021  */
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
  /* "src/parser/parse.y":4037  */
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
  /* "src/parser/parse.y":4049  */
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
  /* "src/parser/parse.y":4063  */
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
  /* "src/parser/parse.y":4075  */
                    {
                        yyval =  yystack.owned_value_at(1);
                    },


  429 =>  /* block_param: f_arg "," f_rest_arg "," f_arg opt_block_args_tail  */
  /* "src/parser/parse.y":4079  */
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
  /* "src/parser/parse.y":4093  */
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
  /* "src/parser/parse.y":4111  */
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
  /* "src/parser/parse.y":4123  */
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
  /* "src/parser/parse.y":4137  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(1));
                        nodes.append(&mut  NodeList::from(yystack.owned_value_at(0)));

                        yyval = Value::NodeList(nodes);
                    },


  434 =>  /* block_param: f_block_optarg "," f_arg opt_block_args_tail  */
  /* "src/parser/parse.y":4144  */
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
  /* "src/parser/parse.y":4156  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(1));
                        nodes.append(&mut  NodeList::from(yystack.owned_value_at(0)));

                        yyval = Value::NodeList(nodes);
                    },


  436 =>  /* block_param: f_rest_arg "," f_arg opt_block_args_tail  */
  /* "src/parser/parse.y":4163  */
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
  /* "src/parser/parse.y":4175  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  438 =>  /* opt_block_param: none  */
  /* "src/parser/parse.y":4181  */
                    {
                        yyval = Value::MaybeNode(
                            self.builder.args(None, vec![], None)
                        );
                    },


  439 =>  /* opt_block_param: block_param_def  */
  /* "src/parser/parse.y":4187  */
                    {
                        self.yylexer.command_start = true;
                        yyval =  yystack.owned_value_at(0);
                    },


  440 =>  /* block_param_def: "|" opt_bv_decl "|"  */
  /* "src/parser/parse.y":4194  */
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
  /* "src/parser/parse.y":4208  */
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
  /* "src/parser/parse.y":4228  */
                    {
                        yyval = Value::NodeList( Box::default() );
                    },


  443 =>  /* opt_bv_decl: opt_nl ";" bv_decls opt_nl  */
  /* "src/parser/parse.y":4232  */
                    {
                        yyval =  yystack.owned_value_at(1);
                    },


  444 =>  /* bv_decls: bvar  */
  /* "src/parser/parse.y":4238  */
                    {
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  445 =>  /* bv_decls: bv_decls "," bvar  */
  /* "src/parser/parse.y":4242  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(2));
                        nodes.push(  Node::from(yystack.owned_value_at(0)) );
                        yyval = Value::NodeList(nodes);
                    },


  446 =>  /* bvar: "local variable or method"  */
  /* "src/parser/parse.y":4250  */
                    {
                        let ident_t =  Token::from(yystack.owned_value_at(0));
                        self.static_env.declare(clone_value(&ident_t).as_str());
                        yyval = Value::Node(
                            self.builder.shadowarg(ident_t)?
                        );
                    },


  447 =>  /* bvar: f_bad_arg  */
  /* "src/parser/parse.y":4258  */
                    {
                        yyval = Value::None;
                    },


  448 =>  /* paren_arg_start: %empty  */
  /* "src/parser/parse.y":4264  */
                    {
                        yyval = Value::Cmdarg(self.yylexer.cmdarg.clone());
                        if self.yylexer.version < 24 {
                            self.yylexer.cmdarg.clear();
                        }
                    },


  449 =>  /* @21: %empty  */
  /* "src/parser/parse.y":4273  */
                    {
                        self.static_env.extend_dynamic();
                        self.max_numparam_stack.push(false);
                        yyval = Value::Num(self.yylexer.lpar_beg);
                        self.yylexer.lpar_beg = self.yylexer.paren_nest;
                    },


  450 =>  /* @22: %empty  */
  /* "src/parser/parse.y":4279  */
                    {
                        yyval = Value::Context(self.context.dump());
                        self.context.set_in_lambda(true);
                    },


  451 =>  /* @23: %empty  */
  /* "src/parser/parse.y":4284  */
                    {
                        yyval = Value::Cmdarg(if self.yylexer.version == 20 {
                            self.yylexer.cmdarg.clone()
                        } else {
                            self.yylexer.enter_cmdarg()
                        });
                    },


  452 =>  /* lambda: "->" @21 @22 f_larglist @23 lambda_body  */
  /* "src/parser/parse.y":4292  */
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
  /* "src/parser/parse.y":4322  */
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
  /* "src/parser/parse.y":4338  */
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
  /* "src/parser/parse.y":4351  */
                    {
                        yyval = Value::Context(self.context.dump());
                        self.context.set_in_lambda(true);
                    },


  456 =>  /* lambda_body: tLAMBEG @24 compstmt "}"  */
  /* "src/parser/parse.y":4356  */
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
  /* "src/parser/parse.y":4367  */
                    {
                        yyval = Value::Context(self.context.dump());
                        self.context.set_in_lambda(true);
                    },


  458 =>  /* lambda_body: "`do' for lambda" @25 bodystmt k_end  */
  /* "src/parser/parse.y":4372  */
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
  /* "src/parser/parse.y":4386  */
                    {
                        yyval = Value::Context(self.context.dump());
                        self.context.set_in_block(true);
                    },


  460 =>  /* do_block: k_do_block @26 do_body k_end  */
  /* "src/parser/parse.y":4391  */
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
  /* "src/parser/parse.y":4406  */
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
  /* "src/parser/parse.y":4419  */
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
  /* "src/parser/parse.y":4433  */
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
  /* "src/parser/parse.y":4448  */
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
  /* "src/parser/parse.y":4471  */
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
  /* "src/parser/parse.y":4495  */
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
  /* "src/parser/parse.y":4510  */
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
  /* "src/parser/parse.y":4525  */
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
  /* "src/parser/parse.y":4540  */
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
  /* "src/parser/parse.y":4553  */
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
  /* "src/parser/parse.y":4568  */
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
  /* "src/parser/parse.y":4583  */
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
  /* "src/parser/parse.y":4597  */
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
  /* "src/parser/parse.y":4609  */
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
  /* "src/parser/parse.y":4621  */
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
  /* "src/parser/parse.y":4634  */
                    {
                        yyval = Value::Context(self.context.dump());
                        self.context.set_in_block(true);
                    },


  477 =>  /* brace_block: "{ (tLCURLY)" @27 brace_body "}"  */
  /* "src/parser/parse.y":4639  */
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
  /* "src/parser/parse.y":4653  */
                    {
                        yyval = Value::Context(self.context.dump());
                        self.context.set_in_block(true);
                    },


  479 =>  /* brace_block: k_do @28 do_body k_end  */
  /* "src/parser/parse.y":4658  */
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
  /* "src/parser/parse.y":4673  */
                    {
                        self.static_env.extend_dynamic();
                        self.max_numparam_stack.push(false);
                        yyval = Value::None;
                    },


  481 =>  /* brace_body: @29 opt_block_param compstmt  */
  /* "src/parser/parse.y":4679  */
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
  /* "src/parser/parse.y":4694  */
                    {
                        self.static_env.extend_dynamic();
                        self.max_numparam_stack.push(false);
                        if self.yylexer.version >= 24 {
                            self.yylexer.cmdarg.push(false);
                        }
                        yyval = Value::None;
                    },


  483 =>  /* do_body: @30 opt_block_param bodystmt  */
  /* "src/parser/parse.y":4703  */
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
  /* "src/parser/parse.y":4720  */
                    {
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  485 =>  /* case_args: "*" arg_value  */
  /* "src/parser/parse.y":4724  */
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
  /* "src/parser/parse.y":4737  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(2));
                        nodes.push(  Node::from(yystack.owned_value_at(0)) );
                        yyval = Value::NodeList(nodes);
                    },


  487 =>  /* case_args: case_args "," "*" arg_value  */
  /* "src/parser/parse.y":4743  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(3));
                        let splat = *self.builder.splat( Token::from(yystack.owned_value_at(1)), Some( BoxedNode::from(yystack.owned_value_at(0))));
                        nodes.push(splat);
                        yyval = Value::NodeList(nodes);
                    },


  488 =>  /* case_body: k_when case_args then compstmt cases  */
  /* "src/parser/parse.y":4754  */
                    {
                        let when = *self.builder.when( Token::from(yystack.owned_value_at(4)),  NodeList::from(yystack.owned_value_at(3)),  Token::from(yystack.owned_value_at(2)),  MaybeBoxedNode::from(yystack.owned_value_at(1)));
                        let Cases { mut when_bodies, opt_else } =  Cases::from(yystack.owned_value_at(0));

                        let mut nodes = Vec::with_capacity(1 + when_bodies.len());
                        nodes.push(when);
                        nodes.append(&mut when_bodies);

                        yyval = Value::new_case_body(CaseBody { when_bodies: nodes, opt_else });
                    },


  489 =>  /* cases: opt_else  */
  /* "src/parser/parse.y":4767  */
                    {
                        yyval = Value::new_cases(Cases { when_bodies: vec![], opt_else:  OptElse::from(yystack.owned_value_at(0)) });
                    },


  490 =>  /* cases: case_body  */
  /* "src/parser/parse.y":4771  */
                    {
                        let CaseBody { when_bodies, opt_else } =  CaseBody::from(yystack.owned_value_at(0));
                        yyval = Value::new_cases(Cases { when_bodies, opt_else });
                    },


  491 =>  /* @31: %empty  */
  /* "src/parser/parse.y":4778  */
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
  /* "src/parser/parse.y":4789  */
                    {
                        self.context.set_in_kwarg( Bool::from(yystack.owned_value_at(2)));
                        self.pattern_variables.pop();
                        self.pattern_hash_keys.pop();
                        yyval = Value::None;
                    },


  493 =>  /* p_case_body: "`in'" @31 p_top_expr then @32 compstmt p_cases  */
  /* "src/parser/parse.y":4797  */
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
  /* "src/parser/parse.y":4818  */
                    {
                        yyval = Value::new_p_cases(PCases { in_bodies: vec![], opt_else:  OptElse::from(yystack.owned_value_at(0)) });
                    },


  495 =>  /* p_cases: p_case_body  */
  /* "src/parser/parse.y":4822  */
                    {
                        let PCaseBody { in_bodies, opt_else } =  PCaseBody::from(yystack.owned_value_at(0));
                        yyval = Value::new_p_cases(PCases { in_bodies, opt_else });
                    },


  496 =>  /* p_top_expr: p_top_expr_body  */
  /* "src/parser/parse.y":4829  */
                    {
                        yyval = Value::new_p_top_expr(PTopExpr { pattern:  BoxedNode::from(yystack.owned_value_at(0)), guard: None });
                    },


  497 =>  /* p_top_expr: p_top_expr_body "`if' modifier" expr_value  */
  /* "src/parser/parse.y":4833  */
                    {
                        let guard = self.builder.if_guard( Token::from(yystack.owned_value_at(1)),  BoxedNode::from(yystack.owned_value_at(0)));
                        yyval = Value::new_p_top_expr(PTopExpr { pattern:  BoxedNode::from(yystack.owned_value_at(2)), guard: Some(guard) });
                    },


  498 =>  /* p_top_expr: p_top_expr_body "`unless' modifier" expr_value  */
  /* "src/parser/parse.y":4838  */
                    {
                        let guard = self.builder.unless_guard( Token::from(yystack.owned_value_at(1)),  BoxedNode::from(yystack.owned_value_at(0)));
                        yyval = Value::new_p_top_expr(PTopExpr { pattern:  BoxedNode::from(yystack.owned_value_at(2)), guard: Some(guard) });
                    },


  499 =>  /* p_top_expr_body: p_expr  */
  /* "src/parser/parse.y":4845  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  500 =>  /* p_top_expr_body: p_expr ","  */
  /* "src/parser/parse.y":4849  */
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
  /* "src/parser/parse.y":4860  */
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
  /* "src/parser/parse.y":4872  */
                    {
                        yyval = Value::Node(
                            self.builder.find_pattern(None,  NodeList::from(yystack.owned_value_at(0)), None)
                        );
                    },


  503 =>  /* p_top_expr_body: p_args_tail  */
  /* "src/parser/parse.y":4878  */
                    {
                        yyval = Value::Node(
                            self.builder.array_pattern(None,  NodeList::from(yystack.owned_value_at(0)), None, None)
                        );
                    },


  504 =>  /* p_top_expr_body: p_kwargs  */
  /* "src/parser/parse.y":4884  */
                    {
                        yyval = Value::Node(
                            self.builder.hash_pattern(None,  NodeList::from(yystack.owned_value_at(0)), None)
                        );
                    },


  505 =>  /* p_expr: p_as  */
  /* "src/parser/parse.y":4892  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  506 =>  /* p_as: p_expr "=>" p_variable  */
  /* "src/parser/parse.y":4898  */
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
  /* "src/parser/parse.y":4908  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  508 =>  /* p_alt: p_alt "|" p_expr_basic  */
  /* "src/parser/parse.y":4914  */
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
  /* "src/parser/parse.y":4924  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  510 =>  /* p_lparen: "( (tLPAREN2)"  */
  /* "src/parser/parse.y":4930  */
                    {
                        yyval =  yystack.owned_value_at(0);
                        self.pattern_hash_keys.push();
                    },


  511 =>  /* p_lbracket: "[ (tLBRACK2)"  */
  /* "src/parser/parse.y":4937  */
                    {
                        yyval =  yystack.owned_value_at(0);
                        self.pattern_hash_keys.push();
                    },


  512 =>  /* p_expr_basic: p_value  */
  /* "src/parser/parse.y":4944  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  513 =>  /* p_expr_basic: p_variable  */
  /* "src/parser/parse.y":4948  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  514 =>  /* p_expr_basic: p_const p_lparen p_args rparen  */
  /* "src/parser/parse.y":4952  */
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
  /* "src/parser/parse.y":4966  */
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
  /* "src/parser/parse.y":4979  */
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
  /* "src/parser/parse.y":4992  */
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
  /* "src/parser/parse.y":5011  */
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
  /* "src/parser/parse.y":5025  */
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
  /* "src/parser/parse.y":5038  */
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
  /* "src/parser/parse.y":5051  */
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
  /* "src/parser/parse.y":5070  */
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
  /* "src/parser/parse.y":5082  */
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
  /* "src/parser/parse.y":5092  */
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
  /* "src/parser/parse.y":5103  */
                    {
                        self.pattern_hash_keys.push();
                        yyval = Value::Bool(self.context.in_kwarg());
                        self.context.set_in_kwarg(false);
                    },


  526 =>  /* p_expr_basic: "{" @33 p_kwargs rbrace  */
  /* "src/parser/parse.y":5109  */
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
  /* "src/parser/parse.y":5121  */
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
  /* "src/parser/parse.y":5131  */
                    {
                        self.pattern_hash_keys.push();
                        yyval = Value::None;
                    },


  529 =>  /* p_expr_basic: "(" @34 p_expr rparen  */
  /* "src/parser/parse.y":5136  */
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
  /* "src/parser/parse.y":5149  */
                    {
                        yyval = Value::new_match_pattern_with_trailing_comma(
                            MatchPatternWithTrailingComma {
                                elements: vec![  Node::from(yystack.owned_value_at(0)) ],
                                trailing_comma: None
                            }
                        );
                    },


  531 =>  /* p_args: p_args_head  */
  /* "src/parser/parse.y":5158  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  532 =>  /* p_args: p_args_head p_arg  */
  /* "src/parser/parse.y":5162  */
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
  /* "src/parser/parse.y":5174  */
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
  /* "src/parser/parse.y":5187  */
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
  /* "src/parser/parse.y":5204  */
                    {
                        yyval = Value::new_match_pattern_with_trailing_comma(
                            MatchPatternWithTrailingComma {
                                elements:  NodeList::from(yystack.owned_value_at(0)),
                                trailing_comma: None
                            }
                        );
                    },


  536 =>  /* p_args_head: p_arg ","  */
  /* "src/parser/parse.y":5215  */
                    {
                        yyval = Value::new_match_pattern_with_trailing_comma(
                            MatchPatternWithTrailingComma {
                                elements: vec![ Node::from(yystack.owned_value_at(1))],
                                trailing_comma: Some( Token::from(yystack.owned_value_at(0))),
                            }
                        );
                    },


  537 =>  /* p_args_head: p_args_head p_arg ","  */
  /* "src/parser/parse.y":5224  */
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
  /* "src/parser/parse.y":5238  */
                    {
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  539 =>  /* p_args_tail: p_rest "," p_args_post  */
  /* "src/parser/parse.y":5242  */
                    {
                        let mut p_args_post =  NodeList::from(yystack.owned_value_at(0));
                        let mut nodes = Box::new(Vec::with_capacity(1 + p_args_post.len()));
                        nodes.push( Node::from(yystack.owned_value_at(2)));
                        nodes.append(&mut p_args_post);

                        yyval = Value::NodeList(nodes);
                    },


  540 =>  /* p_find: p_rest "," p_args_post "," p_rest  */
  /* "src/parser/parse.y":5253  */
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
  /* "src/parser/parse.y":5267  */
                    {
                        yyval = Value::Node(
                            self.builder.match_rest( Token::from(yystack.owned_value_at(1)), Some( Token::from(yystack.owned_value_at(0))))?
                        );
                    },


  542 =>  /* p_rest: "*"  */
  /* "src/parser/parse.y":5273  */
                    {
                        yyval = Value::Node(
                            self.builder.match_rest( Token::from(yystack.owned_value_at(0)), None)?
                        );
                    },


  543 =>  /* p_args_post: p_arg  */
  /* "src/parser/parse.y":5281  */
                    {
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  544 =>  /* p_args_post: p_args_post "," p_arg  */
  /* "src/parser/parse.y":5285  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(2));
                        nodes.push(  Node::from(yystack.owned_value_at(0)) );
                        yyval = Value::NodeList(nodes);
                    },


  545 =>  /* p_arg: p_expr  */
  /* "src/parser/parse.y":5293  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  546 =>  /* p_kwargs: p_kwarg "," p_any_kwrest  */
  /* "src/parser/parse.y":5299  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(2));
                        nodes.append(&mut  NodeList::from(yystack.owned_value_at(0)));

                        yyval = Value::NodeList(nodes);
                    },


  547 =>  /* p_kwargs: p_kwarg  */
  /* "src/parser/parse.y":5306  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  548 =>  /* p_kwargs: p_kwarg ","  */
  /* "src/parser/parse.y":5310  */
                    {
                        yyval =  yystack.owned_value_at(1);
                    },


  549 =>  /* p_kwargs: p_any_kwrest  */
  /* "src/parser/parse.y":5314  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  550 =>  /* p_kwarg: p_kw  */
  /* "src/parser/parse.y":5320  */
                    {
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  551 =>  /* p_kwarg: p_kwarg "," p_kw  */
  /* "src/parser/parse.y":5324  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(2));
                        nodes.push(  Node::from(yystack.owned_value_at(0)) );
                        yyval = Value::NodeList(nodes);
                    },


  552 =>  /* p_kw: p_kw_label p_expr  */
  /* "src/parser/parse.y":5332  */
                    {
                        yyval = Value::Node(
                            self.builder.match_pair(
                                 PKwLabel::from(yystack.owned_value_at(1)),
                                 BoxedNode::from(yystack.owned_value_at(0))
                            )?
                        );
                    },


  553 =>  /* p_kw: p_kw_label  */
  /* "src/parser/parse.y":5341  */
                    {
                        yyval = Value::Node(
                            self.builder.match_label(
                                 PKwLabel::from(yystack.owned_value_at(0)),
                            )?
                        );
                    },


  554 =>  /* p_kw_label: "label"  */
  /* "src/parser/parse.y":5351  */
                    {
                        yyval = Value::new_p_kw_label(
                            PKwLabel::PlainLabel( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  555 =>  /* p_kw_label: "string begin" string_contents tLABEL_END  */
  /* "src/parser/parse.y":5357  */
                    {
                        yyval = Value::new_p_kw_label(
                            PKwLabel::QuotedLabel( ( Token::from(yystack.owned_value_at(2)),  NodeList::from(yystack.owned_value_at(1)),  Token::from(yystack.owned_value_at(0))) )
                        );
                    },


  556 =>  /* p_kwrest: kwrest_mark "local variable or method"  */
  /* "src/parser/parse.y":5365  */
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
  /* "src/parser/parse.y":5378  */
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
  /* "src/parser/parse.y":5393  */
                    {
                        yyval = Value::new_no_kw_rest(
                            NoKwRest {
                                kwrest_mark:  Token::from(yystack.owned_value_at(1)),
                                k_nil:  Token::from(yystack.owned_value_at(0))
                            }
                        );
                    },


  559 =>  /* p_any_kwrest: p_kwrest  */
  /* "src/parser/parse.y":5404  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  560 =>  /* p_any_kwrest: p_kwnorest  */
  /* "src/parser/parse.y":5408  */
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
  /* "src/parser/parse.y":5424  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  562 =>  /* p_value: p_primitive ".." p_primitive  */
  /* "src/parser/parse.y":5428  */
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
  /* "src/parser/parse.y":5444  */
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
  /* "src/parser/parse.y":5460  */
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
  /* "src/parser/parse.y":5473  */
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
  /* "src/parser/parse.y":5486  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  567 =>  /* p_value: p_expr_ref  */
  /* "src/parser/parse.y":5490  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  568 =>  /* p_value: p_const  */
  /* "src/parser/parse.y":5494  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  569 =>  /* p_value: "(.." p_primitive  */
  /* "src/parser/parse.y":5498  */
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
  /* "src/parser/parse.y":5511  */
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
  /* "src/parser/parse.y":5526  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  572 =>  /* p_primitive: strings  */
  /* "src/parser/parse.y":5530  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  573 =>  /* p_primitive: xstring  */
  /* "src/parser/parse.y":5534  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  574 =>  /* p_primitive: regexp  */
  /* "src/parser/parse.y":5538  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  575 =>  /* p_primitive: words  */
  /* "src/parser/parse.y":5542  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  576 =>  /* p_primitive: qwords  */
  /* "src/parser/parse.y":5546  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  577 =>  /* p_primitive: symbols  */
  /* "src/parser/parse.y":5550  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  578 =>  /* p_primitive: qsymbols  */
  /* "src/parser/parse.y":5554  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  579 =>  /* p_primitive: keyword_variable  */
  /* "src/parser/parse.y":5558  */
                    {
                        yyval = Value::Node(
                            self.builder.accessible( BoxedNode::from(yystack.owned_value_at(0)))
                        );
                    },


  580 =>  /* p_primitive: lambda  */
  /* "src/parser/parse.y":5564  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  581 =>  /* p_variable: "local variable or method"  */
  /* "src/parser/parse.y":5570  */
                    {
                        yyval = Value::Node(
                            self.builder.assignable(
                                self.builder.match_var( Token::from(yystack.owned_value_at(0)))?
                            )?
                        );
                    },


  582 =>  /* p_var_ref: "^" "local variable or method"  */
  /* "src/parser/parse.y":5580  */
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


  583 =>  /* p_var_ref: "^" nonlocal_var  */
  /* "src/parser/parse.y":5598  */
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
  /* "src/parser/parse.y":5611  */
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
  /* "src/parser/parse.y":5631  */
                    {
                        yyval = Value::Node(
                            self.builder.const_global( Token::from(yystack.owned_value_at(1)),  Token::from(yystack.owned_value_at(0)))
                        );
                    },


  586 =>  /* p_const: p_const "::" cname  */
  /* "src/parser/parse.y":5637  */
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
  /* "src/parser/parse.y":5647  */
                    {
                        yyval = Value::Node(self.builder.const_( Token::from(yystack.owned_value_at(0))));
                    },


  588 =>  /* opt_rescue: k_rescue exc_list exc_var then compstmt opt_rescue  */
  /* "src/parser/parse.y":5655  */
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
  /* "src/parser/parse.y":5681  */
                    {
                        yyval = Value::NodeList( Box::default() );
                    },


  590 =>  /* exc_list: arg_value  */
  /* "src/parser/parse.y":5687  */
                    {
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  591 =>  /* exc_list: mrhs  */
  /* "src/parser/parse.y":5691  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  592 =>  /* exc_list: none  */
  /* "src/parser/parse.y":5695  */
                    {
                        yyval = Value::NodeList( Box::default() );
                    },


  593 =>  /* exc_var: "=>" lhs  */
  /* "src/parser/parse.y":5701  */
                    {
                        let assoc_t = Some( Token::from(yystack.owned_value_at(1)));
                        let exc_var = Some( BoxedNode::from(yystack.owned_value_at(0)));
                        yyval = Value::new_exc_var(ExcVar { assoc_t, exc_var });
                    },


  594 =>  /* exc_var: none  */
  /* "src/parser/parse.y":5707  */
                    {
                        yyval = Value::new_exc_var(ExcVar { assoc_t: None, exc_var: None });
                    },


  595 =>  /* opt_ensure: k_ensure compstmt  */
  /* "src/parser/parse.y":5713  */
                    {
                        let ensure_t =  Token::from(yystack.owned_value_at(1));
                        let body =  MaybeBoxedNode::from(yystack.owned_value_at(0));
                        yyval = Value::new_opt_ensure(Some(Ensure { ensure_t, body }));
                    },


  596 =>  /* opt_ensure: none  */
  /* "src/parser/parse.y":5719  */
                    {
                        yyval = Value::new_opt_ensure(None);
                    },


  597 =>  /* literal: numeric  */
  /* "src/parser/parse.y":5725  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  598 =>  /* literal: symbol  */
  /* "src/parser/parse.y":5729  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  599 =>  /* strings: string  */
  /* "src/parser/parse.y":5735  */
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
  /* "src/parser/parse.y":5747  */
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
  /* "src/parser/parse.y":5757  */
                    {
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  602 =>  /* string: string string1  */
  /* "src/parser/parse.y":5761  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(1));
                        nodes.push(  Node::from(yystack.owned_value_at(0)) );
                        yyval = Value::NodeList(nodes);
                    },


  603 =>  /* string1: "string begin" string_contents "string end"  */
  /* "src/parser/parse.y":5769  */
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
  /* "src/parser/parse.y":5783  */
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
  /* "src/parser/parse.y":5797  */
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


  606 =>  /* words: "word list" " " word_list "string end"  */
  /* "src/parser/parse.y":5812  */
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
  /* "src/parser/parse.y":5824  */
                    {
                        yyval = Value::NodeList( Box::default() );

                    },


  608 =>  /* word_list: word_list word " "  */
  /* "src/parser/parse.y":5829  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(2));
                        nodes.push(
                            *self.builder.word(  NodeList::from(yystack.owned_value_at(1)) )
                        );
                        yyval = Value::NodeList(nodes);
                    },


  609 =>  /* word: string_content  */
  /* "src/parser/parse.y":5839  */
                    {
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  610 =>  /* word: word string_content  */
  /* "src/parser/parse.y":5843  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(1));
                        nodes.push(  Node::from(yystack.owned_value_at(0)) );
                        yyval = Value::NodeList(nodes);
                    },


  611 =>  /* symbols: "symbol list" " " symbol_list "string end"  */
  /* "src/parser/parse.y":5851  */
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
  /* "src/parser/parse.y":5863  */
                    {
                        yyval = Value::NodeList( Box::default() );
                    },


  613 =>  /* symbol_list: symbol_list word " "  */
  /* "src/parser/parse.y":5867  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(2));
                        nodes.push(
                            *self.builder.word(  NodeList::from(yystack.owned_value_at(1)) )
                        );
                        yyval = Value::NodeList(nodes);
                    },


  614 =>  /* qwords: "verbatim word list" " " qword_list "string end"  */
  /* "src/parser/parse.y":5877  */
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
  /* "src/parser/parse.y":5889  */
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
  /* "src/parser/parse.y":5901  */
                    {
                        yyval = Value::NodeList( Box::default() );
                    },


  617 =>  /* qword_list: qword_list "literal content" " "  */
  /* "src/parser/parse.y":5905  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(2));
                        nodes.push(
                            *self.builder.string_internal(  Token::from(yystack.owned_value_at(1)) )
                        );
                        yyval = Value::NodeList(nodes);
                    },


  618 =>  /* qsym_list: %empty  */
  /* "src/parser/parse.y":5915  */
                    {
                        yyval = Value::NodeList( Box::default() );
                    },


  619 =>  /* qsym_list: qsym_list "literal content" " "  */
  /* "src/parser/parse.y":5919  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(2));
                        nodes.push(
                            *self.builder.symbol_internal(  Token::from(yystack.owned_value_at(1)) )
                        );
                        yyval = Value::NodeList(nodes);
                    },


  620 =>  /* string_contents: %empty  */
  /* "src/parser/parse.y":5929  */
                    {
                        yyval = Value::NodeList( Box::default() );
                    },


  621 =>  /* string_contents: string_contents string_content  */
  /* "src/parser/parse.y":5933  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(1));
                        nodes.push( Node::from(yystack.owned_value_at(0)));
                        yyval = Value::NodeList(nodes);
                    },


  622 =>  /* xstring_contents: %empty  */
  /* "src/parser/parse.y":5941  */
                    {
                        yyval = Value::NodeList( Box::default() );
                    },


  623 =>  /* xstring_contents: xstring_contents string_content  */
  /* "src/parser/parse.y":5945  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(1));
                        nodes.push( Node::from(yystack.owned_value_at(0)));
                        yyval = Value::NodeList(nodes);
                    },


  624 =>  /* regexp_contents: %empty  */
  /* "src/parser/parse.y":5953  */
                    {
                        yyval = Value::NodeList( Box::default() );
                    },


  625 =>  /* regexp_contents: regexp_contents string_content  */
  /* "src/parser/parse.y":5957  */
                    {
                        let mut  nodes =  BoxedNodeList::from(yystack.owned_value_at(1));
                        nodes.push(  Node::from(yystack.owned_value_at(0)) );
                        yyval = Value::NodeList(nodes);
                    },


  626 =>  /* string_content: "literal content"  */
  /* "src/parser/parse.y":5965  */
                    {
                        yyval = Value::Node(
                            self.builder.string_internal( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  627 =>  /* @35: %empty  */
  /* "src/parser/parse.y":5971  */
                    {
                        yyval = Value::MaybeStrTerm(std::mem::take(&mut self.yylexer.strterm));
                        self.yylexer.lex_state.set(EXPR_BEG);
                    },


  628 =>  /* string_content: tSTRING_DVAR @35 string_dvar  */
  /* "src/parser/parse.y":5976  */
                    {
                        self.yylexer.strterm =  MaybeStrTerm::from(yystack.owned_value_at(1));
                        yyval =  yystack.owned_value_at(0);
                    },


  629 =>  /* @36: %empty  */
  /* "src/parser/parse.y":5981  */
                    {
                        self.yylexer.cmdarg.push(false);
                        self.yylexer.cond.push(false);
                        yyval = Value::None;
                    },


  630 =>  /* @37: %empty  */
  /* "src/parser/parse.y":5986  */
                    {
                        yyval = Value::MaybeStrTerm(std::mem::take(&mut self.yylexer.strterm));
                    },


  631 =>  /* @38: %empty  */
  /* "src/parser/parse.y":5989  */
                    {
                        yyval = Value::Num( self.yylexer.lex_state.get() );
                        self.yylexer.lex_state.set(EXPR_BEG);
                    },


  632 =>  /* @39: %empty  */
  /* "src/parser/parse.y":5993  */
                    {
                        yyval = Value::Num( self.yylexer.brace_nest );
                        self.yylexer.brace_nest = 0;
                    },


  633 =>  /* @40: %empty  */
  /* "src/parser/parse.y":5997  */
                    {
                        yyval = Value::Num( self.yylexer.buffer.heredoc_indent );
                        self.yylexer.buffer.heredoc_indent = 0;
                    },


  634 =>  /* string_content: tSTRING_DBEG @36 @37 @38 @39 @40 compstmt "tRCURLY"  */
  /* "src/parser/parse.y":6002  */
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
  /* "src/parser/parse.y":6021  */
                    {
                        yyval = Value::Node(self.builder.gvar( Token::from(yystack.owned_value_at(0))));
                    },


  636 =>  /* string_dvar: "instance variable"  */
  /* "src/parser/parse.y":6025  */
                    {
                        yyval = Value::Node(self.builder.ivar( Token::from(yystack.owned_value_at(0))));

                    },


  637 =>  /* string_dvar: "class variable"  */
  /* "src/parser/parse.y":6030  */
                    {
                        yyval = Value::Node(self.builder.cvar( Token::from(yystack.owned_value_at(0))));
                    },


  638 =>  /* string_dvar: backref  */
  /* "src/parser/parse.y":6034  */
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
  /* "src/parser/parse.y":6045  */
                       { yyval =  yystack.owned_value_at(0); },


  640 =>  /* symbol: dsym  */
  /* "src/parser/parse.y":6046  */
                       { yyval =  yystack.owned_value_at(0); },


  641 =>  /* ssym: "symbol literal" sym  */
  /* "src/parser/parse.y":6050  */
                    {
                        self.yylexer.lex_state.set(EXPR_END);
                        yyval = Value::Node(
                            self.builder.symbol( Token::from(yystack.owned_value_at(1)),  Token::from(yystack.owned_value_at(0)))
                        );
                    },


  642 =>  /* sym: fname  */
  /* "src/parser/parse.y":6058  */
                        { yyval =  yystack.owned_value_at(0); },


  643 =>  /* sym: "instance variable"  */
  /* "src/parser/parse.y":6059  */
                        { yyval =  yystack.owned_value_at(0); },


  644 =>  /* sym: "global variable"  */
  /* "src/parser/parse.y":6060  */
                        { yyval =  yystack.owned_value_at(0); },


  645 =>  /* sym: "class variable"  */
  /* "src/parser/parse.y":6061  */
                        { yyval =  yystack.owned_value_at(0); },


  646 =>  /* dsym: "symbol literal" string_contents "string end"  */
  /* "src/parser/parse.y":6065  */
                    {
                        self.yylexer.lex_state.set(EXPR_END);
                        yyval = Value::Node(
                            self.builder.symbol_compose( Token::from(yystack.owned_value_at(2)),  NodeList::from(yystack.owned_value_at(1)),  Token::from(yystack.owned_value_at(0)))
                        );
                    },


  647 =>  /* numeric: simple_numeric  */
  /* "src/parser/parse.y":6074  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  648 =>  /* numeric: tUMINUS_NUM simple_numeric  */
  /* "src/parser/parse.y":6078  */
                    {
                        yyval = Value::Node(
                            self.builder.unary_num(
                                 Token::from(yystack.owned_value_at(1)),
                                 BoxedNode::from(yystack.owned_value_at(0))
                            )
                        );
                    },


  649 =>  /* simple_numeric: "integer literal"  */
  /* "src/parser/parse.y":6089  */
                    {
                        yyval = Value::Node(
                            self.builder.integer( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  650 =>  /* simple_numeric: "float literal"  */
  /* "src/parser/parse.y":6095  */
                    {
                        yyval = Value::Node(
                            self.builder.float( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  651 =>  /* simple_numeric: "rational literal"  */
  /* "src/parser/parse.y":6101  */
                    {
                        yyval = Value::Node(
                            self.builder.rational( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  652 =>  /* simple_numeric: "imaginary literal"  */
  /* "src/parser/parse.y":6107  */
                    {
                        yyval = Value::Node(
                            self.builder.complex( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  653 =>  /* nonlocal_var: "instance variable"  */
  /* "src/parser/parse.y":6115  */
                    {
                        yyval = Value::Node(
                            self.builder.ivar( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  654 =>  /* nonlocal_var: "global variable"  */
  /* "src/parser/parse.y":6121  */
                    {
                        yyval = Value::Node(
                            self.builder.gvar( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  655 =>  /* nonlocal_var: "class variable"  */
  /* "src/parser/parse.y":6127  */
                    {
                        yyval = Value::Node(
                            self.builder.cvar( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  656 =>  /* user_variable: "local variable or method"  */
  /* "src/parser/parse.y":6135  */
                    {
                        yyval = Value::Node(
                            self.builder.lvar( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  657 =>  /* user_variable: "instance variable"  */
  /* "src/parser/parse.y":6141  */
                    {
                        yyval = Value::Node(
                            self.builder.ivar( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  658 =>  /* user_variable: "global variable"  */
  /* "src/parser/parse.y":6147  */
                    {
                        yyval = Value::Node(
                            self.builder.gvar( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  659 =>  /* user_variable: "constant"  */
  /* "src/parser/parse.y":6153  */
                    {
                        yyval = Value::Node(
                            self.builder.const_( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  660 =>  /* user_variable: "class variable"  */
  /* "src/parser/parse.y":6159  */
                    {
                        yyval = Value::Node(
                            self.builder.cvar( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  661 =>  /* keyword_variable: "`nil'"  */
  /* "src/parser/parse.y":6167  */
                    {
                        yyval = Value::Node(
                            self.builder.nil( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  662 =>  /* keyword_variable: "`self'"  */
  /* "src/parser/parse.y":6173  */
                    {
                        yyval = Value::Node(
                            self.builder.self_( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  663 =>  /* keyword_variable: "`true'"  */
  /* "src/parser/parse.y":6179  */
                    {
                        yyval = Value::Node(
                            self.builder.true_( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  664 =>  /* keyword_variable: "`false'"  */
  /* "src/parser/parse.y":6185  */
                    {
                        yyval = Value::Node(
                            self.builder.false_( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  665 =>  /* keyword_variable: "`__FILE__'"  */
  /* "src/parser/parse.y":6191  */
                    {
                        yyval = Value::Node(
                            self.builder.__file__( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  666 =>  /* keyword_variable: "`__LINE__'"  */
  /* "src/parser/parse.y":6197  */
                    {
                        yyval = Value::Node(
                            self.builder.__line__( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  667 =>  /* keyword_variable: "`__ENCODING__'"  */
  /* "src/parser/parse.y":6203  */
                    {
                        yyval = Value::Node(
                            self.builder.__encoding__( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  668 =>  /* var_ref: user_variable  */
  /* "src/parser/parse.y":6211  */
                    {
                        yyval = Value::Node(
                            self.builder.accessible( BoxedNode::from(yystack.owned_value_at(0)))
                        );
                    },


  669 =>  /* var_ref: keyword_variable  */
  /* "src/parser/parse.y":6217  */
                    {
                        yyval = Value::Node(
                            self.builder.accessible( BoxedNode::from(yystack.owned_value_at(0)))
                        );
                    },


  670 =>  /* var_lhs: user_variable  */
  /* "src/parser/parse.y":6225  */
                    {
                        yyval = Value::Node(
                            self.builder.assignable( BoxedNode::from(yystack.owned_value_at(0)))?
                        );
                    },


  671 =>  /* var_lhs: keyword_variable  */
  /* "src/parser/parse.y":6231  */
                    {
                        yyval = Value::Node(
                            self.builder.assignable( BoxedNode::from(yystack.owned_value_at(0)))?
                        );
                    },


  672 =>  /* backref: "numbered reference"  */
  /* "src/parser/parse.y":6239  */
                    {
                        yyval = Value::Node(
                            self.builder.nth_ref( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  673 =>  /* backref: "back reference"  */
  /* "src/parser/parse.y":6245  */
                    {
                        yyval = Value::Node(
                            self.builder.back_ref( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  674 =>  /* @41: %empty  */
  /* "src/parser/parse.y":6253  */
                    {
                        self.yylexer.lex_state.set(EXPR_BEG);
                        self.yylexer.command_start = true;
                        yyval = Value::None;
                    },


  675 =>  /* superclass: "<" @41 expr_value term  */
  /* "src/parser/parse.y":6259  */
                    {
                        let lt_t  = Some( Token::from(yystack.owned_value_at(3)));
                        let value = Some( BoxedNode::from(yystack.owned_value_at(1)));
                        yyval = Value::new_superclass(
                            Superclass { lt_t, value }
                        );
                    },


  676 =>  /* superclass: %empty  */
  /* "src/parser/parse.y":6267  */
                    {
                        if self.version < 23 && !self.yylexer.is_before_term((yyloc).end) {
                            self.builder.since(23, &(yyloc))?;
                        }
                        yyval = Value::new_superclass(Superclass { lt_t: None, value: None });
                    },


  677 =>  /* f_opt_paren_args: f_paren_args  */
  /* "src/parser/parse.y":6276  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  678 =>  /* f_opt_paren_args: none  */
  /* "src/parser/parse.y":6280  */
                    {
                        self.context.set_in_argdef(false);
                        yyval = Value::MaybeNode(None);
                    },


  679 =>  /* f_paren_args: "( (tLPAREN2)" f_args rparen  */
  /* "src/parser/parse.y":6287  */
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


  680 =>  /* f_arglist: f_paren_args  */
  /* "src/parser/parse.y":6306  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  681 =>  /* @42: %empty  */
  /* "src/parser/parse.y":6309  */
                    {
                        yyval = Value::Context(self.context.dump());
                        self.context.set_in_kwarg(true);
                        self.context.set_in_argdef(true);
                        self.yylexer.lex_state.set(self.yylexer.lex_state.get()|EXPR_LABEL);
                    },


  682 =>  /* f_arglist: @42 f_args term  */
  /* "src/parser/parse.y":6316  */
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


  683 =>  /* args_tail: f_kwarg "," f_kwrest opt_f_block_arg  */
  /* "src/parser/parse.y":6330  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(3));
                        let mut f_kwrest =  NodeList::from(yystack.owned_value_at(1));
                        let mut opt_f_block_arg =  NodeList::from(yystack.owned_value_at(0));

                        nodes.reserve(f_kwrest.len() + opt_f_block_arg.len());
                        nodes.append(&mut f_kwrest);
                        nodes.append(&mut opt_f_block_arg);

                        yyval = Value::NodeList(nodes);
                    },


  684 =>  /* args_tail: f_kwarg opt_f_block_arg  */
  /* "src/parser/parse.y":6342  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(1));
                        nodes.append(&mut  NodeList::from(yystack.owned_value_at(0)));

                        yyval = Value::NodeList(nodes);
                    },


  685 =>  /* args_tail: f_any_kwrest opt_f_block_arg  */
  /* "src/parser/parse.y":6349  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(1));
                        nodes.append(&mut  NodeList::from(yystack.owned_value_at(0)));

                        yyval = Value::NodeList(nodes);
                    },


  686 =>  /* args_tail: f_block_arg  */
  /* "src/parser/parse.y":6356  */
                    {
                        yyval = Value::NodeList(
                            Box::new(
                                vec![  Node::from(yystack.owned_value_at(0)) ]
                            )
                        );
                    },


  687 =>  /* args_tail: args_forward  */
  /* "src/parser/parse.y":6364  */
                    {
                        let forward_arg = *self.builder.forward_arg( Token::from(yystack.owned_value_at(0)));
                        self.static_env.declare_forward_args();
                        yyval = Value::NodeList(
                            Box::new(
                                vec![ forward_arg ]
                            )
                        );
                    },


  688 =>  /* opt_args_tail: "," args_tail  */
  /* "src/parser/parse.y":6376  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  689 =>  /* opt_args_tail: %empty  */
  /* "src/parser/parse.y":6380  */
                    {
                        yyval = Value::NodeList( Box::default() );
                    },


  690 =>  /* f_args: f_arg "," f_optarg "," f_rest_arg opt_args_tail  */
  /* "src/parser/parse.y":6386  */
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


  691 =>  /* f_args: f_arg "," f_optarg "," f_rest_arg "," f_arg opt_args_tail  */
  /* "src/parser/parse.y":6400  */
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


  692 =>  /* f_args: f_arg "," f_optarg opt_args_tail  */
  /* "src/parser/parse.y":6416  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(3));
                        let mut f_optarg =  NodeList::from(yystack.owned_value_at(1));
                        let mut opt_args_tail =  NodeList::from(yystack.owned_value_at(0));

                        nodes.reserve(f_optarg.len() + opt_args_tail.len());
                        nodes.append(&mut f_optarg);
                        nodes.append(&mut opt_args_tail);

                        yyval = Value::NodeList(nodes);
                    },


  693 =>  /* f_args: f_arg "," f_optarg "," f_arg opt_args_tail  */
  /* "src/parser/parse.y":6428  */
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


  694 =>  /* f_args: f_arg "," f_rest_arg opt_args_tail  */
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


  695 =>  /* f_args: f_arg "," f_rest_arg "," f_arg opt_args_tail  */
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


  696 =>  /* f_args: f_arg opt_args_tail  */
  /* "src/parser/parse.y":6468  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(1));
                        nodes.append(&mut  NodeList::from(yystack.owned_value_at(0)));

                        yyval = Value::NodeList(nodes);
                    },


  697 =>  /* f_args: f_optarg "," f_rest_arg opt_args_tail  */
  /* "src/parser/parse.y":6475  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(3));
                        let mut f_rest_arg =  NodeList::from(yystack.owned_value_at(1));
                        let mut opt_args_tail =  NodeList::from(yystack.owned_value_at(0));

                        nodes.reserve(f_rest_arg.len() + opt_args_tail.len());
                        nodes.append(&mut f_rest_arg);
                        nodes.append(&mut opt_args_tail);

                        yyval = Value::NodeList(nodes);
                    },


  698 =>  /* f_args: f_optarg "," f_rest_arg "," f_arg opt_args_tail  */
  /* "src/parser/parse.y":6487  */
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


  699 =>  /* f_args: f_optarg opt_args_tail  */
  /* "src/parser/parse.y":6501  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(1));
                        nodes.append(&mut  NodeList::from(yystack.owned_value_at(0)));

                        yyval = Value::NodeList(nodes);
                    },


  700 =>  /* f_args: f_optarg "," f_arg opt_args_tail  */
  /* "src/parser/parse.y":6508  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(3));
                        let mut f_arg =  NodeList::from(yystack.owned_value_at(1));
                        let mut opt_args_tail =  NodeList::from(yystack.owned_value_at(0));

                        nodes.reserve(f_arg.len() + opt_args_tail.len());
                        nodes.append(&mut f_arg);
                        nodes.append(&mut opt_args_tail);

                        yyval = Value::NodeList(nodes);
                    },


  701 =>  /* f_args: f_rest_arg opt_args_tail  */
  /* "src/parser/parse.y":6520  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(1));
                        nodes.append(&mut  NodeList::from(yystack.owned_value_at(0)));

                        yyval = Value::NodeList(nodes);
                    },


  702 =>  /* f_args: f_rest_arg "," f_arg opt_args_tail  */
  /* "src/parser/parse.y":6527  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(3));
                        let mut f_arg =  NodeList::from(yystack.owned_value_at(1));
                        let mut opt_args_tail =  NodeList::from(yystack.owned_value_at(0));

                        nodes.reserve(f_arg.len() + opt_args_tail.len());
                        nodes.append(&mut f_arg);
                        nodes.append(&mut opt_args_tail);

                        yyval = Value::NodeList(nodes);
                    },


  703 =>  /* f_args: args_tail  */
  /* "src/parser/parse.y":6539  */
                    {
                        yyval = Value::NodeList( BoxedNodeList::from(yystack.owned_value_at(0)));
                    },


  704 =>  /* f_args: %empty  */
  /* "src/parser/parse.y":6543  */
                    {
                        yyval = Value::NodeList( Box::default() );
                    },


  705 =>  /* args_forward: "(..."  */
  /* "src/parser/parse.y":6549  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  706 =>  /* f_bad_arg: "constant"  */
  /* "src/parser/parse.y":6555  */
                    {
                        return self.yyerror(yystack.location_at (0), DiagnosticMessage::ConstArgument {});
                    },


  707 =>  /* f_bad_arg: "instance variable"  */
  /* "src/parser/parse.y":6559  */
                    {
                        return self.yyerror(yystack.location_at (0), DiagnosticMessage::IvarArgument {});
                    },


  708 =>  /* f_bad_arg: "global variable"  */
  /* "src/parser/parse.y":6563  */
                    {
                        return self.yyerror(yystack.location_at (0), DiagnosticMessage::GvarArgument {});
                    },


  709 =>  /* f_bad_arg: "class variable"  */
  /* "src/parser/parse.y":6567  */
                    {
                        return self.yyerror(yystack.location_at (0), DiagnosticMessage::CvarArgument {});
                    },


  710 =>  /* f_norm_arg: f_bad_arg  */
  /* "src/parser/parse.y":6573  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  711 =>  /* f_norm_arg: "local variable or method"  */
  /* "src/parser/parse.y":6577  */
                    {
                        let ident_t =  Token::from(yystack.owned_value_at(0));
                        let name = clone_value(&ident_t);
                        self.static_env.declare(name.as_str());
                        self.max_numparam_stack.set_has_ordinary_params();
                        yyval = Value::Token(ident_t);
                    },


  712 =>  /* f_arg_asgn: f_norm_arg  */
  /* "src/parser/parse.y":6587  */
                    {
                        let arg_t =  Token::from(yystack.owned_value_at(0));
                        let arg_name = clone_value(&arg_t);
                        self.current_arg_stack.set(Some(arg_name));
                        yyval = Value::Token(arg_t);
                    },


  713 =>  /* f_arg_item: f_arg_asgn  */
  /* "src/parser/parse.y":6596  */
                    {
                        self.current_arg_stack.set(None);
                        yyval = Value::Node(
                            self.builder.arg( Token::from(yystack.owned_value_at(0)))?
                        );
                    },


  714 =>  /* f_arg_item: "(" f_margs rparen  */
  /* "src/parser/parse.y":6603  */
                    {
                        yyval = Value::Node(
                            self.builder.multi_lhs(
                                Some( Token::from(yystack.owned_value_at(2))),
                                 NodeList::from(yystack.owned_value_at(1)),
                                Some( Token::from(yystack.owned_value_at(0)))
                            )
                        );
                    },


  715 =>  /* f_arg: f_arg_item  */
  /* "src/parser/parse.y":6615  */
                    {
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  716 =>  /* f_arg: f_arg "," f_arg_item  */
  /* "src/parser/parse.y":6619  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(2));
                        nodes.push(  Node::from(yystack.owned_value_at(0)) );
                        yyval = Value::NodeList(nodes);
                    },


  717 =>  /* f_label: "label"  */
  /* "src/parser/parse.y":6628  */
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


  718 =>  /* f_kw: f_label arg_value  */
  /* "src/parser/parse.y":6645  */
                    {
                        self.current_arg_stack.set(None);
                        self.context.set_in_argdef(true);
                        yyval = Value::Node(
                            self.builder.kwoptarg( Token::from(yystack.owned_value_at(1)),  BoxedNode::from(yystack.owned_value_at(0)))?
                        );
                    },


  719 =>  /* f_kw: f_label  */
  /* "src/parser/parse.y":6653  */
                    {
                        self.current_arg_stack.set(None);
                        self.context.set_in_argdef(true);
                        yyval = Value::Node(
                            self.builder.since_after(21, yystack.location_at (0)).and_then(|()| self.builder.kwarg( Token::from(yystack.owned_value_at(0))))?
                        );
                    },


  720 =>  /* f_block_kw: f_label primary_value  */
  /* "src/parser/parse.y":6663  */
                    {
                        self.context.set_in_argdef(true);
                        yyval = Value::Node(
                            self.builder.kwoptarg( Token::from(yystack.owned_value_at(1)),  BoxedNode::from(yystack.owned_value_at(0)))?
                        );
                    },


  721 =>  /* f_block_kw: f_label  */
  /* "src/parser/parse.y":6670  */
                    {
                        self.context.set_in_argdef(true);
                        yyval = Value::Node(
                            self.builder.since_after(21, yystack.location_at (0)).and_then(|()| self.builder.kwarg( Token::from(yystack.owned_value_at(0))))?
                        );
                    },


  722 =>  /* f_block_kwarg: f_block_kw  */
  /* "src/parser/parse.y":6679  */
                    {
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  723 =>  /* f_block_kwarg: f_block_kwarg "," f_block_kw  */
  /* "src/parser/parse.y":6683  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(2));
                        nodes.push(  Node::from(yystack.owned_value_at(0)) );
                        yyval = Value::NodeList(nodes);
                    },


  724 =>  /* f_kwarg: f_kw  */
  /* "src/parser/parse.y":6692  */
                    {
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  725 =>  /* f_kwarg: f_kwarg "," f_kw  */
  /* "src/parser/parse.y":6696  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(2));
                        nodes.push(  Node::from(yystack.owned_value_at(0)) );
                        yyval = Value::NodeList(nodes);
                    },


  726 =>  /* kwrest_mark: "**"  */
  /* "src/parser/parse.y":6704  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  727 =>  /* kwrest_mark: "**arg"  */
  /* "src/parser/parse.y":6708  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  728 =>  /* f_no_kwarg: p_kwnorest  */
  /* "src/parser/parse.y":6714  */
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


  729 =>  /* f_kwrest: kwrest_mark "local variable or method"  */
  /* "src/parser/parse.y":6731  */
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


  730 =>  /* f_kwrest: kwrest_mark  */
  /* "src/parser/parse.y":6743  */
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


  731 =>  /* f_opt: f_arg_asgn f_eq arg_value  */
  /* "src/parser/parse.y":6756  */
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


  732 =>  /* f_block_opt: f_arg_asgn f_eq primary_value  */
  /* "src/parser/parse.y":6770  */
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


  733 =>  /* f_block_optarg: f_block_opt  */
  /* "src/parser/parse.y":6784  */
                    {
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  734 =>  /* f_block_optarg: f_block_optarg "," f_block_opt  */
  /* "src/parser/parse.y":6788  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(2));
                        nodes.push(  Node::from(yystack.owned_value_at(0)) );
                        yyval = Value::NodeList(nodes);
                    },


  735 =>  /* f_optarg: f_opt  */
  /* "src/parser/parse.y":6796  */
                    {
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  736 =>  /* f_optarg: f_optarg "," f_opt  */
  /* "src/parser/parse.y":6800  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(2));
                        nodes.push(  Node::from(yystack.owned_value_at(0)) );
                        yyval = Value::NodeList(nodes);
                    },


  737 =>  /* restarg_mark: "* (tSTAR2)"  */
  /* "src/parser/parse.y":6808  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  738 =>  /* restarg_mark: "*"  */
  /* "src/parser/parse.y":6812  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  739 =>  /* f_rest_arg: restarg_mark "local variable or method"  */
  /* "src/parser/parse.y":6818  */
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


  740 =>  /* f_rest_arg: restarg_mark  */
  /* "src/parser/parse.y":6831  */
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


  741 =>  /* blkarg_mark: "& (tAMPER2)"  */
  /* "src/parser/parse.y":6844  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  742 =>  /* blkarg_mark: "&"  */
  /* "src/parser/parse.y":6848  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  743 =>  /* f_block_arg: blkarg_mark "local variable or method"  */
  /* "src/parser/parse.y":6854  */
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


  744 =>  /* f_block_arg: blkarg_mark  */
  /* "src/parser/parse.y":6865  */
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


  745 =>  /* opt_f_block_arg: "," f_block_arg  */
  /* "src/parser/parse.y":6878  */
                    {
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  746 =>  /* opt_f_block_arg: none  */
  /* "src/parser/parse.y":6882  */
                    {
                        yyval = Value::NodeList( Box::default() );
                    },


  747 =>  /* singleton: var_ref  */
  /* "src/parser/parse.y":6888  */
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


  748 =>  /* @43: %empty  */
  /* "src/parser/parse.y":6898  */
                           { self.yylexer.lex_state.set(EXPR_BEG); yyval = Value::None; },


  749 =>  /* singleton: "( (tLPAREN2)" @43 expr rparen  */
  /* "src/parser/parse.y":6899  */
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


  750 =>  /* assoc_list: none  */
  /* "src/parser/parse.y":6932  */
                    {
                        yyval = Value::NodeList( Box::default() );
                    },


  751 =>  /* assoc_list: assocs trailer  */
  /* "src/parser/parse.y":6936  */
                    {
                        yyval =  yystack.owned_value_at(1);
                    },


  752 =>  /* assocs: assoc  */
  /* "src/parser/parse.y":6942  */
                    {
                        yyval = Value::NodeList( Box::new(vec![  Node::from(yystack.owned_value_at(0)) ]) );
                    },


  753 =>  /* assocs: assocs "," assoc  */
  /* "src/parser/parse.y":6946  */
                    {
                        let mut nodes =  BoxedNodeList::from(yystack.owned_value_at(2));
                        nodes.push( Node::from(yystack.owned_value_at(0)));
                        yyval = Value::NodeList(nodes);
                    },


  754 =>  /* assoc: arg_value "=>" arg_value  */
  /* "src/parser/parse.y":6954  */
                    {
                        yyval = Value::Node(
                            self.builder.pair(
                                 BoxedNode::from(yystack.owned_value_at(2)),
                                 Token::from(yystack.owned_value_at(1)),
                                 BoxedNode::from(yystack.owned_value_at(0))
                            )
                        );
                    },


  755 =>  /* assoc: "label" arg_value  */
  /* "src/parser/parse.y":6964  */
                    {
                        yyval = Value::Node(
                            self.builder.pair_keyword(
                                 Token::from(yystack.owned_value_at(1)),
                                 BoxedNode::from(yystack.owned_value_at(0))
                            )
                        );
                    },


  756 =>  /* assoc: "label"  */
  /* "src/parser/parse.y":6973  */
                    {
                        self.builder.since_after(31, yystack.location_at (0))?;
                        yyval = Value::Node(
                            self.builder.pair_label( Token::from(yystack.owned_value_at(0)))
                        );
                    },


  757 =>  /* assoc: "string begin" string_contents tLABEL_END arg_value  */
  /* "src/parser/parse.y":6980  */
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


  758 =>  /* assoc: "**arg" arg_value  */
  /* "src/parser/parse.y":6992  */
                    {
                        yyval = Value::Node(
                            self.builder.kwsplat( Token::from(yystack.owned_value_at(1)),  BoxedNode::from(yystack.owned_value_at(0)))
                        );
                    },


  759 =>  /* assoc: "**arg"  */
  /* "src/parser/parse.y":6998  */
                    {
                        yyval = Value::Node(
                            self.builder.forwarded_kwrestarg( Token::from(yystack.owned_value_at(0)))?
                        );
                    },


  760 =>  /* operation: "local variable or method"  */
  /* "src/parser/parse.y":7006  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  761 =>  /* operation: "constant"  */
  /* "src/parser/parse.y":7010  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  762 =>  /* operation: "method"  */
  /* "src/parser/parse.y":7014  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  763 =>  /* operation2: operation  */
  /* "src/parser/parse.y":7020  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  764 =>  /* operation2: op  */
  /* "src/parser/parse.y":7024  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  765 =>  /* operation3: "local variable or method"  */
  /* "src/parser/parse.y":7030  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  766 =>  /* operation3: "method"  */
  /* "src/parser/parse.y":7034  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  767 =>  /* operation3: op  */
  /* "src/parser/parse.y":7038  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  768 =>  /* dot_or_colon: tDOT  */
  /* "src/parser/parse.y":7044  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  769 =>  /* dot_or_colon: "::"  */
  /* "src/parser/parse.y":7048  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  770 =>  /* call_op: tDOT  */
  /* "src/parser/parse.y":7054  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  771 =>  /* call_op: "&."  */
  /* "src/parser/parse.y":7058  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  772 =>  /* call_op2: call_op  */
  /* "src/parser/parse.y":7064  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  773 =>  /* call_op2: "::"  */
  /* "src/parser/parse.y":7068  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  774 =>  /* opt_terms: %empty  */
  /* "src/parser/parse.y":7074  */
                    {
                        yyval = Value::None;
                    },


  775 =>  /* opt_terms: terms  */
  /* "src/parser/parse.y":7078  */
                    {
                        yyval = Value::None;
                    },


  776 =>  /* opt_nl: %empty  */
  /* "src/parser/parse.y":7084  */
                    {
                        yyval = Value::None;
                    },


  777 =>  /* opt_nl: "\n"  */
  /* "src/parser/parse.y":7088  */
                    {
                        yyval = Value::None;
                    },


  778 =>  /* rparen: opt_nl ")"  */
  /* "src/parser/parse.y":7094  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  779 =>  /* rbracket: opt_nl "]"  */
  /* "src/parser/parse.y":7100  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  780 =>  /* rbrace: opt_nl "}"  */
  /* "src/parser/parse.y":7106  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  781 =>  /* trailer: %empty  */
  /* "src/parser/parse.y":7112  */
                    {
                        yyval = Value::None;
                    },


  782 =>  /* trailer: "\n"  */
  /* "src/parser/parse.y":7116  */
                    {
                        yyval = Value::None;
                    },


  783 =>  /* trailer: ","  */
  /* "src/parser/parse.y":7120  */
                    {
                        yyval = Value::None;
                    },


  784 =>  /* term: ";"  */
  /* "src/parser/parse.y":7126  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  785 =>  /* term: "\n"  */
  /* "src/parser/parse.y":7130  */
                    {
                        yyval =  yystack.owned_value_at(0);
                    },


  786 =>  /* terms: term  */
  /* "src/parser/parse.y":7136  */
                    {
                        yyval = Value::None;
                    },


  787 =>  /* terms: terms ";"  */
  /* "src/parser/parse.y":7140  */
                    {
                        yyval = Value::None;
                    },


  788 =>  /* none: %empty  */
  /* "src/parser/parse.y":7146  */
                  {
                        yyval = Value::None;
                  },



/* "src/parser/parse.rs":11655  */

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

const YYPACT_NINF_: i32 = -1072;
const YYTABLE_NINF_: i32 = -789;

impl Parser {
    /* YYPACT[STATE-NUM] -- Index in YYTABLE of the portion describing
    STATE-NUM.  */
    #[allow(non_upper_case_globals)]
    const yypact_: &'static [i32] = &[
        -1072, 142, 4738, -1072, 8735, -1072, -1072, -1072, 13424, -1072, -1072, -1072, -1072,
        -1072, -1072, -1072, 9010, 9010, -1072, -1072, -1072, 7730, 7438, -1072, -1072, -1072,
        -1072, 346, 13279, 93, 24, 121, -1072, -1072, -1072, 6562, 7292, -1072, -1072, 6708, -1072,
        -1072, -1072, -1072, -1072, -1072, -1072, -1072, 11204, 11204, 11204, 11204, 211, 5737,
        187, 9695, 10106, 11889, -1072, 13134, -1072, -1072, -1072, 173, 283, 302, 309, 11204,
        11341, 1236, -1072, 689, -1072, 1378, -1072, -1072, 442, 234, 234, -1072, -1072, 90, 496,
        244, -1072, 455, 12012, -1072, 430, 3535, 55, 101, 488, -1072, 11478, 11478, -1072, -1072,
        10243, 12134, 12256, 12501, 12989, 9010, -1072, 666, 97, -1072, -1072, 506, -1072, -1072,
        -1072, -1072, -1072, -1072, -1072, -1072, -1072, -1072, -1072, -1072, 345, 412, -1072, 468,
        440, -1072, -1072, -1072, -1072, -1072, -1072, -1072, -1072, -1072, -1072, -1072, -1072,
        -1072, -1072, -1072, -1072, -1072, -1072, -1072, -1072, -1072, -1072, -1072, -1072, -1072,
        -1072, -1072, -1072, -1072, -1072, -1072, -1072, -1072, -1072, -1072, -1072, -1072, -1072,
        -1072, -1072, -1072, -1072, -1072, -1072, -1072, -1072, -1072, -1072, -1072, -1072, -1072,
        -1072, -1072, -1072, -1072, -1072, -1072, -1072, -1072, -1072, -1072, -1072, -1072, -1072,
        -1072, -1072, -1072, -1072, -1072, -1072, -1072, -1072, -1072, -1072, -1072, -1072, -1072,
        -1072, -1072, 467, -1072, -1072, -1072, 490, 11204, 576, 5875, 11204, 11204, 11204, -1072,
        11204, -1072, -1072, 558, 14958, 552, -1072, -1072, 571, 500, 71, 102, 699, 269, 706,
        -1072, -1072, 8872, -1072, 9010, 9147, -1072, -1072, 10381, -1072, 11478, 732, -1072, 707,
        6013, -1072, 6151, -1072, -1072, 715, 727, 234, 234, 90, -1072, 553, -1072, 790, 4132,
        4132, 480, -1072, -1072, 5737, 767, 689, -1072, 1378, 93, 754, -1072, -1072, 5875, 698,
        199, 242, -1072, 552, 747, 242, -1072, 93, 829, 12623, 1236, 752, 752, 766, -1072, 693,
        713, 749, 758, -1072, -1072, -1072, -1072, -1072, 740, -1072, 927, 1234, 509, -1072, -1072,
        -1072, -1072, -1072, -1072, -1072, 817, -1072, -1072, -1072, -1072, 8461, 11478, 11478,
        11478, 11478, 9284, 11478, 11478, 1680, 769, 772, 4887, 1680, -1072, 779, 4887, -1072,
        -1072, -1072, 806, -1072, -1072, -1072, -1072, -1072, 10519, -1072, 5737, 12378, 771,
        10519, -1072, 11204, 11204, 11204, 11204, 11204, -1072, -1072, 11204, 11204, 11204, 11204,
        11204, 11204, 11204, 11204, -1072, 11204, 11204, -1072, -1072, 11204, 11204, 11204, 11204,
        11204, 11204, 11204, 11204, 11204, -1072, -1072, 13831, 9010, 13904, 4887, 442, 181, 181,
        6289, 11478, 6289, 689, -1072, 782, 865, -1072, -1072, 827, 903, 129, 147, 151, 982, 1095,
        11478, 323, -1072, 797, 850, -1072, -1072, -1072, -1072, 96, 333, 357, 364, 424, 434, 504,
        545, 670, -1072, -1072, -1072, -1072, 682, -1072, -1072, -1072, 13977, -1072, -1072, 11341,
        11341, -1072, -1072, 308, -1072, -1072, -1072, 847, 11204, 11204, 9421, -1072, -1072,
        14050, 9010, 14123, 11204, 11204, 9832, -1072, 93, 496, 93, 834, -1072, -1072, 11204, 93,
        93, -1072, 823, 93, 837, -1072, 110, -1072, -1072, -1072, -1072, -1072, 13424, -1072,
        11204, 830, 843, 825, 853, 14050, 14123, 11204, 24, 93, -1072, -1072, 8598, 839, -1072,
        -1072, 9969, -1072, -1072, 10106, -1072, -1072, -1072, 707, 988, -1072, 859, -1072, -1072,
        12623, 14196, 9010, 14269, 1523, -1072, -1072, -1072, -1072, -1072, -1072, -1072, -1072,
        -1072, -1072, 1250, 83, 1294, 99, 11204, -1072, -1072, -1072, -1072, -1072, -1072, -1072,
        -1072, -1072, -1072, -1072, -1072, -1072, -1072, -1072, -1072, -1072, 1403, -1072, -1072,
        -1072, -1072, -1072, 860, -1072, -1072, 93, -1072, -1072, -1072, 862, -1072, 867, 11204,
        -1072, 869, 132, -1072, -1072, -1072, 874, 920, 878, 955, -1072, 11615, 1002, 1006, 689,
        11341, 1002, -1072, -1072, -1072, -1072, -1072, 11204, -1072, 891, 892, 974, -1072, 93,
        12623, 895, -1072, -1072, -1072, 978, 896, 3847, -1072, -1072, -1072, 1057, 337, 3668, 790,
        5027, 5027, 5027, 5027, 5165, 3755, 5027, 5027, 4132, 4132, 799, 799, 3668, 1305, 832,
        1305, 38, 38, 790, 790, 790, 14885, 762, 762, 7876, 6854, 8168, 7000, -1072, -1072, 727,
        -1072, 93, 93, 905, 526, -1072, 541, -1072, -1072, 7584, 1002, -1072, 5036, 1015, 5450,
        1002, 75, 1002, 1007, 1020, 155, 14342, 9010, 14415, -1072, 442, -1072, 988, -1072, -1072,
        -1072, 14488, 9010, 13977, 4887, 11478, -1072, -1072, -1072, -1072, -1072, -1072, 2467,
        -1072, 3975, -1072, -1072, -1072, 13424, 11204, -1072, 11204, 552, -1072, 706, 4401, 7146,
        93, 407, 420, -1072, -1072, -1072, -1072, -1072, -1072, 9558, -1072, 9832, -1072, -1072,
        11478, 14958, -1072, -1072, 11752, 11204, 727, 727, -1072, -1072, 550, -1072, 935, 242,
        12623, 859, 393, 646, 93, 483, 592, 1680, -1072, -1072, -1072, 1041, -1072, 64, -1072, 900,
        -1072, -1072, 334, 908, -1072, 790, 1403, 1446, -1072, 933, 93, 936, -1072, 551, -1072,
        -1072, -1072, 11204, 923, 1680, -1072, -1072, 530, -1072, -1072, -1072, 1680, -1072, -1072,
        1943, -1072, -1072, 346, -1072, 1018, 4588, -1072, -1072, -1072, 10656, 136, -1072, -1072,
        1022, 13674, -1072, 942, 941, -1072, 1002, 941, 1002, 948, 10793, 9284, -1072, 859, 12623,
        9284, 11341, 11204, 14561, 9010, 14634, -1072, -1072, -1072, 2774, 2774, 624, -1072, 4247,
        294, 1023, -1072, 1436, -1072, -1072, 423, -1072, 958, -1072, -1072, -1072, 964, -1072,
        975, -1072, 13632, -1072, -1072, -1072, -1072, 657, -1072, -1072, -1072, 331, -1072, -1072,
        -1072, -1072, -1072, -1072, -1072, -1072, -1072, 639, -1072, 953, 11341, 11341, -1072, 806,
        967, -1072, 595, 9421, 11341, 11341, -1072, -1072, 806, -1072, -1072, 745, -1072, 1092,
        -1072, -1072, -1072, -1072, -1072, -1072, 1020, 1002, -1072, 10930, 1002, 84, 119, 93, 174,
        226, 6289, 689, 11478, 4887, 1116, 646, -1072, 93, 1002, 110, 13569, 97, 496, -1072, -1072,
        -1072, -1072, 11204, 11204, 444, 11204, 11204, 93, 984, 110, 346, -1072, -1072, -1072, 597,
        93, 66, -1072, -1072, -1072, -1072, -1072, -1072, -1072, -1072, -1072, -1072, -1072, 93,
        -1072, 1403, -1072, 1373, -1072, -1072, -1072, -1072, -1072, 986, 987, -1072, 1063, 860,
        999, -1072, 1003, -1072, 999, 11341, 11204, 11204, 891, -1072, 1029, -1072, -1072, -1072,
        6289, 5599, -1072, -1072, 11204, 11204, -1072, 2126, 6151, -1072, -1072, 1004, -1072, 4887,
        -1072, 11204, 1008, -1072, 859, -1072, 14958, 8022, 8314, 93, 505, 579, -1072, -1072,
        -1072, -1072, 13632, 457, 93, 4529, -1072, 93, 1021, -1072, 395, 1005, -1072, -1072, 1193,
        -1072, -1072, -1072, -1072, 11478, -1072, 1098, 4529, 13632, 13632, 395, 1051, 2774, 2774,
        624, 728, 17, 3668, 3668, -1072, 11204, -1072, -1072, -1072, -1072, -1072, -1072, 11341,
        -1072, -1072, -1072, -1072, -1072, -1072, 6289, 11478, 1002, -1072, -1072, 1002, 3668,
        1002, -1072, 11204, -1072, 79, -1072, 236, 1002, 4887, 689, 1002, -1072, -1072, -1072,
        -1072, -1072, -1072, 11204, -1072, 9832, -1072, 11204, 1049, 1028, -1072, -1072, -1072,
        -1072, -1072, -1072, 1032, 1033, 1680, -1072, 1943, -1072, -1072, 1943, -1072, 1943, -1072,
        -1072, -1072, 13747, 14958, 14958, 12745, 181, -1072, -1072, 1159, 14958, 14958, 860,
        -1072, 93, 1039, 862, 1045, 12867, -1072, 1050, -1072, 1052, 1054, -1072, -1072, -1072,
        -1072, 1062, 594, 12, -1072, 1051, 1068, 1074, -1072, -1072, -1072, 93, -1072, -1072, 93,
        -1072, -1072, 1086, -1072, 1090, -1072, -1072, -1072, -1072, -1072, -1072, -1072, -1072,
        93, 93, 93, 93, 93, 93, 14958, -1072, -1072, -1072, 181, -1072, -1072, 181, 736, -1072,
        -1072, 11067, 5174, -1072, 1002, -1072, -1072, -1072, 1473, 4887, 6151, -1072, 1373, 1373,
        999, 1093, 999, 999, 11204, 1166, -1072, 1141, 219, 250, 264, 4887, -1072, -1072, 1094,
        -1072, 12867, 2187, -1072, -1072, 1170, 1190, 530, -1072, 2187, -1072, 1773, -1072, -1072,
        13632, -1072, 53, -1072, -1072, 13632, 4529, -1072, -1072, -1072, -1072, -1072, -1072,
        5036, -1072, 11478, 11478, 11204, -1072, 835, -1072, -1072, 559, -1072, -1072, 1002, 1101,
        6427, 1033, -1072, 1943, -1072, -1072, -1072, 14958, 270, 14707, 9010, 14780, 1006, -1072,
        1190, -1072, 1108, 1109, -1072, 14853, -1072, 860, 1110, -1072, 1115, 1110, 1118, 1118,
        -1072, -1072, 745, 5312, -1072, -1072, -1072, -1072, -1072, -1072, 1473, -1072, -1072,
        -1072, 1121, 999, 126, 224, 93, 271, 361, -1072, 2187, -1072, 1773, -1072, 1112, 1117,
        -1072, 1773, -1072, 1773, -1072, -1072, 13632, -1072, 131, -1072, -1072, -1072, 400, 1110,
        1126, 1110, 1110, -1072, -1072, -1072, -1072, 1773, -1072, -1072, -1072, 1110, -1072,
    ];

    /* YYDEFACT[STATE-NUM] -- Default reduction number in state STATE-NUM.
    Performed when YYTABLE does not specify something else to do.  Zero
    means the default is an error.  */
    #[allow(non_upper_case_globals)]
    const yydefact_: &'static [i32] = &[
        2, 0, 0, 1, 0, 378, 379, 380, 0, 371, 372, 373, 376, 374, 375, 377, 366, 367, 368, 369,
        389, 297, 297, 662, 661, 663, 664, 776, 0, 776, 0, 0, 666, 665, 667, 760, 762, 658, 657,
        761, 660, 649, 650, 651, 652, 600, 672, 673, 0, 0, 0, 0, 0, 0, 448, 788, 788, 106, 449,
        620, 620, 622, 624, 0, 0, 0, 0, 0, 0, 0, 3, 774, 6, 9, 34, 47, 39, 681, 681, 59, 77, 297,
        76, 0, 94, 0, 98, 108, 0, 68, 246, 266, 0, 325, 0, 0, 74, 74, 774, 0, 0, 0, 0, 335, 347,
        78, 345, 314, 315, 599, 601, 316, 317, 318, 320, 319, 321, 598, 639, 640, 597, 647, 668,
        669, 322, 0, 323, 82, 5, 8, 187, 198, 188, 211, 184, 204, 194, 193, 214, 215, 209, 192,
        191, 186, 212, 216, 217, 196, 185, 199, 203, 205, 197, 190, 206, 213, 208, 207, 200, 210,
        195, 183, 202, 201, 182, 189, 180, 181, 177, 178, 179, 137, 139, 138, 172, 173, 168, 150,
        151, 152, 159, 156, 158, 153, 154, 174, 175, 160, 161, 165, 169, 147, 149, 155, 157, 176,
        148, 162, 163, 164, 166, 167, 171, 170, 142, 144, 27, 140, 141, 143, 0, 756, 0, 0, 305,
        759, 300, 620, 0, 292, 291, 0, 273, 303, 92, 296, 788, 0, 668, 669, 0, 323, 788, 752, 93,
        776, 90, 0, 788, 472, 89, 776, 777, 0, 0, 22, 258, 0, 10, 0, 366, 367, 339, 473, 681, 681,
        0, 240, 0, 335, 241, 231, 232, 332, 18, 20, 0, 0, 774, 16, 19, 776, 96, 15, 327, 0, 0, 781,
        781, 274, 0, 0, 781, 750, 776, 0, 0, 0, 681, 681, 104, 370, 0, 114, 115, 122, 450, 644,
        643, 645, 642, 0, 641, 0, 0, 0, 607, 616, 612, 618, 253, 63, 252, 648, 784, 785, 4, 786,
        775, 0, 0, 0, 0, 0, 0, 0, 704, 0, 680, 0, 704, 678, 0, 0, 381, 476, 466, 83, 478, 344, 382,
        459, 461, 0, 110, 0, 102, 99, 0, 66, 0, 0, 0, 0, 0, 269, 270, 0, 0, 0, 0, 229, 230, 0, 0,
        64, 0, 0, 267, 268, 0, 0, 0, 0, 0, 0, 0, 0, 0, 770, 771, 0, 788, 0, 0, 73, 0, 0, 0, 0, 0,
        774, 354, 775, 0, 400, 399, 0, 0, 668, 669, 323, 132, 133, 0, 0, 135, 676, 0, 668, 669,
        323, 362, 207, 200, 210, 195, 177, 178, 179, 137, 138, 748, 70, 69, 747, 0, 91, 773, 772,
        0, 346, 602, 0, 0, 145, 755, 332, 304, 758, 299, 0, 0, 0, 0, 293, 302, 0, 788, 0, 0, 0, 0,
        294, 776, 291, 776, 0, 338, 298, 705, 776, 776, 287, 788, 776, 788, 286, 776, 343, 62, 24,
        26, 25, 0, 340, 0, 0, 0, 0, 0, 0, 0, 0, 0, 776, 330, 14, 775, 95, 328, 333, 783, 782, 275,
        783, 277, 334, 751, 0, 121, 112, 107, 648, 680, 0, 0, 788, 0, 704, 626, 646, 629, 627, 621,
        603, 604, 623, 605, 625, 0, 0, 0, 0, 0, 787, 7, 28, 29, 30, 31, 32, 60, 61, 711, 708, 707,
        706, 709, 717, 726, 705, 0, 738, 727, 742, 741, 737, 788, 728, 703, 776, 687, 710, 712,
        713, 715, 689, 719, 724, 788, 730, 413, 412, 735, 689, 740, 689, 744, 686, 0, 0, 788, 0, 0,
        0, 480, 80, 84, 482, 482, 305, 35, 310, 0, 38, 309, 776, 0, 100, 111, 58, 40, 56, 0, 278,
        303, 218, 36, 0, 323, 0, 238, 245, 247, 248, 249, 256, 257, 250, 251, 227, 228, 254, 255,
        0, 242, 244, 243, 233, 234, 235, 236, 237, 776, 271, 272, 760, 762, 761, 764, 471, 763,
        297, 469, 776, 776, 788, 760, 762, 761, 764, 470, 297, 0, 391, 0, 390, 0, 0, 0, 0, 352, 0,
        332, 0, 788, 0, 74, 360, 132, 133, 134, 674, 358, 0, 788, 0, 0, 0, 768, 769, 71, 760, 761,
        463, 297, 41, 278, 219, 48, 226, 0, 0, 754, 308, 306, 301, 788, 760, 761, 776, 760, 761,
        753, 337, 336, 778, 281, 280, 288, 283, 290, 342, 23, 0, 259, 11, 33, 0, 0, 0, 788, 225,
        21, 97, 17, 0, 781, 0, 105, 765, 120, 776, 760, 761, 704, 451, 454, 630, 0, 606, 0, 609, 0,
        614, 611, 0, 0, 615, 239, 0, 411, 403, 405, 776, 408, 401, 0, 685, 746, 679, 0, 0, 0, 696,
        718, 0, 684, 558, 729, 0, 699, 739, 0, 701, 743, 776, 261, 51, 262, 388, 364, 383, 788,
        788, 589, 682, 54, 264, 365, 0, 788, 480, 0, 788, 0, 313, 0, 0, 109, 103, 0, 0, 0, 0, 0,
        788, 0, 581, 587, 554, 0, 0, 0, 528, 776, 525, 542, 620, 0, 580, 67, 499, 505, 507, 509,
        503, 502, 538, 504, 547, 550, 553, 559, 560, 549, 512, 561, 513, 566, 567, 568, 571, 572,
        573, 574, 575, 577, 576, 578, 579, 557, 65, 0, 0, 0, 468, 87, 0, 474, 475, 288, 0, 0, 285,
        467, 85, 284, 326, 788, 392, 788, 350, 394, 75, 393, 351, 491, 0, 0, 385, 0, 0, 765, 331,
        776, 760, 761, 0, 0, 0, 0, 132, 133, 136, 776, 0, 776, 0, 462, 79, 146, 757, 307, 295, 0,
        0, 475, 0, 0, 776, 788, 776, 776, 329, 276, 113, 475, 776, 0, 631, 635, 636, 637, 628, 638,
        608, 610, 617, 613, 619, 776, 410, 0, 714, 0, 745, 731, 415, 688, 716, 689, 689, 725, 730,
        788, 689, 736, 689, 713, 689, 0, 0, 0, 590, 591, 788, 592, 384, 386, 0, 0, 13, 596, 0, 0,
        477, 776, 0, 439, 438, 0, 479, 0, 460, 308, 311, 37, 101, 57, 279, 760, 761, 776, 760, 761,
        569, 570, 133, 585, 0, 530, 776, 531, 535, 776, 0, 524, 0, 0, 527, 541, 0, 582, 654, 653,
        655, 0, 583, 0, 500, 0, 0, 548, 552, 564, 565, 0, 511, 510, 0, 0, 556, 0, 46, 223, 45, 224,
        88, 779, 0, 43, 221, 44, 222, 86, 387, 0, 0, 0, 395, 397, 0, 0, 0, 356, 0, 484, 0, 355,
        475, 0, 0, 0, 0, 475, 363, 749, 72, 464, 465, 0, 282, 289, 341, 0, 0, 442, 457, 455, 452,
        632, 402, 404, 406, 409, 0, 692, 0, 694, 683, 0, 700, 0, 697, 702, 52, 49, 53, 263, 0, 0,
        594, 595, 788, 55, 265, 788, 437, 776, 0, 713, 421, 721, 722, 788, 733, 421, 421, 419, 481,
        81, 483, 312, 475, 776, 522, 545, 533, 532, 523, 536, 620, 776, 780, 555, 776, 506, 501,
        538, 508, 539, 543, 551, 546, 562, 563, 586, 521, 517, 776, 776, 776, 776, 776, 776, 260,
        42, 220, 398, 0, 348, 349, 0, 496, 353, 485, 0, 0, 357, 0, 675, 359, 453, 0, 0, 0, 633, 0,
        0, 689, 689, 689, 689, 0, 0, 593, 0, 668, 669, 323, 0, 12, 418, 0, 440, 0, 422, 430, 428,
        0, 720, 0, 417, 0, 433, 0, 435, 529, 0, 537, 0, 526, 584, 0, 0, 514, 515, 516, 518, 519,
        520, 0, 492, 0, 0, 0, 486, 788, 361, 446, 776, 444, 447, 0, 0, 0, 407, 693, 0, 690, 695,
        698, 50, 332, 0, 788, 0, 788, 441, 732, 420, 421, 421, 332, 0, 723, 788, 421, 734, 421,
        421, 534, 539, 540, 544, 788, 0, 497, 498, 487, 489, 490, 488, 0, 443, 458, 456, 0, 689,
        765, 331, 776, 760, 761, 588, 0, 425, 0, 427, 765, 331, 416, 0, 434, 0, 431, 436, 0, 396,
        788, 445, 634, 691, 475, 421, 421, 421, 421, 494, 495, 493, 426, 0, 423, 429, 432, 421,
        424,
    ];

    /* YYPGOTO[NTERM-NUM].  */
    #[allow(non_upper_case_globals)]
    const yypgoto_: &'static [i32] = &[
        -1072, -1072, -1072, 1014, -1072, 60, 781, -316, 340, -1072, 775, -1072, 35, -1072, -243,
        -1072, 3, -255, -33, -1072, -1072, 366, 2025, 2324, -1072, -62, -84, -1072, -42, -214,
        -695, -1072, 1019, -10, 1147, -153, 69, -7, -1072, -427, 9, 3122, -371, 1169, -55, -5,
        -1072, -1072, 1, -1072, 3809, -1072, 1177, -1072, 1228, -1072, 144, -14, 599, -340, 111,
        82, -1072, -389, -210, 33, -1072, -303, -17, -1072, -1072, -1072, -1072, -1072, -1072,
        -1072, -1072, 816, -1072, -1072, -1072, -1072, -1072, -1072, -1072, -1072, -1072, -1072,
        -1072, -1072, -1072, -1072, -1072, 498, -1072, -326, 1822, -376, -1072, 29, -792, -1072,
        -827, -819, 536, 359, 239, 189, -1072, 330, -892, -1072, -1072, 516, -1072, -869, -1072,
        47, -1072, 324, -1072, -1072, -1072, -1072, -1072, -1072, -1072, 399, -1072, -1072, -1072,
        -96, -1072, -1072, 520, -1072, 726, -1072, -1072, -810, -1072, 26, -1072, -1072, -1072,
        -1072, -543, 380, -1072, -1072, -1072, -1072, 307, -1072, -1072, -52, -1072, -569, -716,
        -860, -775, -893, -175, -1072, 306, -1072, -1072, -196, 315, -1072, -669, 311, -1072,
        -1072, -1072, 91, -1072, -1072, 228, 940, 1103, -1072, 1213, 1247, 1354, 1718, -1072, 802,
        2212, -1072, 2279, 2326, -1072, -1072, -58, -1072, -1072, -247, -1072, -1072, -1072, -1072,
        -1072, -1072, -1072, 7, -1072, -1072, -1072, -1072, 11, -1072, 2865, -1, 1226, 686, 2746,
        -1072, -1072, 54, 591, 65, -1072, -209, -407, -287, -200, -1020, -411, -314, -729, -338,
        -86, 572, 150, -1072, -1072, 56, -1072, -706, -690, -1071, 167, 593, -1072, -643, -1072,
        523, -533, -1072, -1072, -1072, 70, -421, 46, -353, -1072, -1072, -87, -1072, -25, 742,
        279, 487, 232, -234, -57, 10, -2,
    ];

    /* YYDEFGOTO[NTERM-NUM].  */
    #[allow(non_upper_case_globals)]
    const yydefgoto_: &'static [i32] = &[
        0, 1, 2, 70, 71, 72, 248, 571, 572, 268, 269, 484, 270, 474, 74, 768, 75, 592, 76, 615,
        601, 423, 254, 255, 889, 386, 388, 389, 79, 80, 578, 783, 256, 82, 83, 271, 84, 85, 86,
        502, 87, 221, 406, 407, 204, 205, 206, 682, 630, 208, 89, 476, 377, 90, 223, 276, 597, 631,
        856, 462, 463, 236, 237, 225, 445, 637, 585, 586, 91, 384, 717, 705, 869, 653, 882, 880,
        668, 258, 93, 94, 95, 96, 97, 98, 99, 100, 101, 102, 338, 341, 774, 951, 872, 1028, 1029,
        772, 259, 646, 865, 1030, 1031, 398, 743, 744, 745, 746, 548, 752, 753, 1232, 1179, 1180,
        1090, 959, 960, 1057, 1212, 1213, 275, 104, 296, 509, 910, 727, 1061, 1157, 1156, 342, 580,
        105, 106, 339, 576, 579, 781, 782, 784, 785, 1039, 873, 1254, 870, 1034, 1248, 1292, 1144,
        812, 1108, 814, 815, 1011, 1012, 816, 989, 981, 983, 984, 985, 818, 819, 1122, 987, 820,
        821, 822, 823, 824, 549, 826, 827, 828, 829, 830, 831, 832, 775, 947, 1082, 953, 107, 108,
        109, 110, 111, 112, 113, 520, 732, 114, 522, 115, 116, 521, 523, 301, 304, 305, 514, 730,
        729, 911, 1062, 1158, 1217, 915, 117, 118, 302, 119, 120, 121, 999, 228, 229, 124, 230,
        231, 664, 881, 327, 328, 329, 330, 930, 755, 551, 552, 553, 554, 940, 556, 557, 558, 559,
        1095, 1096, 560, 561, 562, 563, 564, 1097, 1098, 565, 566, 567, 568, 569, 749, 426, 669,
        281, 466, 233, 127, 711, 634, 672, 667, 430, 316, 457, 458, 850, 991, 494, 647, 393, 273,
    ];

    /* YYTABLE[YYPACT[STATE-NUM]] -- What to do in state STATE-NUM.  If
    positive, shift that token.  If negative, reduce the rule whose
    number is the opposite.  If YYTABLE_NINF, syntax error.  */
    #[allow(non_upper_case_globals)]
    const yytable_: &'static [i32] = &[
        128, 123, 303, 123, 300, 383, 220, 220, 239, 207, 431, 648, 555, 390, 317, 209, 555, 575,
        429, 219, 219, 454, 453, 245, 461, 931, 311, 758, 633, 207, 643, 694, 817, 387, 662, 209,
        391, 73, 465, 73, 291, 317, 636, 573, 496, 598, 817, 424, 498, 226, 226, 936, 123, 279,
        283, 687, 294, 517, 519, 1035, 207, 385, 385, 687, 129, 385, 290, 336, 644, 291, 1033, 938,
        843, 392, 694, 331, 331, 676, 720, 347, 313, 318, 291, 291, 291, 294, 232, 232, 277, 1091,
        986, 1110, 645, 220, 633, 1059, 643, 1064, 400, 410, 410, 410, 864, 207, 240, 591, 219,
        1066, 691, -127, 1123, 933, 1000, 485, 1240, 350, 334, 550, 939, 510, -776, 550, 272, 334,
        1109, 278, 282, 224, 234, 712, 510, 747, 332, 977, 978, 1214, 226, 355, 356, -127, 449,
        1120, 3, 333, -129, 949, 950, 324, 325, 734, 247, 950, 242, 1019, -123, 712, 868, 242, 762,
        441, 765, 791, 1026, 337, -662, 738, 759, 723, 635, -370, -670, 482, -124, 232, 512, 513,
        -131, 1116, 677, 680, -130, 373, 374, 375, 760, 512, 513, 368, 369, 1060, 591, 591, 587,
        -662, 645, 555, 1240, -370, -370, -126, -123, -671, 735, 917, 1148, 508, 1186, 1188, 468,
        -118, 470, 317, 123, 314, 427, 315, 335, 314, 739, 315, -760, 1175, 728, 335, 446, 455,
        238, 220, 455, -370, 446, -124, -123, 242, 635, 1214, 467, -129, 219, 239, 219, 219, 336,
        487, -120, 128, 123, 249, 123, 780, 242, -128, 331, 331, -114, -761, 453, 527, 528, 529,
        530, -125, -760, -124, -127, 123, -127, 263, 226, 291, 226, 464, -115, 733, 123, 733, -122,
        -131, 488, 501, -121, 694, 73, -130, -126, 294, 385, 385, 385, 385, 274, 532, 533, 635,
        885, 1132, 1135, 1123, 503, -117, 550, 582, 1123, 1246, 712, 232, 593, 232, 479, 480, 657,
        687, 306, 687, 712, 1099, 876, 123, 859, 314, 333, 315, 123, 863, 492, 867, 886, 650, 123,
        291, 747, 923, 123, 1064, 317, 272, 1245, 1126, 1127, 493, 1218, 1268, 1270, 931, 123, 294,
        456, 1275, 459, 1277, 1278, -119, 887, 73, 333, 589, 385, -123, 531, -123, -761, -116,
        -129, -788, -129, 969, 652, 495, 451, 642, 326, 659, 455, 343, -128, 660, 584, 938, 526,
        661, 467, 584, 493, 123, 641, 219, 1246, 123, -124, 123, -124, 593, 593, 267, 1293, 1295,
        1296, 1297, -131, 1253, 510, -661, -131, 1071, -131, 825, 1299, 483, -130, -126, -130,
        -126, 555, -125, 272, 1243, 675, 1252, -118, 825, 1244, -776, 307, 937, 1162, -663, 941,
        632, 1008, 632, -661, 641, -664, 980, 242, 642, 434, -130, 455, 909, 555, 308, 635, 633,
        -670, 643, 467, 555, 309, 931, 641, 219, 635, 801, -663, 512, 513, 974, 963, 1009, 965,
        -664, 446, 687, 446, 817, -131, 1010, 642, 704, -114, 946, 540, 920, -123, 207, 632, 1238,
        895, 324, 325, 209, 241, 641, 906, 918, 242, 123, 291, 1290, 918, 1145, -666, 632, 642,
        632, -118, 455, 501, -128, 901, -128, -665, 544, 294, 467, 899, 1113, -117, 641, 219, -671,
        798, 747, 688, 747, 777, 550, -118, 900, 469, -666, -118, 1000, 340, 1068, 1070, 632, 632,
        -760, 1073, -665, 1075, -118, 1076, 1234, -126, -115, -125, 434, -125, -124, 1241, 1052,
        1036, 931, 750, 1040, 1001, -128, 489, 591, 632, 267, 632, 1174, 379, 1000, 750, 348, 769,
        1047, 718, 1184, 778, -122, 1045, 433, 379, -131, 776, 291, -667, -125, 879, 510, 518, 679,
        681, 483, 344, 501, -545, 635, 380, 381, -117, 294, 539, 478, 1015, 1017, 435, 866, 679,
        681, 380, 447, 1022, 1024, 841, -667, 591, 591, 853, -121, 267, 540, -117, -130, 591, 591,
        -117, -656, 841, 490, 382, -119, 60, 847, 1093, 379, -116, -117, 1287, 853, 241, 713, 448,
        855, 512, 513, 437, 694, -126, 446, 888, 1128, 544, 545, 854, 858, -656, 642, 1092, 123,
        455, 123, 1103, 380, 481, -117, 443, 642, 467, -126, 455, 842, 641, 219, 545, 546, 855,
        1149, 467, 687, -119, 123, 641, 219, -128, 842, 903, 759, 858, -109, 660, 892, 854, -95,
        979, 448, 546, 207, 1255, 267, 446, 442, 125, 209, 125, 1013, 895, 1021, 1021, -119, 444,
        847, 855, 242, -116, 632, 291, 632, 1142, 1273, 1172, 1143, -128, 1146, 858, 632, 907, 632,
        -331, 848, 1150, -119, 294, 1153, -116, -119, -116, -125, -125, 857, -116, 1151, 649, 1161,
        651, 1163, -119, 695, 379, 696, 1164, -116, -659, 125, 698, 699, -331, -331, 701, 1006,
        1007, 703, 747, 747, 670, 993, 593, 555, 1219, 1221, 1222, 1223, 891, 1027, 950, 379, 380,
        428, 715, 1203, 1138, -659, 1204, 243, 902, 246, 948, 954, -331, 291, 1205, 1206, 591, 671,
        961, -668, -761, 961, 642, 501, 471, 455, 123, 380, 506, 294, 123, 825, 1050, 467, 472,
        473, 450, 641, 219, 841, 841, 593, 593, 841, 510, 584, 825, -668, -668, 593, 593, 935,
        1114, 825, 825, -669, 92, 1044, 92, 507, 841, 1043, 968, 1210, -323, 314, 970, 315, 751,
        452, 227, 227, 424, 491, 1133, 1136, 825, 350, 1215, -668, 632, 475, 632, -669, -669, 1239,
        385, 1242, 950, 235, 871, 1284, -323, -323, 363, 364, 1032, 511, 1032, 512, 513, 238, 1092,
        -776, 790, 350, 242, 92, 486, 1092, 1094, 292, 497, 712, 350, -669, 123, 504, 504, 123,
        1260, -94, 227, 500, -323, 1263, 326, 1257, 207, 505, 366, 367, 524, 379, 590, 370, 570,
        125, 446, -677, 292, 371, 372, 373, 374, 375, 574, 350, 227, 227, 577, 510, 227, 397, 408,
        408, 379, 227, 525, 654, 902, 380, 655, 811, 363, 364, 658, 1286, 663, 1288, 1077, 125,
        750, 125, 1117, 697, 1289, 811, 371, 372, 373, 374, 375, 1083, 380, 665, 700, 1119, 123,
        123, 125, 1092, 709, 656, 1298, 707, 123, 1131, 1134, 125, 702, 123, -109, 385, 515, 1141,
        512, 513, 708, 683, 763, 371, 372, 373, 374, 375, 666, 593, 841, 813, 710, 841, 719, 748,
        860, 1152, 862, 1016, 1018, -414, 754, 510, 757, 813, 385, 1023, 1025, 761, 841, 841, 841,
        764, 125, 841, 841, 766, -760, 125, 841, 841, 771, 635, 773, 125, -303, 788, 789, 125, 792,
        81, 793, 81, 925, 794, 499, 123, 861, 92, 852, 125, 868, 841, 125, 81, 81, 871, 905, 919,
        1016, 1018, 123, 1023, 1025, 842, 515, 921, 512, 513, -656, 227, 929, 227, 227, 1192, -332,
        227, 924, 227, 842, 926, 943, 92, 291, 92, 955, 842, 842, 957, 125, 958, 81, -304, 125,
        992, 125, 291, -656, -656, 1170, 1228, 92, 954, -332, -332, 750, 81, 1002, 1003, 842, 92,
        1094, 410, 750, 912, 913, 1094, 914, 1094, 1004, 1094, 292, 1014, 1020, 46, 47, 950, -760,
        1054, -656, 1067, 1069, 81, 81, 760, -332, 81, -760, 125, 125, -761, 81, 851, 1072, 379,
        811, 811, 1074, 1081, 811, 1102, 1115, -306, 92, 227, 227, 227, 227, 92, 227, 227, -765,
        1249, 1250, 92, 1112, 811, 123, 92, 799, 1000, 1154, 380, 796, 123, 123, 1159, 1160, 227,
        291, 92, 292, -659, 599, 1139, 1155, 1048, 949, 1176, 1178, 123, 385, 385, 125, 1183, 410,
        1185, 898, 1187, 1053, 1094, 1055, 1094, -765, 797, 982, -307, 1094, 841, 1094, -659, -659,
        1190, 841, 841, 1139, 1088, 227, 1191, 92, 1063, 123, 1005, 92, 227, 92, 1032, 1094, 379,
        908, 1195, -765, -765, 642, 1196, 123, 455, 1220, 1042, 227, -761, 1225, -659, 1230, 467,
        1235, 776, 1258, 641, 219, -761, 81, 1267, 1269, 1274, 750, 380, 1226, 935, 1276, 1283,
        -765, 1279, -765, 1032, 395, 123, -760, 599, 599, 1294, -760, -761, 81, 1049, 81, 81, 379,
        510, 81, 477, 81, 716, 227, 714, 81, 378, 81, 1227, 412, 927, 632, 952, 632, 890, 1280,
        922, 841, 1032, 927, 1177, 632, 1065, 280, 81, 380, 1236, 1089, 1130, 1051, 1084, 1085,
        988, 81, 41, 42, 43, 44, 1101, 510, 964, 1282, 962, 92, 811, 786, 1291, 811, 1121, 1124,
        1118, 515, 1173, 512, 513, 510, 1116, 666, 1125, 1266, 292, 432, 227, 737, 811, 811, 811,
        425, 934, 811, 811, 125, 1237, 125, 811, 811, 81, 81, 81, 81, 81, 81, 81, 81, 1233, 1193,
        932, 81, 0, 0, 0, 81, 516, 125, 512, 513, 0, 811, 0, 510, 1106, 81, 1041, 81, 0, 844, 81,
        1140, 731, 0, 512, 513, 1046, 0, 0, 0, 849, 849, 0, 0, 982, 350, 0, 0, 1189, 227, 0, 0, 0,
        227, 982, 982, 0, 0, 0, 1194, 0, 0, 363, 364, 81, 0, 81, 292, 0, 0, 81, 81, 81, 1197, 1198,
        1199, 736, 813, 512, 513, 1088, 319, 320, 321, 322, 323, 81, 1088, 534, 1088, 535, 536,
        537, 538, 0, 0, 849, 0, 0, 367, 0, 0, 436, 0, 0, 438, 439, 440, 0, 371, 372, 373, 374, 375,
        0, 81, 81, 0, 534, 0, 535, 536, 537, 538, 1105, 92, 0, 92, 849, 0, 81, 0, 0, 1107, 0, 227,
        1111, 741, 125, 0, 0, 0, 125, 125, 1100, 227, 0, 92, 227, 0, 0, 994, 1209, 995, 996, 0,
        997, 0, 0, 1129, 1216, 534, 0, 535, 536, 537, 538, 741, 0, 1088, 81, 1088, 942, 742, 0,
        1229, 1088, 811, 1088, 0, 0, 0, 811, 811, 227, 0, 0, 0, 1211, 81, 535, 536, 537, 538, 125,
        125, 1088, 0, 292, 0, 998, 0, 125, 125, 833, 0, 1247, 0, 0, 0, 0, 849, 990, 0, 0, 0, 0, 0,
        833, 0, 1259, 0, 0, 0, 0, 0, 0, 0, 125, 0, 0, 125, 0, 0, 583, 0, 0, 0, 534, 596, 535, 536,
        537, 538, 539, 0, 0, 0, 0, 0, 0, 1281, 81, 0, 0, 0, 81, 0, 0, 0, 0, 0, 0, 540, 0, 0, 811,
        0, 92, 0, 0, 292, 92, 599, 0, 0, 227, 541, 0, 0, 0, 849, 0, 0, 1200, 1201, 1202, 542, 0, 0,
        0, 849, 0, 543, 544, 545, 0, 0, 0, 0, 125, 125, 0, 0, 0, 0, 0, 0, 125, 1056, 0, 0, 0, 125,
        1058, 0, 0, 546, 0, 0, 0, 0, 726, 0, 599, 599, 0, 0, 81, 547, 81, 0, 599, 599, 684, 686, 0,
        0, 81, 0, 0, 0, 0, 280, 0, 0, 0, 0, 81, 0, 81, 81, 0, 0, 0, 0, 0, 0, 92, 0, 227, 92, 0,
        1058, 1100, 0, 0, 834, 0, 927, 125, 1100, 0, 1100, 0, 0, 0, 125, 0, 849, 0, 834, 0, 686, 0,
        0, 280, 81, 849, 0, 0, 849, 125, 0, 0, 534, 0, 535, 536, 537, 538, 539, 0, 0, 0, 833, 833,
        0, 0, 833, 0, 0, 0, 1285, 849, 0, 0, 0, 0, 0, 540, 227, 0, 0, 0, 0, 833, 0, 0, 0, 92, 92,
        0, 0, 541, 0, 0, 0, 92, 0, 0, 0, 0, 92, 542, 0, 0, 0, 0, 756, 543, 544, 545, 1100, 0, 1100,
        0, 0, 0, 0, 1100, 0, 1100, 0, 0, 0, 0, 0, 0, 0, 0, 81, 787, 0, 546, 81, 81, 227, 0, 81,
        1100, 0, 0, 0, 0, 0, 547, 103, 534, 103, 535, 536, 537, 538, 539, 1058, 0, 0, 125, 0, 599,
        103, 103, 0, 0, 125, 125, 92, 227, 0, 0, 835, 0, 540, 0, 0, 0, 0, 0, 990, 0, 125, 92, 0, 0,
        835, 0, 81, 81, 0, 0, 0, 0, 0, 0, 81, 81, 542, 103, 849, 849, 849, 0, 0, 544, 545, 0, 0, 0,
        0, 0, 0, 125, 103, 0, 0, 0, 0, 0, 0, 1168, 81, 0, 81, 81, 0, 125, 546, 834, 834, 0, 0, 834,
        1182, 893, 0, 894, 0, 0, 103, 103, 0, 0, 103, 833, 0, 0, 833, 103, 834, 0, 686, 0, 280, 0,
        0, 0, 125, 0, 0, 0, 0, 0, 0, 833, 833, 833, 0, 0, 833, 833, 0, 0, 0, 833, 833, 0, 1256,
        836, 0, 0, 0, 0, 0, 81, 0, 0, 0, 92, 0, 0, 0, 836, 81, 81, 92, 92, 833, 0, 0, 0, 81, 0,
        928, 0, 0, 81, 0, 0, 0, 0, 92, 0, 0, 0, 0, 1231, 0, 534, 0, 535, 536, 537, 538, 539, 945,
        0, 0, 849, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 967, 81, 0, 92, 540, 227, 227, 0, 0, 0, 0, 77, 0,
        77, 0, 0, 0, 92, 541, 103, 0, 0, 0, 0, 81, 77, 77, 227, 542, 0, 0, 81, 81, 835, 835, 544,
        545, 835, 0, 0, 0, 103, 0, 103, 103, 0, 81, 103, 92, 103, 0, 0, 0, 103, 835, 103, 0, 0,
        546, 0, 0, 0, 77, 0, 686, 0, 288, 0, 834, 0, 0, 834, 103, 0, 0, 0, 0, 0, 0, 0, 0, 103, 0,
        0, 1038, 0, 0, 0, 834, 834, 834, 0, 0, 834, 834, 288, 0, 0, 834, 834, 0, 0, 0, 0, 0, 0, 0,
        0, 288, 288, 288, 0, 77, 0, 833, 0, 0, 0, 0, 833, 833, 834, 0, 0, 103, 103, 103, 103, 103,
        103, 103, 103, 0, 0, 0, 103, 0, 0, 0, 103, 836, 836, 0, 0, 836, 0, 0, 0, 0, 103, 0, 103,
        81, 0, 103, 0, 0, 0, 0, 81, 81, 836, 534, 0, 535, 536, 537, 538, 539, 0, 0, 0, 0, 0, 0, 81,
        0, 0, 1104, 0, 0, 0, 0, 0, 0, 0, 0, 540, 103, 0, 103, 0, 0, 0, 103, 103, 103, 0, 0, 0, 0,
        0, 0, 833, 0, 0, 81, 0, 81, 81, 103, 542, 835, 0, 0, 835, 0, 543, 544, 545, 81, 0, 77, 534,
        0, 535, 536, 537, 538, 539, 81, 0, 835, 835, 835, 0, 0, 835, 835, 103, 103, 546, 835, 835,
        77, 0, 77, 77, 540, 1147, 242, 81, 0, 547, 103, 0, 77, 0, 77, 0, 0, 0, 0, 0, 0, 835, 280,
        0, 0, 0, 0, 0, 542, 0, 0, 77, 0, 834, 543, 544, 545, 0, 834, 834, 77, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 103, 288, 0, 0, 0, 0, 0, 0, 546, 837, 0, 0, 0, 0, 0, 0, 78, 0, 78, 103, 547, 0, 0,
        837, 0, 836, 0, 0, 836, 0, 78, 78, 0, 77, 0, 0, 0, 0, 77, 0, 0, 0, 0, 0, 77, 836, 836, 836,
        77, 0, 836, 836, 0, 0, 0, 836, 836, 0, 0, 0, 77, 288, 0, 77, 0, 0, 1208, 78, 0, 0, 0, 289,
        834, 0, 0, 0, 0, 0, 836, 0, 0, 0, 103, 0, 0, 0, 103, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 77, 0,
        77, 289, 0, 0, 77, 0, 77, 0, 0, 0, 0, 0, 0, 0, 289, 289, 289, 0, 78, 0, 0, 0, 0, 0, 0, 0,
        1251, 0, 835, 0, 0, 0, 0, 835, 835, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 77, 77, 0, 0,
        0, 0, 0, 0, 0, -788, 103, 0, 103, 0, 0, 77, 0, -788, -788, -788, 103, 0, -788, -788, -788,
        0, -788, 0, 0, 0, 103, 0, 103, 103, -788, -788, -788, 0, 0, 0, 0, 0, 0, 0, 0, 0, -788,
        -788, 0, -788, -788, -788, -788, -788, 0, 77, 0, 0, 0, 0, 0, 0, 837, 837, 0, 0, 837, 0,
        835, 103, 0, 0, 288, 0, 77, 0, 0, -788, 0, 78, 0, 0, 0, 837, 0, 0, 836, 0, 0, 0, 0, 836,
        836, 0, 0, 0, 0, 0, 0, 0, 0, 78, 0, 78, 78, -788, -788, 0, 0, 0, 0, 0, -788, 78, 0, 78, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -788, 0, 0, 78, 0, 0, -788, -788, 0, 0, 0, 0, 78, 0, 0,
        0, 238, -788, -788, 0, -788, 0, 0, 289, 103, 0, 288, 0, 103, 103, 0, 0, 103, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 836, 0, 0, 0, 0, 0, 0, 0, 0, 78, 0, 0, 0, 0, 78, 0, 0, 0, 0, 0, 78,
        0, 0, 0, 78, 0, 0, 0, 0, 0, 0, 0, 0, 0, 103, 103, 78, 289, 77, 78, 77, 0, 103, 103, 0, 0,
        0, 0, 77, 0, 0, 0, 0, 0, 0, 0, 0, 0, 77, 0, 77, 0, 0, 0, 0, 0, 837, 0, 103, 837, 103, 103,
        0, 78, 0, 78, 0, 0, 0, 78, 0, 78, 0, 0, 0, 0, 837, 837, 837, 0, 0, 837, 837, 0, 0, 0, 837,
        837, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 288, 0, 0, 0, 126, 0, 126, 0, 837, 0, 0, 0, 0,
        78, 78, 0, 0, 0, 0, 0, 103, 0, 0, 0, 0, 0, 0, 0, 78, 103, 103, 0, 0, 0, 0, 0, 0, 103, 0, 0,
        0, 0, 103, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 126, 0, 0, 0, 295, 0, 0, 0, 23, 24, 25, 26,
        0, 78, 838, 77, 0, 0, 288, 77, 77, 103, 0, 77, 32, 33, 34, 0, 838, 0, 289, 0, 78, 295, 41,
        42, 43, 44, 45, 0, 0, 0, 0, 0, 103, 0, 401, 411, 411, 0, 0, 103, 103, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 103, 0, 122, 0, 122, 77, 77, 0, 0, 0, 0, 0, 0, 77, 77, 839, 0, 0, 0, 58,
        59, 60, 61, 62, 63, 64, 65, 66, 0, 839, 0, 0, 0, 0, 0, 0, 0, 0, 0, 77, 0, 0, 77, 837, 0, 0,
        0, 289, 837, 837, 0, 0, 0, 122, 0, 0, 0, 293, 0, 0, 287, 0, 840, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 840, 0, 0, 0, 0, 0, 0, 0, 0, 0, 293, 0, 0, 0, 0, 0, 0, 0, 126, 0, 0, 0, 0, 399,
        409, 409, 409, 0, 0, 78, 103, 78, 0, 0, 0, 77, 77, 103, 103, 78, 0, 0, 0, 77, 0, 0, 0, 0,
        77, 78, 0, 78, 126, 103, 126, 0, 837, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 126, 0,
        838, 838, 0, 0, 838, 0, 0, 126, 0, 0, 0, 103, 0, 103, 103, 0, 0, 0, 295, 0, 0, 838, 0, 0,
        0, 103, 0, 0, 0, 289, 0, 0, 77, 0, 0, 103, 0, 0, 0, 77, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 126,
        0, 0, 0, 77, 126, 103, 0, 0, 0, 0, 126, 0, 0, 122, 126, 0, 839, 839, 0, 0, 839, 0, 0, 0, 0,
        0, 126, 295, 0, 600, 0, 0, 0, 0, 0, 0, 0, 839, 0, 0, 0, 288, 0, 0, 0, 0, 0, 122, 78, 122,
        0, 289, 78, 78, 288, 0, 78, 0, 0, 88, 0, 88, 0, 840, 840, 126, 122, 840, 0, 126, 0, 126, 0,
        0, 0, 122, 0, 0, 0, 0, 0, 0, 0, 0, 840, 0, 293, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 78, 78, 0, 0, 0, 77, 88, 0, 78, 78, 600, 600, 77, 77, 122, 0, 0, 0, 0, 122, 0, 0,
        0, 0, 838, 122, 0, 838, 77, 122, 0, 0, 0, 288, 78, 0, 0, 78, 0, 0, 0, 122, 293, 0, 838,
        838, 838, 0, 0, 838, 838, 0, 396, 0, 838, 838, 0, 0, 0, 77, 0, 0, 0, 0, 0, 126, 0, 0, 0, 0,
        0, 0, 0, 77, 0, 0, 0, 838, 0, 0, 122, 0, 295, 77, 122, 0, 122, 0, 0, 0, 0, 839, 0, 0, 839,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 77, 0, 78, 78, 0, 0, 0, 839, 839, 839, 78, 0, 839, 839, 0, 78,
        0, 839, 839, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 840, 0, 0, 840, 0, 0, 839, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 840, 840, 840, 0, 0, 840, 840, 295, 88, 0, 840, 840, 0, 0,
        0, 0, 0, 0, 78, 0, 0, 0, 0, 0, 0, 78, 122, 0, 0, 0, 0, 0, 0, 840, 0, 0, 0, 0, 0, 0, 78, 0,
        88, 293, 88, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 88, 0, 0, 0, 126, 0, 126, 0,
        0, 88, 0, 0, 0, 0, 838, 0, 0, 289, 0, 838, 838, 0, 0, 0, 0, 0, 126, 0, 0, 0, 289, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 88, 0, 0, 0, 0, 88, 0, 0, 0, 0, 0,
        88, 0, 293, 0, 88, 0, 0, 0, 0, 0, 0, 0, 0, 0, 295, 0, 88, 0, 839, 594, 0, 0, 78, 839, 839,
        916, 0, 0, 0, 78, 78, 0, 0, 0, 0, 0, 0, 0, 0, 0, 838, 0, 0, 0, 0, 78, 0, 0, 0, 0, 289, 0,
        0, 0, 0, 88, 0, 0, 0, 88, 122, 88, 122, 0, 0, 840, 0, 0, 0, 0, 840, 840, 0, 0, 0, 0, 78, 0,
        0, 0, 0, 0, 122, 0, 126, 0, 0, 295, 126, 600, 78, 0, 0, 0, 0, 0, 0, 0, 0, 0, 78, 0, 0, 0,
        594, 594, 0, 839, 0, 349, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 78, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 293, 0, 0, 0, 0, 0, 0, 600, 600, 0, 0, 0, 0, 0, 0, 600, 600, 0, 0, 0, 0, 840, 0, 0,
        0, 0, 88, 0, 350, 351, 352, 353, 354, 355, 356, 357, 358, 359, 360, 361, 362, 126, 0, 0,
        126, 363, 364, 0, 0, 0, 0, 365, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 122,
        0, 0, 293, 122, 0, 0, 0, 0, 0, 0, 366, 367, 368, 369, 0, 370, 0, 0, 0, 0, 0, 371, 372, 373,
        374, 375, 0, 0, 0, 376, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 126, 126, 0, 0, 23, 24, 25, 26,
        126, 0, 0, 0, 0, 126, 0, 0, 0, 0, 0, 0, 32, 33, 34, 799, 0, 0, 0, 800, 0, 801, 41, 42, 43,
        44, 45, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 122, 540, 0, 122, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        802, 803, 0, 0, 0, 0, 0, 0, 804, 600, 88, 805, 88, 0, 806, 807, 126, 808, 544, 0, 58, 59,
        809, 61, 62, 63, 64, 65, 66, 0, 0, 126, 88, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 810, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 122, 122, 0, 287, 0, 0, 0, 0, 122, 222, 222, 1171, 0, 122, 0,
        0, 350, 351, 352, 353, 354, 355, 356, 357, 411, 359, 360, 0, 0, 0, 0, 0, 0, 363, 364, 0, 0,
        0, 0, 0, 0, 257, 260, 261, 262, 0, 0, 0, 222, 222, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 310, 312,
        0, 0, 0, 0, 0, 0, 0, 366, 367, 368, 369, 0, 370, 795, 0, 122, 0, 126, 371, 372, 373, 374,
        375, 0, 126, 126, 0, 0, 0, 0, 122, 0, 0, 88, 222, 0, 0, 88, 594, 0, 126, 0, 0, 0, 0, 411,
        350, 351, 352, 353, 354, 355, 356, 357, 358, 359, 360, 361, 362, 0, 0, 0, 0, 363, 364, 0,
        0, 0, 1169, 0, 0, 126, 0, 0, 0, 0, 0, 0, 0, 0, 0, 409, 0, 0, 0, 126, 0, 0, 0, 594, 594, 0,
        0, 0, -273, 0, 0, 594, 594, 366, 367, 368, 369, 0, 370, 0, 0, 0, 0, 0, 371, 372, 373, 374,
        375, 0, 126, 0, 376, 0, 0, 0, 0, 88, 0, 0, 88, 0, 0, 0, 0, 0, 0, 0, 0, 0, 122, 0, 0, 0, 0,
        795, 222, 122, 122, 222, 222, 222, 0, 312, 0, 0, 0, 0, 0, 0, 0, 0, 0, 122, 0, 0, 0, 0, 409,
        0, 222, 0, 222, 222, 0, 0, 0, 0, 350, 351, 352, 353, 354, 355, 356, 357, 358, 359, 360,
        361, 362, 0, 0, 0, 122, 363, 364, 0, 0, 88, 88, 0, 0, 0, 0, 0, 0, 88, 122, 0, 0, 0, 88, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 366, 367, 368, 369, 0, 370, 0, 0, 122,
        0, 0, 371, 372, 373, 374, 375, 0, 0, 0, 376, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 594, 0, 0, 0, 0, 0, 0, 88, 0, 222, 0, 0, 0, 0, 595, 0, 602, 603, 604, 605, 606, 0,
        88, 607, 608, 609, 610, 611, 612, 613, 614, 0, 616, 617, 0, 0, 618, 619, 620, 621, 622,
        623, 624, 625, 626, 0, 0, 0, 222, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1167, 0, 0, 0, 0, 0,
        350, 351, 352, 353, 354, 355, 356, 357, 358, 359, 360, -789, -789, 0, 0, 0, 0, 363, 364, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 678, 678, 0, 0, 0, 0, 0, 0, 0, 678, 222, 222, 0, 0,
        0, 222, 0, 678, 678, 222, 366, 367, 368, 369, 0, 370, 0, 262, 0, 88, 0, 371, 372, 373, 374,
        375, 88, 88, 23, 24, 25, 26, 0, 706, 0, 0, 0, 0, 0, 0, 678, 0, 88, 0, 32, 33, 34, 799, 0,
        222, 0, 800, 222, 0, 41, 42, 43, 44, 45, 0, 0, 0, 0, 0, 222, 0, 0, 0, 0, 0, 0, 0, 0, 88, 0,
        0, 0, 0, 0, 0, 0, 740, 0, 0, 0, 802, 803, 88, 0, 0, 0, 0, 0, 804, 0, 0, 805, 0, 0, 806,
        807, 0, 808, 0, 0, 58, 59, 60, 61, 62, 63, 64, 65, 66, 0, 222, 0, 0, 88, 0, 0, 0, 0, 0, 0,
        0, 0, 770, 0, 0, 810, 779, 0, 0, 0, 242, 0, 0, 222, 0, 0, 0, 0, 0, 0, 0, 287, 0, 0, -765,
        0, 0, 0, 0, 0, 0, 0, -765, -765, -765, 0, 0, -765, -765, -765, 0, -765, 0, 0, 0, 0, 0, 0,
        0, -765, -765, -765, -765, -765, 0, 0, 0, 0, 0, 0, 0, -765, -765, 0, -765, -765, -765,
        -765, -765, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 222, 0, 0, 0, -765, 0,
        0, 0, 0, 0, 222, 0, 0, -765, -765, -765, -765, -765, -765, -765, -765, -765, -765, -765,
        -765, -765, 0, 222, 0, 222, -765, -765, -765, -765, 0, 896, -765, 0, 0, -765, 0, 0, -765,
        0, 222, 0, 222, 0, 0, 0, 0, 0, 0, 770, 779, 0, -765, 0, 0, -765, 0, -765, -765, -765, -765,
        -127, -765, -765, -765, -765, 0, -765, 0, -765, -765, 0, -765, -765, -765, -765, -765,
        -765, 0, 0, 0, -765, -765, 0, 0, 0, 0, 0, 0, 0, 0, 0, 222, 23, 24, 25, 26, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 32, 33, 34, 799, 0, 222, 0, 800, 0, 0, 41, 42, 43, 44, 45, 0, 0, 0, 0,
        222, 0, 0, 0, 0, 0, 678, 971, 0, 222, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 802, 803, 0, 0,
        0, 0, 0, 0, 804, 0, 0, 805, 0, 944, 806, 807, 0, 808, 0, 0, 58, 59, 60, 61, 62, 63, 64, 65,
        66, 0, 0, 0, 0, 0, 0, 678, 678, 0, 0, 0, 0, 0, 222, 678, 678, 810, 350, 351, 352, 353, 354,
        355, 356, 357, 358, 359, 360, 361, 362, 0, 0, 287, 222, 363, 364, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 678, 678, 0, 678, 678, 0, 0, 0, 0, 0, 0, 0, 0, 366,
        367, 368, 369, 0, 370, 0, 0, 0, 0, 0, 371, 372, 373, 374, 375, 0, 0, 0, 376, -788, 4, 0, 5,
        6, 7, 8, 9, 0, 0, 0, 10, 11, 1078, 1079, 1080, 12, 0, 13, 14, 15, 16, 17, 18, 19, 0, 1086,
        1087, 0, 0, 20, 21, 22, 23, 24, 25, 26, 222, 0, 27, 0, 0, 0, 0, 0, 28, 29, 30, 31, 32, 33,
        34, 35, 36, 37, 38, 39, 40, 0, 41, 42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 48,
        49, 0, 0, 0, 0, 0, 0, 0, 0, 1137, 0, 0, 0, 0, 50, 51, 678, 0, 0, 0, 0, 0, 52, 0, 0, 53, 54,
        0, 55, 56, 0, 57, 222, 0, 58, 59, 60, 61, 62, 63, 64, 65, 66, 0, 0, 0, 0, 678, 0, 222, 0,
        1078, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -788, 0, -788, 0, 0, 0, 0, 0, 67, 68, 0, 0, 264, 69, 5,
        6, 7, 8, 9, -788, -788, -788, 10, 11, 0, 0, -788, 12, 0, 13, 14, 15, 16, 17, 18, 19, 0, 0,
        0, 0, 0, 20, 21, 22, 23, 24, 25, 26, 0, 0, 27, 0, 0, 0, 0, 0, 28, 29, 265, 31, 32, 33, 34,
        35, 36, 37, 38, 39, 40, 0, 41, 42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 222, 0, 0, 0, 0, 48, 49,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1224, 0, 0, 50, 51, 0, 0, 0, 0, 0, 0, 52, 0, 0, 53, 54, 0,
        55, 56, 0, 57, 0, 0, 58, 59, 60, 61, 62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 222,
        0, 0, 0, 0, 0, 0, 0, 0, -788, 0, -788, 0, 0, 0, 0, 0, 67, 68, 0, 222, 264, 69, 5, 6, 7, 8,
        9, 0, 0, -788, 10, 11, 0, -788, -788, 12, 0, 13, 14, 15, 16, 17, 18, 19, 0, 0, 0, 0, 0, 20,
        21, 22, 23, 24, 25, 26, 0, 0, 27, 0, 0, 0, 0, 0, 28, 29, 265, 31, 32, 33, 34, 35, 36, 37,
        38, 39, 40, 0, 41, 42, 43, 44, 45, 46, 47, 0, 0, 350, -789, -789, -789, -789, 355, 356, 48,
        49, -789, -789, 0, 0, 0, 0, 0, 0, 363, 364, 0, 0, 0, 50, 51, 0, 0, 0, 0, 0, 0, 52, 0, 0,
        53, 54, 0, 55, 56, 0, 57, 0, 0, 58, 59, 60, 61, 62, 63, 64, 65, 66, 0, 0, 366, 367, 368,
        369, 0, 370, 0, 0, 0, 0, 0, 371, 372, 373, 374, 375, 0, -788, 264, -788, 5, 6, 7, 8, 9, 67,
        68, -788, 10, 11, 69, 0, -788, 12, -788, 13, 14, 15, 16, 17, 18, 19, 0, 0, 0, 0, 0, 20, 21,
        22, 23, 24, 25, 26, 0, 0, 27, 0, 0, 0, 0, 0, 28, 29, 265, 31, 32, 33, 34, 35, 36, 37, 38,
        39, 40, 0, 41, 42, 43, 44, 45, 46, 47, 0, 0, 350, 351, 352, 353, 354, 355, 356, 48, 49,
        359, 360, 0, 0, 0, 0, 0, 0, 363, 364, 0, 0, 0, 50, 51, 0, 0, 0, 0, 0, 0, 52, 0, 0, 53, 54,
        0, 55, 56, 0, 57, 0, 0, 58, 59, 60, 61, 62, 63, 64, 65, 66, 0, 0, 366, 367, 368, 369, 0,
        370, 0, 0, 0, 0, 0, 371, 372, 373, 374, 375, 0, -788, 264, -788, 5, 6, 7, 8, 9, 67, 68,
        -788, 10, 11, 69, 0, -788, 12, 0, 13, 14, 15, 16, 17, 18, 19, -788, 0, 0, 0, 0, 20, 21, 22,
        23, 24, 25, 26, 0, 0, 27, 0, 0, 0, 0, 0, 28, 29, 265, 31, 32, 33, 34, 35, 36, 37, 38, 39,
        40, 0, 41, 42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 48, 49, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 50, 51, 0, 0, 0, 0, 0, 0, 52, 0, 0, 53, 54, 0, 55, 56, 0, 57, 0, 0, 58,
        59, 60, 61, 62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        -788, 264, -788, 5, 6, 7, 8, 9, 67, 68, -788, 10, 11, 69, 0, -788, 12, 0, 13, 14, 15, 16,
        17, 18, 19, 0, 0, 0, 0, 0, 20, 21, 22, 23, 24, 25, 26, 0, 0, 27, 0, 0, 0, 0, 0, 28, 29,
        265, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 0, 41, 42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 48, 49, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 50, 51, 0, 0, 0, 0, 0, 0, 52, 0,
        0, 53, 54, 0, 55, 56, 0, 57, 0, 0, 58, 59, 60, 61, 62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -788, 0, -788, 0, 0, 0, 0, 0, 67, 68, 0, 0, 264, 69, 5,
        6, 7, 8, 9, 0, -788, -788, 10, 11, 0, 0, 0, 12, 0, 13, 14, 15, 16, 17, 18, 19, 0, 0, 0, 0,
        0, 20, 21, 22, 23, 24, 25, 26, 0, 0, 27, 0, 0, 0, 0, 0, 28, 29, 265, 31, 32, 33, 34, 35,
        36, 37, 38, 39, 40, 0, 41, 42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 48, 49, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 50, 51, 0, 0, 0, 0, 0, 0, 52, 0, 0, 53, 54, 0, 55, 56, 0,
        57, 0, 0, 58, 59, 60, 61, 62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, -788, 264, -788, 5, 6, 7, 8, 9, 67, 68, 0, 10, 11, 69, 0, 0, 12, 0, 13, 14, 15,
        16, 17, 18, 19, 0, 0, 0, 0, 0, 20, 21, 22, 23, 24, 25, 26, 0, 0, 27, 0, 0, 0, 0, 0, 28, 29,
        265, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 0, 41, 42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 48, 49, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 50, 51, 0, 0, 0, 0, 0, 0, 52, 0,
        0, 266, 54, -788, 55, 56, 0, 57, 0, 0, 58, 59, 60, 61, 62, 63, 64, 65, 66, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -788, 264, -788, 5, 6, 7, 8, 9, 67, 68, 0, 10,
        11, 69, 0, 0, 12, 0, 13, 14, 15, 16, 17, 18, 19, 0, 0, 0, 0, 0, 20, 21, 22, 23, 24, 25, 26,
        0, 0, 27, 0, 0, 0, 0, 0, 28, 29, 265, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 0, 41, 42,
        43, 44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 48, 49, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 50, 51, 0, 0, 0, 0, 0, 0, 52, 0, 0, 53, 54, -788, 55, 56, 0, 57, 0, 0, 58, 59, 60, 61,
        62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -788, 4, -788,
        5, 6, 7, 8, 9, 67, 68, 0, 10, 11, 69, 0, 0, 12, 0, 13, 14, 15, 16, 17, 18, 19, 0, 0, 0, 0,
        0, 20, 21, 22, 23, 24, 25, 26, 0, 0, 27, 0, 0, 0, 0, 0, 28, 29, 30, 31, 32, 33, 34, 35, 36,
        37, 38, 39, 40, 0, 41, 42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 48, 49, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 50, 51, 0, 0, 0, 0, 0, 0, 52, 0, 0, 53, 54, 0, 55, 56, 0, 57,
        0, 0, 58, 59, 60, 61, 62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 0, 0, -788, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, -788, 264, -788, 5, 6, 7, 8, 9, 67, 68, 0, 10, 11, 69, 0, 0, 12, 0, 13, 14, 15,
        16, 17, 18, 19, 0, 0, 0, 0, 0, 20, 21, 22, 23, 24, 25, 26, 0, 0, 27, 0, 0, 0, 0, 0, 28, 29,
        265, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 0, 41, 42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 48, 49, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 50, 51, 0, 0, 0, 0, 0, 0, 52, 0,
        0, 53, 54, 0, 55, 56, 0, 57, 0, 0, 58, 59, 60, 61, 62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 0,
        0, -788, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -788, 264, -788, 5, 6, 7, 8, 9, 67, 68, -788, 10,
        11, 69, 0, 0, 12, 0, 13, 14, 15, 16, 17, 18, 19, 0, 0, 0, 0, 0, 20, 21, 22, 23, 24, 25, 26,
        0, 0, 27, 0, 0, 0, 0, 0, 28, 29, 265, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 0, 41, 42,
        43, 44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 48, 49, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 50, 51, 0, 0, 0, 0, 0, 0, 52, 0, 0, 53, 54, 0, 55, 56, 0, 57, 0, 0, 58, 59, 60, 61, 62,
        63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -788, 264, -788,
        5, 6, 7, 8, 9, 67, 68, 0, 10, 11, 69, 0, 0, 12, 0, 13, 14, 15, 16, 17, 18, 19, 0, 0, 0, 0,
        0, 20, 21, 22, 23, 24, 25, 26, 0, 0, 27, 0, 0, 0, 0, 0, 28, 29, 265, 31, 32, 33, 34, 35,
        36, 37, 38, 39, 40, 0, 41, 42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 48, 49, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 50, 51, 0, 0, 0, 0, 0, 0, 52, 0, 0, 53, 54, 0, 55, 56, 0,
        57, 0, 0, 58, 59, 60, 61, 62, 63, 64, 65, 66, 0, -788, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, -656, 0, 0, -788, 0, -788, 0, 0, -656, -656, -656, 67, 68, -656, -656, -656, 69,
        -656, 0, 0, 0, 0, 0, 0, 0, -656, 0, -656, -656, -656, 0, 0, 0, 0, 0, 0, 0, -656, -656, 0,
        -656, -656, -656, -656, -656, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, -656, 0, 0, 0, 0, 0, 0, 0, 0, -656, -656, -656, -656, -656, -656, -656, -656,
        -656, -656, -656, -656, -656, 0, 0, 0, 0, -656, -656, -656, -656, 0, -656, -656, 0, 0,
        -656, 0, 0, -656, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -656, 0, 0, -656, 0, -656, 0,
        -656, -656, -656, -656, -656, -656, -656, 0, -656, 0, -656, -656, 0, -656, -656, -656,
        -656, -656, -656, -659, 0, 0, -656, -656, 0, 0, 0, -659, -659, -659, 0, 0, -659, -659,
        -659, 0, -659, 0, 0, 0, 0, 0, 0, 0, -659, 0, -659, -659, -659, 0, 0, 0, 0, 0, 0, 0, -659,
        -659, 0, -659, -659, -659, -659, -659, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, -659, 0, 0, 0, 0, 0, 0, 0, 0, -659, -659, -659, -659, -659, -659, -659,
        -659, -659, -659, -659, -659, -659, 0, 0, 0, 0, -659, -659, -659, -659, 0, -659, -659, 0,
        0, -659, 0, 0, -659, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -659, 0, 0, -659, 0, -659, 0,
        -659, -659, -659, -659, -659, -659, -659, 0, -659, 0, -659, -659, 0, -659, -659, -659,
        -659, -659, -659, -766, 0, 0, -659, -659, 0, 0, 0, -766, -766, -766, 0, 0, -766, -766,
        -766, 0, -766, 0, 0, 0, 0, 0, 0, 0, -766, -766, -766, -766, -766, 0, 0, 0, 0, 0, 0, 0,
        -766, -766, 0, -766, -766, -766, -766, -766, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, -766, 0, 0, 0, 0, 0, 0, 0, 0, -766, -766, -766, -766, -766, -766,
        -766, -766, -766, -766, -766, -766, -766, 0, 0, 0, 0, -766, -766, -766, -766, 0, 0, -766,
        0, 0, -766, 0, 0, -766, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -766, 0, 0, -766, 0, -766,
        -766, -766, -766, 0, -766, -766, -766, -766, 0, -766, 0, -766, -766, 0, -766, -766, -766,
        -766, -766, -766, -767, 0, 0, -766, -766, 0, 0, 0, -767, -767, -767, 0, 0, -767, -767,
        -767, 0, -767, 0, 0, 0, 0, 0, 0, 0, -767, -767, -767, -767, -767, 0, 0, 0, 0, 0, 0, 0,
        -767, -767, 0, -767, -767, -767, -767, -767, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, -767, 0, 0, 0, 0, 0, 0, 0, 0, -767, -767, -767, -767, -767, -767,
        -767, -767, -767, -767, -767, -767, -767, 0, 0, 0, 0, -767, -767, -767, -767, 0, 0, -767,
        0, 0, -767, 0, 0, -767, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -767, 0, 0, -767, 0, -767,
        -767, -767, -767, 0, -767, -767, -767, -767, 0, -767, 0, -767, -767, 0, -767, -767, -767,
        -767, -767, -767, -331, 0, 0, -767, -767, 0, 0, 0, -331, -331, -331, 0, 0, -331, -331,
        -331, 0, -331, 0, 0, 0, 0, 0, 0, 0, -331, 0, -331, -331, -331, 0, 0, 0, 0, 0, 0, 0, -331,
        -331, 0, -331, -331, -331, -331, -331, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, -331, 0, 0, 0, 0, 0, 0, 0, 0, -331, -331, -331, -331, -331, -331, -331,
        -331, -331, -331, -331, -331, -331, 0, 0, 0, 0, -331, -331, -331, -331, 0, 897, -331, 0, 0,
        -331, 0, 0, -331, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -331, 0, 0, -331, 0, -331, 0,
        -331, -331, -129, -331, -331, -331, -331, 0, -331, 0, -331, -331, 0, -331, -331, -331,
        -331, -331, -331, -324, 0, 0, -331, -331, 0, 0, 0, -324, -324, -324, 0, 0, -324, -324,
        -324, 0, -324, 0, 0, 0, 0, 0, 0, 0, -324, 0, -324, -324, -324, 0, 0, 0, 0, 0, 0, 0, -324,
        -324, 0, -324, -324, -324, -324, -324, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, -324, 0, 0, 0, 0, 0, 0, 0, 0, -324, -324, -324, -324, -324, -324, -324,
        -324, -324, -324, -324, -324, -324, 0, 0, 0, 0, -324, -324, -324, -324, 0, 0, -324, 0, 0,
        -324, 0, 0, -324, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -324, 0, 0, -324, 0, -324, 0,
        -324, -324, 0, -324, -324, -324, -324, 0, -324, 0, -324, -324, 0, -324, -324, -324, -324,
        -324, -324, -473, 0, 0, -324, -324, 0, 0, 0, -473, -473, -473, 0, 0, -473, -473, -473, 0,
        -473, 0, 0, 0, 0, 0, 0, 0, -473, -473, -473, -473, 0, 0, 0, 0, 0, 0, 0, 0, -473, -473, 0,
        -473, -473, -473, -473, -473, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, -473, 0, 0, 0, 0, 0, 0, 0, 0, -473, -473, -473, -473, -473, -473, -473, -473,
        -473, -473, -473, -473, -473, 0, 0, 0, 0, -473, -473, -473, -473, 0, 0, -473, 0, 0, -473,
        0, 0, -473, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -473, 0, 0, 0, 0, -473, -473, -473,
        -473, 0, -473, -473, -473, -473, 0, -473, 238, -473, -473, 0, -473, -473, -473, -473, -473,
        -473, -788, 0, 0, -473, 0, 0, 0, 0, -788, -788, -788, 0, 0, -788, -788, -788, 0, -788, 0,
        0, 0, 0, 0, 0, 0, -788, -788, -788, -788, 0, 0, 0, 0, 0, 0, 0, 0, -788, -788, 0, -788,
        -788, -788, -788, -788, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, -788, 0, 0, 0, 0, 0, 0, 0, 0, -788, -788, -788, -788, -788, -788, -788, -788, -788,
        -788, -788, -788, -788, 0, 0, 0, 0, -788, -788, -788, -788, 0, 0, -788, 0, 0, -788, 0, 0,
        -788, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -788, 0, 0, 0, 0, -788, -788, -788, -788, 0,
        -788, -788, -788, -788, 0, -788, 238, -788, -788, 0, -788, -788, -788, -788, -788, -788,
        -339, 0, 0, -788, 0, 0, 0, 0, -339, -339, -339, 0, 0, -339, -339, -339, 0, -339, 0, 0, 0,
        0, 0, 0, 0, -339, 0, -339, -339, 0, 0, 0, 0, 0, 0, 0, 0, -339, -339, 0, -339, -339, -339,
        -339, -339, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -339, 0,
        0, 0, 0, 0, 0, 0, 0, -339, -339, -339, -339, -339, -339, -339, -339, -339, -339, -339,
        -339, -339, 0, 0, 0, 0, -339, -339, -339, -339, 0, 0, -339, 0, 0, -339, 0, 0, -339, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -339, 0, 0, 0, 0, -339, 0, -339, -339, 0, -339, -339,
        -339, -339, 0, -339, 235, -339, -339, 0, -339, -339, -339, -339, -339, -339, -765, 0, 0,
        -339, 0, 0, 0, 0, -765, -765, -765, 0, 0, 0, -765, -765, 0, -765, 0, 0, 0, 0, 0, 0, 0,
        -765, -765, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -765, -765, 0, -765, -765, -765, -765, -765, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -765, 0, 0, 0, 0, 0, 0,
        0, 0, -765, -765, -765, -765, -765, -765, -765, -765, -765, -765, -765, -765, -765, 0, 0,
        0, 0, -765, -765, -765, -765, 0, 845, -765, 0, 0, -765, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, -765, 0, 0, 0, 0, -118, -765, -765, -765, -127, -765, -765, -765, -765, 0,
        -765, 0, 0, -765, 0, -765, -765, -765, -765, -765, -765, -765, 0, 0, -765, 0, 0, 0, 0,
        -765, -765, -765, 0, 0, 0, -765, -765, 0, -765, 0, 0, 0, 0, 0, 0, 0, -765, -765, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, -765, -765, 0, -765, -765, -765, -765, -765, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -765, 0, 0, 0, 0, 0, 0, 0, 0, -765, -765,
        -765, -765, -765, -765, -765, -765, -765, -765, -765, -765, -765, 0, 0, 0, 0, -765, -765,
        -765, -765, 0, 845, -765, 0, 0, -765, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -765,
        0, 0, 0, 0, -765, -765, -765, -765, -127, -765, -765, -765, -765, 0, -765, 0, 0, -765, 0,
        -765, -765, -765, -765, -765, -765, -331, 0, 0, -765, 0, 0, 0, 0, -331, -331, -331, 0, 0,
        0, -331, -331, 0, -331, 0, 0, 0, 0, 0, 0, 0, -331, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -331,
        -331, 0, -331, -331, -331, -331, -331, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, -331, 0, 0, 0, 0, 0, 0, 0, 0, -331, -331, -331, -331, -331, -331, -331,
        -331, -331, -331, -331, -331, -331, 0, 0, 0, 0, -331, -331, -331, -331, 0, 846, -331, 0, 0,
        -331, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -331, 0, 0, 0, 0, -120, 0, -331,
        -331, -129, -331, -331, -331, -331, 0, -331, 0, 0, -331, 0, -331, -331, -331, -331, -331,
        -331, -331, 0, 0, -331, 0, 0, 0, 0, -331, -331, -331, 0, 0, 0, -331, -331, 0, -331, 0, 0,
        0, 0, 0, 0, 0, -331, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -331, -331, 0, -331, -331, -331,
        -331, -331, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -331, 0,
        0, 0, 0, 0, 0, 0, 0, -331, -331, -331, -331, -331, -331, -331, -331, -331, -331, -331,
        -331, -331, 0, 0, 0, 0, -331, -331, -331, -331, 0, 846, -331, 0, 0, -331, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -331, 0, 0, 0, 0, -331, 0, -331, -331, -129, -331, -331,
        -331, -331, 0, -331, 0, 0, -331, 0, -331, -331, -331, -331, -331, -331, 0, 0, 0, -331, 5,
        6, 7, 8, 9, 0, 0, 0, 10, 11, 0, 0, 0, 12, 0, 13, 14, 15, 16, 17, 18, 19, 0, 0, 0, 0, 0, 20,
        21, 22, 23, 24, 25, 26, 0, 0, 27, 0, 0, 0, 0, 0, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37,
        38, 39, 40, 0, 41, 42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 48, 49, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 50, 51, 0, 0, 0, 0, 0, 0, 52, 0, 0, 53, 54, 0, 55, 56, 0, 57, 0,
        0, 58, 59, 60, 61, 62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 525, 0, 5, 6, 7, 8, 9, 0, 67, 68, 10, 11, 0, 69, 0, 12, 0, 13, 14, 15, 16, 17, 18,
        19, 0, 0, 0, 0, 0, 20, 21, 22, 23, 24, 25, 26, 0, 0, 27, 0, 0, 0, 0, 0, 28, 29, 265, 31,
        32, 33, 34, 35, 36, 37, 38, 39, 40, 0, 41, 42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 48, 49, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 50, 51, 0, 0, 0, 0, 0, 0, 52, 0, 0, 53,
        54, 0, 55, 56, 0, 57, 0, 0, 58, 59, 60, 61, 62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 525, 0, 5, 6, 7, 8, 9, 0, 67, 68, 10, 11, 0, 69, 0, 12, 0,
        13, 14, 15, 16, 17, 18, 19, 0, 0, 0, 0, 0, 20, 21, 22, 23, 24, 25, 26, 0, 0, 27, 0, 0, 0,
        0, 0, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 0, 41, 42, 43, 44, 45, 46, 47, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 48, 49, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 50, 51, 0, 0, 0, 0,
        0, 0, 52, 0, 0, 53, 54, 0, 55, 56, 0, 57, 0, 0, 58, 59, 60, 61, 62, 63, 64, 65, 66, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 6, 7, 0, 9, 0, 67, 68, 10, 11,
        0, 69, 0, 12, 0, 13, 14, 15, 16, 17, 18, 19, 0, 0, 0, 0, 0, 20, 21, 22, 23, 24, 25, 26, 0,
        0, 210, 0, 0, 0, 0, 0, 0, 29, 0, 0, 32, 33, 34, 35, 36, 37, 38, 39, 40, 211, 41, 42, 43,
        44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 48, 49, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        50, 51, 0, 0, 0, 0, 0, 0, 212, 0, 0, 213, 54, 0, 55, 56, 0, 214, 215, 216, 58, 59, 217, 61,
        62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 242, 5,
        6, 7, 0, 9, 67, 218, 0, 10, 11, 69, 0, 0, 12, 0, 13, 14, 15, 16, 17, 18, 19, 0, 0, 0, 0, 0,
        20, 21, 22, 23, 24, 25, 26, 0, 0, 210, 0, 0, 0, 0, 0, 0, 29, 0, 0, 32, 33, 34, 35, 36, 37,
        38, 39, 40, 211, 41, 42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 48, 49, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 50, 51, 0, 0, 0, 0, 0, 0, 212, 0, 0, 213, 54, 0, 55, 56, 0, 214,
        215, 216, 58, 59, 217, 61, 62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 5, 6, 7, 0, 9, 0, 67, 218, 10, 11, 0, 69, 0, 12, 0, 13, 14, 15, 16, 17,
        18, 19, 0, 0, 0, 0, 0, 20, 21, 22, 23, 24, 25, 26, 0, 0, 210, 0, 0, 0, 0, 0, 0, 29, 0, 0,
        32, 33, 34, 35, 36, 37, 38, 39, 40, 211, 41, 42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 48, 49, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 50, 460, 0, 0, 0, 0, 0, 0, 212, 0, 0,
        213, 54, 0, 55, 56, 0, 214, 215, 216, 58, 59, 217, 61, 62, 63, 64, 65, 66, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 6, 7, 8, 9, 0, 67, 218, 10, 11, 0, 69,
        0, 12, 0, 13, 14, 15, 16, 17, 18, 19, 0, 0, 0, 0, 0, 20, 21, 22, 23, 24, 25, 26, 0, 0, 27,
        0, 0, 0, 0, 0, 28, 29, 0, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 0, 41, 42, 43, 44, 45,
        46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 48, 49, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 50, 51,
        0, 0, 0, 0, 0, 0, 52, 0, 0, 53, 54, 0, 55, 56, 0, 57, 0, 0, 58, 59, 60, 61, 62, 63, 64, 65,
        66, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 6, 7, 0, 9, 0, 67,
        68, 10, 11, 0, 69, 0, 12, 0, 13, 14, 15, 250, 251, 18, 19, 0, 0, 0, 0, 0, 20, 252, 253, 23,
        24, 25, 26, 0, 0, 210, 0, 0, 0, 0, 0, 0, 29, 0, 0, 32, 33, 34, 35, 36, 37, 38, 39, 40, 211,
        41, 42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 48, 49, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 50, 51, 0, 0, 0, 0, 0, 0, 212, 0, 0, 213, 54, 0, 55, 56, 0, 685, 215, 216, 58,
        59, 217, 61, 62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 5, 6, 7, 0, 9, 0, 67, 218, 10, 11, 0, 69, 0, 12, 0, 13, 14, 15, 250, 251, 18, 19, 0,
        0, 0, 0, 0, 20, 252, 253, 23, 24, 25, 26, 0, 0, 210, 0, 0, 0, 0, 0, 0, 29, 0, 0, 32, 33,
        34, 35, 36, 37, 38, 39, 40, 211, 41, 42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 48,
        49, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 50, 460, 0, 0, 0, 0, 0, 0, 212, 0, 0, 213, 54,
        0, 55, 56, 0, 685, 215, 216, 58, 59, 217, 61, 62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 6, 7, 0, 9, 0, 67, 218, 10, 11, 0, 69, 0, 12, 0,
        13, 14, 15, 250, 251, 18, 19, 0, 0, 0, 0, 0, 20, 252, 253, 23, 24, 25, 26, 0, 0, 210, 0, 0,
        0, 0, 0, 0, 29, 0, 0, 32, 33, 34, 35, 36, 37, 38, 39, 40, 211, 41, 42, 43, 44, 45, 46, 47,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 48, 49, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 50, 51, 0, 0, 0,
        0, 0, 0, 212, 0, 0, 213, 54, 0, 55, 56, 0, 214, 215, 0, 58, 59, 217, 61, 62, 63, 64, 65,
        66, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 6, 7, 0, 9, 0, 67,
        218, 10, 11, 0, 69, 0, 12, 0, 13, 14, 15, 250, 251, 18, 19, 0, 0, 0, 0, 0, 20, 252, 253,
        23, 24, 25, 26, 0, 0, 210, 0, 0, 0, 0, 0, 0, 29, 0, 0, 32, 33, 34, 35, 36, 37, 38, 39, 40,
        211, 41, 42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 48, 49, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 50, 51, 0, 0, 0, 0, 0, 0, 212, 0, 0, 213, 54, 0, 55, 56, 0, 0, 215, 216, 58,
        59, 217, 61, 62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 5, 6, 7, 0, 9, 0, 67, 218, 10, 11, 0, 69, 0, 12, 0, 13, 14, 15, 250, 251, 18, 19, 0,
        0, 0, 0, 0, 20, 252, 253, 23, 24, 25, 26, 0, 0, 210, 0, 0, 0, 0, 0, 0, 29, 0, 0, 32, 33,
        34, 35, 36, 37, 38, 39, 40, 211, 41, 42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 48,
        49, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 50, 51, 0, 0, 0, 0, 0, 0, 212, 0, 0, 213, 54, 0,
        55, 56, 0, 685, 215, 0, 58, 59, 217, 61, 62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 6, 7, 0, 9, 0, 67, 218, 10, 11, 0, 69, 0, 12, 0, 13,
        14, 15, 250, 251, 18, 19, 0, 0, 0, 0, 0, 20, 252, 253, 23, 24, 25, 26, 0, 0, 210, 0, 0, 0,
        0, 0, 0, 29, 0, 0, 32, 33, 34, 35, 36, 37, 38, 39, 40, 211, 41, 42, 43, 44, 45, 46, 47, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 48, 49, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 50, 51, 0, 0, 0, 0,
        0, 0, 212, 0, 0, 213, 54, 0, 55, 56, 0, 0, 215, 0, 58, 59, 217, 61, 62, 63, 64, 65, 66, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 6, 7, 0, 9, 0, 67, 218, 10,
        11, 0, 69, 0, 12, 0, 13, 14, 15, 16, 17, 18, 19, 0, 0, 0, 0, 0, 20, 21, 22, 23, 24, 25, 26,
        0, 0, 27, 0, 0, 0, 0, 0, 0, 29, 0, 0, 32, 33, 34, 35, 36, 37, 38, 39, 40, 0, 41, 42, 43,
        44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 48, 49, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        50, 51, 0, 0, 0, 0, 0, 0, 212, 0, 0, 213, 54, 0, 55, 56, 0, 0, 0, 0, 58, 59, 60, 61, 62,
        63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 314, 0, 315, 5, 6,
        7, 0, 9, 67, 68, 0, 10, 11, 69, 0, 0, 12, 0, 13, 14, 15, 16, 17, 18, 19, 0, 0, 0, 0, 0, 20,
        21, 22, 23, 24, 25, 26, 0, 0, 27, 0, 0, 0, 0, 0, 0, 29, 0, 0, 32, 33, 34, 35, 36, 37, 38,
        39, 40, 0, 41, 42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 48, 49, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 50, 51, 0, 0, 0, 0, 0, 0, 212, 0, 0, 213, 54, 0, 55, 56, 0, 0, 0, 0,
        58, 59, 60, 61, 62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 242, 5, 6, 7, 0, 9, 67, 68, 0, 10, 11, 69, 0, 0, 12, 0, 13, 14, 15, 16, 17, 18,
        19, 0, 0, 0, 0, 0, 20, 21, 22, 23, 24, 25, 26, 0, 0, 210, 0, 0, 0, 0, 0, 0, 29, 0, 0, 32,
        33, 34, 35, 36, 37, 38, 39, 40, 0, 41, 42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        48, 49, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 50, 51, 0, 0, 0, 0, 0, 0, 212, 0, 0, 213,
        54, 0, 55, 56, 0, 581, 0, 0, 58, 59, 60, 61, 62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 6, 7, 0, 9, 0, 67, 218, 10, 11, 0, 69, 0, 12, 0, 13,
        14, 15, 250, 251, 18, 19, 0, 0, 0, 0, 0, 20, 252, 253, 23, 24, 25, 26, 0, 0, 210, 0, 0, 0,
        0, 0, 0, 29, 0, 0, 32, 33, 34, 35, 36, 37, 38, 39, 40, 0, 41, 42, 43, 44, 45, 46, 47, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 48, 49, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 50, 51, 0, 0, 0, 0, 0,
        0, 212, 0, 0, 213, 54, 0, 55, 56, 0, 581, 0, 0, 58, 59, 60, 61, 62, 63, 64, 65, 66, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 6, 7, 0, 9, 0, 67, 218, 10, 11,
        0, 69, 0, 12, 0, 13, 14, 15, 250, 251, 18, 19, 0, 0, 0, 0, 0, 20, 252, 253, 23, 24, 25, 26,
        0, 0, 210, 0, 0, 0, 0, 0, 0, 29, 0, 0, 32, 33, 34, 35, 36, 37, 38, 39, 40, 0, 41, 42, 43,
        44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 48, 49, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        50, 51, 0, 0, 0, 0, 0, 0, 212, 0, 0, 213, 54, 0, 55, 56, 0, 966, 0, 0, 58, 59, 60, 61, 62,
        63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 6, 7, 0,
        9, 0, 67, 218, 10, 11, 0, 69, 0, 12, 0, 13, 14, 15, 250, 251, 18, 19, 0, 0, 0, 0, 0, 20,
        252, 253, 23, 24, 25, 26, 0, 0, 210, 0, 0, 0, 0, 0, 0, 29, 0, 0, 32, 33, 34, 35, 36, 37,
        38, 39, 40, 0, 41, 42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 48, 49, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 50, 51, 0, 0, 0, 0, 0, 0, 212, 0, 0, 213, 54, 0, 55, 56, 0,
        1037, 0, 0, 58, 59, 60, 61, 62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 5, 6, 7, 0, 9, 0, 67, 218, 10, 11, 0, 69, 0, 12, 0, 13, 14, 15, 250,
        251, 18, 19, 0, 0, 0, 0, 0, 20, 252, 253, 23, 24, 25, 26, 0, 0, 210, 0, 0, 0, 0, 0, 0, 29,
        0, 0, 32, 33, 34, 35, 36, 37, 38, 39, 40, 0, 41, 42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 48, 49, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 50, 51, 0, 0, 0, 0, 0, 0, 212, 0,
        0, 213, 54, 0, 55, 56, 0, 1207, 0, 0, 58, 59, 60, 61, 62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 6, 7, 0, 9, 0, 67, 218, 10, 11, 0, 69, 0,
        12, 0, 13, 14, 15, 250, 251, 18, 19, 0, 0, 0, 0, 0, 20, 252, 253, 23, 24, 25, 26, 0, 0,
        210, 0, 0, 0, 0, 0, 0, 29, 0, 0, 32, 33, 34, 35, 36, 37, 38, 39, 40, 0, 41, 42, 43, 44, 45,
        46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 48, 49, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 50, 51,
        0, 0, 0, 0, 0, 0, 212, 0, 0, 213, 54, 0, 55, 56, 0, 0, 0, 0, 58, 59, 60, 61, 62, 63, 64,
        65, 66, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 6, 7, 0, 9, 0,
        67, 218, 10, 11, 0, 69, 0, 12, 0, 13, 14, 15, 16, 17, 18, 19, 0, 0, 0, 0, 0, 20, 21, 22,
        23, 24, 25, 26, 0, 0, 210, 0, 0, 0, 0, 0, 0, 29, 0, 0, 32, 33, 34, 35, 36, 37, 38, 39, 40,
        0, 41, 42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 48, 49, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 50, 51, 0, 0, 0, 0, 0, 0, 212, 0, 0, 213, 54, 0, 55, 56, 0, 0, 0, 0, 58, 59,
        60, 61, 62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        5, 6, 7, 0, 9, 0, 67, 218, 10, 11, 0, 69, 0, 12, 0, 13, 14, 15, 16, 17, 18, 19, 0, 0, 0, 0,
        0, 20, 21, 22, 23, 24, 25, 26, 0, 0, 27, 0, 0, 0, 0, 0, 0, 29, 0, 0, 32, 33, 34, 35, 36,
        37, 38, 39, 40, 0, 41, 42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 48, 49, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 50, 51, 0, 0, 0, 0, 0, 0, 212, 0, 0, 213, 54, 0, 55, 56, 0,
        0, 0, 0, 58, 59, 60, 61, 62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 5, 6, 7, 0, 9, 0, 67, 68, 10, 11, 0, 69, 0, 12, 0, 13, 14, 15, 16, 17,
        18, 19, 0, 0, 0, 0, 0, 20, 21, 22, 23, 24, 25, 26, 0, 0, 767, 0, 0, 0, 0, 0, 0, 29, 0, 0,
        32, 33, 34, 35, 36, 37, 38, 39, 40, 0, 41, 42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 48, 49, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 50, 51, 0, 0, 0, 0, 0, 0, 212, 0, 0, 213,
        54, 0, 55, 56, 0, 0, 0, 0, 58, 59, 60, 61, 62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 6, 7, 0, 9, 0, 67, 218, 10, 11, 0, 69, 0, 12, 0, 13,
        14, 15, 250, 251, 18, 19, 0, 0, 0, 0, 0, 20, 252, 253, 23, 24, 25, 26, 0, 0, 904, 0, 0, 0,
        0, 0, 0, 29, 0, 0, 32, 33, 34, 35, 36, 37, 38, 39, 40, 0, 41, 42, 43, 44, 45, 46, 47, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 48, 49, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 50, 51, 0, 0, 0, 0, 0,
        0, 212, 0, 0, 213, 54, 0, 55, 56, 0, 0, 0, 0, 58, 59, 60, 61, 62, 63, 64, 65, 66, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 6, 7, 0, 9, 0, 67, 218, 10, 11, 0,
        69, 0, 12, 0, 13, 14, 15, 250, 251, 18, 19, 0, 0, 0, 0, 0, 20, 252, 253, 23, 24, 25, 26, 0,
        0, 210, 0, 0, 0, 0, 0, 0, 284, 0, 0, 32, 33, 34, 35, 36, 37, 38, 39, 40, 0, 41, 42, 43, 44,
        45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 285, 0, 0, 213, 54, 0, 55, 56, 0, 0, 0, 0, 58, 59, 60, 61, 62, 63, 64,
        65, 66, 0, 0, 0, 0, 0, 0, 286, 5, 6, 7, 0, 9, 0, 0, 0, 10, 11, 0, 0, 0, 12, 0, 13, 14, 15,
        250, 251, 18, 19, 0, 0, 0, 287, 0, 20, 252, 253, 23, 24, 25, 26, 0, 0, 210, 0, 0, 0, 0, 0,
        0, 284, 0, 0, 32, 33, 34, 35, 36, 37, 38, 39, 40, 0, 41, 42, 43, 44, 45, 46, 47, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 285,
        0, 0, 345, 54, 0, 55, 56, 0, 346, 0, 0, 58, 59, 60, 61, 62, 63, 64, 65, 66, 0, 0, 0, 0, 0,
        0, 5, 6, 7, 0, 9, 0, 0, 0, 10, 11, 0, 0, 0, 12, 0, 13, 14, 15, 250, 251, 18, 19, 0, 0, 0,
        0, 287, 20, 252, 253, 23, 24, 25, 26, 0, 0, 210, 0, 0, 0, 0, 0, 0, 284, 0, 0, 32, 33, 34,
        35, 36, 37, 38, 39, 40, 0, 41, 42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 394, 0, 0, 53, 54, 0, 55, 56,
        0, 57, 0, 0, 58, 59, 60, 61, 62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 5, 6, 7, 0, 9, 0, 0, 0,
        10, 11, 0, 0, 0, 12, 0, 13, 14, 15, 250, 251, 18, 19, 0, 0, 0, 0, 287, 20, 252, 253, 23,
        24, 25, 26, 0, 0, 210, 0, 0, 0, 0, 0, 0, 284, 0, 0, 32, 33, 34, 402, 36, 37, 38, 403, 40,
        0, 41, 42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 404, 0, 0, 0, 405, 0, 0, 213, 54, 0, 55, 56, 0, 0, 0, 0, 58, 59,
        60, 61, 62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 5, 6, 7, 0, 9, 0, 0, 0, 10, 11, 0, 0, 0, 12,
        0, 13, 14, 15, 250, 251, 18, 19, 0, 0, 0, 0, 287, 20, 252, 253, 23, 24, 25, 26, 0, 0, 210,
        0, 0, 0, 0, 0, 0, 284, 0, 0, 32, 33, 34, 35, 36, 37, 38, 39, 40, 0, 41, 42, 43, 44, 45, 46,
        47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 285, 0, 0, 213, 54, 0, 55, 56, 0, 0, 0, 0, 58, 59, 60, 61, 62, 63, 64, 65, 66, 0,
        0, 0, 0, 0, 0, 588, 5, 6, 7, 0, 9, 0, 0, 0, 10, 11, 0, 0, 0, 12, 0, 13, 14, 15, 250, 251,
        18, 19, 0, 0, 0, 287, 0, 20, 252, 253, 23, 24, 25, 26, 0, 0, 210, 0, 0, 0, 0, 0, 0, 284, 0,
        0, 32, 33, 34, 402, 36, 37, 38, 403, 40, 0, 41, 42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 405, 0, 0,
        213, 54, 0, 55, 56, 0, 0, 0, 0, 58, 59, 60, 61, 62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 5, 6,
        7, 0, 9, 0, 0, 0, 10, 11, 0, 0, 0, 12, 0, 13, 14, 15, 250, 251, 18, 19, 0, 0, 0, 0, 287,
        20, 252, 253, 23, 24, 25, 26, 0, 0, 210, 0, 0, 0, 0, 0, 0, 284, 0, 0, 32, 33, 34, 35, 36,
        37, 38, 39, 40, 0, 41, 42, 43, 44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 285, 0, 0, 345, 54, 0, 55, 56, 0, 0, 0,
        0, 58, 59, 60, 61, 62, 63, 64, 65, 66, 0, 0, 0, 0, 0, 0, 5, 6, 7, 0, 9, 0, 0, 0, 10, 11, 0,
        0, 0, 12, 0, 13, 14, 15, 250, 251, 18, 19, 0, 0, 0, 0, 287, 20, 252, 253, 23, 24, 25, 26,
        0, 0, 210, 0, 0, 0, 0, 0, 0, 284, 0, 0, 32, 33, 34, 35, 36, 37, 38, 39, 40, 0, 41, 42, 43,
        44, 45, 46, 47, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 1166, 0, 0, 213, 54, 0, 55, 56, 0, 0, 0, 0, 58, 59, 60, 61, 62, 63,
        64, 65, 66, 0, 0, 0, 0, 0, 0, 5, 6, 7, 0, 9, 0, 0, 0, 10, 11, 0, 0, 0, 12, 0, 13, 14, 15,
        250, 251, 18, 19, 0, 0, 0, 0, 287, 20, 252, 253, 23, 24, 25, 26, 0, 0, 210, 0, 0, 0, 0, 0,
        0, 284, 0, 0, 32, 33, 34, 35, 36, 37, 38, 39, 40, 0, 41, 42, 43, 44, 45, 46, 47, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        1181, 0, 0, 213, 54, 0, 55, 56, 0, 0, 0, 0, 58, 59, 60, 61, 62, 63, 64, 65, 66, 0, 0, 0, 0,
        0, 0, 130, 131, 132, 133, 134, 135, 136, 137, 138, 139, 140, 141, 142, 143, 144, 145, 146,
        147, 148, 149, 150, 151, 152, 153, 0, 0, 287, 154, 155, 156, 413, 414, 415, 416, 161, 162,
        163, 0, 0, 0, 0, 0, 164, 165, 166, 167, 417, 418, 419, 420, 172, 37, 38, 421, 40, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 174, 175, 176, 177, 178, 179, 180, 181, 182, 0,
        0, 183, 184, 0, 0, 0, 0, 185, 186, 187, 188, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 189, 190, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 191, 192, 193, 194, 195, 196,
        422, 0, 0, 0, 0, 197, 198, 199, 200, 201, 202, 203, 130, 131, 132, 133, 134, 135, 136, 137,
        138, 139, 140, 141, 142, 143, 144, 145, 146, 147, 148, 149, 150, 151, 152, 153, 0, 0, 0,
        154, 155, 156, 157, 158, 159, 160, 161, 162, 163, 0, 0, 0, 0, 0, 164, 165, 166, 167, 168,
        169, 170, 171, 172, 297, 298, 173, 299, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        174, 175, 176, 177, 178, 179, 180, 181, 182, 0, 0, 183, 184, 0, 0, 0, 0, 185, 186, 187,
        188, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 189, 190, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 191, 192, 193, 194, 195, 196, 0, 0, 0, 0, 0, 197, 198, 199, 200, 201,
        202, 203, 130, 131, 132, 133, 134, 135, 136, 137, 138, 139, 140, 141, 142, 143, 144, 145,
        146, 147, 148, 149, 150, 151, 152, 153, 0, 0, 0, 154, 155, 156, 157, 158, 159, 160, 161,
        162, 163, 0, 0, 0, 0, 0, 164, 165, 166, 167, 168, 169, 170, 171, 172, 244, 0, 173, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 174, 175, 176, 177, 178, 179, 180, 181, 182,
        0, 0, 183, 184, 0, 0, 0, 0, 185, 186, 187, 188, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 189, 190,
        0, 0, 59, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 191, 192, 193, 194, 195,
        196, 0, 0, 0, 0, 0, 197, 198, 199, 200, 201, 202, 203, 130, 131, 132, 133, 134, 135, 136,
        137, 138, 139, 140, 141, 142, 143, 144, 145, 146, 147, 148, 149, 150, 151, 152, 153, 0, 0,
        0, 154, 155, 156, 157, 158, 159, 160, 161, 162, 163, 0, 0, 0, 0, 0, 164, 165, 166, 167,
        168, 169, 170, 171, 172, 0, 0, 173, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        174, 175, 176, 177, 178, 179, 180, 181, 182, 0, 0, 183, 184, 0, 0, 0, 0, 185, 186, 187,
        188, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 189, 190, 0, 0, 59, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 191, 192, 193, 194, 195, 196, 0, 0, 0, 0, 0, 197, 198, 199, 200, 201,
        202, 203, 130, 131, 132, 133, 134, 135, 136, 137, 138, 139, 140, 141, 142, 143, 144, 145,
        146, 147, 148, 149, 150, 151, 152, 153, 0, 0, 0, 154, 155, 156, 157, 158, 159, 160, 161,
        162, 163, 0, 0, 0, 0, 0, 164, 165, 166, 167, 168, 169, 170, 171, 172, 0, 0, 173, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 174, 175, 176, 177, 178, 179, 180, 181, 182,
        0, 0, 183, 184, 0, 0, 0, 0, 185, 186, 187, 188, 23, 24, 25, 26, 0, 0, 0, 0, 0, 0, 0, 189,
        190, 0, 0, 0, 32, 33, 34, 799, 0, 0, 0, 800, 0, 0, 41, 42, 43, 44, 45, 0, 0, 0, 191, 192,
        193, 194, 195, 196, 0, 0, 0, 0, 0, 197, 198, 199, 200, 201, 202, 203, 0, 956, 0, 0, 0, 802,
        803, 0, 0, 0, 0, 0, 0, 804, 0, 0, 805, 0, 0, 806, 807, 0, 0, 0, 0, 58, 59, 60, 61, 62, 63,
        64, 65, 66, 350, 351, 352, 353, 354, 355, 356, 357, 358, 359, 360, 361, 362, 0, 0, 0, 810,
        363, 364, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 287, 0, 0, 0, 0, 0, 0, 0, 1165, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 366, 367, 368, 369, 0, 370, 0, 0, 0, 0, 0, 371, 372, 373, 374,
        375, 0, 0, 0, 376, 350, 351, 352, 353, 354, 355, 356, 357, 358, 359, 360, 361, 362, 0, 0,
        0, 0, 363, 364, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 366, 367, 368, 369, 0, 370, 627, 628, 0, 0, 629, 371, 372, 373,
        374, 375, 0, 0, 0, 376, 0, 0, 0, 0, 0, 0, 0, 0, 0, 174, 175, 176, 177, 178, 179, 180, 181,
        182, 0, 0, 183, 184, 0, 0, 0, 0, 185, 186, 187, 188, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 189,
        190, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 638, 639, 0, 0, 640, 191, 192, 193,
        194, 195, 196, 238, 0, 0, 0, 0, 197, 198, 199, 200, 201, 202, 203, 174, 175, 176, 177, 178,
        179, 180, 181, 182, 0, 0, 183, 184, 0, 0, 0, 0, 185, 186, 187, 188, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 189, 190, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 673, 639, 0, 0, 674,
        191, 192, 193, 194, 195, 196, 238, 0, 0, 0, 0, 197, 198, 199, 200, 201, 202, 203, 174, 175,
        176, 177, 178, 179, 180, 181, 182, 0, 0, 183, 184, 0, 0, 0, 0, 185, 186, 187, 188, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 189, 190, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 689, 628,
        0, 0, 690, 191, 192, 193, 194, 195, 196, 238, 0, 0, 0, 0, 197, 198, 199, 200, 201, 202,
        203, 174, 175, 176, 177, 178, 179, 180, 181, 182, 0, 0, 183, 184, 0, 0, 0, 0, 185, 186,
        187, 188, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 189, 190, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 692, 639, 0, 0, 693, 191, 192, 193, 194, 195, 196, 238, 0, 0, 0, 0, 197, 198, 199,
        200, 201, 202, 203, 174, 175, 176, 177, 178, 179, 180, 181, 182, 0, 0, 183, 184, 0, 0, 0,
        0, 185, 186, 187, 188, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 189, 190, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 721, 628, 0, 0, 722, 191, 192, 193, 194, 195, 196, 238, 0, 0, 0, 0,
        197, 198, 199, 200, 201, 202, 203, 174, 175, 176, 177, 178, 179, 180, 181, 182, 0, 0, 183,
        184, 0, 0, 0, 0, 185, 186, 187, 188, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 189, 190, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 724, 639, 0, 0, 725, 191, 192, 193, 194, 195, 196, 238,
        0, 0, 0, 0, 197, 198, 199, 200, 201, 202, 203, 174, 175, 176, 177, 178, 179, 180, 181, 182,
        0, 0, 183, 184, 0, 0, 0, 0, 185, 186, 187, 188, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 189, 190,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 874, 628, 0, 0, 875, 191, 192, 193, 194,
        195, 196, 238, 0, 0, 0, 0, 197, 198, 199, 200, 201, 202, 203, 174, 175, 176, 177, 178, 179,
        180, 181, 182, 0, 0, 183, 184, 0, 0, 0, 0, 185, 186, 187, 188, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 189, 190, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 877, 639, 0, 0, 878, 191,
        192, 193, 194, 195, 196, 238, 0, 0, 0, 0, 197, 198, 199, 200, 201, 202, 203, 174, 175, 176,
        177, 178, 179, 180, 181, 182, 0, 0, 183, 184, 0, 0, 0, 0, 185, 186, 187, 188, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 189, 190, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 883, 628, 0,
        0, 884, 191, 192, 193, 194, 195, 196, 238, 0, 0, 0, 0, 197, 198, 199, 200, 201, 202, 203,
        174, 175, 176, 177, 178, 179, 180, 181, 182, 0, 0, 183, 184, 0, 0, 0, 0, 185, 186, 187,
        188, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 189, 190, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 972, 628, 0, 0, 973, 191, 192, 193, 194, 195, 196, 238, 0, 0, 0, 0, 197, 198, 199,
        200, 201, 202, 203, 174, 175, 176, 177, 178, 179, 180, 181, 182, 0, 0, 183, 184, 0, 0, 0,
        0, 185, 186, 187, 188, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 189, 190, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 975, 639, 0, 0, 976, 191, 192, 193, 194, 195, 196, 238, 0, 0, 0, 0,
        197, 198, 199, 200, 201, 202, 203, 174, 175, 176, 177, 178, 179, 180, 181, 182, 0, 0, 183,
        184, 0, 0, 0, 0, 185, 186, 187, 188, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 189, 190, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1261, 628, 0, 0, 1262, 191, 192, 193, 194, 195, 196,
        238, 0, 0, 0, 0, 197, 198, 199, 200, 201, 202, 203, 174, 175, 176, 177, 178, 179, 180, 181,
        182, 0, 0, 183, 184, 0, 0, 0, 0, 185, 186, 187, 188, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 189,
        190, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1264, 639, 0, 0, 1265, 191, 192, 193,
        194, 195, 196, 238, 0, 0, 0, 0, 197, 198, 199, 200, 201, 202, 203, 174, 175, 176, 177, 178,
        179, 180, 181, 182, 0, 0, 183, 184, 0, 0, 0, 0, 185, 186, 187, 188, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 189, 190, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1271, 628, 0, 0, 1272,
        191, 192, 193, 194, 195, 196, 238, 0, 0, 0, 0, 197, 198, 199, 200, 201, 202, 203, 174, 175,
        176, 177, 178, 179, 180, 181, 182, 0, 0, 183, 184, 0, 0, 0, 0, 185, 186, 187, 188, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 189, 190, 350, 351, 352, 353, 354, 355, 356, 357, 358, 359, 360,
        361, 362, 0, 0, 0, 0, 363, 364, 0, 0, 191, 192, 193, 194, 195, 196, 238, 0, 0, 0, 0, 197,
        198, 199, 200, 201, 202, 203, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 366, 367, 368, 369,
        0, 370, 0, 0, 0, 0, 242, 371, 372, 373, 374, 375, 0, 0, 0, 376, 350, 351, 352, 353, 354,
        355, 356, 357, 358, 359, 360, 361, 362, 0, 0, 0, 0, 363, 364, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 366, 367, 368, 369,
        0, 370, 0, 0, 0, 0, 0, 371, 372, 373, 374, 375, 0, 0, 0, 376,
    ];

    #[allow(non_upper_case_globals)]
    const yycheck_: &'static [i32] = &[
        2, 2, 60, 4, 59, 92, 16, 17, 22, 8, 106, 387, 326, 97, 71, 8, 330, 333, 105, 16, 17, 235,
        232, 28, 238, 754, 68, 560, 381, 28, 383, 452, 601, 95, 405, 28, 98, 2, 238, 4, 57, 98,
        382, 330, 278, 348, 615, 102, 282, 16, 17, 757, 53, 55, 56, 444, 57, 304, 305, 869, 59, 94,
        95, 452, 4, 98, 57, 81, 384, 86, 862, 761, 615, 98, 495, 77, 78, 430, 505, 86, 69, 71, 99,
        100, 101, 86, 16, 17, 55, 958, 806, 984, 13, 103, 447, 29, 449, 924, 99, 100, 101, 102, 27,
        102, 22, 348, 103, 926, 448, 25, 1003, 754, 100, 266, 1185, 77, 26, 326, 761, 66, 103, 330,
        53, 26, 984, 55, 56, 16, 17, 482, 66, 542, 78, 802, 803, 1155, 103, 82, 83, 13, 227, 1001,
        0, 78, 25, 9, 15, 37, 38, 66, 126, 15, 140, 848, 25, 508, 25, 140, 565, 217, 567, 588, 857,
        81, 68, 66, 34, 507, 382, 68, 99, 258, 25, 103, 121, 122, 25, 124, 433, 434, 25, 143, 144,
        145, 52, 121, 122, 132, 133, 123, 433, 434, 345, 97, 13, 509, 1267, 96, 97, 25, 129, 99,
        119, 139, 125, 292, 1098, 1099, 241, 125, 243, 268, 213, 138, 103, 140, 126, 138, 119, 140,
        136, 1090, 509, 126, 226, 235, 136, 237, 238, 128, 232, 129, 13, 140, 448, 1255, 238, 13,
        235, 253, 237, 238, 256, 268, 125, 247, 247, 126, 249, 575, 140, 25, 254, 255, 125, 136,
        466, 319, 320, 321, 322, 25, 136, 13, 138, 266, 140, 56, 235, 286, 237, 238, 125, 520, 275,
        522, 125, 13, 268, 286, 125, 702, 247, 13, 13, 286, 319, 320, 321, 322, 103, 324, 325, 507,
        665, 1011, 1012, 1190, 287, 125, 509, 343, 1195, 1196, 657, 235, 348, 237, 254, 255, 397,
        700, 139, 702, 667, 958, 656, 318, 644, 138, 255, 140, 323, 649, 125, 651, 666, 389, 329,
        346, 741, 742, 333, 1160, 391, 266, 1196, 1006, 1007, 140, 1159, 1233, 1234, 1072, 345,
        346, 235, 1239, 237, 1241, 1242, 125, 668, 318, 289, 346, 389, 138, 323, 140, 136, 125,
        138, 129, 140, 792, 391, 125, 99, 383, 136, 404, 382, 129, 13, 52, 343, 1067, 318, 56, 382,
        348, 140, 384, 383, 382, 1279, 388, 138, 390, 140, 433, 434, 53, 1286, 1287, 1288, 1289,
        129, 1209, 66, 68, 138, 936, 140, 601, 1298, 99, 138, 138, 140, 140, 726, 13, 345, 1190,
        430, 1209, 25, 615, 1195, 127, 139, 761, 1067, 68, 764, 381, 97, 383, 97, 430, 68, 804,
        140, 449, 99, 129, 448, 726, 754, 139, 656, 796, 99, 798, 448, 761, 139, 1178, 449, 448,
        666, 58, 97, 121, 122, 797, 784, 128, 786, 97, 464, 852, 466, 1034, 129, 136, 482, 474,
        125, 774, 77, 139, 129, 474, 430, 1183, 688, 37, 38, 474, 136, 482, 718, 732, 140, 488,
        505, 1281, 737, 1034, 68, 447, 508, 449, 103, 507, 505, 138, 700, 140, 68, 108, 505, 507,
        99, 112, 25, 508, 507, 99, 599, 924, 444, 926, 573, 726, 125, 99, 241, 97, 129, 100, 28,
        932, 933, 481, 482, 136, 937, 97, 939, 140, 941, 1178, 129, 125, 138, 99, 140, 129, 1185,
        99, 870, 1274, 548, 873, 125, 129, 271, 794, 506, 213, 508, 1088, 68, 100, 560, 129, 570,
        887, 492, 1096, 574, 125, 882, 99, 68, 129, 572, 588, 68, 129, 658, 66, 67, 433, 434, 99,
        125, 588, 125, 797, 96, 97, 103, 588, 58, 249, 845, 846, 125, 650, 450, 451, 96, 97, 853,
        854, 601, 97, 845, 846, 99, 125, 266, 77, 125, 129, 853, 854, 129, 68, 615, 275, 128, 25,
        112, 633, 958, 68, 25, 140, 1267, 99, 136, 483, 128, 643, 121, 122, 56, 1054, 129, 637,
        669, 1008, 108, 109, 99, 643, 97, 657, 958, 646, 656, 648, 964, 96, 97, 125, 100, 667, 656,
        129, 666, 601, 657, 656, 109, 131, 676, 1039, 666, 1054, 125, 668, 667, 666, 129, 615, 705,
        34, 676, 125, 52, 682, 99, 129, 56, 128, 131, 682, 125, 345, 688, 129, 2, 682, 4, 52, 902,
        99, 99, 103, 125, 711, 712, 140, 103, 655, 719, 657, 1030, 1238, 1082, 1033, 129, 1035,
        712, 665, 719, 667, 68, 633, 1042, 125, 719, 1045, 125, 129, 125, 129, 129, 643, 129, 1043,
        388, 1067, 390, 1069, 140, 454, 68, 456, 1074, 140, 68, 53, 461, 462, 96, 97, 465, 88, 89,
        468, 1159, 1160, 68, 809, 794, 1067, 1161, 1162, 1163, 1164, 676, 14, 15, 68, 96, 97, 485,
        1141, 1021, 97, 1144, 27, 700, 29, 774, 775, 128, 792, 40, 41, 1021, 97, 782, 68, 136, 785,
        798, 792, 54, 797, 789, 96, 97, 792, 793, 989, 890, 797, 64, 65, 99, 798, 797, 802, 803,
        845, 846, 806, 66, 774, 1004, 96, 97, 853, 854, 757, 989, 1011, 1012, 68, 2, 881, 4, 128,
        823, 880, 789, 1151, 68, 138, 793, 140, 551, 125, 16, 17, 889, 137, 1011, 1012, 1034, 77,
        1156, 128, 796, 136, 798, 96, 97, 1185, 881, 1187, 15, 136, 17, 1260, 96, 97, 94, 95, 860,
        119, 862, 121, 122, 136, 1178, 137, 587, 77, 140, 53, 103, 1185, 958, 57, 127, 1228, 77,
        128, 879, 288, 289, 882, 1220, 129, 68, 56, 128, 1227, 136, 1215, 889, 125, 130, 131, 77,
        68, 125, 135, 129, 213, 902, 129, 86, 141, 142, 143, 144, 145, 129, 77, 94, 95, 106, 66,
        98, 99, 100, 101, 68, 103, 138, 56, 852, 96, 97, 601, 94, 95, 25, 1267, 133, 1269, 942,
        247, 936, 249, 998, 103, 1276, 615, 141, 142, 143, 144, 145, 947, 96, 97, 125, 1001, 951,
        952, 266, 1267, 129, 128, 1294, 127, 959, 1011, 1012, 275, 125, 964, 125, 998, 119, 1029,
        121, 122, 127, 124, 52, 141, 142, 143, 144, 145, 128, 1021, 981, 601, 129, 984, 125, 125,
        646, 1044, 648, 845, 846, 129, 125, 66, 125, 615, 1029, 853, 854, 125, 1001, 1002, 1003,
        125, 318, 1006, 1007, 52, 26, 323, 1011, 1012, 10, 1227, 8, 329, 125, 125, 44, 333, 125, 2,
        44, 4, 745, 129, 284, 1028, 13, 213, 125, 345, 25, 1034, 348, 16, 17, 17, 103, 139, 896,
        897, 1043, 899, 900, 989, 119, 139, 121, 122, 68, 235, 129, 237, 238, 1113, 68, 241, 125,
        243, 1004, 125, 44, 247, 1081, 249, 44, 1011, 1012, 127, 384, 130, 53, 125, 388, 52, 390,
        1094, 96, 97, 1081, 1168, 266, 1085, 96, 97, 1088, 68, 130, 125, 1034, 275, 1178, 1094,
        1096, 54, 55, 1183, 57, 1185, 125, 1187, 286, 150, 137, 64, 65, 15, 126, 125, 128, 125,
        125, 94, 95, 52, 128, 98, 136, 433, 434, 26, 103, 636, 125, 68, 802, 803, 125, 100, 806,
        127, 127, 125, 318, 319, 320, 321, 322, 323, 324, 325, 26, 1205, 1206, 329, 125, 823, 1149,
        333, 52, 100, 103, 96, 97, 1156, 1157, 125, 125, 343, 1177, 345, 346, 68, 348, 1021, 138,
        888, 9, 130, 125, 1172, 1205, 1206, 488, 125, 1177, 125, 691, 125, 901, 1267, 903, 1269,
        68, 128, 806, 125, 1274, 1190, 1276, 96, 97, 125, 1195, 1196, 1052, 958, 382, 125, 384,
        922, 1203, 823, 388, 389, 390, 1209, 1294, 68, 723, 125, 96, 97, 1228, 125, 1217, 1227,
        125, 879, 404, 126, 56, 128, 130, 1227, 56, 1229, 127, 1228, 1227, 136, 213, 125, 125, 125,
        1238, 96, 97, 1183, 125, 120, 126, 125, 128, 1247, 99, 1248, 136, 433, 434, 125, 136, 136,
        235, 889, 237, 238, 68, 66, 241, 247, 243, 488, 448, 484, 247, 90, 249, 128, 101, 748,
        1226, 775, 1228, 676, 1247, 741, 1279, 1281, 757, 1092, 1236, 924, 56, 266, 96, 97, 958,
        1010, 891, 951, 952, 806, 275, 59, 60, 61, 62, 959, 66, 785, 1255, 783, 488, 981, 580,
        1281, 984, 1002, 1004, 1000, 119, 1085, 121, 122, 66, 124, 128, 1004, 1229, 505, 109, 507,
        522, 1001, 1002, 1003, 102, 757, 1006, 1007, 646, 1183, 648, 1011, 1012, 318, 319, 320,
        321, 322, 323, 324, 325, 1178, 1114, 754, 329, -1, -1, -1, 333, 119, 668, 121, 122, -1,
        1034, -1, 66, 981, 343, 876, 345, -1, 624, 348, 1028, 119, -1, 121, 122, 886, -1, -1, -1,
        635, 636, -1, -1, 1001, 77, -1, -1, 1106, 570, -1, -1, -1, 574, 1011, 1012, -1, -1, -1,
        1117, -1, -1, 94, 95, 382, -1, 384, 588, -1, -1, 388, 389, 390, 1131, 1132, 1133, 119,
        1034, 121, 122, 1178, 40, 41, 42, 43, 44, 404, 1185, 52, 1187, 54, 55, 56, 57, -1, -1, 691,
        -1, -1, 131, -1, -1, 211, -1, -1, 214, 215, 216, -1, 141, 142, 143, 144, 145, -1, 433, 434,
        -1, 52, -1, 54, 55, 56, 57, 974, 646, -1, 648, 723, -1, 448, -1, -1, 983, -1, 656, 986,
        101, 789, -1, -1, -1, 793, 794, 958, 666, -1, 668, 669, -1, -1, 52, 1149, 54, 55, -1, 57,
        -1, -1, 1009, 1157, 52, -1, 54, 55, 56, 57, 101, -1, 1267, 488, 1269, 767, 107, -1, 1172,
        1274, 1190, 1276, -1, -1, -1, 1195, 1196, 705, -1, -1, -1, 52, 507, 54, 55, 56, 57, 845,
        846, 1294, -1, 719, -1, 101, -1, 853, 854, 601, -1, 1203, -1, -1, -1, -1, 806, 807, -1, -1,
        -1, -1, -1, 615, -1, 1217, -1, -1, -1, -1, -1, -1, -1, 879, -1, -1, 882, -1, -1, 343, -1,
        -1, -1, 52, 348, 54, 55, 56, 57, 58, -1, -1, -1, -1, -1, -1, 1248, 570, -1, -1, -1, 574,
        -1, -1, -1, -1, -1, -1, 77, -1, -1, 1279, -1, 789, -1, -1, 792, 793, 794, -1, -1, 797, 91,
        -1, -1, -1, 876, -1, -1, 1134, 1135, 1136, 101, -1, -1, -1, 886, -1, 107, 108, 109, -1, -1,
        -1, -1, 951, 952, -1, -1, -1, -1, -1, -1, 959, 904, -1, -1, -1, 964, 909, -1, -1, 131, -1,
        -1, -1, -1, 136, -1, 845, 846, -1, -1, 646, 143, 648, -1, 853, 854, 443, 444, -1, -1, 656,
        -1, -1, -1, -1, 452, -1, -1, -1, -1, 666, -1, 668, 669, -1, -1, -1, -1, -1, -1, 879, -1,
        881, 882, -1, 958, 1178, -1, -1, 601, -1, 1183, 1021, 1185, -1, 1187, -1, -1, -1, 1028, -1,
        974, -1, 615, -1, 492, -1, -1, 495, 705, 983, -1, -1, 986, 1043, -1, -1, 52, -1, 54, 55,
        56, 57, 58, -1, -1, -1, 802, 803, -1, -1, 806, -1, -1, -1, 1263, 1009, -1, -1, -1, -1, -1,
        77, 942, -1, -1, -1, -1, 823, -1, -1, -1, 951, 952, -1, -1, 91, -1, -1, -1, 959, -1, -1,
        -1, -1, 964, 101, -1, -1, -1, -1, 558, 107, 108, 109, 1267, -1, 1269, -1, -1, -1, -1, 1274,
        -1, 1276, -1, -1, -1, -1, -1, -1, -1, -1, 789, 581, -1, 131, 793, 794, 998, -1, 797, 1294,
        -1, -1, -1, -1, -1, 143, 2, 52, 4, 54, 55, 56, 57, 58, 1090, -1, -1, 1149, -1, 1021, 16,
        17, -1, -1, 1156, 1157, 1028, 1029, -1, -1, 601, -1, 77, -1, -1, -1, -1, -1, 1114, -1,
        1172, 1043, -1, -1, 615, -1, 845, 846, -1, -1, -1, -1, -1, -1, 853, 854, 101, 53, 1134,
        1135, 1136, -1, -1, 108, 109, -1, -1, -1, -1, -1, -1, 1203, 68, -1, -1, -1, -1, -1, -1,
        1081, 879, -1, 881, 882, -1, 1217, 131, 802, 803, -1, -1, 806, 1094, 683, -1, 685, -1, -1,
        94, 95, -1, -1, 98, 981, -1, -1, 984, 103, 823, -1, 700, -1, 702, -1, -1, -1, 1248, -1, -1,
        -1, -1, -1, -1, 1001, 1002, 1003, -1, -1, 1006, 1007, -1, -1, -1, 1011, 1012, -1, 1212,
        601, -1, -1, -1, -1, -1, 942, -1, -1, -1, 1149, -1, -1, -1, 615, 951, 952, 1156, 1157,
        1034, -1, -1, -1, 959, -1, 752, -1, -1, 964, -1, -1, -1, -1, 1172, -1, -1, -1, -1, 1177,
        -1, 52, -1, 54, 55, 56, 57, 58, 774, -1, -1, 1263, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        788, 998, -1, 1203, 77, 1205, 1206, -1, -1, -1, -1, 2, -1, 4, -1, -1, -1, 1217, 91, 213,
        -1, -1, -1, -1, 1021, 16, 17, 1227, 101, -1, -1, 1028, 1029, 802, 803, 108, 109, 806, -1,
        -1, -1, 235, -1, 237, 238, -1, 1043, 241, 1248, 243, -1, -1, -1, 247, 823, 249, -1, -1,
        131, -1, -1, -1, 53, -1, 852, -1, 57, -1, 981, -1, -1, 984, 266, -1, -1, -1, -1, -1, -1,
        -1, -1, 275, -1, -1, 872, -1, -1, -1, 1001, 1002, 1003, -1, -1, 1006, 1007, 86, -1, -1,
        1011, 1012, -1, -1, -1, -1, -1, -1, -1, -1, 99, 100, 101, -1, 103, -1, 1190, -1, -1, -1,
        -1, 1195, 1196, 1034, -1, -1, 318, 319, 320, 321, 322, 323, 324, 325, -1, -1, -1, 329, -1,
        -1, -1, 333, 802, 803, -1, -1, 806, -1, -1, -1, -1, 343, -1, 345, 1149, -1, 348, -1, -1,
        -1, -1, 1156, 1157, 823, 52, -1, 54, 55, 56, 57, 58, -1, -1, -1, -1, -1, -1, 1172, -1, -1,
        966, -1, -1, -1, -1, -1, -1, -1, -1, 77, 382, -1, 384, -1, -1, -1, 388, 389, 390, -1, -1,
        -1, -1, -1, -1, 1279, -1, -1, 1203, -1, 1205, 1206, 404, 101, 981, -1, -1, 984, -1, 107,
        108, 109, 1217, -1, 213, 52, -1, 54, 55, 56, 57, 58, 1227, -1, 1001, 1002, 1003, -1, -1,
        1006, 1007, 433, 434, 131, 1011, 1012, 235, -1, 237, 238, 77, 1037, 140, 1248, -1, 143,
        448, -1, 247, -1, 249, -1, -1, -1, -1, -1, -1, 1034, 1054, -1, -1, -1, -1, -1, 101, -1, -1,
        266, -1, 1190, 107, 108, 109, -1, 1195, 1196, 275, -1, -1, -1, -1, -1, -1, -1, -1, -1, 488,
        286, -1, -1, -1, -1, -1, -1, 131, 601, -1, -1, -1, -1, -1, -1, 2, -1, 4, 507, 143, -1, -1,
        615, -1, 981, -1, -1, 984, -1, 16, 17, -1, 318, -1, -1, -1, -1, 323, -1, -1, -1, -1, -1,
        329, 1001, 1002, 1003, 333, -1, 1006, 1007, -1, -1, -1, 1011, 1012, -1, -1, -1, 345, 346,
        -1, 348, -1, -1, 1148, 53, -1, -1, -1, 57, 1279, -1, -1, -1, -1, -1, 1034, -1, -1, -1, 570,
        -1, -1, -1, 574, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 382, -1, 384, 86, -1, -1, 388, -1,
        390, -1, -1, -1, -1, -1, -1, -1, 99, 100, 101, -1, 103, -1, -1, -1, -1, -1, -1, -1, 1207,
        -1, 1190, -1, -1, -1, -1, 1195, 1196, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, 433, 434, -1, -1, -1, -1, -1, -1, -1, 0, 646, -1, 648, -1, -1, 448, -1, 8, 9, 10, 656,
        -1, 13, 14, 15, -1, 17, -1, -1, -1, 666, -1, 668, 669, 25, 26, 27, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, 37, 38, -1, 40, 41, 42, 43, 44, -1, 488, -1, -1, -1, -1, -1, -1, 802, 803, -1,
        -1, 806, -1, 1279, 705, -1, -1, 505, -1, 507, -1, -1, 68, -1, 213, -1, -1, -1, 823, -1, -1,
        1190, -1, -1, -1, -1, 1195, 1196, -1, -1, -1, -1, -1, -1, -1, -1, 235, -1, 237, 238, 96,
        97, -1, -1, -1, -1, -1, 103, 247, -1, 249, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, 120, -1, -1, 266, -1, -1, 126, 127, -1, -1, -1, -1, 275, -1, -1, -1, 136, 137, 138, -1,
        140, -1, -1, 286, 789, -1, 588, -1, 793, 794, -1, -1, 797, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, 1279, -1, -1, -1, -1, -1, -1, -1, -1, 318, -1, -1, -1, -1, 323, -1, -1,
        -1, -1, -1, 329, -1, -1, -1, 333, -1, -1, -1, -1, -1, -1, -1, -1, -1, 845, 846, 345, 346,
        646, 348, 648, -1, 853, 854, -1, -1, -1, -1, 656, -1, -1, -1, -1, -1, -1, -1, -1, -1, 666,
        -1, 668, -1, -1, -1, -1, -1, 981, -1, 879, 984, 881, 882, -1, 382, -1, 384, -1, -1, -1,
        388, -1, 390, -1, -1, -1, -1, 1001, 1002, 1003, -1, -1, 1006, 1007, -1, -1, -1, 1011, 1012,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 719, -1, -1, -1, 2, -1, 4, -1, 1034,
        -1, -1, -1, -1, 433, 434, -1, -1, -1, -1, -1, 942, -1, -1, -1, -1, -1, -1, -1, 448, 951,
        952, -1, -1, -1, -1, -1, -1, 959, -1, -1, -1, -1, 964, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, 53, -1, -1, -1, 57, -1, -1, -1, 33, 34, 35, 36, -1, 488, 601, 789, -1, -1, 792,
        793, 794, 998, -1, 797, 49, 50, 51, -1, 615, -1, 505, -1, 507, 86, 59, 60, 61, 62, 63, -1,
        -1, -1, -1, -1, 1021, -1, 99, 100, 101, -1, -1, 1028, 1029, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, 1043, -1, 2, -1, 4, 845, 846, -1, -1, -1, -1, -1, -1, 853, 854, 601,
        -1, -1, -1, 110, 111, 112, 113, 114, 115, 116, 117, 118, -1, 615, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, 879, -1, -1, 882, 1190, -1, -1, -1, 588, 1195, 1196, -1, -1, -1, 53, -1, -1,
        -1, 57, -1, -1, 151, -1, 601, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 615, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, 86, -1, -1, -1, -1, -1, -1, -1, 213, -1, -1, -1, -1, 99,
        100, 101, 102, -1, -1, 646, 1149, 648, -1, -1, -1, 951, 952, 1156, 1157, 656, -1, -1, -1,
        959, -1, -1, -1, -1, 964, 666, -1, 668, 247, 1172, 249, -1, 1279, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, 266, -1, 802, 803, -1, -1, 806, -1, -1, 275, -1, -1, -1,
        1203, -1, 1205, 1206, -1, -1, -1, 286, -1, -1, 823, -1, -1, -1, 1217, -1, -1, -1, 719, -1,
        -1, 1021, -1, -1, 1227, -1, -1, -1, 1028, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 318, -1,
        -1, -1, 1043, 323, 1248, -1, -1, -1, -1, 329, -1, -1, 213, 333, -1, 802, 803, -1, -1, 806,
        -1, -1, -1, -1, -1, 345, 346, -1, 348, -1, -1, -1, -1, -1, -1, -1, 823, -1, -1, -1, 1081,
        -1, -1, -1, -1, -1, 247, 789, 249, -1, 792, 793, 794, 1094, -1, 797, -1, -1, 2, -1, 4, -1,
        802, 803, 384, 266, 806, -1, 388, -1, 390, -1, -1, -1, 275, -1, -1, -1, -1, -1, -1, -1, -1,
        823, -1, 286, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 845, 846,
        -1, -1, -1, 1149, 53, -1, 853, 854, 433, 434, 1156, 1157, 318, -1, -1, -1, -1, 323, -1, -1,
        -1, -1, 981, 329, -1, 984, 1172, 333, -1, -1, -1, 1177, 879, -1, -1, 882, -1, -1, -1, 345,
        346, -1, 1001, 1002, 1003, -1, -1, 1006, 1007, -1, 99, -1, 1011, 1012, -1, -1, -1, 1203,
        -1, -1, -1, -1, -1, 488, -1, -1, -1, -1, -1, -1, -1, 1217, -1, -1, -1, 1034, -1, -1, 384,
        -1, 505, 1227, 388, -1, 390, -1, -1, -1, -1, 981, -1, -1, 984, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, 1248, -1, 951, 952, -1, -1, -1, 1001, 1002, 1003, 959, -1, 1006, 1007, -1, 964, -1,
        1011, 1012, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 981, -1, -1, 984,
        -1, -1, 1034, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 1001, 1002, 1003, -1, -1,
        1006, 1007, 588, 213, -1, 1011, 1012, -1, -1, -1, -1, -1, -1, 1021, -1, -1, -1, -1, -1, -1,
        1028, 488, -1, -1, -1, -1, -1, -1, 1034, -1, -1, -1, -1, -1, -1, 1043, -1, 247, 505, 249,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 266, -1, -1, -1, 646, -1,
        648, -1, -1, 275, -1, -1, -1, -1, 1190, -1, -1, 1081, -1, 1195, 1196, -1, -1, -1, -1, -1,
        668, -1, -1, -1, 1094, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, 318, -1, -1, -1, -1, 323, -1, -1, -1, -1, -1, 329, -1, 588, -1, 333, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, 719, -1, 345, -1, 1190, 348, -1, -1, 1149, 1195, 1196, 730,
        -1, -1, -1, 1156, 1157, -1, -1, -1, -1, -1, -1, -1, -1, -1, 1279, -1, -1, -1, -1, 1172, -1,
        -1, -1, -1, 1177, -1, -1, -1, -1, 384, -1, -1, -1, 388, 646, 390, 648, -1, -1, 1190, -1,
        -1, -1, -1, 1195, 1196, -1, -1, -1, -1, 1203, -1, -1, -1, -1, -1, 668, -1, 789, -1, -1,
        792, 793, 794, 1217, -1, -1, -1, -1, -1, -1, -1, -1, -1, 1227, -1, -1, -1, 433, 434, -1,
        1279, -1, 25, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 1248, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, 719, -1, -1, -1, -1, -1, -1, 845, 846, -1, -1, -1, -1, -1, -1, 853, 854,
        -1, -1, -1, -1, 1279, -1, -1, -1, -1, 488, -1, 77, 78, 79, 80, 81, 82, 83, 84, 85, 86, 87,
        88, 89, 879, -1, -1, 882, 94, 95, -1, -1, -1, -1, 100, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, 789, -1, -1, 792, 793, -1, -1, -1, -1, -1, -1, 130,
        131, 132, 133, -1, 135, -1, -1, -1, -1, -1, 141, 142, 143, 144, 145, -1, -1, -1, 149, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 951, 952, -1, -1, 33, 34, 35, 36, 959, -1, -1,
        -1, -1, 964, -1, -1, -1, -1, -1, -1, 49, 50, 51, 52, -1, -1, -1, 56, -1, 58, 59, 60, 61,
        62, 63, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 879, 77, -1, 882, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, 90, 91, -1, -1, -1, -1, -1, -1, 98, 1021, 646, 101, 648, -1, 104,
        105, 1028, 107, 108, -1, 110, 111, 112, 113, 114, 115, 116, 117, 118, -1, -1, 1043, 668,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 135, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, 951, 952, -1, 151, -1, -1, -1, -1, 959, 16, 17, 1081, -1, 964, -1, -1, 77, 78,
        79, 80, 81, 82, 83, 84, 1094, 86, 87, -1, -1, -1, -1, -1, -1, 94, 95, -1, -1, -1, -1, -1,
        -1, 48, 49, 50, 51, -1, -1, -1, 55, 56, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 67, 68, -1,
        -1, -1, -1, -1, -1, -1, 130, 131, 132, 133, -1, 135, 44, -1, 1028, -1, 1149, 141, 142, 143,
        144, 145, -1, 1156, 1157, -1, -1, -1, -1, 1043, -1, -1, 789, 103, -1, -1, 793, 794, -1,
        1172, -1, -1, -1, -1, 1177, 77, 78, 79, 80, 81, 82, 83, 84, 85, 86, 87, 88, 89, -1, -1, -1,
        -1, 94, 95, -1, -1, -1, 1081, -1, -1, 1203, -1, -1, -1, -1, -1, -1, -1, -1, -1, 1094, -1,
        -1, -1, 1217, -1, -1, -1, 845, 846, -1, -1, -1, 125, -1, -1, 853, 854, 130, 131, 132, 133,
        -1, 135, -1, -1, -1, -1, -1, 141, 142, 143, 144, 145, -1, 1248, -1, 149, -1, -1, -1, -1,
        879, -1, -1, 882, -1, -1, -1, -1, -1, -1, -1, -1, -1, 1149, -1, -1, -1, -1, 44, 211, 1156,
        1157, 214, 215, 216, -1, 218, -1, -1, -1, -1, -1, -1, -1, -1, -1, 1172, -1, -1, -1, -1,
        1177, -1, 235, -1, 237, 238, -1, -1, -1, -1, 77, 78, 79, 80, 81, 82, 83, 84, 85, 86, 87,
        88, 89, -1, -1, -1, 1203, 94, 95, -1, -1, 951, 952, -1, -1, -1, -1, -1, -1, 959, 1217, -1,
        -1, -1, 964, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 130,
        131, 132, 133, -1, 135, -1, -1, 1248, -1, -1, 141, 142, 143, 144, 145, -1, -1, -1, 149, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 1021, -1, -1, -1, -1,
        -1, -1, 1028, -1, 343, -1, -1, -1, -1, 348, -1, 350, 351, 352, 353, 354, -1, 1043, 357,
        358, 359, 360, 361, 362, 363, 364, -1, 366, 367, -1, -1, 370, 371, 372, 373, 374, 375, 376,
        377, 378, -1, -1, -1, 382, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 1081, -1, -1, -1,
        -1, -1, 77, 78, 79, 80, 81, 82, 83, 84, 85, 86, 87, 88, 89, -1, -1, -1, -1, 94, 95, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 433, 434, -1, -1, -1, -1, -1, -1, -1, 442,
        443, 444, -1, -1, -1, 448, -1, 450, 451, 452, 130, 131, 132, 133, -1, 135, -1, 460, -1,
        1149, -1, 141, 142, 143, 144, 145, 1156, 1157, 33, 34, 35, 36, -1, 476, -1, -1, -1, -1, -1,
        -1, 483, -1, 1172, -1, 49, 50, 51, 52, -1, 492, -1, 56, 495, -1, 59, 60, 61, 62, 63, -1,
        -1, -1, -1, -1, 507, -1, -1, -1, -1, -1, -1, -1, -1, 1203, -1, -1, -1, -1, -1, -1, -1, 524,
        -1, -1, -1, 90, 91, 1217, -1, -1, -1, -1, -1, 98, -1, -1, 101, -1, -1, 104, 105, -1, 107,
        -1, -1, 110, 111, 112, 113, 114, 115, 116, 117, 118, -1, 558, -1, -1, 1248, -1, -1, -1, -1,
        -1, -1, -1, -1, 570, -1, -1, 135, 574, -1, -1, -1, 140, -1, -1, 581, -1, -1, -1, -1, -1,
        -1, -1, 151, -1, -1, 0, -1, -1, -1, -1, -1, -1, -1, 8, 9, 10, -1, -1, 13, 14, 15, -1, 17,
        -1, -1, -1, -1, -1, -1, -1, 25, 26, 27, 28, 29, -1, -1, -1, -1, -1, -1, -1, 37, 38, -1, 40,
        41, 42, 43, 44, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        656, -1, -1, -1, 68, -1, -1, -1, -1, -1, 666, -1, -1, 77, 78, 79, 80, 81, 82, 83, 84, 85,
        86, 87, 88, 89, -1, 683, -1, 685, 94, 95, 96, 97, -1, 99, 100, -1, -1, 103, -1, -1, 106,
        -1, 700, -1, 702, -1, -1, -1, -1, -1, -1, 709, 710, -1, 120, -1, -1, 123, -1, 125, 126,
        127, 128, 129, 130, 131, 132, 133, -1, 135, -1, 137, 138, -1, 140, 141, 142, 143, 144, 145,
        -1, -1, -1, 149, 150, -1, -1, -1, -1, -1, -1, -1, -1, -1, 752, 33, 34, 35, 36, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, 49, 50, 51, 52, -1, 774, -1, 56, -1, -1, 59, 60, 61,
        62, 63, -1, -1, -1, -1, 788, -1, -1, -1, -1, -1, 794, 795, -1, 797, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, 90, 91, -1, -1, -1, -1, -1, -1, 98, -1, -1, 101, -1, 44, 104, 105,
        -1, 107, -1, -1, 110, 111, 112, 113, 114, 115, 116, 117, 118, -1, -1, -1, -1, -1, -1, 845,
        846, -1, -1, -1, -1, -1, 852, 853, 854, 135, 77, 78, 79, 80, 81, 82, 83, 84, 85, 86, 87,
        88, 89, -1, -1, 151, 872, 94, 95, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, 896, 897, -1, 899, 900, -1, -1, -1, -1, -1, -1, -1, -1, 130,
        131, 132, 133, -1, 135, -1, -1, -1, -1, -1, 141, 142, 143, 144, 145, -1, -1, -1, 149, 0, 1,
        -1, 3, 4, 5, 6, 7, -1, -1, -1, 11, 12, 942, 943, 944, 16, -1, 18, 19, 20, 21, 22, 23, 24,
        -1, 955, 956, -1, -1, 30, 31, 32, 33, 34, 35, 36, 966, -1, 39, -1, -1, -1, -1, -1, 45, 46,
        47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, -1, 59, 60, 61, 62, 63, 64, 65, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, 75, 76, -1, -1, -1, -1, -1, -1, -1, -1, 1014, -1, -1, -1, -1, 90, 91,
        1021, -1, -1, -1, -1, -1, 98, -1, -1, 101, 102, -1, 104, 105, -1, 107, 1037, -1, 110, 111,
        112, 113, 114, 115, 116, 117, 118, -1, -1, -1, -1, 1052, -1, 1054, -1, 1056, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, 138, -1, 140, -1, -1, -1, -1, -1, 146, 147, -1, -1, 1, 151, 3,
        4, 5, 6, 7, 8, 9, 10, 11, 12, -1, -1, 15, 16, -1, 18, 19, 20, 21, 22, 23, 24, -1, -1, -1,
        -1, -1, 30, 31, 32, 33, 34, 35, 36, -1, -1, 39, -1, -1, -1, -1, -1, 45, 46, 47, 48, 49, 50,
        51, 52, 53, 54, 55, 56, 57, -1, 59, 60, 61, 62, 63, 64, 65, -1, -1, -1, -1, 1148, -1, -1,
        -1, -1, 75, 76, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 1165, -1, -1, 90, 91, -1, -1, -1,
        -1, -1, -1, 98, -1, -1, 101, 102, -1, 104, 105, -1, 107, -1, -1, 110, 111, 112, 113, 114,
        115, 116, 117, 118, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 1207, -1, -1, -1, -1, -1, -1,
        -1, -1, 138, -1, 140, -1, -1, -1, -1, -1, 146, 147, -1, 1227, 1, 151, 3, 4, 5, 6, 7, -1,
        -1, 10, 11, 12, -1, 14, 15, 16, -1, 18, 19, 20, 21, 22, 23, 24, -1, -1, -1, -1, -1, 30, 31,
        32, 33, 34, 35, 36, -1, -1, 39, -1, -1, -1, -1, -1, 45, 46, 47, 48, 49, 50, 51, 52, 53, 54,
        55, 56, 57, -1, 59, 60, 61, 62, 63, 64, 65, -1, -1, 77, 78, 79, 80, 81, 82, 83, 75, 76, 86,
        87, -1, -1, -1, -1, -1, -1, 94, 95, -1, -1, -1, 90, 91, -1, -1, -1, -1, -1, -1, 98, -1, -1,
        101, 102, -1, 104, 105, -1, 107, -1, -1, 110, 111, 112, 113, 114, 115, 116, 117, 118, -1,
        -1, 130, 131, 132, 133, -1, 135, -1, -1, -1, -1, -1, 141, 142, 143, 144, 145, -1, 138, 1,
        140, 3, 4, 5, 6, 7, 146, 147, 10, 11, 12, 151, -1, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24,
        -1, -1, -1, -1, -1, 30, 31, 32, 33, 34, 35, 36, -1, -1, 39, -1, -1, -1, -1, -1, 45, 46, 47,
        48, 49, 50, 51, 52, 53, 54, 55, 56, 57, -1, 59, 60, 61, 62, 63, 64, 65, -1, -1, 77, 78, 79,
        80, 81, 82, 83, 75, 76, 86, 87, -1, -1, -1, -1, -1, -1, 94, 95, -1, -1, -1, 90, 91, -1, -1,
        -1, -1, -1, -1, 98, -1, -1, 101, 102, -1, 104, 105, -1, 107, -1, -1, 110, 111, 112, 113,
        114, 115, 116, 117, 118, -1, -1, 130, 131, 132, 133, -1, 135, -1, -1, -1, -1, -1, 141, 142,
        143, 144, 145, -1, 138, 1, 140, 3, 4, 5, 6, 7, 146, 147, 10, 11, 12, 151, -1, 15, 16, -1,
        18, 19, 20, 21, 22, 23, 24, 25, -1, -1, -1, -1, 30, 31, 32, 33, 34, 35, 36, -1, -1, 39, -1,
        -1, -1, -1, -1, 45, 46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, -1, 59, 60, 61, 62, 63,
        64, 65, -1, -1, -1, -1, -1, -1, -1, -1, -1, 75, 76, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, 90, 91, -1, -1, -1, -1, -1, -1, 98, -1, -1, 101, 102, -1, 104, 105, -1, 107,
        -1, -1, 110, 111, 112, 113, 114, 115, 116, 117, 118, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 138, 1, 140, 3, 4, 5, 6, 7, 146, 147, 10, 11, 12,
        151, -1, 15, 16, -1, 18, 19, 20, 21, 22, 23, 24, -1, -1, -1, -1, -1, 30, 31, 32, 33, 34,
        35, 36, -1, -1, 39, -1, -1, -1, -1, -1, 45, 46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57,
        -1, 59, 60, 61, 62, 63, 64, 65, -1, -1, -1, -1, -1, -1, -1, -1, -1, 75, 76, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, 90, 91, -1, -1, -1, -1, -1, -1, 98, -1, -1, 101, 102,
        -1, 104, 105, -1, 107, -1, -1, 110, 111, 112, 113, 114, 115, 116, 117, 118, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 138, -1, 140, -1, -1, -1, -1,
        -1, 146, 147, -1, -1, 1, 151, 3, 4, 5, 6, 7, -1, 9, 10, 11, 12, -1, -1, -1, 16, -1, 18, 19,
        20, 21, 22, 23, 24, -1, -1, -1, -1, -1, 30, 31, 32, 33, 34, 35, 36, -1, -1, 39, -1, -1, -1,
        -1, -1, 45, 46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, -1, 59, 60, 61, 62, 63, 64, 65,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, 75, 76, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, 90, 91, -1, -1, -1, -1, -1, -1, 98, -1, -1, 101, 102, -1, 104, 105, -1, 107, -1, -1,
        110, 111, 112, 113, 114, 115, 116, 117, 118, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, 138, 1, 140, 3, 4, 5, 6, 7, 146, 147, -1, 11, 12, 151, -1,
        -1, 16, -1, 18, 19, 20, 21, 22, 23, 24, -1, -1, -1, -1, -1, 30, 31, 32, 33, 34, 35, 36, -1,
        -1, 39, -1, -1, -1, -1, -1, 45, 46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, -1, 59, 60,
        61, 62, 63, 64, 65, -1, -1, -1, -1, -1, -1, -1, -1, -1, 75, 76, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, 90, 91, -1, -1, -1, -1, -1, -1, 98, -1, -1, 101, 102, 103, 104,
        105, -1, 107, -1, -1, 110, 111, 112, 113, 114, 115, 116, 117, 118, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 138, 1, 140, 3, 4, 5, 6, 7, 146, 147,
        -1, 11, 12, 151, -1, -1, 16, -1, 18, 19, 20, 21, 22, 23, 24, -1, -1, -1, -1, -1, 30, 31,
        32, 33, 34, 35, 36, -1, -1, 39, -1, -1, -1, -1, -1, 45, 46, 47, 48, 49, 50, 51, 52, 53, 54,
        55, 56, 57, -1, 59, 60, 61, 62, 63, 64, 65, -1, -1, -1, -1, -1, -1, -1, -1, -1, 75, 76, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 90, 91, -1, -1, -1, -1, -1, -1, 98, -1, -1,
        101, 102, 103, 104, 105, -1, 107, -1, -1, 110, 111, 112, 113, 114, 115, 116, 117, 118, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 138, 1, 140, 3, 4,
        5, 6, 7, 146, 147, -1, 11, 12, 151, -1, -1, 16, -1, 18, 19, 20, 21, 22, 23, 24, -1, -1, -1,
        -1, -1, 30, 31, 32, 33, 34, 35, 36, -1, -1, 39, -1, -1, -1, -1, -1, 45, 46, 47, 48, 49, 50,
        51, 52, 53, 54, 55, 56, 57, -1, 59, 60, 61, 62, 63, 64, 65, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, 75, 76, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 90, 91, -1, -1, -1, -1, -1,
        -1, 98, -1, -1, 101, 102, -1, 104, 105, -1, 107, -1, -1, 110, 111, 112, 113, 114, 115, 116,
        117, 118, -1, -1, -1, -1, -1, -1, -1, -1, 127, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 138,
        1, 140, 3, 4, 5, 6, 7, 146, 147, -1, 11, 12, 151, -1, -1, 16, -1, 18, 19, 20, 21, 22, 23,
        24, -1, -1, -1, -1, -1, 30, 31, 32, 33, 34, 35, 36, -1, -1, 39, -1, -1, -1, -1, -1, 45, 46,
        47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, -1, 59, 60, 61, 62, 63, 64, 65, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, 75, 76, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 90, 91, -1,
        -1, -1, -1, -1, -1, 98, -1, -1, 101, 102, -1, 104, 105, -1, 107, -1, -1, 110, 111, 112,
        113, 114, 115, 116, 117, 118, -1, -1, -1, -1, -1, -1, -1, -1, 127, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, 138, 1, 140, 3, 4, 5, 6, 7, 146, 147, 10, 11, 12, 151, -1, -1, 16, -1, 18,
        19, 20, 21, 22, 23, 24, -1, -1, -1, -1, -1, 30, 31, 32, 33, 34, 35, 36, -1, -1, 39, -1, -1,
        -1, -1, -1, 45, 46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, -1, 59, 60, 61, 62, 63, 64,
        65, -1, -1, -1, -1, -1, -1, -1, -1, -1, 75, 76, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, 90, 91, -1, -1, -1, -1, -1, -1, 98, -1, -1, 101, 102, -1, 104, 105, -1, 107, -1,
        -1, 110, 111, 112, 113, 114, 115, 116, 117, 118, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, 138, 1, 140, 3, 4, 5, 6, 7, 146, 147, -1, 11, 12, 151,
        -1, -1, 16, -1, 18, 19, 20, 21, 22, 23, 24, -1, -1, -1, -1, -1, 30, 31, 32, 33, 34, 35, 36,
        -1, -1, 39, -1, -1, -1, -1, -1, 45, 46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, -1, 59,
        60, 61, 62, 63, 64, 65, -1, -1, -1, -1, -1, -1, -1, -1, -1, 75, 76, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, 90, 91, -1, -1, -1, -1, -1, -1, 98, -1, -1, 101, 102, -1, 104,
        105, -1, 107, -1, -1, 110, 111, 112, 113, 114, 115, 116, 117, 118, -1, 120, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 0, -1, -1, 138, -1, 140, -1, -1, 8, 9, 10, 146,
        147, 13, 14, 15, 151, 17, -1, -1, -1, -1, -1, -1, -1, 25, -1, 27, 28, 29, -1, -1, -1, -1,
        -1, -1, -1, 37, 38, -1, 40, 41, 42, 43, 44, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 68, -1, -1, -1, -1, -1, -1, -1, -1, 77, 78, 79,
        80, 81, 82, 83, 84, 85, 86, 87, 88, 89, -1, -1, -1, -1, 94, 95, 96, 97, -1, 99, 100, -1,
        -1, 103, -1, -1, 106, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 120, -1, -1, 123,
        -1, 125, -1, 127, 128, 129, 130, 131, 132, 133, -1, 135, -1, 137, 138, -1, 140, 141, 142,
        143, 144, 145, 0, -1, -1, 149, 150, -1, -1, -1, 8, 9, 10, -1, -1, 13, 14, 15, -1, 17, -1,
        -1, -1, -1, -1, -1, -1, 25, -1, 27, 28, 29, -1, -1, -1, -1, -1, -1, -1, 37, 38, -1, 40, 41,
        42, 43, 44, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, 68, -1, -1, -1, -1, -1, -1, -1, -1, 77, 78, 79, 80, 81, 82, 83, 84, 85, 86, 87,
        88, 89, -1, -1, -1, -1, 94, 95, 96, 97, -1, 99, 100, -1, -1, 103, -1, -1, 106, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 120, -1, -1, 123, -1, 125, -1, 127, 128, 129, 130,
        131, 132, 133, -1, 135, -1, 137, 138, -1, 140, 141, 142, 143, 144, 145, 0, -1, -1, 149,
        150, -1, -1, -1, 8, 9, 10, -1, -1, 13, 14, 15, -1, 17, -1, -1, -1, -1, -1, -1, -1, 25, 26,
        27, 28, 29, -1, -1, -1, -1, -1, -1, -1, 37, 38, -1, 40, 41, 42, 43, 44, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 68, -1, -1, -1, -1,
        -1, -1, -1, -1, 77, 78, 79, 80, 81, 82, 83, 84, 85, 86, 87, 88, 89, -1, -1, -1, -1, 94, 95,
        96, 97, -1, -1, 100, -1, -1, 103, -1, -1, 106, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, 120, -1, -1, 123, -1, 125, 126, 127, 128, -1, 130, 131, 132, 133, -1, 135, -1, 137,
        138, -1, 140, 141, 142, 143, 144, 145, 0, -1, -1, 149, 150, -1, -1, -1, 8, 9, 10, -1, -1,
        13, 14, 15, -1, 17, -1, -1, -1, -1, -1, -1, -1, 25, 26, 27, 28, 29, -1, -1, -1, -1, -1, -1,
        -1, 37, 38, -1, 40, 41, 42, 43, 44, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, 68, -1, -1, -1, -1, -1, -1, -1, -1, 77, 78, 79, 80, 81,
        82, 83, 84, 85, 86, 87, 88, 89, -1, -1, -1, -1, 94, 95, 96, 97, -1, -1, 100, -1, -1, 103,
        -1, -1, 106, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 120, -1, -1, 123, -1, 125,
        126, 127, 128, -1, 130, 131, 132, 133, -1, 135, -1, 137, 138, -1, 140, 141, 142, 143, 144,
        145, 0, -1, -1, 149, 150, -1, -1, -1, 8, 9, 10, -1, -1, 13, 14, 15, -1, 17, -1, -1, -1, -1,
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
        -1, 100, -1, -1, 103, -1, -1, 106, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 120,
        -1, -1, 123, -1, 125, -1, 127, 128, -1, 130, 131, 132, 133, -1, 135, -1, 137, 138, -1, 140,
        141, 142, 143, 144, 145, 0, -1, -1, 149, 150, -1, -1, -1, 8, 9, 10, -1, -1, 13, 14, 15, -1,
        17, -1, -1, -1, -1, -1, -1, -1, 25, 26, 27, 28, -1, -1, -1, -1, -1, -1, -1, -1, 37, 38, -1,
        40, 41, 42, 43, 44, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, 68, -1, -1, -1, -1, -1, -1, -1, -1, 77, 78, 79, 80, 81, 82, 83, 84, 85,
        86, 87, 88, 89, -1, -1, -1, -1, 94, 95, 96, 97, -1, -1, 100, -1, -1, 103, -1, -1, 106, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 120, -1, -1, -1, -1, 125, 126, 127, 128,
        -1, 130, 131, 132, 133, -1, 135, 136, 137, 138, -1, 140, 141, 142, 143, 144, 145, 0, -1,
        -1, 149, -1, -1, -1, -1, 8, 9, 10, -1, -1, 13, 14, 15, -1, 17, -1, -1, -1, -1, -1, -1, -1,
        25, 26, 27, 28, -1, -1, -1, -1, -1, -1, -1, -1, 37, 38, -1, 40, 41, 42, 43, 44, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 68, -1, -1,
        -1, -1, -1, -1, -1, -1, 77, 78, 79, 80, 81, 82, 83, 84, 85, 86, 87, 88, 89, -1, -1, -1, -1,
        94, 95, 96, 97, -1, -1, 100, -1, -1, 103, -1, -1, 106, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, 120, -1, -1, -1, -1, 125, 126, 127, 128, -1, 130, 131, 132, 133, -1, 135,
        136, 137, 138, -1, 140, 141, 142, 143, 144, 145, 0, -1, -1, 149, -1, -1, -1, -1, 8, 9, 10,
        -1, -1, 13, 14, 15, -1, 17, -1, -1, -1, -1, -1, -1, -1, 25, -1, 27, 28, -1, -1, -1, -1, -1,
        -1, -1, -1, 37, 38, -1, 40, 41, 42, 43, 44, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 68, -1, -1, -1, -1, -1, -1, -1, -1, 77, 78, 79,
        80, 81, 82, 83, 84, 85, 86, 87, 88, 89, -1, -1, -1, -1, 94, 95, 96, 97, -1, -1, 100, -1,
        -1, 103, -1, -1, 106, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 120, -1, -1, -1,
        -1, 125, -1, 127, 128, -1, 130, 131, 132, 133, -1, 135, 136, 137, 138, -1, 140, 141, 142,
        143, 144, 145, 0, -1, -1, 149, -1, -1, -1, -1, 8, 9, 10, -1, -1, -1, 14, 15, -1, 17, -1,
        -1, -1, -1, -1, -1, -1, 25, 26, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 37, 38, -1, 40, 41,
        42, 43, 44, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, 68, -1, -1, -1, -1, -1, -1, -1, -1, 77, 78, 79, 80, 81, 82, 83, 84, 85, 86, 87,
        88, 89, -1, -1, -1, -1, 94, 95, 96, 97, -1, 99, 100, -1, -1, 103, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 120, -1, -1, -1, -1, 125, 126, 127, 128, 129, 130,
        131, 132, 133, -1, 135, -1, -1, 138, -1, 140, 141, 142, 143, 144, 145, 0, -1, -1, 149, -1,
        -1, -1, -1, 8, 9, 10, -1, -1, -1, 14, 15, -1, 17, -1, -1, -1, -1, -1, -1, -1, 25, 26, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, 37, 38, -1, 40, 41, 42, 43, 44, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 68, -1, -1, -1, -1, -1,
        -1, -1, -1, 77, 78, 79, 80, 81, 82, 83, 84, 85, 86, 87, 88, 89, -1, -1, -1, -1, 94, 95, 96,
        97, -1, 99, 100, -1, -1, 103, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, 120, -1, -1, -1, -1, 125, 126, 127, 128, 129, 130, 131, 132, 133, -1, 135, -1, -1, 138,
        -1, 140, 141, 142, 143, 144, 145, 0, -1, -1, 149, -1, -1, -1, -1, 8, 9, 10, -1, -1, -1, 14,
        15, -1, 17, -1, -1, -1, -1, -1, -1, -1, 25, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 37,
        38, -1, 40, 41, 42, 43, 44, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, 68, -1, -1, -1, -1, -1, -1, -1, -1, 77, 78, 79, 80, 81, 82, 83,
        84, 85, 86, 87, 88, 89, -1, -1, -1, -1, 94, 95, 96, 97, -1, 99, 100, -1, -1, 103, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 120, -1, -1, -1, -1, 125, -1, 127,
        128, 129, 130, 131, 132, 133, -1, 135, -1, -1, 138, -1, 140, 141, 142, 143, 144, 145, 0,
        -1, -1, 149, -1, -1, -1, -1, 8, 9, 10, -1, -1, -1, 14, 15, -1, 17, -1, -1, -1, -1, -1, -1,
        -1, 25, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 37, 38, -1, 40, 41, 42, 43, 44, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 68, -1,
        -1, -1, -1, -1, -1, -1, -1, 77, 78, 79, 80, 81, 82, 83, 84, 85, 86, 87, 88, 89, -1, -1, -1,
        -1, 94, 95, 96, 97, -1, 99, 100, -1, -1, 103, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, 120, -1, -1, -1, -1, 125, -1, 127, 128, 129, 130, 131, 132, 133, -1,
        135, -1, -1, 138, -1, 140, 141, 142, 143, 144, 145, -1, -1, -1, 149, 3, 4, 5, 6, 7, -1, -1,
        -1, 11, 12, -1, -1, -1, 16, -1, 18, 19, 20, 21, 22, 23, 24, -1, -1, -1, -1, -1, 30, 31, 32,
        33, 34, 35, 36, -1, -1, 39, -1, -1, -1, -1, -1, 45, 46, 47, 48, 49, 50, 51, 52, 53, 54, 55,
        56, 57, -1, 59, 60, 61, 62, 63, 64, 65, -1, -1, -1, -1, -1, -1, -1, -1, -1, 75, 76, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 90, 91, -1, -1, -1, -1, -1, -1, 98, -1, -1,
        101, 102, -1, 104, 105, -1, 107, -1, -1, 110, 111, 112, 113, 114, 115, 116, 117, 118, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 138, -1, 3, 4, 5,
        6, 7, -1, 146, 147, 11, 12, -1, 151, -1, 16, -1, 18, 19, 20, 21, 22, 23, 24, -1, -1, -1,
        -1, -1, 30, 31, 32, 33, 34, 35, 36, -1, -1, 39, -1, -1, -1, -1, -1, 45, 46, 47, 48, 49, 50,
        51, 52, 53, 54, 55, 56, 57, -1, 59, 60, 61, 62, 63, 64, 65, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, 75, 76, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 90, 91, -1, -1, -1, -1, -1,
        -1, 98, -1, -1, 101, 102, -1, 104, 105, -1, 107, -1, -1, 110, 111, 112, 113, 114, 115, 116,
        117, 118, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 138,
        -1, 3, 4, 5, 6, 7, -1, 146, 147, 11, 12, -1, 151, -1, 16, -1, 18, 19, 20, 21, 22, 23, 24,
        -1, -1, -1, -1, -1, 30, 31, 32, 33, 34, 35, 36, -1, -1, 39, -1, -1, -1, -1, -1, 45, 46, 47,
        48, 49, 50, 51, 52, 53, 54, 55, 56, 57, -1, 59, 60, 61, 62, 63, 64, 65, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, 75, 76, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 90, 91, -1, -1,
        -1, -1, -1, -1, 98, -1, -1, 101, 102, -1, 104, 105, -1, 107, -1, -1, 110, 111, 112, 113,
        114, 115, 116, 117, 118, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, 3, 4, 5, -1, 7, -1, 146, 147, 11, 12, -1, 151, -1, 16, -1, 18, 19, 20,
        21, 22, 23, 24, -1, -1, -1, -1, -1, 30, 31, 32, 33, 34, 35, 36, -1, -1, 39, -1, -1, -1, -1,
        -1, -1, 46, -1, -1, 49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62, 63, 64, 65, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, 75, 76, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        90, 91, -1, -1, -1, -1, -1, -1, 98, -1, -1, 101, 102, -1, 104, 105, -1, 107, 108, 109, 110,
        111, 112, 113, 114, 115, 116, 117, 118, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, 140, 3, 4, 5, -1, 7, 146, 147, -1, 11, 12, 151, -1, -1, 16,
        -1, 18, 19, 20, 21, 22, 23, 24, -1, -1, -1, -1, -1, 30, 31, 32, 33, 34, 35, 36, -1, -1, 39,
        -1, -1, -1, -1, -1, -1, 46, -1, -1, 49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62,
        63, 64, 65, -1, -1, -1, -1, -1, -1, -1, -1, -1, 75, 76, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, 90, 91, -1, -1, -1, -1, -1, -1, 98, -1, -1, 101, 102, -1, 104, 105, -1,
        107, 108, 109, 110, 111, 112, 113, 114, 115, 116, 117, 118, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 3, 4, 5, -1, 7, -1, 146, 147, 11, 12,
        -1, 151, -1, 16, -1, 18, 19, 20, 21, 22, 23, 24, -1, -1, -1, -1, -1, 30, 31, 32, 33, 34,
        35, 36, -1, -1, 39, -1, -1, -1, -1, -1, -1, 46, -1, -1, 49, 50, 51, 52, 53, 54, 55, 56, 57,
        58, 59, 60, 61, 62, 63, 64, 65, -1, -1, -1, -1, -1, -1, -1, -1, -1, 75, 76, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, 90, 91, -1, -1, -1, -1, -1, -1, 98, -1, -1, 101, 102,
        -1, 104, 105, -1, 107, 108, 109, 110, 111, 112, 113, 114, 115, 116, 117, 118, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 3, 4, 5, 6, 7, -1,
        146, 147, 11, 12, -1, 151, -1, 16, -1, 18, 19, 20, 21, 22, 23, 24, -1, -1, -1, -1, -1, 30,
        31, 32, 33, 34, 35, 36, -1, -1, 39, -1, -1, -1, -1, -1, 45, 46, -1, 48, 49, 50, 51, 52, 53,
        54, 55, 56, 57, -1, 59, 60, 61, 62, 63, 64, 65, -1, -1, -1, -1, -1, -1, -1, -1, -1, 75, 76,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 90, 91, -1, -1, -1, -1, -1, -1, 98, -1,
        -1, 101, 102, -1, 104, 105, -1, 107, -1, -1, 110, 111, 112, 113, 114, 115, 116, 117, 118,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 3, 4,
        5, -1, 7, -1, 146, 147, 11, 12, -1, 151, -1, 16, -1, 18, 19, 20, 21, 22, 23, 24, -1, -1,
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
        -1, -1, 98, -1, -1, 101, 102, -1, 104, 105, -1, -1, -1, -1, 110, 111, 112, 113, 114, 115,
        116, 117, 118, -1, -1, -1, -1, -1, -1, 125, 3, 4, 5, -1, 7, -1, -1, -1, 11, 12, -1, -1, -1,
        16, -1, 18, 19, 20, 21, 22, 23, 24, -1, -1, -1, 151, -1, 30, 31, 32, 33, 34, 35, 36, -1,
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
        52, -1, -1, -1, 56, -1, -1, 59, 60, 61, 62, 63, -1, -1, -1, 130, 131, 132, 133, 134, 135,
        -1, -1, -1, -1, -1, 141, 142, 143, 144, 145, 146, 147, -1, 44, -1, -1, -1, 90, 91, -1, -1,
        -1, -1, -1, -1, 98, -1, -1, 101, -1, -1, 104, 105, -1, -1, -1, -1, 110, 111, 112, 113, 114,
        115, 116, 117, 118, 77, 78, 79, 80, 81, 82, 83, 84, 85, 86, 87, 88, 89, -1, -1, -1, 135,
        94, 95, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 151, -1, -1, -1, -1, -1, -1,
        -1, 44, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 130, 131, 132, 133, -1, 135, -1,
        -1, -1, -1, -1, 141, 142, 143, 144, 145, -1, -1, -1, 149, 77, 78, 79, 80, 81, 82, 83, 84,
        85, 86, 87, 88, 89, -1, -1, -1, -1, 94, 95, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        130, 131, 132, 133, -1, 135, 52, 53, -1, -1, 56, 141, 142, 143, 144, 145, -1, -1, -1, 149,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, 75, 76, 77, 78, 79, 80, 81, 82, 83, -1, -1, 86, 87, -1,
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
        -1, -1, -1, -1, -1, -1, -1, -1, -1, 107, 108, 77, 78, 79, 80, 81, 82, 83, 84, 85, 86, 87,
        88, 89, -1, -1, -1, -1, 94, 95, -1, -1, 130, 131, 132, 133, 134, 135, 136, -1, -1, -1, -1,
        141, 142, 143, 144, 145, 146, 147, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        130, 131, 132, 133, -1, 135, -1, -1, -1, -1, 140, 141, 142, 143, 144, 145, -1, -1, -1, 149,
        77, 78, 79, 80, 81, 82, 83, 84, 85, 86, 87, 88, 89, -1, -1, -1, -1, 94, 95, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
        -1, -1, -1, -1, -1, -1, -1, 130, 131, 132, 133, -1, 135, -1, -1, -1, -1, -1, 141, 142, 143,
        144, 145, -1, -1, -1, 149,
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
        65, 166, 136, 204, 156, 161, 372, 372, 97, 411, 99, 164, 188, 103, 413, 420, 415, 161, 137,
        125, 140, 418, 125, 418, 127, 418, 414, 56, 190, 192, 363, 373, 125, 97, 128, 411, 274, 66,
        119, 121, 122, 350, 119, 119, 350, 67, 350, 339, 345, 342, 346, 77, 138, 158, 178, 178,
        178, 178, 165, 171, 171, 52, 54, 55, 56, 57, 58, 77, 91, 101, 107, 108, 109, 131, 143, 259,
        320, 376, 378, 379, 380, 381, 382, 383, 384, 385, 386, 389, 390, 391, 392, 393, 396, 397,
        398, 399, 400, 129, 160, 161, 378, 129, 160, 285, 106, 183, 286, 281, 107, 181, 207, 218,
        219, 220, 188, 125, 193, 125, 167, 170, 181, 194, 203, 207, 209, 220, 230, 369, 173, 203,
        203, 203, 203, 203, 203, 203, 203, 203, 203, 203, 203, 203, 172, 203, 203, 203, 203, 203,
        203, 203, 203, 203, 203, 203, 52, 53, 56, 201, 210, 407, 408, 409, 182, 212, 218, 52, 53,
        56, 201, 210, 408, 160, 13, 250, 419, 250, 161, 178, 161, 413, 226, 56, 97, 128, 411, 25,
        171, 52, 56, 195, 133, 370, 97, 128, 411, 229, 403, 68, 97, 410, 52, 56, 210, 408, 170,
        203, 209, 170, 209, 200, 124, 207, 107, 207, 216, 405, 52, 56, 212, 52, 56, 406, 415, 415,
        103, 415, 415, 125, 415, 125, 415, 198, 224, 203, 127, 127, 129, 129, 408, 408, 209, 159,
        415, 163, 223, 405, 125, 192, 52, 56, 212, 52, 56, 136, 276, 378, 352, 351, 119, 340, 350,
        66, 119, 119, 340, 66, 119, 203, 101, 107, 255, 256, 257, 258, 381, 125, 401, 421, 415,
        260, 261, 125, 377, 207, 125, 401, 34, 52, 125, 377, 52, 125, 377, 52, 39, 168, 186, 203,
        10, 248, 8, 243, 328, 421, 419, 186, 203, 248, 287, 288, 184, 289, 290, 289, 207, 125, 44,
        415, 192, 125, 44, 129, 44, 97, 128, 411, 52, 56, 58, 90, 91, 98, 101, 104, 105, 107, 112,
        135, 272, 299, 300, 301, 302, 305, 310, 311, 312, 315, 316, 317, 318, 319, 320, 321, 322,
        323, 324, 325, 326, 327, 332, 333, 336, 337, 338, 341, 343, 344, 366, 390, 299, 414, 99,
        99, 210, 214, 414, 416, 416, 125, 99, 99, 210, 211, 214, 421, 248, 161, 13, 161, 248, 27,
        251, 419, 248, 25, 225, 294, 17, 245, 292, 52, 56, 212, 52, 56, 179, 228, 371, 227, 52, 56,
        195, 212, 160, 171, 177, 211, 214, 198, 207, 207, 217, 99, 99, 416, 99, 99, 379, 405, 171,
        39, 103, 418, 190, 416, 378, 275, 353, 54, 55, 57, 357, 369, 139, 350, 139, 139, 139, 257,
        381, 125, 415, 125, 400, 207, 129, 376, 383, 396, 398, 386, 390, 392, 384, 393, 398, 382,
        384, 414, 44, 44, 207, 220, 329, 421, 9, 15, 244, 246, 331, 421, 44, 44, 127, 130, 266,
        267, 421, 287, 248, 266, 248, 107, 207, 165, 192, 165, 203, 52, 56, 212, 52, 56, 323, 323,
        56, 195, 307, 300, 308, 309, 310, 311, 314, 416, 306, 414, 417, 52, 347, 52, 54, 55, 57,
        101, 364, 100, 125, 130, 125, 125, 300, 88, 89, 97, 128, 136, 303, 304, 52, 150, 170, 209,
        170, 209, 183, 137, 99, 170, 209, 170, 209, 183, 14, 246, 247, 252, 253, 421, 253, 295,
        292, 248, 107, 207, 291, 248, 416, 161, 419, 178, 160, 416, 248, 415, 174, 284, 280, 99,
        415, 125, 415, 414, 268, 414, 29, 123, 277, 354, 415, 255, 258, 256, 125, 377, 125, 377,
        401, 125, 377, 125, 377, 377, 186, 203, 203, 203, 100, 330, 421, 161, 161, 203, 203, 259,
        262, 265, 268, 382, 384, 385, 387, 388, 394, 395, 398, 400, 161, 127, 160, 207, 416, 300,
        416, 300, 312, 314, 416, 125, 112, 315, 127, 124, 178, 324, 308, 312, 305, 313, 314, 317,
        321, 323, 323, 195, 416, 415, 308, 311, 315, 308, 311, 315, 203, 170, 209, 161, 178, 248,
        248, 298, 299, 248, 207, 125, 250, 248, 160, 419, 248, 103, 138, 279, 278, 355, 125, 125,
        384, 398, 384, 384, 44, 98, 194, 230, 365, 366, 369, 250, 331, 401, 268, 130, 260, 125,
        263, 264, 98, 230, 125, 401, 125, 263, 125, 263, 415, 125, 125, 347, 417, 415, 125, 125,
        415, 415, 415, 416, 416, 416, 250, 250, 40, 41, 107, 207, 161, 248, 52, 269, 270, 380, 160,
        161, 356, 256, 377, 125, 377, 377, 377, 203, 56, 97, 128, 411, 161, 130, 230, 262, 395,
        398, 56, 97, 387, 392, 384, 394, 398, 384, 313, 313, 312, 314, 161, 296, 178, 178, 207,
        253, 292, 293, 125, 414, 248, 127, 161, 384, 52, 56, 212, 52, 56, 328, 125, 263, 125, 263,
        52, 56, 401, 125, 263, 125, 263, 263, 125, 252, 161, 270, 120, 377, 416, 384, 398, 384,
        384, 253, 294, 297, 263, 125, 263, 263, 263, 384, 263,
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
        366, 366, 367, 367, 368, 368, 369, 369, 371, 370, 370, 372, 372, 373, 374, 375, 374, 376,
        376, 376, 376, 376, 377, 377, 378, 378, 378, 378, 378, 378, 378, 378, 378, 378, 378, 378,
        378, 378, 378, 379, 380, 380, 380, 380, 381, 381, 382, 383, 383, 384, 384, 385, 386, 386,
        387, 387, 388, 388, 389, 389, 390, 390, 391, 392, 392, 393, 394, 395, 395, 396, 396, 397,
        397, 398, 398, 399, 399, 400, 400, 401, 401, 402, 403, 402, 404, 404, 405, 405, 406, 406,
        406, 406, 406, 406, 407, 407, 407, 408, 408, 409, 409, 409, 410, 410, 411, 411, 412, 412,
        413, 413, 414, 414, 415, 416, 417, 418, 418, 418, 419, 419, 420, 420, 421,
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
        1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 4, 0, 1, 1, 3, 1, 0, 3, 4, 2, 2, 1, 1, 2, 0,
        6, 8, 4, 6, 4, 6, 2, 4, 6, 2, 4, 2, 4, 1, 0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 3, 1, 3, 1, 2, 1,
        2, 1, 1, 3, 1, 3, 1, 1, 1, 2, 1, 3, 3, 1, 3, 1, 3, 1, 1, 2, 1, 1, 1, 2, 1, 2, 1, 1, 0, 4,
        1, 2, 1, 3, 3, 2, 1, 4, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 1, 0, 1, 2, 2,
        2, 0, 1, 1, 1, 1, 1, 2, 0,
    ];

    /* YYRLINE[YYN] -- Source line where rule number YYN was defined.  */
    #[allow(non_upper_case_globals)]
    const yyrline_: &'static [i32] = &[
        0, 346, 346, 346, 364, 373, 377, 381, 387, 393, 397, 406, 418, 442, 466, 475, 479, 483,
        489, 495, 500, 499, 510, 509, 520, 531, 542, 546, 555, 566, 577, 588, 599, 619, 634, 638,
        651, 668, 712, 722, 728, 738, 748, 763, 780, 797, 814, 831, 835, 847, 858, 880, 901, 927,
        964, 987, 1028, 1034, 1057, 1067, 1071, 1082, 1093, 1104, 1116, 1115, 1149, 1148, 1181,
        1187, 1205, 1217, 1216, 1237, 1245, 1245, 1263, 1267, 1273, 1277, 1293, 1292, 1312, 1318,
        1331, 1353, 1366, 1388, 1401, 1423, 1435, 1447, 1459, 1471, 1485, 1495, 1507, 1517, 1529,
        1533, 1539, 1546, 1558, 1565, 1577, 1590, 1601, 1614, 1627, 1631, 1643, 1647, 1655, 1659,
        1667, 1673, 1679, 1690, 1705, 1715, 1730, 1742, 1753, 1763, 1769, 1775, 1786, 1796, 1806,
        1816, 1828, 1839, 1849, 1853, 1859, 1865, 1871, 1883, 1887, 1891, 1895, 1900, 1906, 1912,
        1918, 1923, 1922, 1935, 1936, 1937, 1938, 1939, 1940, 1941, 1942, 1943, 1944, 1945, 1946,
        1947, 1948, 1949, 1950, 1951, 1952, 1953, 1954, 1955, 1956, 1957, 1958, 1959, 1960, 1961,
        1962, 1963, 1964, 1967, 1968, 1969, 1970, 1971, 1972, 1973, 1974, 1975, 1976, 1977, 1978,
        1979, 1980, 1981, 1982, 1983, 1984, 1985, 1986, 1987, 1988, 1989, 1990, 1991, 1992, 1993,
        1994, 1995, 1996, 1997, 1998, 1999, 2000, 2001, 2002, 2003, 2004, 2005, 2006, 2007, 2010,
        2020, 2030, 2045, 2062, 2079, 2096, 2113, 2129, 2139, 2155, 2171, 2185, 2199, 2212, 2225,
        2231, 2237, 2243, 2249, 2255, 2261, 2274, 2283, 2292, 2298, 2304, 2310, 2316, 2320, 2326,
        2332, 2338, 2344, 2354, 2365, 2374, 2380, 2386, 2397, 2409, 2408, 2426, 2441, 2462, 2483,
        2520, 2543, 2582, 2588, 2592, 2596, 2600, 2606, 2616, 2633, 2641, 2645, 2649, 2661, 2677,
        2683, 2708, 2718, 2729, 2750, 2766, 2776, 2789, 2793, 2797, 2801, 2808, 2824, 2830, 2835,
        2842, 2853, 2865, 2871, 2871, 2903, 2912, 2928, 2932, 2938, 2942, 2955, 2963, 2969, 2976,
        2984, 2990, 2996, 3002, 3010, 3025, 3029, 3033, 3037, 3041, 3045, 3049, 3053, 3057, 3061,
        3065, 3079, 3078, 3091, 3096, 3096, 3116, 3126, 3136, 3142, 3152, 3162, 3174, 3186, 3199,
        3211, 3224, 3223, 3241, 3252, 3263, 3285, 3289, 3306, 3310, 3329, 3348, 3364, 3381, 3380,
        3404, 3403, 3426, 3444, 3462, 3461, 3492, 3491, 3519, 3518, 3544, 3563, 3584, 3596, 3608,
        3620, 3634, 3642, 3648, 3655, 3661, 3667, 3673, 3679, 3685, 3698, 3711, 3718, 3724, 3730,
        3736, 3742, 3748, 3754, 3761, 3767, 3776, 3780, 3784, 3790, 3794, 3800, 3805, 3832, 3836,
        3844, 3848, 3854, 3860, 3872, 3876, 3884, 3888, 3894, 3906, 3910, 3923, 3929, 3937, 3941,
        3947, 3947, 3957, 3969, 3976, 3983, 3990, 3995, 4000, 4006, 4020, 4036, 4048, 4062, 4074,
        4078, 4092, 4110, 4122, 4136, 4143, 4155, 4162, 4174, 4180, 4186, 4193, 4207, 4227, 4231,
        4237, 4241, 4249, 4257, 4263, 4273, 4279, 4284, 4272, 4321, 4337, 4351, 4350, 4367, 4366,
        4386, 4385, 4405, 4418, 4432, 4447, 4470, 4494, 4509, 4524, 4539, 4552, 4567, 4582, 4596,
        4608, 4620, 4634, 4633, 4653, 4652, 4673, 4673, 4694, 4694, 4719, 4723, 4736, 4742, 4751,
        4766, 4770, 4778, 4789, 4777, 4817, 4821, 4828, 4832, 4837, 4844, 4848, 4859, 4871, 4877,
        4883, 4891, 4897, 4907, 4913, 4923, 4929, 4936, 4943, 4947, 4951, 4965, 4978, 4991, 5010,
        5024, 5037, 5050, 5069, 5081, 5091, 5103, 5102, 5120, 5131, 5130, 5148, 5157, 5161, 5173,
        5186, 5203, 5214, 5223, 5237, 5241, 5252, 5266, 5272, 5280, 5284, 5292, 5298, 5305, 5309,
        5313, 5319, 5323, 5331, 5340, 5350, 5356, 5364, 5377, 5392, 5403, 5407, 5423, 5427, 5443,
        5459, 5472, 5485, 5489, 5493, 5497, 5510, 5525, 5529, 5533, 5537, 5541, 5545, 5549, 5553,
        5557, 5563, 5569, 5579, 5597, 5610, 5630, 5636, 5646, 5652, 5680, 5686, 5690, 5694, 5700,
        5706, 5712, 5718, 5724, 5728, 5734, 5746, 5756, 5760, 5768, 5782, 5796, 5811, 5824, 5828,
        5838, 5842, 5850, 5863, 5866, 5876, 5888, 5901, 5904, 5915, 5918, 5929, 5932, 5941, 5944,
        5953, 5956, 5964, 5971, 5970, 5981, 5986, 5989, 5993, 5997, 5980, 6020, 6024, 6029, 6033,
        6045, 6046, 6049, 6058, 6059, 6060, 6061, 6064, 6073, 6077, 6088, 6094, 6100, 6106, 6114,
        6120, 6126, 6134, 6140, 6146, 6152, 6158, 6166, 6172, 6178, 6184, 6190, 6196, 6202, 6210,
        6216, 6224, 6230, 6238, 6244, 6253, 6252, 6267, 6275, 6279, 6286, 6305, 6309, 6309, 6329,
        6341, 6348, 6355, 6363, 6375, 6380, 6385, 6399, 6415, 6427, 6441, 6453, 6467, 6474, 6486,
        6500, 6507, 6519, 6526, 6538, 6543, 6548, 6554, 6558, 6562, 6566, 6572, 6576, 6586, 6595,
        6602, 6614, 6618, 6627, 6644, 6652, 6662, 6669, 6678, 6682, 6691, 6695, 6703, 6707, 6713,
        6730, 6742, 6755, 6769, 6783, 6787, 6795, 6799, 6807, 6811, 6817, 6830, 6843, 6847, 6853,
        6864, 6877, 6881, 6887, 6898, 6898, 6931, 6935, 6941, 6945, 6953, 6963, 6972, 6979, 6991,
        6997, 7005, 7009, 7013, 7019, 7023, 7029, 7033, 7037, 7043, 7047, 7053, 7057, 7063, 7067,
        7074, 7077, 7084, 7087, 7093, 7099, 7105, 7112, 7115, 7119, 7125, 7129, 7135, 7139, 7146,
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

    const YYLAST_: i32 = 15107;
    const YYEMPTY_: i32 = -2;
    const YYFINAL_: i32 = 3;
    const YYNTOKENS_: i32 = 153;
}

/* Unqualified %code blocks.  */
/* "src/parser/parse.y":71  */

// pre-code

/* "src/parser/parse.rs":15795  */

/* "src/parser/parse.y":7151  */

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
