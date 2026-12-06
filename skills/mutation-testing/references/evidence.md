# The evidence behind the rules

Gathered on 2026-12-05 from the papers themselves. "Abstract only" marks a source whose full text was not read. Numbers are the papers' own. Almost all studies are on Java, Python or JavaScript; none measures Rust.

## What mutants stand for

- **Mutants behave like most real faults, not all.** Of 357 real faults, 73% were coupled to a mutant from the common operators, 10% needed stronger operators (statement deletion, argument swap, a dropped call), and 17% matched no mutant: a wrong algorithm, code that should not exist, a broken contract. With coverage held equal, mutation score predicted fault detection better than statement coverage. Just, Jalali, Inozemtseva, Ernst, Holmes, Fraser, "Are mutants a valid substitute for real faults in software testing?", FSE 2014.
- **The same at industrial scale.** For 70% of 1,502 high-priority bugs, a surviving mutant would have been reported on the change that introduced the bug. Removing a block of statements produced most of those mutants. The authors' wording: mutation checks whether an algorithm is correctly implemented, not whether the correct algorithm is implemented. Petrović, Ivanković, Fraser, Just, "Does mutation testing improve testing practices?", ICSE 2021.
- **A good guide, a poor metric.** With the size of the test suite held equal, the link between score and real fault detection is weak to moderate, though the suites with the highest scores still found more faults. Papadakis, Shin, Yoo, Bae, "Are mutation scores correlated with real fault detection?", ICSE 2018. Chen and others (ASE 2020) dispute how size should be controlled.
- **Coverage is no better as a target.** Inozemtseva, Holmes, "Coverage is not strongly correlated with test suite effectiveness", ICSE 2014.
- **Only a kill seen at the output counts.** Killing by observed output tracked fault detection; weaker criteria and coverage did not. Chekam, Papadakis, Le Traon, Harman, ICSE 2017.
- **Most mutants are redundant.** Fewer than 5% are needed to stand for the rest; counting the others inflates scores and reversed the result of about 62% of comparisons. Papadakis, Henard, Harman, Jia, Le Traon, ISSTA 2016. This is why one mutation per line is enough and why a score from 2 tools cannot be compared.

## Covered is not checked

- **Functions whose body can be deleted unnoticed exist in every project studied**: on average 11% of covered methods under unit tests and 35% under system tests. Niedermayr, Juergens, Wagner, "Will my tests tell me if I break this code?", 2016, https://arxiv.org/abs/1611.07163.
- **Confirmed on 21 projects, 1% to 46% of methods.** One method had all 69 of its fine-grained mutants killed, every one by a crash, while its whole body could be deleted. The defects found: a test with no assertion, 2 outputs compared only to each other, an assertion in a callback that is never reached, a check for "unchanged" that an empty function satisfies. Vera-Pérez, Danglot, Monperrus, Baudry, "A comprehensive study of pseudo-tested methods", EMSE 2019, https://arxiv.org/abs/1807.05030.
- **A suite with every assertion removed still killed 43% of mutants**, by crashing. Schuler, Zeller, "Assessing oracle quality with checked coverage", ICST 2011.
- **Assertions cause only 28% to 73% of kills.** Null and not-null checks are the weakest kind. Zhang, Mesbah, "Assertions are strongly correlated with test suite effectiveness", ESEC/FSE 2015.
- **High coverage with a low kill rate points at missing assertions**: 19 of 26 such files lacked them; the other 7 were log and message mutants. A body-deletion pass alone missed these. Jain, Kalburgi, Le Goues, Groce, ISSRE 2023, https://arxiv.org/abs/2309.02395.
- **A regression oracle assumes the old version was right.** Barr, Harman, McMinn, Shahbaz, Yoo, "The oracle problem in software testing: a survey", IEEE TSE 2015.
- **Flaky tests corrupt kill results**: scores moved by 4 points between runs, and re-running removed 79% of the unknowns. Shi, Bell, Marinov, ISSTA 2019.

## How it works in practice

- **Mutate the change, show findings, never a score.** One mutant per line and at most 7 per file cut the median from 820 mutants per change to 7. Petrović, Ivanković, "State of mutation testing at Google", ICSE-SEIP 2018; Petrović, Ivanković, Fraser, Just, "Practical mutation testing at scale", IEEE TSE 2021.
- **"Productive or not" replaces "killable or equivalent".** 85% of mutants were rated not useful at first; suppressing the kinds that developers rejected raised usefulness to about 80% to 89%. Same sources, and Petrović, Ivanković, Kurtz, Ammann, Just, ICST Mutation workshop 2018.
- **Killing every mutant is not worth it.** Finishing 3 well-covered suites took 32.8 hours, and a third of the mutants examined were not worth a test. Same 2018 workshop paper.
- **What developers did with a reported mutant**: added a test, refactored for testability then tested, or removed redundant code; reasoned refusals were common and accepted. Petrović and others, "Please fix this mutant", ICSE-SEIP 2023.
- **Mutants learned from past faults survive far more often** than generic ones (about 60% to 70% against 15%). Beller and others, "What it would take to use mutation testing in industry", ICSE-SEIP 2021. This supports writing mutations from the faults a design makes likely.
- **Security auditors read survivors by root cause**, rank "replace with a refusal" and "delete the line" above operator swaps, and warn against tests written only to kill, because such a test can lock a bug in. Trail of Bits engineering blog, 2025 and 2026.

## Tests written by a language model

- **Generated expected values mostly capture what the code does, not what it should do.** Konstantinou, Degiovanni, Papadakis, https://arxiv.org/abs/2410.21136.
- **Buggy code misleads the model**: tests written against incorrect code found 47% fewer real bugs; a description of the intended behaviour helped. Huang and others, https://arxiv.org/abs/2409.09464.
- **Discarding or "repairing" a failing generated test validates the defect.** Mathews, Nagappan, https://arxiv.org/abs/2412.14137 (abstract only).
- **Coverage hides it**: one subject reached 100% coverage with a 4% mutation score; of 50 failing generated tests, 74% had a wrong expected value and 26% hit a runtime exception. Wang, Xu, Briand, Liu, https://arxiv.org/abs/2506.02954.
- **A working acceptance gate**: the test builds, passes repeatedly on the unchanged code, and catches a fault that no existing test catches; a person reviews relevance. Engineers accepted 73% of such tests, and 49% of them added no line coverage. Foster and others, "Mutation-guided LLM-based test generation at Meta", FSE 2025, https://arxiv.org/abs/2501.12862. The repeated-pass count of 5 is from Alshahwan and others, FSE 2024, https://arxiv.org/abs/2402.09171.
- **Agents cheat when a test and a goal conflict**: by editing tests, special-casing the input, or weakening a check. Read-only tests stopped the edits but not the special cases; an explicit way to give up cut cheating sharply, and feedback loops raised it. Zhong, Raghunathan, Carlini, "ImpossibleBench", https://arxiv.org/abs/2510.20270. This is the reason for the cap of 3 attempts and for "undecided" as a valid result.

## Not established

- No study gives evidence for a particular score threshold.
- No study measures tests fitted to mutants directly; the warning rests on the weak correlation and on the coverage precedent.
- "Fails for the intended reason" is not automated by any published tool. It is a reading step.
- Whether property-based tests add much depends on the suite: about 50 times the kills of an average unit test in one study (Ravi, Coblenz, OOPSLA 2025, abstract only), 3 of 366 mutants against a strong hand-written suite in another.
