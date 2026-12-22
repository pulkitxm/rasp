#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Instruction {
    pub(super) line: usize,
    pub(super) kind: Kind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Comment {
    pub(super) line: usize,
    pub(super) text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Dockerfile {
    pub(super) instructions: Vec<Instruction>,
    pub(super) comments: Vec<Comment>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Kind {
    From(Image),
    Run(Run),
    Copy(Transfer),
    Add(Transfer),
    Expose(Vec<PortRange>),
    Env(Vec<Pair>),
    Label(Vec<Pair>),
    Arg(String),
    Workdir(String),
    User(String),
    Cmd(Arguments),
    Entrypoint(Arguments),
    Shell(Arguments),
    Healthcheck(Option<Arguments>),
    Onbuild(Box<Self>),
    Maintainer,
    Stopsignal,
    Volume,
    Nothing,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Image {
    pub(super) platform: Option<String>,
    pub(super) registry: Option<String>,
    pub(super) name: String,
    pub(super) tag: Option<String>,
    pub(super) digest: Option<String>,
    pub(super) alias: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Arguments {
    Text(String),
    List(Vec<String>),
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(super) struct RunFlags {
    pub(super) mounts: Vec<Mount>,
    pub(super) network: Option<String>,
    pub(super) security: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Mount {
    pub(super) kind: String,
    pub(super) target: Option<String>,
    pub(super) options: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Run {
    pub(super) flags: RunFlags,
    pub(super) arguments: Arguments,
    pub(super) heredoc: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Transfer {
    pub(super) from: Option<String>,
    pub(super) sources: Vec<String>,
    pub(super) target: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Pair {
    pub(super) key: String,
    pub(super) value: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct PortRange {
    pub(super) first: Option<u64>,
    pub(super) last: Option<u64>,
}

impl RunFlags {
    pub(super) fn same_as(&self, other: &Self) -> bool {
        self.network == other.network
            && self.security == other.security
            && same_items(&self.mounts, &other.mounts, Mount::same_as)
    }
}

impl Mount {
    fn same_as(&self, other: &Self) -> bool {
        self.kind == other.kind
            && self.target == other.target
            && same_items(&self.options, &other.options, PartialEq::eq)
    }
}

fn same_items<T>(left: &[T], right: &[T], same: fn(&T, &T) -> bool) -> bool {
    let holds = |all: &[T], one: &T| all.iter().any(|item| same(item, one));
    left.iter().all(|item| holds(right, item)) && right.iter().all(|item| holds(left, item))
}

impl Arguments {
    pub(super) fn joined(&self) -> String {
        match self {
            Self::Text(text) => text.clone(),
            Self::List(words) => words.join(" "),
        }
    }
}
