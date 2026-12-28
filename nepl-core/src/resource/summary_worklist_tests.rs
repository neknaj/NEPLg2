use alloc::string::ToString;
use alloc::vec;
use alloc::vec::Vec;

use crate::ast::Effect;
use crate::resource::model::{
    EffectOp, Place, PlaceRoot, ResourceBlock, ResourceBlockId, ResourceCallTarget,
    ResourceFunction, ResourceModule, ResourceOp, ResourceTerminator,
};
use crate::span::Span;
use crate::types::TypeId;

use super::super::summary_dependency::ResourceSummaryDependencyGraph;
use super::super::summary_worklist_order::initial_summary_order;
use super::*;

#[test]
fn initial_summary_order_places_callees_before_callers() {
    let module = ResourceModule {
        functions: vec![
            function_with_ops("caller", vec![call("callee")]),
            function_with_ops("callee", vec![call("leaf")]),
            function_with_ops("leaf", vec![]),
            function_with_ops("recursive", vec![call("recursive")]),
        ],
        entry: None,
        string_literals: vec![],
    };

    let order = initial_summary_order(&module);

    assert_before(&order, 2, 1);
    assert_before(&order, 1, 0);
    assert_eq!(order.len(), 4);
    assert_eq!(order.iter().filter(|index| **index == 3).count(), 1);
}

#[test]
fn owner_replays_follow_dependencies_when_updates_meet_inside_a_cycle() {
    let module = ResourceModule {
        functions: vec![
            function_with_ops("finish", vec![call("step")]),
            function_with_ops("step", vec![call("next")]),
            function_with_ops("next", vec![call("finish")]),
        ],
        entry: None,
        string_literals: vec![],
    };
    let graph = ResourceSummaryDependencyGraph::build(&module);
    for changes in [[1, 2], [2, 1]] {
        let mut worklist = SummaryWorklist::new_filtered_with_dependency_edges(
            &module,
            vec![true; 3],
            graph.owner_dependents(),
            graph.owner_initial_order(),
        );
        worklist.prioritize_replays(graph.owner_initial_order());
        assert_eq!(drain_worklist(&mut worklist), vec![2, 1, 0]);
        // 返す射影の由来が不明なら true、仮引数への対応が判明したら false とする。
        // 各辺で同じ事実を伝搬する。二つの通知を到着順で処理すると更新が循環し得る。
        let mut unknown = [false, true, false];
        for index in changes {
            worklist.notify_changed(index);
        }
        while let Some(index) = worklist.try_pop().unwrap() {
            let incoming = unknown[(index + 1) % 3];
            if unknown[index] != incoming {
                unknown[index] = incoming;
                worklist.notify_changed(index);
            }
        }
        assert_eq!(unknown, [false; 3]);
        assert_eq!(worklist.recomputations(), 5);
    }
}

#[test]
fn owner_replay_retains_pending_notification_on_limit_and_deduplicates() {
    let module = ResourceModule {
        functions: vec![
            function_with_ops("caller", vec![call("leaf")]),
            function_with_ops("leaf", vec![]),
            function_with_ops("unrelated", vec![call("leaf")]),
        ],
        entry: None,
        string_literals: vec![],
    };
    let graph = ResourceSummaryDependencyGraph::build(&module);
    let mut worklist = SummaryWorklist::new_filtered_with_dependency_edges(
        &module,
        vec![true, true, false],
        graph.owner_dependents(),
        graph.owner_initial_order(),
    );
    worklist.prioritize_replays(graph.owner_initial_order());
    assert_eq!(drain_worklist(&mut worklist), vec![1, 0]);
    worklist.notify_changed(1);
    worklist.notify_changed(1);
    worklist.set_max_recomputations_for_test(2);
    assert_eq!(
        worklist.try_pop(),
        Err(SummaryLimit {
            function_index: 0,
            recomputations: 2,
        })
    );
    worklist.set_max_recomputations_for_test(3);
    assert_eq!(drain_worklist(&mut worklist), vec![0]);
}

#[test]
fn filtered_summary_worklist_initially_queues_only_relevant_functions() {
    let module = ResourceModule {
        functions: vec![
            function_with_ops("caller", vec![call("callee")]),
            function_with_ops("callee", vec![call("leaf")]),
            function_with_ops("leaf", vec![]),
            function_with_ops("unrelated", vec![]),
        ],
        entry: None,
        string_literals: vec![],
    };
    let mut worklist = SummaryWorklist::new_filtered(&module, vec![true, false, true, false]);

    assert_eq!(drain_worklist(&mut worklist), vec![2, 0]);
}

#[test]
fn dependency_graph_worklist_matches_default_order_and_dependents() {
    let module = ResourceModule {
        functions: vec![
            function_with_ops("caller", vec![call("callee")]),
            function_with_ops("callee", vec![call("leaf")]),
            function_with_ops("leaf", vec![]),
            function_with_ops("unrelated", vec![]),
        ],
        entry: None,
        string_literals: vec![],
    };
    let graph = ResourceSummaryDependencyGraph::build(&module);
    let mut default_worklist =
        SummaryWorklist::new_filtered(&module, vec![true, false, true, false]);
    let mut graph_worklist = SummaryWorklist::new_filtered_with_dependency_graph(
        &module,
        vec![true, false, true, false],
        &graph,
    );

    assert_eq!(
        drain_worklist(&mut graph_worklist),
        drain_worklist(&mut default_worklist)
    );
}

