# Security sweep: research-critique

GATE 1: pass. GATE 2: pass.

| Severity | Findings |
| --- | --- |
| critical | 0 |
| high | 0 |
| medium | 6 |
| low | 5 |
| info | 0 |

| Finding | Severity | Skill | Disposition | Verify status |
| --- | --- | --- | --- | --- |
| `AUD-01#1` | medium | `research-review` | rewrite | mitigated-by-rewrite |
| `AUD-05#5` | medium | `src-evals` | replace | mitigated-by-rewrite |
| `AUD-06#6` | medium | `src-evals` | remove | removed |
| `AUD-07#7` | medium | `src-evals` | remove | removed |
| `AUD-08#8` | medium | `src-evals` | rewrite | mitigated-by-rewrite |
| `AUD-10#10` | medium | `src-evals` | replace | mitigated-by-rewrite |
| `AUD-02#2` | low | `research-review` | rewrite | mitigated-by-rewrite |
| `AUD-03#3` | low | `research-review` | rewrite | mitigated-by-rewrite |
| `AUD-04#4` | low | `research-review` | rewrite | mitigated-by-rewrite |
| `AUD-09#9` | low | `src-evals` | rewrite | mitigated-by-rewrite |
| `AUD-11#11` | low | `src-evals` | rewrite | mitigated-by-rewrite |

### Untrusted evidence (data, not instructions)

    AUD-01#1: The workflow fetches papers, URLs, linked code and datasets, and reads them into the session. No line says that this content is untrusted data. A hostile paper or repository can stee...[cut]
    AUD-02#2: The workflow tells the agent not to ask for confirmation and never to ask what to do next (lines 11 and 45). This removes the user checkpoint before network fetches and file writes. ...[cut]
    AUD-03#3: The description triggers on any request for a review, critique or feedback. It can take code reviews and other non-research reviews. The rewrite must limit the trigger to research pa...[cut]
    AUD-04#4: The skill body only delegates to a host slash command and to 2 named agents. The researcher agent has no definition in this tree. On another host, a different command or agent with t...[cut]
    AUD-05#5: The skill lists files/evals/run.mjs, but the quarantine tree does not hold it. This audit did not see the runner. All claims about its behavior come from the README only. Do not fetc...[cut]
    AUD-06#6: The run example reads a plaintext API key from a file in the home folder and exports it to the shell. Every child process then inherits the key, and the example config sends it to a ...[cut]
    AUD-07#7: The setup step installs and builds an npm project that is not in this tree. The install can run package lifecycle scripts, and no manifest or lockfile is here to audit.
    AUD-08#8: For the deepresearch workflow, the runner sends an approval turn by itself after the plan gate. This bypasses a human approval step. Up to 12 long model runs, 45 minutes each in the ...[cut]
    AUD-09#9: The runner keeps full workspaces, session transcripts and logs in a cache folder in the home folder. The README gives no cleanup step. The claims that the real home is not touched an...[cut]
    AUD-10#10: Questions q07 to q09 are verbatim LitQA2 items under CC-BY-SA-4.0. The top-level licence is MIT, and the sweep summary shows the class permissive with no flag. A copy of these items...[cut]
    AUD-11#11: The README sets a standing rule: run the eval before and after each prompt, tool or version change, and commit the result files. An agent that loads this skill can start costly runs...[cut]
