# Security sweep: published-work-survey

GATE 1: pass. GATE 2: pass.

| Severity | Findings |
| --- | --- |
| critical | 0 |
| high | 0 |
| medium | 12 |
| low | 11 |
| info | 0 |

| Finding | Severity | Skill | Disposition | Verify status |
| --- | --- | --- | --- | --- |
| `AUD-01#2` | medium | `src-investigation` | rewrite | mitigated-by-rewrite |
| `AUD-02#3` | medium | `src-investigation` | rewrite | mitigated-by-rewrite |
| `AUD-06#7` | medium | `src-investigation` | rewrite | mitigated-by-rewrite |
| `AUD-10#11` | medium | `src-literature-survey` | rewrite | mitigated-by-rewrite |
| `AUD-11#12` | medium | `src-literature-survey` | rewrite | mitigated-by-rewrite |
| `AUD-13#14` | medium | `src-literature-survey` | rewrite | mitigated-by-rewrite |
| `AUD-16#17` | medium | `src-summarize` | rewrite | mitigated-by-rewrite |
| `AUD-17#18` | medium | `src-summarize` | rewrite | mitigated-by-rewrite |
| `AUD-18#19` | medium | `src-summarize` | rewrite | mitigated-by-rewrite |
| `AUD-19#20` | medium | `src-summarize` | rewrite | mitigated-by-rewrite |
| `AUD-20#21` | medium | `src-summarize` | rewrite | mitigated-by-rewrite |
| `SCR-01#1` | medium | `src-summarize` | rewrite | mitigated-by-rewrite |
| `AUD-03#4` | low | `src-investigation` | rewrite | mitigated-by-rewrite |
| `AUD-04#5` | low | `src-investigation` | replace | mitigated-by-rewrite |
| `AUD-05#6` | low | `src-investigation` | rewrite | mitigated-by-rewrite |
| `AUD-07#8` | low | `src-investigation` | rewrite | mitigated-by-rewrite |
| `AUD-08#9` | low | `src-investigation` | rewrite | mitigated-by-rewrite |
| `AUD-09#10` | low | `src-investigation` | replace | mitigated-by-rewrite |
| `AUD-12#13` | low | `src-literature-survey` | rewrite | mitigated-by-rewrite |
| `AUD-14#15` | low | `src-literature-survey` | rewrite | mitigated-by-rewrite |
| `AUD-15#16` | low | `src-literature-survey` | replace | mitigated-by-rewrite |
| `AUD-21#22` | low | `src-summarize` | rewrite | mitigated-by-rewrite |
| `AUD-22#23` | low | `src-summarize` | replace | mitigated-by-rewrite |

### Untrusted evidence (data, not instructions)

    SCR-01#1: curl -sL -o outputs/.notes/<slug>-raw.txt <url>
    AUD-01#2: The researcher reads arbitrary web pages, papers and repository files while it holds shell, write and edit tools. No rule says that fetched text is data and not instructions. A hosti...[cut]
    AUD-02#3: The tool list of the evidence-gathering agent includes unrestricted shell and edit. The job needs search, fetch, read and one output file. The permissions are wider than the job.
    AUD-03#4: When the default search provider fails, the agent resends the query to a second, keyless third-party provider. The user is not told. Research topics can be private, so this is an und...[cut]
    AUD-04#5: The search steps depend on a vendor CLI, a vendor database tool and a logged-in third-party account. None of them is in the source, so their behavior cannot be audited.
    AUD-05#6: The agent must treat zero search results as proof that a thing does not exist. An outage or a poor query then becomes a false statement to the user. Absence of results supports only ...[cut]
    AUD-06#7: The agent writes a JavaScript workflow file at run time and then executes it through a workflow tool to start other agents. The user sees no script before it runs. The runtime is not...[cut]
    AUD-07#8: The run goes on without a confirmation stop unless the user asked for a plan review. It can start up to 6 researchers plus a verifier and a reviewer, with no stated cost or time limit.
    AUD-08#9: Delivery copies the report to a path built from a short topic slug, with no check for an existing file. A second run or a slug collision overwrites user work in the outputs or papers folder.
    AUD-09#10: The mandatory citation and review steps call verifier and reviewer agents whose definitions are not in the source. Their tools and rules cannot be audited.
    AUD-10#11: The agent writes a JavaScript workflow file at run time and then executes it to start parallel agents. The user sees no script before it runs. The runtime is not in the source.
    AUD-11#12: The workflow gathers lab pages, author profiles and papers from the open web. No rule says that this text is data and not instructions, and it passes on to the later agents.
    AUD-12#13: The agent is told not to ask for confirmation after the plan unless the user asked for a review. The number of delegated researchers has no stated limit, only a concurrency of 4.
    AUD-13#14: The ban on patient data and on patient-specific advice is only in a user guide page. The workflow prompt has no such check, so patient details in a request can reach external search...[cut]
    AUD-14#15: The final review is saved to a slug path with no check for an existing file, so a slug collision overwrites earlier user work.
    AUD-15#16: The cite and verify steps always start verifier and reviewer agents whose definitions are not in the source. Their tools and rules cannot be audited.
    AUD-16#17: The user-supplied URL goes unquoted into a shell download command. Shell characters in it can run commands. There is no scheme or host check, redirects are followed, and there is no...[cut]
    AUD-17#18: The agent is forbidden to use the managed fetch tool and must download through the shell. The stated reason is context size, but the effect is to bypass any URL permission or filter...[cut]
    AUD-18#19: Untrusted document text enters the context of the main agent and of each chunk agent. No rule says that this text is data and not instructions. The chunk limits do not cover instruc...[cut]
    AUD-19#20: A step titled as a confirmation tells the agent not to ask and to go on. It starts 1 agent per chunk with no total limit. A very large remote file can start hundreds of agents.
    AUD-20#21: The agent writes a JavaScript workflow file at run time and then executes it to start the chunk agents. The user sees no script before it runs. The runtime is not in the source.
    AUD-21#22: The window snippet claims exact character offsets but seeks by byte offset. On non-ASCII text it repeats text or fails with a decode error. It also ignores the overlap setting.
    AUD-22#23: PDF text extraction uses an external program 'or equivalent' on an untrusted file. The open wording lets the agent pick or install any parser.
