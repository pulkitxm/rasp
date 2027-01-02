<?php

declare(strict_types=1);

ini_set('memory_limit', '1G');
error_reporting(0);

const DROPPED = [',', '(', ')', ';', '{', '}'];

const MODIFIERS = [T_PUBLIC, T_PRIVATE, T_PROTECTED, T_STATIC, T_FINAL, T_ABSTRACT, T_READONLY, T_VAR];

function words(array $tokens): array
{
    $kept = [];
    $comments = [];
    $imports = [];
    $modifiers = [];
    $depth = 0;
    $import = null;
    foreach ($tokens as $at => $token) {
        $text = is_array($token) ? $token[1] : $token;
        $kind = is_array($token) ? $token[0] : 0;
        if (in_array(strtolower($text), ['null', 'true', 'false', 'const'], true)) {
            $text = strtolower($text);
        }
        if ($kind === T_WHITESPACE || $kind === T_CLOSE_TAG) {
            continue;
        }
        if ($kind === T_COMMENT || $kind === T_DOC_COMMENT) {
            $comments[] = $text;
            continue;
        }
        if (in_array($kind, MODIFIERS, true)) {
            $modifiers[] = $text;
            continue;
        }
        if ($modifiers) {
            sort($modifiers);
            array_push($kept, ...$modifiers);
            $modifiers = [];
        }
        $depth += match (true) {
            $text === '{', $kind === T_CURLY_OPEN, $kind === T_DOLLAR_OPEN_CURLY_BRACES => 1,
            $text === '}' => -1,
            default => 0,
        };
        if ($kind === T_USE && $depth === 0) {
            $import = [];
            continue;
        }
        if ($import !== null) {
            if ($text === ';' || $text === '(') {
                $text === ';' ? ($imports[] = implode(' ', $import)) : array_push($kept, ...$import);
                $import = null;
            } else {
                $import[] = $text;
            }
            continue;
        }
        if ($kind === T_INLINE_HTML) {
            $kept[] = 'html ' . $text;
        } elseif ($kind === T_CONSTANT_ENCAPSED_STRING) {
            $kept[] = 'text ' . str_replace('\\', '', substr($text, 1, -1));
        } elseif ($kind !== T_USE && !in_array($text, DROPPED, true)) {
            $kept[] = trim($text);
        }
    }
    sort($imports);
    return ['tree' => implode("\u{1}", [...$kept, ...$imports]), 'comments' => $comments];
}

while (($path = fgets(STDIN)) !== false) {
    try {
        $source = str_replace(["\r\n", "\r"], "\n", file_get_contents(rtrim($path, "\n")));
        $answer = words(token_get_all($source, TOKEN_PARSE));
    } catch (Throwable $error) {
        $answer = ['error' => $error->getMessage()];
    }
    echo json_encode($answer, JSON_INVALID_UTF8_SUBSTITUTE), "\n";
}