#[test]
fn filtered_summary_worklist_notify_changed_skips_irrelevant_dependents() {
    let module = ResourceModule {
        functions: vec![
            function_with_ops("relevant_caller", vec![call("callee")]),
            function_with_ops("callee", vec![]),
            function_with_ops("irrelevant_caller", vec![call("callee")]),
        ],
        entry: None,
        string_literals: vec![],
    };
    let mut worklist = SummaryWorklist::new_filtered(&module, vec![true, true, false]);

    assert_eq!(worklist.try_pop().unwrap(), Some(1));
    assert_eq!(worklist.try_pop().unwrap(), Some(0));
    worklist.notify_changed(1);

    assert_eq!(drain_worklist(&mut worklist), vec![0]);
}

#[test]
fn summary_worklist_does_not_treat_a_pending_convergence_limit_as_success() {
    let module = ResourceModule {
        functions: vec![
            function_with_ops("caller", vec![call("callee")]),
            function_with_ops("callee", vec![]),
        ],
        entry: None,
        string_literals: vec![],
    };
    let mut worklist = SummaryWorklist::new_filtered(&module, vec![true, true]);
    worklist.set_max_recomputations_for_test(1);

    assert_eq!(worklist.try_pop().unwrap(), Some(1));
    assert_eq!(
        worklist.try_pop(),
        Err(SummaryLimit { function_index: 0, recomputations: 1 })
    );
}

#[test]
fn pending_function_and_completed_visits_are_reported_at_the_limit() {
    let module = ResourceModule {
        functions: vec![function_with_ops("recur", vec![call("recur")])],
        entry: None,
        string_literals: vec![],
    };
    let mut worklist = SummaryWorklist::new_filtered(&module, vec![true]);
    worklist.reserve_propagation(|_| 3);
    for _ in 0..4 {
        assert_eq!(worklist.try_pop(), Ok(Some(0)));
        worklist.notify_changed(0);
    }
    let expected = SummaryLimit {
        function_index: 0,
        recomputations: 4,
    };
    assert_eq!(worklist.try_pop(), Err(expected));
    assert_eq!(worklist.try_pop(), Err(expected));
}

#[test]
fn summary_worklist_accepts_an_exact_limit_after_the_queue_drains() {
    let module = ResourceModule {
        functions: vec![function_with_ops("leaf", vec![])],
        entry: None,
        string_literals: vec![],
    };
    let mut worklist = SummaryWorklist::new_filtered(&module, vec![true]);
    worklist.set_max_recomputations_for_test(1);

    assert_eq!(worklist.try_pop().unwrap(), Some(0));
    assert_eq!(worklist.try_pop().unwrap(), None);
}

#[test]
fn unrecomputed_initial_skips_keep_only_entries_that_never_reentered_worklist() {
    let module = ResourceModule {
        functions: vec![
            function_with_ops("caller", vec![call("callee")]),
            function_with_ops("callee", vec![]),
            function_with_ops("independent", vec![]),
        ],
        entry: None,
        string_literals: vec![],
    };
    let mut worklist = SummaryWorklist::new_filtered_with_initial_skips(
        &module,
        vec![true, true, true],
        vec![true, false, true],
    );

    assert_eq!(worklist.try_pop().unwrap(), Some(1));
    worklist.notify_changed(1);
    assert_eq!(worklist.try_pop().unwrap(), Some(0));

    assert_eq!(
        worklist.unrecomputed_initial_skips(&[true, false, true]),
        vec![false, false, true]
    );
}

fn assert_before(order: &[usize], left: usize, right: usize) {
    let left_pos = order.iter().position(|index| *index == left).unwrap();
    let right_pos = order.iter().position(|index| *index == right).unwrap();
    assert!(left_pos < right_pos);
}

fn drain_worklist(worklist: &mut SummaryWorklist) -> Vec<usize> {
    let mut out = Vec::new();
    while let Some(index) = worklist.try_pop().unwrap() {
        out.push(index);
    }
    out
}

fn function_with_ops(name: &str, ops: Vec<ResourceOp>) -> ResourceFunction {
    ResourceFunction {
        name: name.to_string(),
        origin_name: name.to_string(),
        type_params: vec![],
        params: vec![],
        result: TypeId(0),
        effect: Effect::Pure,
        entry_block: ResourceBlockId(0),
        blocks: vec![ResourceBlock {
            id: ResourceBlockId(0),
            ops,
            terminator: ResourceTerminator::Return {
                value: None,
                span: Span::dummy(),
            },
            span: Span::dummy(),
        }],
        span: Span::dummy(),
    }
}

fn call(name: &str) -> ResourceOp {
    ResourceOp::Call {
        output: place("call_out"),
        target: ResourceCallTarget::User {
            name: name.to_string(),
            scalar: None,
            non_owning_address_view: false,
            type_args: vec![],
        },
        args: vec![],
        effect: EffectOp::Pure,
        span: Span::dummy(),
    }
}

fn place(name: &str) -> Place {
    Place {
        root: PlaceRoot::Local(name.to_string()),
        projections: vec![],
        ty: TypeId(0),
    }
}
