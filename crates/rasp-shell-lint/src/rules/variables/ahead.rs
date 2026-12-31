use rasp_shell::Token;
use rasp_shell::ast::{Command, SubstForm, TestExpr, WordPart};

use crate::script::Script;
use crate::tree::{Id, Node, Place, Role};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Way {
    goes_on: bool,
    ends: bool,
}

impl Way {
    const ON: Self = Self {
        goes_on: true,
        ends: false,
    };
    const END: Self = Self {
        goes_on: false,
        ends: true,
    };
    const NONE: Self = Self {
        goes_on: false,
        ends: false,
    };

    const fn or(self, other: Self) -> Self {
        Self {
            goes_on: self.goes_on || other.goes_on,
            ends: self.ends || other.ends,
        }
    }

    fn then(self, next: impl FnOnce() -> Self) -> Self {
        if !self.goes_on {
            return self;
        }
        let next = next();
        Self {
            goes_on: next.goes_on,
            ends: self.ends || next.ends,
        }
    }
}

pub(super) fn always_meets_a_subshell(script: &Script<'_>, from: Id, stmt: Id) -> bool {
    is_apart(script, stmt) || !can_end_before_one(script, from, stmt)
}

fn can_end_before_one(script: &Script<'_>, from: Id, stmt: Id) -> bool {
    let mut at = stmt;
    let mut way = past_words(script, stmt, from);
    loop {
        let Some(parent) = script.tree.parent(at) else {
            return true;
        };
        let role = script.tree.role(at);
        let outer = script
            .tree
            .ancestors(at)
            .find(|id| matches!(script.tree.node(*id), Some(Node::Stmt(_))));
        way = way.then(|| following(script, parent, at));
        way = way.then(|| match (role, outer) {
            (Role::Stmt(Place::Condition), _) => branches(script, parent),
            (Role::Stmt(Place::LoopBody), Some(outer)) => next_round(script, parent, outer),
            (Role::Stmt(Place::CommandSubst), Some(outer)) => past_words(script, outer, parent),
            (Role::Left, _) => right_side(script, parent),
            _ => Way::ON,
        });
        if !way.goes_on || way.ends {
            return way.ends;
        }
        match outer {
            Some(outer) if role != Role::FunctionBody => at = outer,
            _ => return true,
        }
    }
}

fn is_apart(script: &Script<'_>, stmt: Id) -> bool {
    let function = script.function_around(stmt);
    script
        .tree
        .with_ancestors(stmt)
        .take_while(|id| Some(*id) != function)
        .any(|id| {
            matches!(
                script.tree.role(id),
                Role::Coprocess | Role::Stmt(Place::ProcessSubst)
            ) || script.is_pipe(id) && script.tree.parent(id) != function
                || is_background(script, id)
        })
}

fn is_background(script: &Script<'_>, stmt: Id) -> bool {
    matches!(script.tree.node(stmt), Some(Node::Stmt(stmt)) if stmt.background)
}

fn following(script: &Script<'_>, parent: Id, stmt: Id) -> Way {
    let role = script.tree.role(stmt);
    if !matches!(role, Role::Stmt(_)) {
        return Way::ON;
    }
    script
        .tree
        .children(parent)
        .filter(|id| *id > stmt && script.tree.role(*id) == role)
        .fold(Way::ON, |way, next| way.then(|| across(script, next)))
}

fn list(script: &Script<'_>, parent: Id, place: Place) -> Way {
    script
        .tree
        .children(parent)
        .filter(|id| script.tree.role(*id) == Role::Stmt(place))
        .fold(Way::ON, |way, next| way.then(|| across(script, next)))
}

fn next_round(script: &Script<'_>, clause: Id, stmt: Id) -> Way {
    let counts = script
        .tree
        .children(clause)
        .any(|id| script.tree.role(id) == Role::Arithm);
    if counts {
        past_words(script, stmt, stmt)
    } else {
        list(script, clause, Place::LoopCondition)
    }
}

fn across(script: &Script<'_>, stmt: Id) -> Way {
    if is_background(script, stmt) {
        return Way::ON;
    }
    past_words(script, stmt, stmt).then(|| through(script, stmt))
}

