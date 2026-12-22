use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::source::RubyStr;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Str, Kind::Regexp],
    make: |cx| {
        let allowed = cx.config.strings("AllowedAddresses");
        Box::new(IpAddresses {
            allowed: allowed.iter().map(|text| text.to_lowercase()).collect(),
        })
    },
    ..CopDef::new("Style/IpAddresses")
};

crate::regexes! {
    IPV4 = r"\A(?:(?:0|1(?:[0-9][0-9]?)?|2(?:[0-4][0-9]?|5[0-5]?|[6-9])?|[3-9][0-9]?)\.){3}
        (?:0|1(?:[0-9][0-9]?)?|2(?:[0-4][0-9]?|5[0-5]?|[6-9])?|[3-9][0-9]?)\z", "x";
    IPV6 = r"\A(?:
        (?:[0-9A-Fa-f]{1,4}:){7}[0-9A-Fa-f]{1,4}
        |(?:[0-9A-Fa-f]{1,4}(?::[0-9A-Fa-f]{1,4})*)?::(?:[0-9A-Fa-f]{1,4}(?::[0-9A-Fa-f]{1,4})*)?
        |(?:[0-9A-Fa-f]{1,4}:){6}[0-9]+\.[0-9]+\.[0-9]+\.[0-9]+
        |(?:[0-9A-Fa-f]{1,4}(?::[0-9A-Fa-f]{1,4})*)?::(?:[0-9A-Fa-f]{1,4}:)*[0-9]+\.[0-9]+\.[0-9]+\.[0-9]+
        |[Ff][Ee]80(?::[0-9A-Fa-f]{1,4}){7}%[-0-9A-Za-z._~]+
        |[Ff][Ee]80:(?:
            (?:[0-9A-Fa-f]{1,4}(?::[0-9A-Fa-f]{1,4})*)?::(?:[0-9A-Fa-f]{1,4}(?::[0-9A-Fa-f]{1,4})*)?
            |:(?:[0-9A-Fa-f]{1,4}(?::[0-9A-Fa-f]{1,4})*)?
        )?:[0-9A-Fa-f]{1,4}%[-0-9A-Za-z._~]+
    )\z", "x";
}

const IPV6_MAX_SIZE: usize = 45;

struct IpAddresses {
    allowed: Vec<String>,
}

impl IpAddresses {
    fn is_address(&self, contents: &str) -> bool {
        !self.allowed.contains(&contents.to_lowercase())
            && contents.char_len() <= IPV6_MAX_SIZE
            && contents.starts_with(|c: char| c.is_ascii_hexdigit() || c == ':')
            && (IPV4.is_match(contents) || IPV6.is_match(contents))
    }
}

fn contents<'a>(node: Node<'a>) -> &'a str {
    let mut chars = node.source().chars();
    chars.next();
    chars.next_back();
    chars.as_str()
}

impl<'a> Cop<'a> for IpAddresses {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.is(Kind::Regexp) {
            cx.ignore_node(node);
        } else if node.loc_begin().is_some()
            && self.is_address(contents(node))
            && !cx.is_part_of_ignored_node(node)
        {
            cx.offense(node, "Do not hardcode IP addresses.");
        }
    }
}
