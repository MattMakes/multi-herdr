use horch_core::taskledger::contention::causes::{
    classify_resource, find_serial_chains, find_unblocked_overlaps, Classification, ContentionNode,
    OverlapPair, ResourceCause, ResourceEvidence, RuntimeDiffs, SerialChainsResult,
};

fn file(owners: usize) -> ResourceEvidence {
    ResourceEvidence {
        path: "src/a.rs".into(),
        distinct_owners: owners,
        ..ResourceEvidence::default()
    }
}

fn folder(owners: usize) -> ResourceEvidence {
    ResourceEvidence {
        path: "src/".into(),
        is_folder: true,
        ..file(owners)
    }
}

fn file_diffs(total_changed: &[u64], changed: &[u64], deleted: &[u64]) -> Option<RuntimeDiffs> {
    Some(RuntimeDiffs {
        total_changed_per_task: total_changed.to_vec(),
        changed_in_folder_per_task: Vec::new(),
        lines_changed_in_file_per_task: changed.to_vec(),
        lines_deleted_in_file_per_task: deleted.to_vec(),
    })
}

fn folder_diffs(changed_in_folder: &[u64]) -> Option<RuntimeDiffs> {
    Some(RuntimeDiffs {
        total_changed_per_task: vec![9; changed_in_folder.len()],
        changed_in_folder_per_task: changed_in_folder.to_vec(),
        ..RuntimeDiffs::default()
    })
}

fn causes(classification: &Classification) -> Vec<ResourceCause> {
    classification.causes.iter().map(|c| c.cause).collect()
}

fn primary(evidence: &ResourceEvidence) -> ResourceCause {
    classify_resource(evidence).primary
}

fn node(id: &str, own: &[&str]) -> ContentionNode {
    ContentionNode {
        id: id.into(),
        own: own.iter().map(|p| p.to_string()).collect(),
    }
}

fn nodes_owning(ids: &[&str], own: &[&str]) -> Vec<ContentionNode> {
    ids.iter().map(|id| node(id, own)).collect()
}

fn chain_ids(result: &SerialChainsResult) -> Vec<Vec<&str>> {
    result
        .chains
        .iter()
        .map(|chain| chain.node_ids.iter().map(String::as_str).collect())
        .collect()
}

fn overlap(first: &str, second: &str, paths: &[&str]) -> OverlapPair {
    OverlapPair {
        first: first.into(),
        second: second.into(),
        paths: paths.iter().map(|p| p.to_string()).collect(),
    }
}

#[test]
fn each_cause_carries_its_own_remedy() {
    let synthetic = |cause| ResourceEvidence {
        synthetic: Some(cause),
        ..file(3)
    };
    let cases = [
        (
            synthetic(ResourceCause::ExclusiveTask),
            ResourceCause::ExclusiveTask,
            "Drop Parallel: no (parallel=0), or give the task a narrow Own list.",
        ),
        (
            synthetic(ResourceCause::SharedCheckout),
            ResourceCause::SharedCheckout,
            "Use isolated or grouped task worktrees unless large assets require shared checkout.",
        ),
        (
            ResourceEvidence {
                path: "docs/CHANGELOG.md".into(),
                own_path_counts: vec![4, 5, 6],
                ..file(3)
            },
            ResourceCause::AppendCollision,
            "Use fragments: 1 new file per task, merged at release.",
        ),
        (
            ResourceEvidence {
                own_path_counts: vec![4, 5, 6],
                ..file(3)
            },
            ResourceCause::AppendCollision,
            "Split the file, so that each task adds to a part of its own, or run 1 task first.",
        ),
        (
            ResourceEvidence {
                path: "src/changelog.rs".into(),
                own_path_counts: vec![4, 5, 6],
                ..file(3)
            },
            ResourceCause::AppendCollision,
            "Split the file, so that each task adds to a part of its own, or run 1 task first.",
        ),
        (
            folder(1),
            ResourceCause::SharedEdit,
            "Narrow Own to the exact files in the folder, or run 1 task first.",
        ),
        (
            ResourceEvidence {
                in_serial_chain: true,
                ..folder(1)
            },
            ResourceCause::SerialChain,
            "Narrow Own to the exact files in the folder, or put a contract in front of them, before the tasks that need them.",
        ),
        (
            folder(2),
            ResourceCause::OwnTooWide,
            "Narrow Own to the exact files each task changes.",
        ),
        (
            ResourceEvidence {
                in_serial_chain: true,
                ..file(3)
            },
            ResourceCause::SerialChain,
            "Break it down first, or put a contract in front of it, before the tasks that need it.",
        ),
        (
            file(2),
            ResourceCause::SharedEdit,
            "Split the file, or run 1 task first.",
        ),
    ];
    for (evidence, cause, remedy) in cases {
        let found = classify_resource(&evidence);
        assert_eq!((found.primary, found.remedy), (cause, remedy));
        assert_eq!(causes(&found), [cause]);
    }
}

