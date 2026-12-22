pub(super) fn has_glob(pattern: &str) -> bool {
    pattern.contains(['*', '{', '[', '?'])
}

pub(super) fn expand_braces(pattern: &str) -> Vec<String> {
    let mut out = Vec::new();
    expand(pattern, &mut out);
    out
}

fn expand(pattern: &str, out: &mut Vec<String>) {
    let bytes = pattern.as_bytes();
    let mut open = None;
    let mut close = None;
    let mut nest = 0;
    let mut at = 0;
    while at < bytes.len() {
        match bytes[at] {
            b'{' => {
                if nest == 0 {
                    open = Some(at);
                }
                nest += 1;
            }
            b'}' if open.is_some() => {
                nest -= 1;
                if nest == 0 {
                    close = Some(at);
                    break;
                }
            }
            b'\\' => at += 1,
            _ => {}
        }
        at += 1;
    }
    match (open, close) {
        (Some(open), Some(close)) => {
            let mut start = open + 1;
            while start <= close {
                let end = alternative_end(bytes, start, close);
                expand(
                    &format!(
                        "{}{}{}",
                        &pattern[..open],
                        &pattern[start..end],
                        &pattern[close + 1..]
                    ),
                    out,
                );
                start = end + 1;
            }
        }
        (None, None) => out.push(pattern.to_owned()),
        _ => {}
    }
}

fn alternative_end(bytes: &[u8], start: usize, close: usize) -> usize {
    let mut nest = 0;
    let mut at = start;
    while at < close && !(bytes[at] == b',' && nest == 0) {
        match bytes[at] {
            b'{' => nest += 1,
            b'}' => nest -= 1,
            b'\\' => at += 1,
            _ => {}
        }
        at += 1;
    }
    at.min(close)
}

pub(super) fn fnmatch(pattern: &str, path: &str, dotmatch: bool) -> bool {
    if pattern.contains(['{', '}']) {
        expand_braces(pattern)
            .iter()
            .any(|pattern| matches(pattern, path, dotmatch))
    } else {
        matches(pattern, path, dotmatch)
    }
}

fn byte(text: &[u8], at: usize) -> u8 {
    text.get(at).copied().unwrap_or(0)
}

fn char_len(text: &[u8], at: usize) -> usize {
    match byte(text, at) {
        0..=0xbf => 1,
        0xc0..=0xdf => 2,
        0xe0..=0xef => 3,
        _ => 4,
    }
}

fn segment_end(text: &[u8], mut at: usize) -> usize {
    while !matches!(byte(text, at), 0 | b'/') {
        at += 1;
    }
    at
}

pub(super) fn matches(pattern: &str, path: &str, dotmatch: bool) -> bool {
    let (p, s) = (pattern.as_bytes(), path.as_bytes());
    let (mut pi, mut si) = (0, 0);
    let mut retry: Option<(usize, usize)> = None;
    loop {
        if p[pi.min(p.len())..].starts_with(b"**/") {
            while p[pi..].starts_with(b"**/") {
                pi += 3;
            }
            retry = Some((pi, si));
        }
        if let Some((after_pattern, after_path)) = match_segment(p, pi, s, si, dotmatch) {
            pi = after_pattern;
            si = segment_end(s, after_path);
            match (byte(p, pi), byte(s, si)) {
                (0, 0) => return true,
                (0, _) | (_, 0) => {}
                _ => {
                    pi += 1;
                    si += 1;
                    continue;
                }
            }
        }
        let Some((retry_pattern, retry_path)) = retry else {
            return false;
        };
        if !dotmatch && byte(s, retry_path) == b'.' {
            return false;
        }
        let end = segment_end(s, retry_path);
        if byte(s, end) == 0 {
            return false;
        }
        pi = retry_pattern;
        si = end + 1;
        retry = Some((pi, si));
    }
}

fn unescape(p: &[u8], at: usize) -> usize {
    if byte(p, at) == b'\\' && byte(p, at + 1) != 0 {
        at + 1
    } else {
        at
    }
}

fn match_segment(
    p: &[u8],
    mut pi: usize,
    s: &[u8],
    mut si: usize,
    dotmatch: bool,
) -> Option<(usize, usize)> {
    let ended = |text: &[u8], at: usize| matches!(byte(text, at), 0 | b'/');
    if !dotmatch && byte(s, si) == b'.' && byte(p, unescape(p, pi)) != b'.' {
        return None;
    }
    let mut retry: Option<(usize, usize)> = None;
    loop {
        let matched = match byte(p, pi) {
            b'*' => {
                while byte(p, pi) == b'*' {
                    pi += 1;
                }
                if ended(p, unescape(p, pi)) {
                    return Some((unescape(p, pi), si));
                }
                if ended(s, si) {
                    return None;
                }
                retry = Some((pi, si));
                continue;
            }
            b'?' => {
                if ended(s, si) {
                    return None;
                }
                Some((pi + 1, si + char_len(s, si)))
            }
            b'[' => {
                if ended(s, si) {
                    return None;
                }
                match_bracket(p, pi + 1, s, si).map(|next| (next, si + char_len(s, si)))
            }
            _ => {
                pi = unescape(p, pi);
                if ended(s, si) {
                    return ended(p, pi).then_some((pi, si));
                }
                (!ended(p, pi) && p[pi] == s[si]).then_some((pi + 1, si + 1))
            }
        };
        if let Some(next) = matched {
            (pi, si) = next;
            continue;
        }
        let (retry_pattern, retry_path) = retry?;
        si = retry_path + char_len(s, retry_path);
        pi = retry_pattern;
        retry = Some((pi, si));
    }
}

fn match_bracket(p: &[u8], mut at: usize, s: &[u8], si: usize) -> Option<usize> {
    let negated = matches!(byte(p, at), b'!' | b'^');
    if negated {
        at += 1;
    }
    let current = &s[si..(si + char_len(s, si)).min(s.len())];
    let take = |from: usize| -> Option<(&[u8], usize)> {
        let from = if byte(p, from) == b'\\' {
            from + 1
        } else {
            from
        };
        let end = from + char_len(p, from);
        (byte(p, from) != 0 && end < p.len()).then(|| (&p[from..end], end))
    };
    let mut found = false;
    while at < p.len() {
        if p[at] == b']' {
            return (found != negated).then_some(at + 1);
        }
        let (low, next) = take(at)?;
        at = next;
        if byte(p, at) == b'-' && byte(p, at + 1) != b']' {
            let (high, next) = take(at + 1)?;
            at = next;
            found |= current == low || current == high || (low <= current && current <= high);
        } else {
            found |= current == low;
        }
    }
    None
}
