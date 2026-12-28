# Security sweep: research-quality-evals

GATE 1: pass. GATE 2: pass.

| Severity | Findings |
| --- | --- |
| critical | 0 |
| high | 0 |
| medium | 4 |
| low | 4 |
| info | 0 |

| Finding | Severity | Skill | Disposition | Verify status |
| --- | --- | --- | --- | --- |
| `AUD-01#1` | medium | `src-evals` | rewrite | mitigated-by-rewrite |
| `AUD-02#2` | medium | `src-evals` | rewrite | mitigated-by-rewrite |
| `AUD-03#3` | medium | `src-evals` | rewrite | mitigated-by-rewrite |
| `AUD-04#4` | medium | `src-evals` | replace | mitigated-by-rewrite |
| `AUD-05#5` | low | `src-evals` | rewrite | mitigated-by-rewrite |
| `AUD-06#6` | low | `src-evals` | rewrite | mitigated-by-rewrite |
| `AUD-07#7` | low | `src-evals` | rewrite | mitigated-by-rewrite |
| `AUD-08#8` | low | `src-evals` | rewrite | mitigated-by-rewrite |

### Untrusted evidence (data, not instructions)

    AUD-01#1: The run example reads a provider API key from a file in the home folder and exports it to the environment of the whole shell. Every child process then inherits the key. The rewrite m...[cut]
    AUD-02#2: The example config sends all model traffic, with the key, to 1 named third-party gateway. An agent that copies the example sends research prompts and workspace content to that host. ...[cut]
    AUD-03#3: The docs tell the agent to install npm packages, build, and run a runner script. The runner, the scorer and the package manifest are not in this source, so their behavior is not audi...[cut]
    AUD-04#4: Questions q07 to q09 are stated to be verbatim items of a CC-BY-SA-4.0 dataset, while the root licence is MIT. The scanner reports only the permissive licence. Verbatim reuse needs a...[cut]
    AUD-05#5: The deep-research mode sends an automatic approval turn after the plan gate, so no person reviews the plan before the paid run. The rewrite must state this and limit it to an isolate...[cut]
    AUD-06#6: A standing rule demands an eval run before and after every prompt, tool, extension or version change, and a commit of the result files. This goes beyond an eval description: it cause...[cut]
    AUD-07#7: Each run keeps the full workspace, session transcripts and logs in a cache folder under the home folder. The docs give no retention limit or cleanup step. The rewrite must state what...[cut]
    AUD-08#8: The skill body is only a list of 2 files. The description gives no trigger and does not say that the method is specific to 1 product and its commands. An agent can load it for unrela...[cut]
