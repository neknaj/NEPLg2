use super::*;
use crate::resource::model::ResourceConditionFact::{All, Any, EqZero, I32Relation, Negative};
use crate::resource::model::ResourceI32RelationOp::{Gt, Le};

#[test]
fn the_upper_bound_belongs_to_the_tested_value_and_the_selected_branch() {
    let ty = TypeCtx::new().i32();
    let count = Place::local("count".into(), ty);
    let other = Place::local("other".into(), ty);
    let limit = Place::local("limit".into(), ty);
    let invalid = Any(vec![
        Negative { place: count.clone() },
        I32Relation { left: count.clone(), op: Gt, right: limit.clone() },
    ]);
    assert_eq!(guarded_maximum(Some(&count), &invalid, false), Some(&limit));
    assert_eq!(guarded_maximum(Some(&other), &invalid, false), None);
    assert_eq!(guarded_maximum(Some(&count), &invalid, true), None);

    let valid = All(vec![
        ResourceConditionFact::NonNegative { place: count.clone() },
        I32Relation { left: count.clone(), op: Le, right: limit.clone() },
    ]);
    assert_eq!(guarded_maximum(Some(&count), &valid, true), Some(&limit));
    assert_eq!(guarded_maximum(Some(&count), &valid, false), None);
    let reversed = I32Relation { left: limit.clone(), op: Gt, right: count.clone() };
    assert_eq!(guarded_maximum(Some(&count), &reversed, true), Some(&limit));
    assert_eq!(guarded_maximum(Some(&count), &reversed, false), None);
}

#[test]
fn a_zero_return_must_also_be_bounded_by_the_argument() {
    let limit = Place::local("limit".into(), TypeCtx::new().i32());
    let empty = EqZero { place: limit.clone() };
    let negative = Negative { place: limit.clone() };
    assert_eq!(guarded_maximum(None, &empty, true), Some(&limit));
    assert_eq!(guarded_maximum(None, &empty, false), None);
    assert_eq!(guarded_maximum(None, &negative, false), Some(&limit));
    assert_eq!(guarded_maximum(None, &negative, true), None);
}
