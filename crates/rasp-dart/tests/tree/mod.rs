use rasp_dart::ast::{Ast, Entity, Node, NodeId};
use rasp_dart::token::{TokenId, TokenKind};

struct Seen {
    token: TokenId,
    in_symbol: bool,
}

fn first_token(ast: &Ast, entity: Entity) -> TokenId {
    match entity {
        Entity::Node(node) => ast.begin(node),
        Entity::Token(token) => token,
    }
}

fn walk(ast: &Ast, node: NodeId, seen: &mut Vec<Seen>) -> Option<String> {
    let mut entities = Vec::new();
    ast.node(node)
        .entities(ast, &mut |entity| entities.push(entity));
    entities.sort_by_key(|&entity| ast.token(first_token(ast, entity)).offset);
    for entity in entities {
        match entity {
            Entity::Node(child) => {
                if ast.parent(child) != Some(node) {
                    return Some("a node has the wrong parent".to_string());
                }
                if let Some(problem) = walk(ast, child, seen) {
                    return Some(problem);
                }
            }
            Entity::Token(token) => seen.push(Seen {
                token,
                in_symbol: matches!(ast.node(node), Node::SymbolLiteral(_)),
            }),
        }
    }
    None
}

fn text_before(ast: &Ast, id: TokenId, start: u32) -> String {
    let mut text = String::new();
    let mut at = start;
    for comment in ast.comments_before(id) {
        text.push_str(&ast.source[at as usize..comment.offset as usize]);
        at = comment.end;
    }
    text.push_str(&ast.source[at as usize..ast.token(id).offset as usize]);
    text
}

pub fn problem(ast: &Ast) -> Option<String> {
    let mut seen = Vec::new();
    if let Some(problem) = walk(ast, ast.root, &mut seen) {
        return Some(problem);
    }
    let mut expected = seen.iter().peekable();
    let mut token = ast.first_token;
    let mut previous = token;
    let mut end = 0;
    while let Some(next) = expected.peek() {
        let current = ast.token(token);
        let offset = current.offset;
        if current.previous != previous {
            return Some(format!("{offset}: the tokens are not linked"));
        }
        let text = text_before(ast, token, end);
        if !text.trim_matches('\u{feff}').trim().is_empty() {
            return Some(format!("{offset}: lost text {text:?}"));
        }
        let separator = current.kind == TokenKind::Comma
            || (next.in_symbol && current.kind == TokenKind::Period);
        if token == next.token {
            _ = expected.next();
        } else if !separator {
            return Some(format!(
                "{offset}: {:?} is not in the tree, expected {:?}",
                ast.lexeme(token),
                ast.lexeme(next.token)
            ));
        }
        end = current.end;
        previous = token;
        token = current.next;
    }
    None
}
