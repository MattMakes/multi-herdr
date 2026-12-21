use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ResourceCause {
    ExclusiveTask,
    SharedCheckout,
    AppendCollision,
    OwnTooWide,
    SerialChain,
    SharedEdit,
}

pub fn remedy(cause: ResourceCause) -> &'static str {
    match cause {
        ResourceCause::ExclusiveTask => {
            "Drop Parallel: no (parallel=0), or give the task a narrow Own list."
        }
        ResourceCause::SharedCheckout => {
            "Use isolated or grouped task worktrees unless large assets require shared checkout."
        }
        ResourceCause::AppendCollision => "Use fragments: 1 new file per task, merged at release.",
        ResourceCause::OwnTooWide => "Narrow Own to the exact files each task changes.",
        ResourceCause::SerialChain => {
            "Break it down first, or put a contract in front of it, before the tasks that need it."
        }
        ResourceCause::SharedEdit => "Split the file, or run 1 task first.",
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct RuntimeDiffs {
    pub total_changed_per_task: Vec<u64>,
    pub changed_in_folder_per_task: Vec<u64>,
    pub lines_changed_in_file_per_task: Vec<u64>,
    pub lines_deleted_in_file_per_task: Vec<u64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ResourceEvidence {
    pub path: String,
    pub synthetic: Option<ResourceCause>,
    pub is_folder: bool,
    pub distinct_owners: usize,
    pub overlaps_narrower_child: bool,
    pub in_serial_chain: bool,
    pub own_path_counts: Vec<u64>,
    pub runtime_diffs: Option<RuntimeDiffs>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CauseMatch {
    pub cause: ResourceCause,
    pub evidence: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Classification {
    pub primary: ResourceCause,
    pub remedy: &'static str,
    pub causes: Vec<CauseMatch>,
}

pub fn classify_resource(evidence: &ResourceEvidence) -> Classification {
    let primary = evidence.synthetic.unwrap_or(ResourceCause::SharedEdit);
    Classification {
        primary,
        remedy: remedy(primary),
        causes: vec![CauseMatch {
            cause: primary,
            evidence: format!("{} tasks", evidence.distinct_owners),
        }],
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ContentionNode {
    pub id: String,
    pub own: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ChainLink {
    pub blocker: String,
    pub blocked: String,
    pub shared_paths: Vec<String>,
    pub wait_s: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SerialChain {
    pub node_ids: Vec<String>,
    pub links: Vec<ChainLink>,
    pub total_wait_s: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct SerialChainsResult {
    pub chains: Vec<SerialChain>,
    pub plain_chains: usize,
}

pub fn find_serial_chains(
    _nodes: &[ContentionNode],
    _edges: &[(usize, usize, u64)],
) -> SerialChainsResult {
    SerialChainsResult::default()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OverlapPair {
    pub first: String,
    pub second: String,
    pub paths: Vec<String>,
}

pub fn find_unblocked_overlaps(
    _nodes: &[ContentionNode],
    _edges: &[(usize, usize)],
) -> Vec<OverlapPair> {
    Vec::new()
}
