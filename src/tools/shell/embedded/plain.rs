const CHECKED: &str = "\
. : [ [[ { ! alias ar awk bg break case cat cd chgrp chmod chown command comm continue coproc cp \
csh cut dash date dd declare df dirname do docker doas done du echo egrep elif else env esac eval exec \
exit export expr false fc fg fgrep fi find for function gawk getopts git grep gzip hash head history \
id if in install jobs join kill ksh let ln local locale ls mail make mapfile mawk mkdir mkfifo mktemp \
mount mv nohup openssl od pushd popd paste perl pgrep pidof ping pkill printf ps pwd python read readarray \
readlink readonly realpath return rm rmdir rsync run sed select seq set sh sha256sum shift shopt sleep \
sort source ssh stat su sudo suspend tail tar tee tempfile test then time timeout times touch tr trap \
true type typeset ulimit umask unalias uname unexport uniq unset until unzip useradd wait wc wget which \
while who xargs yes zsh bash basename bc busybox chroot cmp cpio crontab curl diff eza ftp gpg groupadd \
hostname host ed ex kubectl logger lsof man nc netstat nice nslookup parallel patch pax scp script service \
sftp shred split sync systemctl telnet tsort tty usermod uudecode uuencode vi xz zcat zgrep";

pub(super) fn is_plain(script: &str) -> bool {
    let script = script.trim_end_matches('\n');
    !script.is_empty()
        && !script.starts_with([' ', '\t'])
        && script.split(" && ").all(is_plain_command)
}

fn is_plain_command(command: &str) -> bool {
    let mut words = command.split(' ');
    let Some(first) = words.next() else {
        return false;
    };
    let starts_well = first.starts_with(|c: char| c.is_ascii_alphabetic())
        || first.starts_with("./") && first.len() > 2;
    let name = first.rsplit('/').next().unwrap_or(first);
    starts_well
        && name.ends_with(|c: char| c.is_ascii_alphanumeric())
        && first
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "_-./".contains(c))
        && !is_checked(name)
        && are_plain_words(words.collect::<Vec<_>>().as_slice())
}

fn is_checked(name: &str) -> bool {
    CHECKED.split_ascii_whitespace().any(|known| known == name)
}

fn are_plain_words(words: &[&str]) -> bool {
    let mut quote: Option<char> = None;
    for word in words {
        if let Some(open) = quote {
            let inner = word.strip_suffix(open).unwrap_or(word);
            if !inner.chars().all(is_quoted_char) {
                return false;
            }
            if inner.len() < word.len() {
                quote = None;
            }
            continue;
        }
        let Some(open) = word.chars().next().filter(|c| matches!(c, '"' | '\'')) else {
            if word.is_empty()
                || !word.chars().all(is_plain_char)
                || is_checked(word) && is_keyword(word)
            {
                return false;
            }
            if word.starts_with(['=', '~']) || word.ends_with('=') {
                return false;
            }
            continue;
        };
        let rest = word.get(1..).unwrap_or_default();
        let inner = rest.strip_suffix(open).unwrap_or(rest);
        if inner.is_empty() || !inner.chars().all(is_quoted_char) {
            return false;
        }
        if inner.len() == rest.len() {
            quote = Some(open);
        }
    }
    quote.is_none()
}

fn is_keyword(word: &str) -> bool {
    matches!(
        word,
        "do" | "done"
            | "then"
            | "fi"
            | "esac"
            | "else"
            | "elif"
            | "if"
            | "for"
            | "while"
            | "until"
            | "case"
            | "in"
            | "function"
            | "select"
            | "time"
            | "exec"
            | "eval"
    )
}

const fn is_plain_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '/' | ':' | '@' | ',' | '=' | '+')
}

const fn is_quoted_char(c: char) -> bool {
    is_plain_char(c) || matches!(c, '*' | '{' | '}')
}

#[cfg(test)]
mod tests {
    use super::is_plain;

    #[test]
    fn only_simple_words_are_plain() {
        for text in [
            "tsc",
            "tsc && vite build --mode=production",
            "eslint . --ext .ts,.tsx\n",
            "./node_modules/.bin/jest --ci",
            "prettier --write \"src/**/*.{js,ts}\" 'test/a b.js'",
        ] {
            assert!(is_plain(text), "{text}");
        }
        for text in [
            "", " tsc", "cd a", "tsc $x", "tsc *.ts", "A=1 tsc", "a = b", "a += b", "a; b", "a  b",
            "a | b", "a \"b", "a \"b\"c", "a ''", "a then", "a ~/b", "a\nb", "a &&", "/a/rm b",
            "-a", "a.",
        ] {
            assert!(!is_plain(text), "{text}");
        }
    }
}