#[test]
fn a_synthetic_resource_has_only_its_synthetic_cause() {
    for cause in [ResourceCause::ExclusiveTask, ResourceCause::SharedCheckout] {
        let evidence = ResourceEvidence {
            synthetic: Some(cause),
            in_serial_chain: true,
            own_path_counts: vec![9, 9, 9],
            ..file(3)
        };
        assert_eq!(causes(&classify_resource(&evidence)), [cause]);
    }
}

#[test]
fn a_static_append_collision_needs_3_owners_and_a_median_above_3_own_paths() {
    let with_counts = |owners, counts: &[u64]| ResourceEvidence {
        own_path_counts: counts.to_vec(),
        ..file(owners)
    };
    assert_eq!(
        primary(&with_counts(4, &[3, 3, 4, 9])),
        ResourceCause::AppendCollision
    );
    assert_eq!(
        primary(&with_counts(3, &[3, 3, 9])),
        ResourceCause::SharedEdit
    );
    assert_eq!(primary(&with_counts(2, &[9, 9])), ResourceCause::SharedEdit);
    assert_eq!(
        primary(&ResourceEvidence {
            own_path_counts: vec![9, 9, 9],
            ..folder(3)
        }),
        ResourceCause::OwnTooWide
    );
}

#[test]
fn a_runtime_append_collision_is_a_small_append_in_a_wide_task() {
    let with_diffs = |total: &[u64], changed: &[u64], deleted: &[u64]| ResourceEvidence {
        runtime_diffs: file_diffs(total, changed, deleted),
        ..file(3)
    };
    let cases = [
        (
            with_diffs(&[8, 9, 10], &[6, 6, 6], &[0, 0, 0]),
            ResourceCause::AppendCollision,
        ),
        (
            with_diffs(&[3, 4], &[25, 25], &[2, 2]),
            ResourceCause::AppendCollision,
        ),
        (
            with_diffs(&[3, 3], &[6, 6], &[0, 0]),
            ResourceCause::SharedEdit,
        ),
        (
            with_diffs(&[8, 8], &[25, 26], &[0, 0]),
            ResourceCause::SharedEdit,
        ),
        (
            with_diffs(&[8, 8], &[6, 6], &[2, 3]),
            ResourceCause::SharedEdit,
        ),
    ];
    for (evidence, cause) in cases {
        assert_eq!(primary(&evidence), cause, "{evidence:?}");
    }
}

#[test]
fn a_growing_source_file_is_a_serial_chain_or_a_shared_edit() {
    let growing = |in_serial_chain| ResourceEvidence {
        in_serial_chain,
        own_path_counts: vec![9, 9, 9],
        runtime_diffs: file_diffs(&[12, 12, 12], &[70, 80, 90], &[10, 15, 20]),
        ..file(3)
    };
    assert_eq!(
        causes(&classify_resource(&growing(true))),
        [ResourceCause::SerialChain]
    );
    assert_eq!(
        causes(&classify_resource(&growing(false))),
        [ResourceCause::SharedEdit]
    );
}

#[test]
fn a_static_folder_is_too_wide_with_2_owners_or_a_narrower_child() {
    assert_eq!(primary(&folder(2)), ResourceCause::OwnTooWide);
    assert_eq!(primary(&folder(1)), ResourceCause::SharedEdit);
    assert_eq!(
        primary(&ResourceEvidence {
            overlaps_narrower_child: true,
            ..folder(1)
        }),
        ResourceCause::OwnTooWide
    );
}

#[test]
fn a_runtime_folder_is_too_wide_when_tasks_change_at_most_3_files_in_it() {
    let with_diffs = |changed: &[u64]| ResourceEvidence {
        overlaps_narrower_child: true,
        runtime_diffs: folder_diffs(changed),
        ..folder(4)
    };
    assert_eq!(primary(&with_diffs(&[1, 3, 9])), ResourceCause::OwnTooWide);
    assert_eq!(primary(&with_diffs(&[3, 4])), ResourceCause::SharedEdit);
}

