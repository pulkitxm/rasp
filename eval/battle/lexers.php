<?php

ini_set('memory_limit', '1G');
error_reporting(0);

const DROPPED = [',', '(', ')', ';', '{', '}'];

const MODIFIERS = [T_PUBLIC, T_PRIVATE, T_PROTECTED, T_STATIC, T_FINAL, T_ABSTRACT, T_READONLY, T_VAR];

function without_indent(array $tokens): array
{
    $opened = null;
    foreach ($tokens as $at => $token) {
        $kind = is_array($token) ? $token[0] : 0;
        if ($kind === T_START_HEREDOC) {
            $opened = $at;
        } elseif ($kind === T_END_HEREDOC && $opened !== null) {
            $indent = strspn($token[1], " \t");
            $line_starts = true;
            for ($inside = $opened + 1; $indent > 0 && $inside < $at; $inside++) {
                if (is_array($tokens[$inside]) && $tokens[$inside][0] === T_ENCAPSED_AND_WHITESPACE) {
                    $text = ($line_starts ? "\n" : '') . $tokens[$inside][1];
                    $text = preg_replace('/\n[ \t]{1,' . $indent . '}/', "\n", $text);
                    $tokens[$inside][1] = $line_starts ? substr($text, 1) : $text;
                }
                $line_starts = false;
            }
            $tokens[$at][1] = ltrim($token[1]);
            $opened = null;
        }
    }
    return $tokens;
}

function one_by_one(array $import): array
{
    $open = array_search('{', $import, true);
    if ($open === false) {
        return [implode(' ', $import)];
    }
    $start = implode(' ', array_slice($import, 0, $open));
    $start = preg_replace('/ ?\\\\ ?$/', '\\', $start);
    $names = [''];
    foreach (array_slice($import, $open + 1) as $word) {
        if ($word === ',') {
            $names[] = '';
        } elseif ($word !== '}') {
            $names[count($names) - 1] .= ($names[count($names) - 1] === '' ? '' : ' ') . $word;
        }
    }
    $names = array_filter($names, static fn(string $name): bool => $name !== '');
    return array_map(static function (string $name) use ($start): string {
        $kind = preg_match('/^(function|const) (.*)$/', $name, $found) ? $found[1] . ' ' : '';
        return $kind . $start . ($found[2] ?? $name);
    }, $names);
}

function with_sorted_types(array $kept): array
{
    $name = static fn(string $text): bool => preg_match('/^[\\\\\w]+$/', $text) === 1;
    for ($at = 1; $at < count($kept) - 1; $at++) {
        if ($kept[$at] !== '|' || !$name($kept[$at - 1]) || !$name($kept[$at + 1])) {
            continue;
        }
        $names = [$kept[$at - 1]];
        $end = $at;
        while ($end < count($kept) - 1 && $kept[$end] === '|' && $name($kept[$end + 1])) {
            $names[] = $kept[$end + 1];
            $end += 2;
        }
        $length = count($names) * 2 - 1;
        sort($names);
        $bare = array_values(array_diff($names, ['null']));
        $short = count($names) === 2 && count($bare) === 1;
        array_splice($kept, $at - 1, $length, $short ? ['?', $bare[0]] : [implode('|', $names)]);
    }
    return $kept;
}

function words(array $tokens): array
{
    $tokens = without_indent($tokens);
    $kept = $comments = $imports = $modifiers = [];
    $depth = 0;
    $outside = 0;
    $import = null;
    foreach ($tokens as $at => $token) {
        $text = is_array($token) ? $token[1] : $token;
        $kind = is_array($token) ? $token[0] : 0;
        if (in_array(strtolower($text), ['null', 'true', 'false', 'const'], true) || ($kind > 0 && $kind !== T_STRING && ctype_alpha($text))) {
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
        if ($kind === T_NAMESPACE) {
            $outside = -1;
        } elseif ($outside === -1 && ($text === '{' || $text === ';')) {
            $outside = $text === '{' ? $depth + 1 : 0;
        }
        $depth += match (true) {
            $text === '{', $kind === T_CURLY_OPEN, $kind === T_DOLLAR_OPEN_CURLY_BRACES => 1,
            $text === '}' => -1,
            default => 0,
        };
        if ($kind === T_USE && $depth === max($outside, 0)) {
            $import = [];
            continue;
        }
        if ($import !== null) {
            if ($text === ';' || $text === '(') {
                $text === ';' ? array_push($imports, ...one_by_one($import)) : array_push($kept, ...$import);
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
    $last = count($kept) - 1;
    if ($last >= 0 && str_starts_with($kept[$last], 'html ')) {
        $kept[$last] = rtrim($kept[$last]);
        if ($kept[$last] === 'html') {
            array_pop($kept);
        }
    }
    sort($imports);
    $kept = with_sorted_types($kept);
    return ['tree' => implode("\u{1}", [...$kept, ...$imports]), 'comments' => $comments];
}

while (($path = fgets(STDIN)) !== false) {
    try {
        $source = str_replace(["\r\n", "\r"], "\n", file_get_contents(rtrim($path, "\n")));
        $source = preg_replace('/<\?(?=\s)/', '<?php', $source);
        $answer = words(token_get_all($source, TOKEN_PARSE));
    } catch (Throwable $error) {
        $answer = ['error' => $error->getMessage()];
    }
    echo json_encode($answer, JSON_INVALID_UTF8_SUBSTITUTE), "\n";
}
