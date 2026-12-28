use super::initialized_alias_relation::{I32RelationFact, I32RelationFacts};
use super::model::Place;

impl I32RelationFacts {
    pub(super) fn copy_from_aliases(
        &mut self,
        facts: &Self,
        source: &Place,
        aliases: &[Place],
        target: &Place,
    ) {
        for fact in &facts.relations {
            fact.copy_to(source, aliases, target, |copied| copied.insert(&mut self.relations));
        }
    }

    pub(super) fn clear_prefix(&mut self, place: &Place) {
        I32RelationFact::clear_prefix(&mut self.relations, place);
    }

    pub(super) fn merge_paths<'a>(paths: impl Iterator<Item = &'a Self>) -> Self {
        Self {
            relations: I32RelationFact::common(paths.map(|p| p.relations.as_slice())),
        }
    }
}
