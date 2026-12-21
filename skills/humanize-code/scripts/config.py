MIN_TOKENS = 40
MIN_SIZE_RATIO = 0.5
BANDS = (("same", 0.9), ("gap", 0.7), ("related", 0.5))
UNIFY_BANDS = ("same", "gap")
UNIFY_FLOOR = min(dict(BANDS)[name] for name in UNIFY_BANDS)
UNIFY_MIN_TEMPLATE_RATIO = 0.5
TEMPLATE_RATIO_REFERENCE = 0.8
FAMILY_MIN_FUNCTIONS = 3
SPLIT_MIN_COMPONENTS = 2
SPLIT_MIN_STATEMENTS = 3
ENTANGLED_MIN_HELPERS = 3
RENAME_MIN_SIMILARITY = 0.8
DEFAULT_MAX_COMMITS = 400
DEFAULT_TOP = 20
SAME_DUCK_MIN_SHARED = 2
SAME_DUCK_MIN_CALLEE_OVERLAP = 0.5
SPLIT_CONFIRM_MIN_COMMITS = 3
HIDDEN_MIN_SHARED = 3
HIDDEN_MIN_CONFIDENCE = 0.3
WIDE_COMMIT_FILES = 30
HISTORY_WEAK_MIN_COMMITS = 20
HIDDEN_MAX_SIMILARITY = 0.5
HIDDEN_TOP = 3
REIMPLEMENT_MIN_CALLEES = 3
REIMPLEMENT_MIN_SHARE = 0.8

EFFECT_PATTERNS = {
    "fs": [["fs", "::"], ["File", "::"], ["OpenOptions"]],
    "net": [["net", "::"], ["TcpStream"], ["TcpListener"], ["UdpSocket"], ["UnixStream"], ["UnixListener"], ["ureq", "::"]],
    "process": [["process", "::"], ["Command", "::"]],
    "env": [["env", "::"]],
    "time": [["Instant", "::", "now"], ["SystemTime", "::", "now"], ["Utc", "::", "now"], ["Local", "::", "now"], ["sleep", "("]],
    "random": [["rand", "::"], ["thread_rng"], ["OsRng"]],
    "stdio": [["println", "!"], ["print", "!"], ["eprintln", "!"], ["eprint", "!"], ["dbg", "!"], ["stdin", "("], ["stdout", "("], ["stderr", "("]],
    "panic": [[".", "unwrap", "("], [".", "expect", "("], ["panic", "!"], ["unreachable", "!"]],
    "fallible": [["?"]],
    "async": [[".", "await"], ["async"]],
    "unsafe": [["unsafe"]],
    "lock": [[".", "lock", "("], [".", "try_lock", "("], ["Mutex", "::"], ["RwLock", "::"]],
}
PURE_EFFECTS = {"fallible"}

READINGS = [
    {
        "reading": "same-duck",
        "type": "unify",
        "tier": "history",
        "rule": "effects equal, callee overlap 0.5 or over, shared 2 or over",
        "outcome": "extract fully",
    },
    {
        "reading": "battery-duck",
        "type": "unify",
        "tier": "history",
        "rule": "effects not equal or callee overlap under 0.5, and only_a + only_b over shared",
        "outcome": "leave separate, or extract the common core and keep the effect at the edge",
    },
    {
        "reading": "diverged-twin",
        "type": "unify",
        "tier": "history",
        "rule": "a commit changed 1 copy and not the other after both existed, and M1 dropped across that commit",
        "outcome": "flag for the human: a possible missed fix in the other copy",
    },
    {
        "reading": "young-twin",
        "type": "unify",
        "tier": "low",
        "rule": "no history evidence in either direction",
        "outcome": "low priority; judge by M2 only",
    },
    {
        "reading": "two-jobs",
        "type": "split",
        "tier": "history",
        "rule": "2 or more components each have 3 or more exclusive commits (H3)",
        "outcome": "split",
    },
    {
        "reading": "two-shapes",
        "type": "split",
        "tier": "low",
        "rule": "split not confirmed by H3",
        "outcome": "weak; split only when the names of the parts are obvious",
    },
    {
        "reading": "flag-switch",
        "type": "flag",
        "tier": "static",
        "rule": "1 or more literal call sites",
        "outcome": "split by behaviour, or keep and record why",
    },
    {
        "reading": "flag-variable",
        "type": "flag",
        "tier": "low",
        "rule": "no literal call site",
        "outcome": "keep unless the callers pick the value from a constant",
    },
    {
        "reading": "hidden-duplicate",
        "type": "hidden_partner",
        "tier": "history",
        "rule": "M1 under 0.5, and support 3 or over with confidence 0.3 or over in 1 direction (H6), or a reimplementation signal, which alone is static evidence",
        "outcome": "look for one piece of knowledge in 2 shapes",
    },
    {
        "reading": "entangled",
        "type": "entangled",
        "tier": "static",
        "rule": "a pub function with 3 or more private single-caller helpers",
        "outcome": "read the helpers with their caller; inline those you cannot understand alone",
    },
    {
        "reading": "forwarder",
        "type": "pass_through",
        "tier": "static",
        "rule": "the body is 1 forwarding call",
        "outcome": "remove, unless it reads a private field, or carries a convention and has 2 or more callers",
    },
    {
        "reading": "per-type-copy",
        "type": "per-type-copy",
        "tier": "static",
        "rule": "the same trait method in 2 or more impl blocks, with holes that are only type names",
        "outcome": "a generic impl, a blanket impl or macro_rules!, or leave and record the link",
    },
]
TIER_ORDER = ("history", "static", "low")

