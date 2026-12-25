use super::config::Indent;

pub fn write_indentation(indent: &[Indent], out: &mut String) {
    for unit in indent {
        write_indent(*unit, out);
    }
}

pub fn write_indent(indent: Indent, out: &mut String) {
    let character = match indent {
        Indent::Tabs(_) => '\t',
        Indent::Spaces(_) => ' ',
    };
    out.extend(std::iter::repeat_n(character, indent.count()));
}
