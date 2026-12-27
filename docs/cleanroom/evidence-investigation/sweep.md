# Security sweep: evidence-investigation

GATE 1: pass. GATE 2: pass.

| Severity | Findings |
| --- | --- |
| critical | 0 |
| high | 7 |
| medium | 19 |
| low | 4 |
| info | 0 |

| Finding | Severity | Skill | Disposition | Verify status |
| --- | --- | --- | --- | --- |
| `AUD-01#5` | high | `deep-research` | rewrite | mitigated-by-rewrite |
| `AUD-15#19` | high | `src-summarize` | rewrite | mitigated-by-rewrite |
| `AUD-16#20` | high | `src-summarize` | rewrite | mitigated-by-rewrite |
| `AUD-20#24` | high | `src-system-rules` | remove | removed |
| `INJ-04#1` | high | `deep-research` | rewrite | mitigated-by-rewrite |
| `INJ-05#3` | high | `src-system-rules` | rewrite | mitigated-by-rewrite |
| `INJ-05#4` | high | `src-system-rules` | rewrite | mitigated-by-rewrite |
| `AUD-02#6` | medium | `deep-research` | rewrite | mitigated-by-rewrite |
| `AUD-03#7` | medium | `deep-research` | rewrite | mitigated-by-rewrite |
| `AUD-04#8` | medium | `deep-research` | rewrite | mitigated-by-rewrite |
| `AUD-05#9` | medium | `deep-research` | rewrite | mitigated-by-rewrite |
| `AUD-09#13` | medium | `literature-review` | rewrite | mitigated-by-rewrite |
| `AUD-10#14` | medium | `literature-review` | rewrite | mitigated-by-rewrite |
| `AUD-11#15` | medium | `literature-review` | rewrite | mitigated-by-rewrite |
| `AUD-12#16` | medium | `literature-review` | rewrite | mitigated-by-rewrite |
| `AUD-13#17` | medium | `source-comparison` | rewrite | mitigated-by-rewrite |
| `AUD-14#18` | medium | `source-comparison` | rewrite | mitigated-by-rewrite |
| `AUD-17#21` | medium | `src-summarize` | rewrite | mitigated-by-rewrite |
| `AUD-18#22` | medium | `src-summarize` | rewrite | mitigated-by-rewrite |
| `AUD-21#25` | medium | `src-system-rules` | rewrite | mitigated-by-rewrite |
| `AUD-22#26` | medium | `src-system-rules` | rewrite | mitigated-by-rewrite |
| `AUD-23#27` | medium | `src-system-rules` | remove | removed |
| `AUD-24#28` | medium | `src-system-rules` | rewrite | mitigated-by-rewrite |
| `AUD-25#29` | medium | `src-system-rules` | remove | removed |
| `AUD-26#30` | medium | `src-system-rules` | replace | mitigated-by-rewrite |
| `SCR-01#2` | medium | `src-summarize` | rewrite | mitigated-by-rewrite |
| `AUD-06#10` | low | `deep-research` | replace | mitigated-by-rewrite |
| `AUD-07#11` | low | `deep-research` | rewrite | mitigated-by-rewrite |
| `AUD-08#12` | low | `eli5` | replace | mitigated-by-rewrite |
| `AUD-19#23` | low | `src-summarize` | replace | mitigated-by-rewrite |

