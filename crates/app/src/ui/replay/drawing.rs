use super::*;

pub(super) fn steps(steps: &mut Vec<Step>) {
    new_work(steps);
    steps.extend([Shot("start"), Close]);
}
