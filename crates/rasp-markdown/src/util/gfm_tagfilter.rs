use crate::util::constant::{GFM_HTML_TAGFILTER_NAMES, GFM_HTML_TAGFILTER_SIZE_MAX};
use alloc::string::String;
use core::str;
extern crate std;

pub fn gfm_tagfilter(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut result = String::with_capacity(bytes.len());
    let mut index = 0;
    let mut start = 0;
    let len = bytes.len();

    while index < len {
        if bytes[index] == b'<' {
            let mut name_start = index + 1;

            if name_start < len && bytes[name_start] == b'/' {
                name_start += 1;
            }

            let mut name_end = name_start;

            while name_end < len
                && name_end - name_start < GFM_HTML_TAGFILTER_SIZE_MAX
                && bytes[name_end].is_ascii_alphabetic()
            {
                name_end += 1;
            }

            if (name_end == len
                || (name_end != name_start
                    && matches!(
                        bytes[name_end],
                        b'\t' | b'\n' | 12 | b'\r' | b' ' | b'/' | b'>'
                    )))
                && GFM_HTML_TAGFILTER_NAMES.contains(
                    &str::from_utf8(&bytes[name_start..name_end])
                        .unwrap()
                        .to_ascii_lowercase()
                        .as_str(),
                )
            {
                result.push_str(&value[start..index]);
                result.push_str("&lt;");
                start = index + 1;
            }

            index = name_end;
            continue;
        }

        index += 1;
    }

    result.push_str(&value[start..]);

    result
}