fn through(script: &Script<'_>, stmt: Id) -> Way {
    let Some(id) = script
        .tree
        .children(stmt)
        .find(|id| script.tree.role(*id) == Role::Command)
    else {
        return Way::ON;
    };
    let Some(Node::Command(command)) = script.tree.node(id) else {
        return Way::ON;
    };
    match command {
        Command::Subshell(_) => Way::NONE,
        Command::Block(_) => list(script, id, Place::Block),
        Command::If(_) => list(script, id, Place::Condition).then(|| branches(script, id)),
        Command::While(_) => list(script, id, Place::LoopCondition)
            .then(|| list(script, id, Place::LoopBody).or(Way::ON)),
        Command::For(_) => list(script, id, Place::LoopBody).or(Way::ON),
        Command::Case(_) => items(script, id),
        Command::Binary(binary) if matches!(binary.op, Token::AndAnd | Token::OrOr) => {
            first(script, id).then(|| right_side(script, id))
        }
        Command::Time(_) => first(script, id),
        Command::Call(_)
            if script
                .call_of(stmt)
                .is_some_and(|call| call.is(&["exit", "return"])) =>
        {
            Way::END
        }
        _ => Way::ON,
    }
}

fn first(script: &Script<'_>, command: Id) -> Way {
    script
        .tree
        .children(command)
        .next()
        .map_or(Way::ON, |stmt| across(script, stmt))
}

fn right_side(script: &Script<'_>, binary: Id) -> Way {
    script
        .tree
        .children(binary)
        .find(|id| script.tree.role(*id) == Role::Right)
        .map_or(Way::ON, |right| across(script, right).or(Way::ON))
}

fn branches(script: &Script<'_>, clause: Id) -> Way {
    let other = script
        .tree
        .children(clause)
        .find(|id| script.tree.role(*id) == Role::Elif);
    match other {
        Some(other) => list(script, clause, Place::Then)
            .or(list(script, other, Place::Condition).then(|| branches(script, other))),
        None if is_plain_else(script, clause) => list(script, clause, Place::Else),
        None => list(script, clause, Place::Then).or(Way::ON),
    }
}

fn is_plain_else(script: &Script<'_>, clause: Id) -> bool {
    script
        .tree
        .children(clause)
        .any(|id| script.tree.role(id) == Role::Stmt(Place::Else))
}

fn items(script: &Script<'_>, clause: Id) -> Way {
    let is_rest = |id: &Id| script.tree.role(*id) == Role::Pattern && script.source(*id) == "*";
    let mut way = Way::NONE;
    let mut has_rest = false;
    for item in script
        .tree
        .children(clause)
        .filter(|id| script.tree.role(*id) == Role::Item)
    {
        way = way.or(list(script, item, Place::CaseBody));
        has_rest |= script.tree.children(item).any(|id| is_rest(&id));
    }
    if has_rest { way } else { way.or(Way::ON) }
}

fn past_words(script: &Script<'_>, stmt: Id, from: Id) -> Way {
    let runs = script
        .tree
        .inside(stmt)
        .filter(|id| *id > from && is_substitution(script, *id))
        .any(|id| {
            script.tree.with_ancestors(id).find(|id| {
                matches!(script.tree.node(*id), Some(Node::Stmt(_)))
                    || is_second_condition(script, *id)
            }) == Some(stmt)
        });
    if runs { Way::NONE } else { Way::ON }
}

fn is_substitution(script: &Script<'_>, id: Id) -> bool {
    matches!(
        script.tree.node(id),
        Some(Node::Part(WordPart::Cmd(part)))
            if matches!(part.form, SubstForm::Parens | SubstForm::Backquotes)
    )
}

fn is_second_condition(script: &Script<'_>, id: Id) -> bool {
    script.tree.role(id) == Role::TestRight
        && matches!(
            script.tree.parent(id).and_then(|id| script.tree.node(id)),
            Some(Node::Test(TestExpr::Binary(test)))
                if matches!(test.op, Token::AndAnd | Token::OrOr)
        )
}
