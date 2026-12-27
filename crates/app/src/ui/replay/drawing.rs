use super::*;

pub(super) fn steps(steps: &mut Vec<Step>) {
    scene::picture(steps, include_str!("../../../../../tests/birds.txt"));
}
