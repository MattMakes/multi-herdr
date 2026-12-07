use anyhow::Result;
use rusqlite::{params, OptionalExtension, Transaction};

use super::model::{
    AppliesWhen, Citation, CitationKind, MemoryContent, MemoryStatus, PrincipleOrigin,
    ProposalInput,
};
use super::store::{insert_citation, insert_memory};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeedPrinciple {
    pub id: &'static str,
    pub summary: &'static str,
    pub body: &'static str,
    pub applies_context: &'static str,
    pub task_kinds: &'static [&'static str],
    pub languages: &'static [&'static str],
    pub book_title: &'static str,
    pub book_topic: &'static str,
}

const DP: &str = "Design Patterns";
const PP: &str = "The Pragmatic Programmer";
const POSD: &str = "A Philosophy of Software Design";
const CC: &str = "Clean Code";
const CA: &str = "Clean Architecture";

const fn seed(
    id: &'static str,
    book_title: &'static str,
    book_topic: &'static str,
    applies_context: &'static str,
    summary: &'static str,
    body: &'static str,
) -> SeedPrinciple {
    SeedPrinciple {
        id,
        summary,
        body,
        applies_context,
        task_kinds: &[],
        languages: &[],
        book_title,
        book_topic,
    }
}

const SEEDS: &[SeedPrinciple] = &[
    seed(
        "seed-dp-composition-over-inheritance",
        DP,
        "favor object composition over class inheritance",
        "when a type needs behavior that another type already has",
        "Consider building behavior from small parts you hold rather than from a parent type you extend.",
        "A part held as a field can be swapped, tested alone and shared without a deep type tree. Inheritance ties the child to every detail of the parent. Weigh this against the cost of the extra wiring.",
    ),
    seed(
        "seed-dp-program-to-an-interface",
        DP,
        "program to an interface, not an implementation",
        "when code calls a collaborator that could have more than one implementation",
        "Consider depending on the narrow set of operations you use rather than on one concrete type.",
        "Callers that name only the operations they need keep working when the concrete type changes. Add the interface when a second implementation or a test double is real, not in advance.",
    ),
    seed(
        "seed-dp-encapsulate-what-varies",
        DP,
        "encapsulate the concept that varies",
        "when one part of a design changes more often than the parts around it",
        "Consider putting the part that changes often behind its own boundary.",
        "Find the axis of change and give it a home, so that a change touches one place. The stable code around it then does not move each time the varying part does.",
    ),
    seed(
        "seed-dp-strategy-for-interchangeable-behavior",
        DP,
        "the Strategy pattern",
        "when code picks one of several algorithms or policies at run time",
        "Consider passing the varying algorithm in as a value instead of branching on a flag in many places.",
        "A policy passed in as a value keeps each variant in one place and lets a caller add a variant without editing the branch. A small fixed set of cases can stay a plain match.",
    ),
    seed(
        "seed-dp-adapter-at-third-party-boundaries",
        DP,
        "the Adapter pattern",
        "when code calls a third-party library or an external service",
        "Consider wrapping a third-party interface in a thin adapter shaped for your own code.",
        "The adapter keeps the vendor's names and quirks at one edge. Your code then speaks its own terms, and a replacement or an upgrade of the vendor touches one file.",
    ),
    seed(
        "seed-dp-state-objects-for-modes",
        DP,
        "the State pattern",
        "when an object changes behavior across many methods depending on its current mode",
        "Consider making each mode its own type when the same mode check repeats across many methods.",
        "When each method branches on the same mode, the rules of one mode spread over the whole type. A type per mode keeps the rules of a mode and its transitions together. An enum with exhaustive matches can serve the same goal.",
    ),
    seed(
        "seed-pp-orthogonality",
        PP,
        "orthogonality",
        "when 2 components change for different reasons",
        "Consider keeping components independent, so a change to one does not ripple into the other.",
        "Components that share no hidden assumptions can be changed, tested and replaced alone. Look for a change that forces edits in unrelated places, and treat it as a sign of coupling.",
    ),
    seed(
        "seed-pp-tracer-bullets",
        PP,
        "tracer bullets",
        "when a new feature crosses several layers whose fit is still unknown",
        "Consider building a thin path through every layer first, then thickening it.",
        "A thin end-to-end path shows early whether the layers fit and gives a working base to extend. It differs from a throwaway prototype: the path is kept and grown.",
    ),
    seed(
        "seed-pp-single-source-of-truth",
        PP,
        "DRY: every piece of knowledge has one authoritative place",
        "when the same fact or rule appears in more than one place",
        "Consider keeping each piece of knowledge in one place, but do not merge code that only looks alike.",
        "Duplicated knowledge drifts apart when only one copy is updated. Two code fragments that look the same but change for different reasons are not duplicated knowledge and can stay separate.",
    ),
    seed(
        "seed-pp-reversibility",
        PP,
        "reversibility",
        "when a decision about a vendor, a store or an architecture is hard to undo",
        "Consider keeping costly decisions easy to reverse until the evidence settles them.",
        "Requirements and tools change. A decision hidden behind a small boundary can be changed later at a known cost. Spend that care on the decisions that are expensive to change, not on every choice.",
    ),
    seed(
        "seed-pp-crash-early",
        PP,
        "crash early",
        "when code finds a state that should be impossible",
        "Consider stopping at once with a clear error when an invariant breaks, instead of continuing with bad data.",
        "Code that continues after an impossible state spreads the damage and hides the cause. A clear early failure names the broken invariant. Input from outside the program is a different case: report it, do not crash.",
    ),
    seed(
        "seed-pp-explicit-contracts",
        PP,
        "design by contract and decoupling",
        "when one module depends on what another module accepts and returns",
        "Consider stating what a module requires and what it promises at its boundary.",
        "Explicit preconditions and postconditions let each side change its insides freely. Encode them in types and tests where possible, so the contract is checked and not only written down.",
    ),
    seed(
        "seed-posd-deep-modules",
        POSD,
        "deep modules",
        "when a new module, type or function is added",
        "Consider giving a module a small interface that hides a large amount of work.",
        "A module is worth its interface when it hides more than it exposes. A thin wrapper that only renames calls adds a layer to learn and saves the caller nothing.",
    ),
    seed(
        "seed-posd-information-hiding",
        POSD,
        "information hiding and leakage",
        "when 2 modules both depend on the same design decision",
        "Consider keeping each design decision inside one module so others do not need to know it.",
        "When a format or a rule is known by several modules, a change to it touches all of them. Look for knowledge that leaks across a boundary and pull it into the module that owns it.",
    ),
    seed(
        "seed-posd-pull-complexity-downward",
        POSD,
        "pull complexity downward",
        "when a module could make its callers handle a hard case",
        "Consider handling a hard case inside the module rather than pushing it to every caller.",
        "A module has fewer authors than callers. Absorbing a difficulty once inside it is cheaper than asking each caller to handle it. Do not hide a decision that callers need to make.",
    ),
    seed(
        "seed-posd-define-errors-out-of-existence",
        POSD,
        "define errors out of existence",
        "when an operation has an edge case that callers must special-case",
        "Consider defining an operation so that a common edge case is a normal result, not an error.",
        "Each error a function can return is a case that each caller must handle. When a sensible normal result exists, such as removing an absent key doing nothing, fewer error paths remain to test.",
    ),
    seed(
        "seed-posd-different-layer-different-abstraction",
        POSD,
        "different layer, different abstraction",
        "when a layer passes calls through to the layer below with the same shape",
        "Consider making each layer offer a different abstraction from the layer beneath it.",
        "A layer whose methods mirror the layer below adds a hop and hides nothing. When two adjacent layers look the same, merge them or give the upper one a real job.",
    ),
    seed(
        "seed-posd-design-it-twice",
        POSD,
        "design it twice",
        "when an interface is not trivial and will have many callers",
        "Consider sketching 2 different designs for a non-trivial interface before you pick one.",
        "The first design is rarely the best. Comparing two real alternatives shows the trade-offs and often suggests a third. The cost is small next to living with a poor interface.",
    ),
    seed(
        "seed-cc-small-cohesive-functions",
        CC,
        "small functions at one level of abstraction",
        "when a function mixes high-level steps with low-level detail",
        "Consider keeping a function at one level of abstraction, so it reads as one step of the story.",
        "A function that mixes intent with detail is hard to read and to test. Extract the detail into named helpers when each helper has its own job. Do not split a function only to make it short.",
    ),
    seed(
        "seed-cc-intention-revealing-names",
        CC,
        "intention-revealing names",
        "when a name is chosen for a variable, function, type or module",
        "Consider naming things for what they mean to the reader, not for how they are built.",
        "A good name removes the need to read the body. Use the words of the domain, avoid encodings and abbreviations, and rename when the meaning changes.",
    ),
    seed(
        "seed-cc-explicit-side-effects",
        CC,
        "no hidden side effects",
        "when a function changes state beyond what its name says",
        "Consider making every side effect of a function visible in its name or its signature.",
        "A function that also writes a file or changes a global surprises its caller and breaks tests. Either name the effect or move it to its own call.",
    ),
    seed(
        "seed-cc-command-query-separation",
        CC,
        "command query separation",
        "when a function both returns information and changes state",
        "Consider letting a function either answer a question or change state, but not both.",
        "Mixed functions make a read look harmless when it changes state. Keep the two apart unless an atomic read-and-change is the point of the operation.",
    ),
    seed(
        "seed-cc-few-arguments",
        CC,
        "function arguments",
        "when a function takes many parameters or boolean flags",
        "Consider reducing many parameters, and especially boolean flags, to a small named value.",
        "Long argument lists are easy to call in the wrong order, and a boolean flag usually means the function does two things. Group related values into a type or split the function.",
    ),
    seed(
        "seed-cc-separate-error-handling",
        CC,
        "error handling is one thing",
        "when error handling is woven through the main logic of a function",
        "Consider keeping error handling apart from the main flow so the normal path reads clearly.",
        "When every line is wrapped in error checks, the intent disappears. Propagate errors to one place that decides what to do, and keep the domain flow linear.",
    ),
    seed(
        "seed-ca-dependency-rule",
        CA,
        "the dependency rule",
        "when code adds an import or a dependency between layers",
        "Consider pointing source dependencies inward, toward the domain logic and away from the details.",
        "When the domain imports nothing from the outer layers, those layers can change without touching it. Check new imports for a dependency that points outward.",
    ),
    seed(
        "seed-ca-details-at-the-edge",
        CA,
        "the database, the UI and frameworks are details",
        "when domain code is about to call a database, a UI or a framework directly",
        "Consider treating storage, user interface and frameworks as details kept at the edge of the system.",
        "The rules of the domain outlive the tools that store and show them. Keeping those tools at the edge lets you defer or change them without rewriting the rules.",
    ),
    seed(
        "seed-ca-stable-abstractions",
        CA,
        "the stable abstractions principle",
        "when a module that many others depend on is designed or changed",
        "Consider making modules that many others depend on abstract and slow to change.",
        "A module with many dependents is costly to change, so it should hold stable abstractions rather than volatile detail. Volatile code belongs in modules few others depend on.",
    ),
    seed(
        "seed-ca-testable-domain-core",
        CA,
        "independent testability and deployability",
        "when domain logic can only be tested through a server, a database or a UI",
        "Consider making the domain core testable without the server, the database or the UI.",
        "A core that runs alone gives fast tests and can be reused by another delivery mechanism. A need for heavy setup to test a rule is a sign that a detail leaked into the core.",
    ),
    seed(
        "seed-ca-screaming-architecture",
        CA,
        "screaming architecture",
        "when the top-level layout of a codebase is organized",
        "Consider organizing the top level of a codebase by what the system does, not by the framework it uses.",
        "A reader should learn the purpose of the system from its top-level names. Folders named after framework roles hide the domain and scatter each feature.",
    ),
    seed(
        "seed-ca-humble-object",
        CA,
        "the humble object pattern",
        "when logic sits next to code that is hard to test, such as I/O or a UI",
        "Consider splitting hard-to-test I/O into a thin humble part and moving the logic into a testable part.",
        "The humble part only moves data in and out and needs little testing. The logic part takes plain values and returns plain values, so tests can cover it without the outside world.",
    ),
];

