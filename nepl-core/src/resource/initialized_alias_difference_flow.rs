use super::initialized_alias_difference::{I32DifferenceFact, I32DifferenceFacts};
use super::model::Place;

impl I32DifferenceFacts {
    pub(super) fn copy_from_aliases(
        &mut self,
        facts: &Self,
        source: &Place,
        aliases: &[Place],
        target: &Place,
    ) {
        for fact in &facts.facts {
            fact.copy_to(source, aliases, target, |copied| self.push_difference_fact(copied));
        }
    }

    pub(super) fn clear_prefix(&mut self, place: &Place) {
        I32DifferenceFact::clear_prefix(&mut self.facts, place);
    }

    pub(super) fn merge_paths<'a>(paths: impl Iterator<Item = &'a Self>) -> Self {
        Self {
            facts: I32DifferenceFact::common(paths.map(|p| p.facts.as_slice())),
        }
    }
}