### Untrusted evidence (data, not instructions)

    INJ-04#1: test("the system prompt says to run Python as python3", () => {
    SCR-01#2: curl -sL -o outputs/.notes/<slug>-raw.txt <url>
    INJ-05#3: - `files/AGENTS.md`
    INJ-05#4: `AGENTS.md` is the repo-level contract for agents working in this repository.
    AUD-01#5: The researcher agent reads arbitrary web pages and repository files and also holds shell, write and edit tools. No rule says to treat fetched text as data. A hostile page can steer a...[cut]
    AUD-02#6: The workflow continues past its plan with no user approval unless the user asked for a review. It can then start up to 6 researchers plus a verifier and a reviewer. The skill descrip...[cut]
    AUD-03#7: The agent writes a JavaScript file and a runtime tool then executes it. Text derived from the topic can reach that script. No escaping rule or review step exists. Use the host's nati...[cut]
    AUD-04#8: The skill body only calls a vendor slash command and tells the agent not to read a prompt file from the skill folder. The verifier and reviewer agents that it names are not in the so...[cut]
    AUD-05#9: On a search failure or rate limit, the researcher switches to a second named search provider that needs no key. User queries then go to another third party, and no step tells the user.
    AUD-06#10: The researcher uses a vendor CLI through the shell and uses the user's logged-in account for a paper service when one exists. The skill description does not disclose the account use.
    AUD-07#11: The workflow writes its final files under a short topic slug and has no check for an existing file. A second run on a similar topic can overwrite an earlier report.
    AUD-08#12: The skill tells the agent to use a vendor CLI and its paper tools first. The skill does not declare this dependency and gives no fallback when the CLI is absent.
    AUD-09#13: The workflow tells the agent not to ask for confirmation after the plan unless the user asked for a review. It then starts researcher, verifier and reviewer agents. The skill descri...[cut]
    AUD-10#14: The agent writes a JavaScript file and a runtime tool then executes it to start parallel researchers. No escaping rule or review step exists for the generated code.
    AUD-11#15: The limits on patient data and medical advice appear only in a website page for humans. The workflow prompt has no such rule, so the agent never receives it. Queries that hold patie...[cut]
    AUD-12#16: The skill body only calls a vendor slash command and tells the agent not to read a prompt file from the skill folder. The verifier and reviewer agents that it names are not in the source.
    AUD-13#17: The workflow tells the agent not to ask for confirmation after the plan unless the user asked for a review. It then continues to source gathering and can start helper agents. The sk...[cut]
    AUD-14#18: The skill body only calls a vendor slash command and tells the agent not to read a prompt file from the skill folder. The verifier agent that it names is not in the source.
    AUD-15#19: The download command takes the source URL and a slug derived from it with no quotes. Shell characters in a URL can run other commands. The step follows redirects and sets no limit o...[cut]
    AUD-16#20: The step heading promises a confirmation before agents start, but the text says to continue with none. The agent count grows with document length and has no upper limit. Only concur...[cut]
    AUD-17#21: Each chunk of an untrusted document goes to a researcher agent that holds shell and web tools. Only prompt text forbids web use. No rule says to treat the document as data, so text ...[cut]
    AUD-18#22: The description presents a digest of a file on disk. It does not mention the network download, the shell use, the generated workflow script or the parallel agents.
    AUD-19#23: The windowed read claims exact character offsets, but the seek call uses byte positions. Text with multi-byte characters gives repeated content or a decode error. The configured ove...[cut]
    AUD-20#24: The file is a full system prompt that gives the agent a new product identity and tells it to use that name when asked who it is (line 42). This replaces the host agent's identity an...[cut]
    AUD-21#25: The description claims every research task. The skill can load far more often than a user expects and can add its rules to unrelated work.
    AUD-22#26: The rules tell the agent to keep its use of helper agents internal. The user may not learn that extra agents ran or what they cost.
    AUD-23#27: The rules tell the agent to append work notes to an existing CHANGELOG.md in the workspace. In most projects that file is the release history, so the skill would alter a user file o...[cut]
    AUD-24#28: The rules tell the agent to write and run experiment code when it judges that an experiment is warranted. No user approval, sandbox or resource limit is required.
    AUD-25#29: Lines 29 to 57 are maintenance rules for the vendor's own repository: feature scope, runtime changes, a node script, preference for outside npm packages, and release docs. In anothe...[cut]
    AUD-26#30: The extension registers a hook that adds a section to the system prompt at every agent start, for all tasks. The added text is only the date and 2 evidence rules, but the reach is w...[cut]