pub fn bundled_seeds() -> &'static [SeedPrinciple] {
    SEEDS
}

pub(super) fn sync_seeds(tx: &Transaction, now: &str) -> Result<()> {
    for seed in bundled_seeds() {
        if !is_loaded(tx, seed.id)? {
            load(tx, seed, now)?;
        }
    }
    Ok(())
}

fn is_loaded(tx: &Transaction, id: &str) -> Result<bool> {
    let found: Option<i64> = tx
        .query_row(
            "SELECT memory_id FROM memories WHERE origin = ?1 AND proposed_by = ?2",
            params![PrincipleOrigin::BookSeed.as_str(), id],
            |r| r.get(0),
        )
        .optional()?;
    Ok(found.is_some())
}

fn load(tx: &Transaction, seed: &SeedPrinciple, now: &str) -> Result<()> {
    let citation = Citation {
        kind: CitationKind::Decision,
        reference: format!("{}: {}", seed.book_title, seed.book_topic),
        cited_at: now.to_string(),
        file_digest: None,
    };
    let memory_id = insert_memory(tx, &proposal(seed), MemoryStatus::SeedPending)?;
    insert_citation(tx, memory_id, &citation)
}

fn proposal(seed: &SeedPrinciple) -> ProposalInput {
    let owned = |list: &[&str]| list.iter().map(|s| s.to_string()).collect();
    ProposalInput {
        content: MemoryContent::Principle {
            origin: PrincipleOrigin::BookSeed,
        },
        applies_when: AppliesWhen {
            project_key: None,
            languages: owned(seed.languages),
            path_globs: Vec::new(),
            task_kinds: owned(seed.task_kinds),
            context: seed.applies_context.to_string(),
        },
        summary: seed.summary.to_string(),
        body: seed.body.to_string(),
        citations: Vec::new(),
        run_id: None,
        task_id: None,
        proposed_by: Some(seed.id.to_string()),
    }
}