#[test]
fn a_run_with_no_diff_uses_the_static_rules() {
    let no_diff = Some(RuntimeDiffs::default());
    let wide_tasks = ResourceEvidence {
        own_path_counts: vec![4, 4, 4],
        runtime_diffs: no_diff.clone(),
        ..file(3)
    };
    let wide_folder = ResourceEvidence {
        runtime_diffs: no_diff,
        ..folder(2)
    };
    assert_eq!(primary(&wide_tasks), ResourceCause::AppendCollision);
    assert_eq!(primary(&wide_folder), ResourceCause::OwnTooWide);
}

#[test]
fn every_matching_cause_is_listed_with_its_numbers_and_the_first_gives_the_remedy() {
    let append_log = classify_resource(&ResourceEvidence {
        in_serial_chain: true,
        runtime_diffs: file_diffs(&[7, 8], &[6, 7], &[0, 1]),
        ..file(3)
    });
    let wide_folder = classify_resource(&ResourceEvidence {
        in_serial_chain: true,
        ..folder(5)
    });

    assert_eq!(
        causes(&append_log),
        [ResourceCause::AppendCollision, ResourceCause::SerialChain]
    );
    assert_eq!(append_log.primary, ResourceCause::AppendCollision);
    assert_eq!(
        append_log.causes[0].evidence,
        "3 owners; median per task: 7.5 files changed, 6.5 lines changed and 0.5 lines deleted in this file"
    );
    assert_eq!(
        causes(&wide_folder),
        [ResourceCause::OwnTooWide, ResourceCause::SerialChain]
    );
    assert_eq!(wide_folder.primary, ResourceCause::OwnTooWide);
    assert_eq!(wide_folder.causes[0].evidence, "5 owners of the folder");
}

#[test]
fn a_serial_chain_lists_the_narrower_shared_paths_and_the_wait_of_each_link() {
    let nodes = [
        node("01", &["src/", "docs/x.md"]),
        node("02", &["src/b.rs", "src/a.rs", "docs/x.md"]),
        node("03", &["src/a.rs"]),
    ];

    let result = find_serial_chains(&nodes, &[(0, 1, 30), (1, 2, 12), (0, 1, 20)]);

    assert_eq!(chain_ids(&result), [["01", "02", "03"]]);
    let chain = &result.chains[0];
    assert_eq!(chain.total_wait_s, 42);
    assert_eq!(
        chain.links[0].shared_paths,
        ["docs/x.md", "src/a.rs", "src/b.rs"]
    );
    assert_eq!(chain.links[1].shared_paths, ["src/a.rs"]);
    assert_eq!((chain.links[0].wait_s, chain.links[1].wait_s), (30, 12));
    assert_eq!(
        (
            chain.links[1].blocker.as_str(),
            chain.links[1].blocked.as_str()
        ),
        ("02", "03")
    );
}

#[test]
fn only_maximal_chains_of_3_or_more_nodes_are_listed() {
    let nodes = [
        node("01", &["src/a.rs"]),
        node("02", &["src/a.rs"]),
        node("03", &["src/a.rs"]),
        node("04", &["src/a.rs"]),
        node("05", &["src/b.rs"]),
        node("06", &["src/b.rs"]),
    ];
    let edges = [(0, 1, 0), (1, 2, 0), (2, 3, 0), (3, 4, 0), (4, 5, 0)];

    let result = find_serial_chains(&nodes, &edges);

    assert_eq!(chain_ids(&result), [["01", "02", "03", "04"]]);
    assert_eq!(result.plain_chains, 0);
}

#[test]
fn plain_chains_count_only_paths_that_share_no_path_on_any_link() {
    let nodes = [
        node("01", &["src/a.rs"]),
        node("02", &["src/b.rs"]),
        node("03", &["src/c.rs"]),
        node("04", &["src/d.rs"]),
        node("05", &["src/b.rs"]),
    ];
    let edges = [(0, 1, 0), (1, 2, 0), (1, 3, 0), (1, 4, 0)];

    let result = find_serial_chains(&nodes, &edges);

    assert_eq!(result.plain_chains, 2);
    assert_eq!(chain_ids(&result), Vec::<Vec<&str>>::new());
}

#[test]
fn chains_sort_by_wait_then_length_then_node_ids() {
    let ids = [
        "a1", "a2", "a3", "b1", "b2", "b3", "b4", "c1", "c2", "c3", "d1", "d2", "d3",
    ];
    let mut nodes = nodes_owning(&ids, &["src/a.rs"]);
    nodes.push(node("a0", &["src/a.rs"]));
    let edges = [
        (0, 1, 5),
        (1, 2, 5),
        (1, 13, 5),
        (3, 4, 5),
        (4, 5, 5),
        (5, 6, 0),
        (7, 8, 50),
        (8, 9, 0),
        (10, 11, 5),
        (11, 12, 5),
    ];

    let result = find_serial_chains(&nodes, &edges);

    assert_eq!(
        chain_ids(&result),
        [
            vec!["c1", "c2", "c3"],
            vec!["b1", "b2", "b3", "b4"],
            vec!["a1", "a2", "a0"],
            vec!["a1", "a2", "a3"],
            vec!["d1", "d2", "d3"],
        ]
    );
}

