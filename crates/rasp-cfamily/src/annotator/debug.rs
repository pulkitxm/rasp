/*! The annotation dump used to compare with a debug build, ported from
`clang/lib/Format/TokenAnnotator.cpp` of LLVM 23.1.8.
Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
Translated to Rust and changed for rasp. */

use std::fmt::Write;

use crate::kinds::Kind;
use crate::line::Line;
use crate::token::FormatToken;

fn push_snake_case(name: &mut String, words: &str) {
    for (index, letter) in words.chars().enumerate() {
        if letter.is_ascii_uppercase() && index > 0 {
            name.push('_');
        }
        name.push(letter.to_ascii_lowercase());
    }
}

fn starts_with_upper(text: &str) -> bool {
    text.starts_with(|letter: char| letter.is_ascii_uppercase())
}

fn token_name(tok: &FormatToken<'_>) -> String {
    let fixed = match tok.kind.get() {
        Kind::KwTypeTrait if tok.text.get() == "__is_same_as" => "__is_same",
        Kind::KwTypeTrait if tok.text.get() == "__is_literal_type" => "__is_literal",
        Kind::KwTypeTrait | Kind::KwTransformTypeTrait | Kind::KwArmAttribute => tok.text.get(),
        Kind::KwUExtInt => "_ExtInt",
        Kind::KwUBitInt => "_BitInt",
        Kind::KwUuFunc => "__func__",
        Kind::KwUuBuiltinFile => "__builtin_FILE",
        Kind::KwUuBuiltinFileName => "__builtin_FILE_NAME",
        Kind::KwUuBuiltinFunction => "__builtin_FUNCTION",
        Kind::KwUuBuiltinFuncsig => "__builtin_FUNCSIG",
        Kind::KwUuBuiltinLine => "__builtin_LINE",
        Kind::KwUuBuiltinColumn => "__builtin_COLUMN",
        Kind::KwUuExtension => "__extension__",
        Kind::KwUuLabel => "__label__",
        Kind::KwUuFunction => "__FUNCTION__",
        Kind::KwUuPrettyFunction => "__PRETTY_FUNCTION__",
        Kind::KwUuFuncdname => "__FUNCDNAME__",
        Kind::KwUuFuncsig => "__FUNCSIG__",
        Kind::KwLFunction => "L__FUNCTION__",
        Kind::KwLFuncsig => "L__FUNCSIG__",
        Kind::KwUuPrivateExtern => "__private_extern__",
        Kind::KwUuModulePrivate => "__module_private__",
        _ => "",
    };
    if !fixed.is_empty() {
        return fixed.to_owned();
    }
    let variant = format!("{:?}", tok.kind.get());
    let mut name = String::new();
    let Some(keyword) = variant
        .strip_prefix("Kw")
        .filter(|keyword| starts_with_upper(keyword))
    else {
        push_snake_case(&mut name, &variant);
        return name;
    };
    if let Some(word) = keyword
        .strip_prefix("Uu")
        .filter(|word| starts_with_upper(word))
    {
        name.push_str("__");
        push_snake_case(&mut name, word);
    } else if let Some(word) = keyword
        .strip_prefix('U')
        .filter(|word| starts_with_upper(word))
    {
        push_snake_case(&mut name, word);
        if let Some(first) = name.get(..1).map(str::to_ascii_uppercase) {
            name.replace_range(..1, &first);
        }
        name.insert(0, '_');
    } else {
        push_snake_case(&mut name, keyword);
    }
    name
}

pub fn debug_dump(line: Line<'_>) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "AnnotatedTokens(L={}, P={}, T={}, C={}):",
        line.level.get(),
        line.pp_level.get(),
        line.line_type.get() as u32,
        u32::from(line.is_continuation.get()),
    );
    let mut cursor = Some(line.first);
    while let Some(tok) = cursor {
        let _ = write!(
            out,
            " I={} M={} C={} T={:?} S={} F={} B={} BK={} P={} Name={} N={} L={} PPK={} FakeLParens=",
            tok.indent_level.get(),
            u32::from(tok.must_break_before.get()),
            u32::from(tok.can_break_before.get()),
            tok.get_type(),
            tok.spaces_required_before.get(),
            u32::from(tok.finalized.get()),
            tok.block_parameter_count.get(),
            tok.block_kind.get() as u32,
            tok.split_penalty.get(),
            token_name(tok),
            tok.nesting_level.get(),
            tok.total_length.get(),
            tok.packing_kind.get() as u32,
        );
        for precedence in tok.fake_l_parens.borrow().iter() {
            let _ = write!(out, "{}/", *precedence as u32);
        }
        let _ = writeln!(
            out,
            " FakeRParens={} II={} Text='{}'",
            tok.fake_r_parens.get(),
            if tok.has_ident.get() { "0x1" } else { "0x0" },
            tok.text.get(),
        );
        cursor = tok.nxt();
    }
    out.push_str("----\n");
    out
}
