use alloc::{string::String, vec::Vec};

pub fn normalize_identifier(value: &str) -> String {
    normalize_identifier_up_to(value.as_bytes(), usize::MAX).unwrap_or_default()
}

pub fn normalize_identifier_up_to(bytes: &[u8], most: usize) -> Option<String> {
    let mut result = Vec::with_capacity(bytes.len().min(most));
    let mut in_whitespace = true;
    let mut index = 0;
    let mut start = 0;

    while index < bytes.len() {
        if matches!(bytes[index], b'\t' | b'\n' | b'\r' | b' ') {
            if !in_whitespace {
                result.extend_from_slice(&bytes[start..index]);
                in_whitespace = true;
            }
        } else if in_whitespace {
            if start != 0 {
                result.push(b' ');
            }

            start = index;
            in_whitespace = false;
        }

        if !in_whitespace && result.len() + index - start >= most {
            return None;
        }

        index += 1;
    }

    if !in_whitespace {
        result.extend_from_slice(&bytes[start..]);
    }

    let result = String::from_utf8(result).ok()?;
    Some(result.to_lowercase().to_uppercase())
}
