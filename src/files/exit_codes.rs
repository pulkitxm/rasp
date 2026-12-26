#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ExitCode {
    Success,
    HasResults(bool),
    GeneralError,
    Refused,
    KilledBySigint,
}

impl From<ExitCode> for i32 {
    fn from(code: ExitCode) -> Self {
        match code {
            ExitCode::Success => 0,
            ExitCode::HasResults(has_results) => Self::from(!has_results),
            ExitCode::GeneralError => 1,
            ExitCode::Refused => 2,
            ExitCode::KilledBySigint => 130,
        }
    }
}

impl ExitCode {
    fn is_error(self) -> bool {
        i32::from(self) != 0
    }
}

impl From<ExitCode> for std::process::ExitCode {
    fn from(code: ExitCode) -> Self {
        Self::from(u8::try_from(i32::from(code)).unwrap_or(1))
    }
}

pub(crate) fn merge_exitcodes(results: impl IntoIterator<Item = ExitCode>) -> ExitCode {
    results
        .into_iter()
        .fold(ExitCode::Success, |all, code| match (all, code) {
            (ExitCode::Refused, _) | (_, ExitCode::Refused) => ExitCode::Refused,
            _ if all.is_error() || code.is_error() => ExitCode::GeneralError,
            _ => ExitCode::Success,
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn success_when_no_results() {
        assert_eq!(merge_exitcodes([]), ExitCode::Success);
    }

    #[test]
    fn general_error_if_at_least_one_error() {
        assert_eq!(
            merge_exitcodes([ExitCode::GeneralError]),
            ExitCode::GeneralError
        );
        assert_eq!(
            merge_exitcodes([ExitCode::KilledBySigint]),
            ExitCode::GeneralError
        );
        assert_eq!(
            merge_exitcodes([ExitCode::KilledBySigint, ExitCode::Success]),
            ExitCode::GeneralError
        );
        assert_eq!(
            merge_exitcodes([ExitCode::Success, ExitCode::GeneralError]),
            ExitCode::GeneralError
        );
        assert_eq!(
            merge_exitcodes([ExitCode::GeneralError, ExitCode::KilledBySigint]),
            ExitCode::GeneralError
        );
    }

    #[test]
    fn a_refused_command_stays_visible_beside_other_errors() {
        for codes in [
            [ExitCode::Refused, ExitCode::GeneralError],
            [ExitCode::GeneralError, ExitCode::Refused],
            [ExitCode::Success, ExitCode::Refused],
        ] {
            assert_eq!(merge_exitcodes(codes), ExitCode::Refused);
        }
    }

    #[test]
    fn success_if_no_error() {
        assert_eq!(merge_exitcodes([ExitCode::Success]), ExitCode::Success);
        assert_eq!(
            merge_exitcodes([ExitCode::Success, ExitCode::Success]),
            ExitCode::Success
        );
    }
}
