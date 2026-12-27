use super::super::super::Check;
use super::super::super::options::Options;
use super::super::super::source::Source;
use super::Search;

pub(super) fn build(options: &mut Options<'_>) -> Check {
    let flags = if options.flag("matchAcrossLines", false) {
        "s"
    } else {
        "m"
    };
    let search = Search::new(options, flags);
    let group = options.number("reportGroup", 0);
    if group > search.pattern.group_count() {
        options.refuse("reportGroup");
    }
    Box::new(move |source, found| {
        let text = source.file.source;
        let mut count = 0;
        let mut from = 0;
        for (start, end) in search.pattern.all(text) {
            count += 1;
            if count > search.maximum {
                let place = if group == 0 {
                    Some((start, end))
                } else {
                    search.pattern.group_from(text, from, group)
                };
                let at = place.map_or(start, |place| place.0);
                found.line(line(source, at), search.message.as_str());
            }
            from = end;
        }
        if count < search.minimum {
            found.line(1, search.message.as_str());
        }
    })
}

pub(super) fn line(source: &Source<'_, '_>, at: usize) -> u32 {
    let text = source.file.source;
    let line = source.file.line(u32::try_from(at).unwrap_or(u32::MAX));
    let is_open = at == text.len() && !text.is_empty() && !text.ends_with(['\n', '\r']);
    line + u32::from(is_open)
}