NOTES = [
    "Calls are resolved without types: self.f(), Type::f(), module::f() and f() reach a function. x.f() reaches none, and the caller count of each method f is then unknown.",
    "sweep1 counts callers in the scope only. sweep2 counts the callers of a pass_through candidate in the whole workspace.",
    "Effects are direct only: a call to a function with an effect does not add that effect.",
    "Test functions are measured but are never candidates, never count as callers and are not in the M1 comparison population.",
    "M1 bands are borrowed from BigCloneBench categories. They are not calibrated for this ratio.",
    "M2 template ratio: Wrangler uses 0.8 by default. The split into data and structural holes is not validated.",
    "pass_through, the single-caller helper counts and the exemption for 2 or more callers are inference. No study tests them.",
]
HISTORY_NOTES = [
    "git log --follow follows 1 path only: a function that moved from another file loses its earlier history.",
    f"H2 and H6 skip a commit that changes more than {WIDE_COMMIT_FILES} source files (code-maat, Zimmermann). A limit of about 8 is an open question.",
    "H3: HIST validated the split rule at class level only, on 14 Divergent Change instances in 8 Java projects. The rule for blocks of 1 function is not validated.",
    "H6 support and confidence are the measures of Zimmermann. Co-change finds hidden coupling. It does not draw module boundaries.",
]
WEAK_HISTORY_NOTE = (
    f"history evidence weak: the target file has fewer than {HISTORY_WEAK_MIN_COMMITS} commits or 1 author, "
    "so history readings rank as static. The limit of 20 is inference."
)

THRESHOLDS = {
    "min_tokens": MIN_TOKENS,
    "min_size_ratio": MIN_SIZE_RATIO,
    "bands": dict(BANDS),
    "unify_min_template_ratio": UNIFY_MIN_TEMPLATE_RATIO,
    "template_ratio_reference": TEMPLATE_RATIO_REFERENCE,
    "family_min_functions": FAMILY_MIN_FUNCTIONS,
    "split_min_components": SPLIT_MIN_COMPONENTS,
    "split_min_statements": SPLIT_MIN_STATEMENTS,
    "entangled_min_helpers": ENTANGLED_MIN_HELPERS,
    "rename_min_similarity": RENAME_MIN_SIMILARITY,
    "same_duck_min_shared": SAME_DUCK_MIN_SHARED,
    "same_duck_min_callee_overlap": SAME_DUCK_MIN_CALLEE_OVERLAP,
    "split_confirm_min_commits": SPLIT_CONFIRM_MIN_COMMITS,
    "hidden_min_shared": HIDDEN_MIN_SHARED,
    "hidden_min_confidence": HIDDEN_MIN_CONFIDENCE,
    "wide_commit_files": WIDE_COMMIT_FILES,
    "history_weak_min_commits": HISTORY_WEAK_MIN_COMMITS,
    "hidden_max_similarity": HIDDEN_MAX_SIMILARITY,
    "hidden_top": HIDDEN_TOP,
    "reimplement_min_callees": REIMPLEMENT_MIN_CALLEES,
    "reimplement_min_share": REIMPLEMENT_MIN_SHARE,
}
