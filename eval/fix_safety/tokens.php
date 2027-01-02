<?php

declare(strict_types=1);

$skipped = [T_WHITESPACE, T_COMMENT, T_DOC_COMMENT, T_OPEN_TAG, T_CLOSE_TAG];
while (($path = fgets(STDIN)) !== false) {
    try {
        $tokens = token_get_all(file_get_contents(rtrim($path, "\n")), TOKEN_PARSE);
        $kept = [];
        foreach ($tokens as $token) {
            if (!is_array($token)) {
                $kept[] = $token;
            } elseif (!in_array($token[0], $skipped, true)) {
                $kept[] = [$token[0], $token[1]];
            }
        }
        echo hash('sha256', serialize($kept)), "\n";
    } catch (Throwable $error) {
        echo "invalid\n";
    }
}
