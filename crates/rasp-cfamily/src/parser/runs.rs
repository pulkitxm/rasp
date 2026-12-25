use rustc_hash::FxHashSet;

use super::UnwrappedLineParser;

const COSTLY: usize = 2_000_000;

#[derive(Debug, Default)]
pub(super) struct Branches {
    known: FxHashSet<Vec<i32>>,
    is_unbalanced: bool,
}

impl Branches {
    pub(super) fn see(&mut self, chains: &[i32], depth: Option<usize>) {
        if depth.is_none_or(|depth| depth + 1 != chains.len()) {
            self.is_unbalanced = true;
        } else if chains.iter().all(|branch| *branch >= 0) && !self.known.contains(chains) {
            self.known.insert(chains.to_vec());
        }
    }
}

impl UnwrappedLineParser<'_, '_> {
    pub(super) fn has_costly_runs(&self) -> bool {
        self.pp_level_branch_count
            .iter()
            .map(|count| usize::try_from(*count).unwrap_or(0).max(1))
            .fold(self.all_tokens.len(), usize::saturating_mul)
            > COSTLY
    }

    pub(super) fn choose_next_branches(&mut self, only_new_code: bool) -> bool {
        loop {
            while let (Some(index), Some(count)) = (
                self.pp_level_branch_index.last(),
                self.pp_level_branch_count.last(),
            ) && index + 1 >= *count
            {
                self.pp_level_branch_index.pop();
                self.pp_level_branch_count.pop();
            }
            let Some(index) = self.pp_level_branch_index.last_mut() else {
                return false;
            };
            *index += 1;
            if !only_new_code
                || self.branches.is_unbalanced
                || self.branches.known.contains(&self.pp_level_branch_index)
            {
                return true;
            }
        }
    }
}
