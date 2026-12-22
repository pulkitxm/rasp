use super::Severity::{self, Error, Info, Style, Warning};

pub(super) const fn describe(code: u16) -> (Severity, &'static str) {
    match code {
        1000..=1045 => words(code),
        1046..=1076 => clauses(code),
        1077..=1112 => symbols(code),
        _ => rest(code),
    }
}

const fn words(code: u16) -> (Severity, &'static str) {
    match code {
        1001 => (
            Info,
            "This backslash has no effect here. Quote it to keep it.",
        ),
        1003 => (
            Info,
            "A backslash does not escape a single quote. Write `'\\''` instead.",
        ),
        1007 => (
            Warning,
            "The space after `=` assigns an empty value and runs the rest as a command.",
        ),
        1009 => (Info, "The syntax error is inside this part."),
        1010 => (
            Warning,
            "This word is a plain argument here. Put `;` or a newline before it, or quote it.",
        ),
        1011 => (Warning, "This apostrophe ends the single-quoted text."),
        1012 => (
            Warning,
            "This is a plain letter, the backslash is dropped. Use `$'...'` or `printf`.",
        ),
        1014 => (
            Warning,
            "Run the command directly as the condition, without brackets.",
        ),
        1017 => (
            Error,
            "This line ends with a carriage return. Use Unix line ends.",
        ),
        1018 => (
            Error,
            "This is a Unicode space. Replace it with a plain space.",
        ),
        1019 => (Error, "This test operator needs an operand."),
        1020 => (
            Error,
            "The last word and the closing bracket touch. Separate them with a space.",
        ),
        1021 => (Error, "Put a space before `\\)`."),
        1026 => (
            Error,
            "Group conditions with parentheses, not with brackets.",
        ),
        1027 => (Error, "This operator needs a word after it."),
        1028 => (Error, "Escape parentheses inside `[ ]`, or use `[[ ]]`."),
        1029 => (Error, "Do not escape parentheses inside `[[ ]]`."),
        1033 => (Error, "This test opens with `[[` but closes with `]`."),
        1034 => (Error, "This test opens with `[` but closes with `]]`."),
        1035 => (Error, "A space is missing here."),
        1036 => (Error, "`(` is not valid here. Escape or quote it."),
        1037 => (
            Error,
            "Write positional parameters above 9 with braces, like `${10}`.",
        ),
        1038 => (
            Error,
            "Put a space between the redirection and the process substitution.",
        ),
        1039 => (Error, "Remove the indentation before the end token."),
        1040 => (
            Error,
            "With `<<-` only tabs may stand before the end token.",
        ),
        1041 => (Error, "The end token is present, but not alone on a line."),
        1042 => (
            Error,
            "A line is close to the end token, but not equal to it.",
        ),
        1043 => (
            Error,
            "The end token is present with other upper and lower case.",
        ),
        1044 => (Error, "The end token of this here-document is missing."),
        1045 => (Error, "`&` already ends the command. Remove the `;`."),
        _ => unexpected(),
    }
}

const fn clauses(code: u16) -> (Severity, &'static str) {
    match code {
        1046 => (Error, "This `if` has no `fi`."),
        1047 => (Error, "`fi` is missing here."),
        1048 => (
            Error,
            "This branch has no command. Use `:` for an empty one.",
        ),
        1049 => (Error, "This `if` has no `then`."),
        1050 => (Error, "`then` is missing here."),
        1051 | 1052 => (Error, "Remove the semicolon after `then`."),
        1053 => (Error, "Remove the semicolon after `else`."),
        1054 => (Error, "Put a space or a newline after `{`."),
        1055 => (
            Error,
            "This block has no command. Use `:` for an empty one.",
        ),
        1056 => (
            Error,
            "`}` is missing here, or no `;` or newline stands before it.",
        ),
        1057 => (Error, "This loop has no `do`."),
        1058 => (Error, "`do` is missing here."),
        1059 => (Error, "Remove the semicolon after `do`."),
        1060 => (Error, "This loop has no command. Use `:` for an empty one."),
        1061 => (Error, "This `do` has no `done`."),
        1062 => (Error, "`done` is missing here."),
        1063 => (Error, "Put a newline or `;` before `do`."),
        1064 => (Error, "The function body must start with `{` or `(`."),
        1065 => (
            Error,
            "Shell functions take no declared parameters. Read `$1`, `$2` and so on.",
        ),
        1066 => (Error, "A name takes no `$` when it is given a value."),
        1069 => (Error, "Put a space before `[`."),
        1070 => (Error, "The script cannot be read from here on."),
        1072 => (
            Error,
            "This is not what the syntax allows here. The rest of the file is not checked.",
        ),
        1073 => (Error, "This part has a syntax error."),
        1074 => (Error, "The previous case item may miss its `;;`."),
        1075 => (
            Error,
            "Write `elif` instead of `else if`, or close this `if` with its own `fi`.",
        ),
        1076 => (
            Error,
            "Tests do no arithmetic. Use `$((...))` or `(( ... ))`.",
        ),
        _ => unexpected(),
    }
}