#[test]
fn a_cycle_ends_a_chain_at_its_first_repeated_node() {
    let nodes = nodes_owning(&["01", "02", "03"], &["src/a.rs"]);

    let entered = find_serial_chains(&nodes, &[(0, 1, 0), (1, 2, 0), (2, 1, 0)]);
    let closed = find_serial_chains(&nodes, &[(0, 1, 0), (1, 2, 0), (2, 0, 0)]);

    assert_eq!(chain_ids(&entered), [["01", "02", "03"]]);
    assert_eq!(chain_ids(&closed), Vec::<Vec<&str>>::new());
}

#[test]
fn a_dense_map_lists_at_most_100_chains() {
    let ids: Vec<String> = (0..30).map(|i| format!("{i:02}")).collect();
    let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
    let nodes = nodes_owning(&ids, &["src/a.rs"]);
    let edges: Vec<(usize, usize, u64)> = (0..30)
        .flat_map(|from| (from + 1..30).map(move |to| (from, to, 1)))
        .collect();

    let result = find_serial_chains(&nodes, &edges);

    assert_eq!(result.chains.len(), 100);
    assert_eq!(result.chains[0].node_ids, ids);
}

#[test]
fn the_chain_search_stops_after_10_000_steps() {
    let mut nodes = vec![node("root", &["src/a.rs"]), node("hub", &["src/b.rs"])];
    nodes.extend((0..10_050).map(|i| node(&format!("leaf{i}"), &["src/c.rs"])));
    let mut edges = vec![(0, 1, 0)];
    edges.extend((2..nodes.len()).map(|leaf| (1, leaf, 0)));

    assert_eq!(find_serial_chains(&nodes, &edges).plain_chains, 9_998);
}

#[test]
fn tasks_ordered_through_another_task_are_not_an_unblocked_overlap() {
    let nodes = nodes_owning(&["01", "04", "06"], &["src/a.rs"]);

    assert_eq!(find_unblocked_overlaps(&nodes, &[(0, 1), (1, 2)]), []);
    assert_eq!(find_unblocked_overlaps(&nodes, &[(2, 1), (1, 0)]), []);
}

#[test]
fn concurrent_branches_that_share_a_path_are_an_unblocked_overlap() {
    let nodes = [
        node("01", &["src/a.rs"]),
        node("02", &["src/", "docs/x.md"]),
        node("03", &["src/b.rs", "src/a.rs", "src/a.rs"]),
        node("04", &["docs/x.md"]),
    ];

    let pairs = find_unblocked_overlaps(&nodes, &[(0, 1), (0, 2)]);

    assert_eq!(
        pairs,
        [
            overlap("02", "03", &["src/a.rs", "src/b.rs"]),
            overlap("02", "04", &["docs/x.md"]),
        ]
    );
}

#[test]
fn a_blocker_cycle_does_not_hide_an_overlap_outside_it() {
    let nodes = nodes_owning(&["01", "02", "03"], &["src/a.rs"]);

    let pairs = find_unblocked_overlaps(&nodes, &[(0, 1), (1, 0)]);

    assert_eq!(
        pairs,
        [
            overlap("01", "03", &["src/a.rs"]),
            overlap("02", "03", &["src/a.rs"]),
        ]
    );
}

#[test]
fn the_evidence_of_1_owner_or_1_task_is_singular() {
    let evidence = |found: ResourceEvidence| classify_resource(&found).causes[0].evidence.clone();
    let alone = ResourceEvidence {
        synthetic: Some(ResourceCause::ExclusiveTask),
        ..file(1)
    };
    let in_chain = ResourceEvidence {
        in_serial_chain: true,
        ..file(1)
    };
    let over_a_child = ResourceEvidence {
        overlaps_narrower_child: true,
        ..folder(1)
    };

    assert_eq!(evidence(alone), "1 task");
    assert_eq!(evidence(file(1)), "1 owner");
    assert_eq!(evidence(file(2)), "2 owners");
    assert!(evidence(in_chain).starts_with("1 owner; "));
    assert!(evidence(over_a_child).starts_with("1 owner of the folder; "));
}
