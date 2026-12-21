# Sources

This file traces each research delta and each number of the references to its source. The report is "Shape proposes; history and behaviour decide" (version 2, corrected on 2026-12-20). Claim ids such as `RH 9` name a row of the claims table of 1 research thread: AL ai-loop-gaming, CL clones, FP fp-founders, MM modularity-metrics, RH responsibility-history, SE substitutability-effects, TS top-of-stack.

The mark of each row:

- `read`: the report links the source with no dagger, or names it, and the researchers fetched and read it.
- `cited from memory`: the report puts a dagger after the link. The researchers did not open the page.
- `not verified`: the report marks the claim "(not verified)": the source was unreachable, no source supports it, or nobody searched.
- `findings only`: a research thread found the source, and the report does not cite it.
- `unsourced`: neither the report nor a thread gives a source. It is a design default or an inference of this skill.

When a row has more than 1 mark, it shows the weakest.

## Research deltas

| id | delta | claims | source | mark |
|---|---|---|---|---|
| D1 | Check that no test file changed; keep "never edit a test" | AL 16, 28, 31; AL N3 | [ImpossibleBench](https://arxiv.org/html/2510.20270v1); [FreshBrew](https://arxiv.org/pdf/2510.04852); EvilGenie, arXiv 2511.21654 | read |
| D2 | Keep "leave" and "flag for the human" as good outcomes | AL 16 | [ImpossibleBench](https://arxiv.org/html/2510.20270v1) | read |
| D3 | Guard row for a body that became empty or a stub | AL 29 | [SWE-Refactor](https://arxiv.org/html/2602.03712v1) | read |
| D4 | No single score; located findings | AL 30, 43 | [Hagatulah et al.](https://arxiv.org/pdf/2610.33343) | read |
| D5 | 1 candidate type and 1 location in each packet | AL 15; AL N2 | [Liu et al.](https://arxiv.org/html/2411.04444v1); CodeTaste, arXiv 2603.04177 | findings only |
| D6 | Name the refactoring before the edit | AL 15, 20; AL N2 | [Liu et al.](https://arxiv.org/html/2411.04444v1); CodeTaste, arXiv 2603.04177 | findings only |
| D7 | Apply a rust-analyzer assist (deferred) | AL 20; AL N1 | [Liu et al.](https://arxiv.org/html/2411.04444v1); RustRefactor, arXiv 2611.29321 | read |
| D8 | Read the M3 signature buckets before a new helper | AL 24, 26 | [RepoReuse](https://arxiv.org/pdf/2609.35357); [AGENTS.md evaluation](https://arxiv.org/html/2602.11988v1) | read |
| D9 | Compare the ranking with a line-count ranking | AL 2 | [Borg et al. 2024](https://arxiv.org/html/2401.13407v1) (vendor) | read |
| D10 | State the limits of the evidence | AL 24, 30, 37; RH 11, 12, 13; SE 16 to 20 | [CodeShovel](https://www.cs.ubc.ca/~rtholmes/papers/icse_2021_grund.pdf); [HistoryFinder](https://arxiv.org/html/2507.14716v1); [Maddox et al.](https://lab-design.github.io/papers/FSE-18/fse18.pdf) | read |
| D11 | Label `pass_through`, single-caller counts and the 2-caller exemption as inference | AL 32; MM 54; TS 32 | [Packwerk retrospective](https://shopify.engineering/a-packwerk-retrospective); no source tests the gaming rows | not verified |
| D12 | M1 bands borrowed from BigCloneBench, not calibrated | CL 2, 3, 4, 5 | [SourcererCC](https://ar5iv.arxiv.org/html/1512.06448) | not verified |
| D13 | Test functions are not in the M1 population | CL 17 | [Tsantalis et al.](https://bibbase.org/network/publication/tsantalis-mazinanian-krishnan-assessingtherefactorabilityofsoftwareclones-2015) (abstract only) | read |
| D14 | Compare tests only with tests (deferred) | CL 17; CL N | Pizzolotto 2022 | read |
| D15 | Candidate type `per-type-copy` | CL N | Pizzolotto 2022 | read |
| D16 | Wrangler 0.8 for `template_ratio`; hole split unvalidated | CL 15, 16, 18, 20 | [Bulychev & Minea](https://clonedigger.sourceforge.net/duplicate_code_detection_bulychev_minea.pdf); [Li & Thompson](https://www.cs.kent.ac.uk/pubs/2010/2975/content.pdf) | not verified |
| D17 | H5 containment test as a reimplementation signal | CL 38 | [RepoReuse](https://arxiv.org/pdf/2609.35357) | read |
| D18 | Reading `diverged-twin` | CL 27, 28, 29, 30 | [Juergens et al.](https://arxiv.org/pdf/1701.05472); [Mondal et al. 2016](https://clones.usask.ca/pubfiles/articles/MMondalHarmfulnessSQJ2016.pdf); [Wagner et al.](https://arxiv.org/pdf/1611.08005) | read |
| D19 | `young-twin` is the most common reading | CL 25, 32; CL N | [Kim et al.](https://dada.cs.washington.edu/research/tr/2005/04/UW-CSE-05-04-01.pdf); [Mondal et al. 2014](https://www.cs.usask.ca/~croy/papers/2014/MondalCSMRWCRE2014CloneRefactoring.pdf); Göde & Koschke 2011 (abstract only) | read |
| D20 | Report tie-break: same file, then smaller functions | CL 17, 31 | [Tsantalis et al.](https://bibbase.org/network/publication/tsantalis-mazinanian-krishnan-assessingtherefactorabilityofsoftwareclones-2015); [CREC](https://arxiv.org/pdf/1807.11184) | read |
| D21 | 33% to 71% beneficial clones; 64% to 69% not removable | CL 24, 25, 26 | [Kapser & Godfrey](https://cormack.uwaterloo.ca/~migod/papers/2008/emse08-ClonePatterns.pdf); [Kim et al.](https://dada.cs.washington.edu/research/tr/2005/04/UW-CSE-05-04-01.pdf); [Rahman et al.](https://microsoft.com/en-us/research/wp-content/uploads/2016/02/rahman2010cws.pdf) | read |
| D22 | jscpd, similarity-rs and PMD CPD as optional cross-checks | CL 7, 8, 10 | [jscpd](https://github.com/kucherenko/jscpd); [mizchi/similarity](https://github.com/mizchi/similarity); [PMD CPD](https://docs.pmd-code.org/latest/pmd_userdocs_cpd.html) | read |
| D23 | H7: `pure` is no direct effect found; a property test finds a counterexample or none | FP 30, 32, 33; SE 10, 11, 13; CL 22, 23 | [SEP on Church](https://plato.stanford.edu/entrieS/church/supplementA.html); [Söndergaard & Sestoft](https://www.cs.tufts.edu/%7Enr/cs257/archive/peter-sestoft/ref-trans.pdf); [Hypothesis](https://hypothesis.readthedocs.io/en/latest/stateful.html); [fast-check](https://fast-check.dev/docs/advanced/model-based-testing/) | read |
| D24 | M3 flattens tuple parameters | FP 25 | [Rittri](https://www.cambridge.org/core/journals/journal-of-functional-programming/article/using-types-as-search-keys-in-function-libraries/BA56BB3061DB73396847E37048544E19); [Runciman & Toyn](https://www.cambridge.org/core/journals/journal-of-functional-programming/article/retrieving-reusable-software-components-by-polymorphic-type/A7B301B2E32F01136F9EC29DD70B0881) | read |
| D25 | M1 `alpha_equal` flag | FP 34, 35, 36 | [Maziarz et al.](https://www.microsoft.com/en-us/research/publication/hashing-modulo-alpha-equivalence-2/); [Unison](https://unison-lang.org/docs/the-big-idea) | read |
| D26 | Sameness ladder; never print "equivalent" | FP 30, 36 | [SEP on Church](https://plato.stanford.edu/entrieS/church/supplementA.html); rung 4 has no citation | not verified |
| D27 | Each functional rule has an evidence label | FP 37 to 42, 53 to 55, 59, 60 | [Uesbeck et al.](https://oasis.library.unlv.edu/compsci_fac_articles/6/); [Mehlhorn & Hanenberg](https://conf.researchr.org/details/icse-2022/icse-2022-papers/54/Imperative-versus-Declarative-Collection-Processing-An-RCT-on-the-Understandability-); [Salvaneschi et al.](https://sarahnadi.org/assets/pdf/pubs/SalvaneschiTSE17.pdf); [Lucas et al.](https://sol.sbc.org.br/index.php/sbes/article/view/9253); [Wlaschin](https://fsharpforfunandprofit.com/posts/against-railway-oriented-programming/); [Haskell wiki](https://wiki.haskell.org/Pointfree) | read |
| D28 | Rule "a pure core and an effectful edge" | FP 56, 64, 65 | [Bernhardt](https://www.destroyallsoftware.com/talks/boundaries); [Carmack](https://www.gamedeveloper.com/programming/in-depth-functional-programming-in-c-); [Meijer](https://queue.acm.org/detail.cfm?id=2611829) | not verified |
| D29 | Rule "1 application context type" | FP 49, 57; TS 4 | [FP Complete](https://tech.fpcomplete.com/blog/2017/06/readert-design-pattern); [Wadler 1992](https://www.classes.cs.uchicago.edu/archive/2023/fall/22300-1/notes/monads/the-essence-of-functional-programming.pdf) | read |
| D30 | Rule "a shared wrapper for a cross-cutting concern" | FP 58; FP N1; TS 4 | [Wadler 1992](https://www.classes.cs.uchicago.edu/archive/2023/fall/22300-1/notes/monads/the-essence-of-functional-programming.pdf) | read |
| D31 | Wlaschin's exceptions to typed failures | FP 53, 54 | [Wlaschin](https://fsharpforfunandprofit.com/posts/against-railway-oriented-programming/) | read |
| D32 | No operator-trait overload with a non-arithmetic meaning (inference) | FP 43, 48, 61 | [Haskell wiki](https://wiki.haskell.org/Pointfree); [Czaplicki](https://gist.github.com/evancz/769bba8abb9ddc3bf81d69fa80cc76b1) | read |
| D33 | Do not cite language-level defect studies | FP N2 | [Berger et al.](https://arxiv.org/abs/1901.10220) | read |
| D34 | Remove "a functional pattern is usually better" (deferred) | FP 52 | [Hickey](https://github.com/matthiasn/talk-transcripts/blob/master/Hickey_Rich/SimpleMadeEasy.md); the claim is unsupported | not verified |
| D35 | `entangled` is a question; 3 helpers is inference | MM 52, 53 | [Ousterhout and Martin](https://github.com/johnousterhout/aposd-vs-clean-code) | not verified |
| D36 | Read each count beside size and rank | MM 29, 30, 31, 33, 38 | [Tahir et al.](https://arxiv.org/pdf/2106.04687); [Landman et al.](https://homepages.cwi.nl/~jurgenv/papers/JSEP-2015.pdf); [Sjøberg et al.](https://cms.simula.no/sites/default/files/publications/Simula.simula.1460.pdf); [Peitek et al.](https://www.se.cs.uni-saarland.de/publications/docs/PAP+21.pdf) | read |
| D37 | No validated depth metric; cargo-coupling unsourced | MM 40, 41, 42, 44 | [cargo-coupling](https://docs.rs/cargo-coupling/0.2.1/src/cargo_coupling/aposd.rs.html); [Bouwers et al.](https://research.tudelft.nl/files/145936870/icsme2014_bouwers.pdf) | not verified |
| D38 | M5 provenance: Fowler, Metz, Ruff FBT003, Clippy default 3 | MM 11, 56; RH 23, 24, 25 | [Fowler](https://martinfowler.com/bliki/FlagArgument.html); [Metz](https://sandimetz.com/blog/2016/1/20/the-wrong-abstraction); [Ruff](https://docs.astral.sh/ruff/rules/); [Clippy](https://rust-lang.github.io/rust-clippy/master/index.html) | cited from memory |
| D39 | Liskov exception rule and extra methods | MM 13, 15 | [Liskov & Wing 1994](https://www.cs.columbia.edu/~wing/publications/LiskovWing94.pdf) | read |
| D40 | An M4 split is a nomination; 19% to 28% precision | MM 25, 36; RH 19, 20 | [Radjenovic et al.](https://gup.ub.gu.se/file/127150); [Charalampidou et al.](https://pure.rug.nl/ws/files/66517165/60398126_4130218_charalampidou2017tse.pdf) | read |
| D41 | Cite *Refactoring* chapter 3 for smells (deferred) | MM 10 | [Refactoring catalog](https://refactoring.com/catalog/) | cited from memory |
| D42 | H1 parse per version; `--follow` follows 1 path | RH 11, 12, 13 | [CodeShovel](https://www.cs.ubc.ca/~rtholmes/papers/icse_2021_grund.pdf); [HistoryFinder](https://arxiv.org/html/2507.14716v1) | read |
| D43 | Skip commits over 30 source files | RH 1, 3; RH N | [Zimmermann et al.](https://www.st.uni-trier.de/diehl/pubs/icse04.pdf); [code-maat](https://github.com/adamtornhill/code-maat); Moonen 2016 (named as "mining guidelines") | read |
| D44 | Test files are not co-change partners | RH N | Silva et al., JSS 2019 | read |
| D45 | H6 support and confidence with Zimmermann's names | RH 1, 3 | [Zimmermann et al.](https://www.st.uni-trier.de/diehl/pubs/icse04.pdf); [code-maat](https://github.com/adamtornhill/code-maat) | read |
| D46 | H3 confirms at 3 exclusive commits; HIST class level only | RH 8, 9, 15 | [Palomba et al.](https://people.lu.usi.ch/bavotg/papers/ase2013.pdf) | read |
| D47 | Count tangled commits (deferred) | RH N | Herzig & Zeller, MSR 2013 | read |
| D48 | "History evidence weak" | RH 6; RH N | [D'Ambros et al.](https://inf.usi.ch/lanza/Downloads/DAmb2009e.pdf); Kirbas et al., JSEP 2017 | read |
| D49 | Co-change does not draw module boundaries | RH 28, 30, 31 | [Bavota et al.](https://people.lu.usi.ch/bavotg/papers/icse2013_Coupling.pdf); [Beck & Diehl](https://www.st.uni-trier.de/diehl/pubs/esecfse11.pdf) | read |
| D50 | H4 direction and differing effect kinds | SE 19, 21 | [Maddox et al.](https://lab-design.github.io/papers/FSE-18/fse18.pdf) | read |
| D51 | Base-rate line and "no combined score" line | SE 16, 17, 20, 23 | [Maddox et al.](https://lab-design.github.io/papers/FSE-18/fse18.pdf); SE 23 has no source | not verified |
| D52 | M6 direct effects only | RH 26, 27; SE 16, 18 | [Maddox et al.](https://lab-design.github.io/papers/FSE-18/fse18.pdf) | read |
| D53 | Candidate type `override-effects` (deferred) | SE 19, 21 | [Maddox et al.](https://lab-design.github.io/papers/FSE-18/fse18.pdf) | read |
| D54 | Do not cite TypeScript or mypy | SE 3, 4, 5, 6 | [TypeScript](https://www.typescriptlang.org/tsconfig/strictFunctionTypes.html); [mypy](https://mypy.readthedocs.io/en/stable/common_issues.html) | read |
| D55 | Kapser and Godfrey patterns as outcome hints | TS 5; TS N-D | [Kapser & Godfrey](https://cormack.uwaterloo.ca/~migod/papers/2008/emse08-ClonePatterns.pdf) | read |
| D56 | Regular sibling structure; "leave" is good | TS 8, 9, 10 | [Feitelson](https://www.cse.huji.ac.il/~feit/papers/Comp23CACM.pdf) | read |
| D57 | Guard reports hunk count and mean gap | TS 11, 12; TS N-A | [Al-Haque & Johnson](https://drops.dagstuhl.de/storage/00lipics/lipics-vol394-esem2026/LIPIcs.ESEM.2026.3/LIPIcs.ESEM.2026.3.pdf) | read |
| D58 | Next-sibling cost (deferred) | TS 12, 23, 24, 33; TS N-A, N-B | [Al-Haque & Johnson](https://drops.dagstuhl.de/storage/00lipics/lipics-vol394-esem2026/LIPIcs.ESEM.2026.3/LIPIcs.ESEM.2026.3.pdf); [Eaddy et al.](https://thomas-zimmermann.com/publications/files/eaddy-tse-2008.pdf); Passos et al., IEEE TSE 2018 | read |
| D59 | Drop separator tokens before M1 (deferred) | TS 28; TS N-C | the claim row is unsupported; the source is an abstract only | not verified |
| D60 | M6 `error_discarded` (deferred) | TS 19 to 22 | [de Pádua & Shang](https://arxiv.org/abs/1704.00778) | read |
| D61 | M6 `effect_nesting` (deferred) | FP 63 | no source gives a threshold or a validation | unsourced |

## Numbers in the references

| id | numbers | claim | where | source | mark |
|---|---|---|---|---|---|
| N1 | 0.9, 0.7, 0.5 | M1 bands `same`, `gap`, `related` | measurements.md M1 | BigCloneBench categories, via [SourcererCC](https://ar5iv.arxiv.org/html/1512.06448) | not verified |
| N2 | 40 tokens, 0.5 | M1 skips a function under 40 tokens and a pair whose size ratio is under 0.5 | measurements.md M1 | design default of `scripts/config.py` | unsourced |
| N3 | 0.8 | Wrangler's default threshold for the template ratio | measurements.md M2 | [Li & Thompson](https://www.cs.kent.ac.uk/pubs/2010/2975/content.pdf) | read |
| N4 | 0.5 | a `unify` candidate needs an M2 template ratio of 0.5 or over | measurements.md candidate types | design default | unsourced |
| N5 | 30.0% to 67.8% | a short list of existing signatures "doubled self-reuse in 1 benchmark" | measurements.md M3 | [RepoReuse](https://arxiv.org/pdf/2609.35357) | read |
| N6 | 3 | Clippy `fn_params_excessive_bools` default maximum | measurements.md M5 | [Clippy](https://rust-lang.github.io/rust-clippy/master/index.html) | cited from memory |
| N7 | 400 commits | H1 and A6 read at most 400 commits | measurements.md H1, lane-depth.md A6 | design default | unsourced |
| N8 | 0.8 | H1 matches a lost name to a new function with M1 0.8 or over | measurements.md H1 | design default | unsourced |
| N9 | 3 commits | H3 confirms a component with 3 or more exclusive commits | measurements.md H3 | HIST γ = 3, [Palomba et al.](https://people.lu.usi.ch/bavotg/papers/ase2013.pdf) | read |
| N10 | 14 instances | HIST validated the rule on 14 Divergent Change instances in 8 Java projects. The earlier text said 18: that count adds 4 Shotgun Surgery instances, a different smell | measurements.md H3, `scripts/config.py` | [Palomba et al.](https://people.lu.usi.ch/bavotg/papers/ase2013.pdf), RH 9 | read |
| N11 | 80%, 3 | H5 reimplementation: 1 function calls 80% or more of the 3 or more scope functions that the other calls | measurements.md H5 | [RepoReuse](https://arxiv.org/pdf/2609.35357), CL 38 | read |
| N12 | 0.3 | H6 and A6 confidence 0.3 or over | measurements.md H6, lane-depth.md A6 | code-maat minimum coupling 30%, [code-maat](https://github.com/adamtornhill/code-maat) | read |
| N13 | 3 | H6 and A6 support 3 or over; code-maat uses 5 | measurements.md H6, lane-depth.md A6 | design default | unsourced |
| N14 | 0.5 | H6 partners have M1 under 0.5 | measurements.md H6 | design default | unsourced |
| N15 | 30 files | H2, H6 and A6 skip a commit that changes more than 30 source files | measurements.md, lane-depth.md A6 | [code-maat](https://github.com/adamtornhill/code-maat); [Zimmermann et al.](https://www.st.uni-trier.de/diehl/pubs/icse04.pdf) | read |
| N16 | about 8 | the mining guideline of about 8 entities per change set | measurements.md | Moonen 2016, named in the report as "mining guidelines" | read |
| N17 | 20 commits | "history evidence weak" under 20 commits or 1 author | lane-shape.md, `scripts/config.py` | inference of this skill | unsourced |
| N18 | 0.5, 2 | `same-duck` needs H5 0.5 or over and `shared` 2 or over | measurements.md readings | design default | unsourced |
| N19 | 90% | CodeShovel found complete histories for 90% of Java methods | measurements.md limits | [CodeShovel](https://www.cs.ubc.ca/~rtholmes/papers/icse_2021_grund.pdf) | read |
| N20 | about 8% | overriding and overridden Java methods had equal effect sets in about 8% of pairs ("differ in most pairs") | measurements.md limits, `report.py` | [Maddox et al.](https://lab-design.github.io/papers/FSE-18/fse18.pdf) | read |
| N21 | 33% to 71% | sampled clones rated beneficial | measurements.md limits | [Kapser & Godfrey](https://cormack.uwaterloo.ca/~migod/papers/2008/emse08-ClonePatterns.pdf) | read |
| N22 | 64% to 69% | clone genealogies not removable with standard refactorings | measurements.md limits | [Kim et al.](https://dada.cs.washington.edu/research/tr/2005/04/UW-CSE-05-04-01.pdf) | read |
| N23 | 19% to 28% | precision of the best static split detectors (SEMI 18.8%, JDeodorant 28.0%) | SKILL.md, lane-shape.md | [Charalampidou et al.](https://pure.rug.nl/ws/files/66517165/60398126_4130218_charalampidou2017tse.pdf) | read |
| N24 | 0.5 | lane A `shallow`: A3 0.5 or over, or `depth_rank` in the lowest fifth | lane-depth.md | design default | unsourced |
| N25 | 3 helpers | `entangled`: 3 or more private single-caller helpers | measurements.md | inference; no source counts helpers | not verified |
| N26 | 10%, 3 cycles | lane C: at most 3 cycles; within 10% of cycle 1 the fix was not enough | lane-complexity.md | the skill `improve-code-quality` | unsourced |
| N27 | 0.23, 171, 5.2, 16.2 | the Maintainability Index formula | complexity-metrics.md | the documentation of the analyser | unsourced |
| N28 | 0.5% and 2%, 20% and 23%, about 4% | LLM-generated context files lowered task success by about 0.5% and 2% on 2 benchmarks and raised cost by 20% and 23%; developer-written ones raised success about 4% on average | lessons.md | [AGENTS.md evaluation](https://arxiv.org/html/2602.11988v1), AL 25 | read |
| N29 | 2 | `LL merge` takes by default only lessons with `seen` 2 or more | lessons.md, SKILL.md | design choice of this skill | unsourced |
| N30 | 21 to 26 points | an agent that sees a health metric refactors more, adds excess-argument smells and new defects; mechanical splitting as the game of a complexity metric is the inference of the report | lane-complexity.md, SKILL.md | [Hagatulah et al.](https://arxiv.org/pdf/2610.33343), AL 30, 32 | not verified |

The limits of the lesson format (20 words, 12 lines, 5 lessons, `--max` 12) are design limits. They state no fact about code, and they have no source.