const fn symbols(code: u16) -> (Severity, &'static str) {
    match code {
        1077 => (
            Error,
            "This is an accent. Use a backquote or `$( )` to run a command.",
        ),
        1078 => (
            Warning,
            "Is this quoted text closed? The next quote is several lines away.",
        ),
        1079 => (
            Info,
            "This quote closes the text above, but the character after it looks wrong for that.",
        ),
        1080 => (Error, "A line break in `[ ]` needs a backslash before it."),
        1081 => (Error, "Shell keywords are lower case."),
        1082 => (Error, "The file starts with a byte order mark. Remove it."),
        1083 => (
            Warning,
            "This brace is a plain character here. Quote it, or check the syntax around it.",
        ),
        1084 => (
            Error,
            "Write `#!`, not `!#`, at the start of the first line.",
        ),
        1085 => (Error, "The pattern of this case item needs `)`."),
        1086 => (Error, "Write the loop variable without `$`."),
        1087 => (
            Error,
            "Read array elements with braces, like `${array[index]}`.",
        ),
        1088 => (Error, "The script cannot be read from this parenthesis on."),
        1089 => (
            Error,
            "The script cannot be read from this keyword or bracket on. Is something before it closed twice?",
        ),
        1090 => (
            Warning,
            "The name of this file is only known at run time. Name it with a `source` directive.",
        ),
        1091 => (
            Info,
            "This file is not read here, so what it sets is not known.",
        ),
        1095 => (Error, "Put a space between the function name and `{`."),
        1097 => (Error, "`==` compares only in tests. Use one `=` to assign."),
        1099 => (Error, "Put a space before `#`."),
        1100 => (Error, "This is a Unicode dash. Replace it with `-`."),
        1098 => (
            Warning,
            "Quote this `(`, or `eval` reads the text as several words.",
        ),
        1101 => (
            Error,
            "Spaces after this backslash stop it from joining the lines.",
        ),
        1102 => (
            Error,
            "`$((` starts arithmetic. Put a space after `$(` for a subshell.",
        ),
        1103 => (Error, "This shell name is not known."),
        1104 => (
            Error,
            "Write `#!`, not `!`, at the start of the first line.",
        ),
        1105 => (
            Error,
            "`((` starts arithmetic. Put a space after `(` for a subshell.",
        ),
        1106 => (
            Error,
            "Arithmetic compares with `<`, `>`, `==`, not with test operators.",
        ),
        1107 => (Warning, "This directive key is not known."),
        1108 => (Error, "Put spaces around the comparison operator."),
        1109 => (Error, "This is an HTML entity. Write the character itself."),
        1110 => (
            Warning,
            "This is a Unicode quote. Replace it, or quote it to keep it.",
        ),
        1111 | 1112 => (
            Warning,
            "This is a Unicode quote. Close the text and quote it to keep it.",
        ),
        _ => unexpected(),
    }
}

const fn rest(code: u16) -> (Severity, &'static str) {
    match code {
        2107 => (Error, "`&&` ends the command `[`. Use `[ a ] && [ b ]`."),
        2212 => (Style, "This test is empty and always fails. Use `false`."),
        2109 => (Error, "`||` ends the command `[`. Use `[ a ] || [ b ]`."),
        1113 => (Error, "Write `#!`, not `#`, to name the shell."),
        1114 => (Error, "Remove the spaces before `#!`."),
        1115 => (Error, "Remove the space between `#` and `!`."),
        1116 => (
            Error,
            "Is this arithmetic? Then a `$` is missing before `((`.",
        ),
        1118 => (Error, "Remove the spaces after the end token."),
        1119 => (Error, "Put a newline between the end token and `)`."),
        1120 => (Error, "No comment may follow the end token."),
        1121 => (
            Error,
            "Put the rest of this command on the line that starts the here-document.",
        ),
        1122 => (Error, "Nothing may follow the end token."),
        1123 => (
            Error,
            "Directives stand before whole commands, not in the middle of one.",
        ),
        1124 => (
            Error,
            "Directives stand before the whole `case`, not before one of its items.",
        ),
        1125 => (
            Error,
            "Separate directive settings with spaces, and start notes with `#`.",
        ),
        1126 => (
            Error,
            "Directives stand on their own line before a command, not after one.",
        ),
        1127 => (Error, "Shell comments start with `#`."),
        1128 => (Error, "`#!` has an effect only on the first line."),
        1129 => (Error, "Put a space before `!`."),
        1130 => (Error, "Put a space before `:`."),
        1131 => (Error, "Write `elif` for another condition."),
        1132 => (
            Warning,
            "This `&` ends the command. Escape it, or put a space after it.",
        ),
        1133 => (
            Error,
            "A line cannot start with this. Put it at the end of the line before.",
        ),
        1134 => (
            Error,
            "This line is no setting, so the whole file is ignored. Write `key=value`.",
        ),
        1135 => (Style, "Write `\\$` for a `$` inside the quotes."),
        1138 => (Error, "Join the two parentheses of the arithmetic loop."),
        1137 => (Error, "An arithmetic `for` needs `((` and `))`."),
        1139 => (Error, "Join tests with `&&` and `||` outside the brackets."),
        1140 => (
            Error,
            "Unexpected text after the test. Is `&&` or `;` missing?",
        ),
        1141 => (
            Error,
            "Unexpected text after this compound command. Is `;` or a redirection missing?",
        ),
        1142 => (Error, "Redirect into the loop with `< <(...)`."),
        1143 => (
            Error,
            "This backslash is part of a comment and joins no lines.",
        ),
        1144 => (
            Error,
            "Outside files can be turned on only in the configuration.",
        ),
        1145 | 1146 => (Error, "This setting must be `true` or `false`."),
        2296 => (Error, "No parameter name can start like this."),
        _ => unexpected(),
    }
}

const fn unexpected() -> (Severity, &'static str) {
    (Error, "This is a syntax error.")
}
