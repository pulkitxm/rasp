#[derive(Debug, Clone, Copy)]
pub(crate) struct Availability {
    pub(crate) contexts: &'static [&'static str],
    pub(crate) functions: &'static [&'static str],
}

const NONE: &[&str] = &[];
const HASH_FILES: &[&str] = &["hashfiles"];
const STATUS: &[&str] = &["always", "cancelled", "failure", "success"];
const STATUS_AND_HASH_FILES: &[&str] = &["always", "cancelled", "failure", "hashfiles", "success"];
const EVERYTHING: &[&str] = &[
    "env", "github", "inputs", "job", "matrix", "needs", "runner", "secrets", "steps", "strategy",
    "vars",
];
const JOB: &[&str] = &["github", "inputs", "matrix", "needs", "strategy", "vars"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Key {
    Any,
    CallInputDefault,
    CallOutputValue,
    RunName,
    Env,
    Concurrency,
    Job,
    JobStrategy,
    JobIf,
    JobEnv,
    JobSecrets,
    JobDefaults,
    JobEnvironmentUrl,
    JobOutputs,
    Credentials,
    ContainerEnv,
    SnapshotIf,
    Step,
    StepIf,
}

impl Key {
    pub(crate) const fn availability(self) -> Availability {
        let (contexts, functions): (&[&str], &[&str]) = match self {
            Self::Any => (NONE, NONE),
            Self::CallInputDefault | Self::RunName | Self::Concurrency => {
                (&["github", "inputs", "vars"], NONE)
            }
            Self::CallOutputValue => (&["github", "inputs", "jobs", "vars"], NONE),
            Self::Env => (&["github", "inputs", "secrets", "vars"], NONE),
            Self::Job | Self::SnapshotIf => (JOB, NONE),
            Self::JobStrategy => (&["github", "inputs", "needs", "vars"], NONE),
            Self::JobIf => (&["github", "inputs", "needs", "vars"], STATUS),
            Self::JobEnv | Self::JobSecrets => (
                &[
                    "github", "inputs", "matrix", "needs", "secrets", "strategy", "vars",
                ],
                NONE,
            ),
            Self::JobDefaults => (
                &[
                    "env", "github", "inputs", "matrix", "needs", "strategy", "vars",
                ],
                NONE,
            ),
            Self::JobEnvironmentUrl => (
                &[
                    "env", "github", "inputs", "job", "matrix", "needs", "runner", "steps",
                    "strategy", "vars",
                ],
                NONE,
            ),
            Self::JobOutputs => (EVERYTHING, NONE),
            Self::Credentials => (
                &[
                    "env", "github", "inputs", "matrix", "needs", "secrets", "strategy", "vars",
                ],
                NONE,
            ),
            Self::ContainerEnv => (
                &[
                    "env", "github", "inputs", "job", "matrix", "needs", "runner", "secrets",
                    "strategy", "vars",
                ],
                NONE,
            ),
            Self::Step => (EVERYTHING, HASH_FILES),
            Self::StepIf => (
                &[
                    "env", "github", "inputs", "job", "matrix", "needs", "runner", "steps",
                    "strategy", "vars",
                ],
                STATUS_AND_HASH_FILES,
            ),
        };
        Availability {
            contexts,
            functions,
        }
    }
}

pub(crate) fn special_function_keys(function: &str) -> Option<&'static [&'static str]> {
    match function {
        "always" | "cancelled" | "failure" | "success" => {
            Some(&["jobs.<job_id>.if", "jobs.<job_id>.steps.if"])
        }
        "hashfiles" => Some(&[
            "jobs.<job_id>.steps.continue-on-error",
            "jobs.<job_id>.steps.env",
            "jobs.<job_id>.steps.if",
            "jobs.<job_id>.steps.name",
            "jobs.<job_id>.steps.run",
            "jobs.<job_id>.steps.timeout-minutes",
            "jobs.<job_id>.steps.with",
            "jobs.<job_id>.steps.working-directory",
        ]),
        _ => None,
    }
}
