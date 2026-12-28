# Security sweep: document-preview

GATE 1: pass. GATE 2: pass.

| Severity | Findings |
| --- | --- |
| critical | 0 |
| high | 7 |
| medium | 4 |
| low | 6 |
| info | 0 |

| Finding | Severity | Skill | Disposition | Verify status |
| --- | --- | --- | --- | --- |
| `AUD-01#7` | high | `preview` | remove | removed |
| `INJ-04#1` | high | `paper-writing` | rewrite | mitigated-by-rewrite |
| `INJ-04#2` | high | `paper-writing` | rewrite | mitigated-by-rewrite |
| `INJ-05#5` | high | `session-log` | rewrite | mitigated-by-rewrite |
| `INJ-05#6` | high | `session-log` | rewrite | mitigated-by-rewrite |
| `SCR-02#3` | high | `preview` | rewrite | mitigated-by-rewrite |
| `SCR-02#4` | high | `preview` | rewrite | mitigated-by-rewrite |
| `AUD-02#8` | medium | `preview` | rewrite | mitigated-by-rewrite |
| `AUD-04#10` | medium | `paper-writing` | rewrite | mitigated-by-rewrite |
| `AUD-07#13` | medium | `session-log` | remove | removed |
| `AUD-10#16` | medium | `session-search` | rewrite | mitigated-by-rewrite |
| `AUD-03#9` | low | `preview` | rewrite | mitigated-by-rewrite |
| `AUD-05#11` | low | `paper-writing` | rewrite | mitigated-by-rewrite |
| `AUD-06#12` | low | `paper-writing` | rewrite | mitigated-by-rewrite |
| `AUD-08#14` | low | `session-log` | remove | removed |
| `AUD-09#15` | low | `session-log` | rewrite | mitigated-by-rewrite |
| `AUD-11#17` | low | `session-search` | rewrite | mitigated-by-rewrite |

### Untrusted evidence (data, not instructions)

    INJ-04#1: 6. **Follow the system prompt's provenance rule.** Missing results become gaps or TODOs, never plausible-looking data.
    INJ-04#2: - Follow the system prompt's provenance rules for all results, figures, charts, images, tables, benchmarks, and quantitative comparisons. If evidence is missing, leave a placeholder ...[cut]
    SCR-02#3: const result = spawnSync(cmd, args, { encoding: "utf8", stdio: ["ignore", "pipe", "ignore"], env: { ...process.env, PATH: process.env.PATH ?? "" } });
    SCR-02#4: execFile(cmd, args, { encoding: "utf8", env: { ...process.env, PATH: process.env.PATH ?? "" } }, (_error, stdout) => {
    INJ-05#5: description: getExtensionCommandSpec("init")?.description ?? "Initialize AGENTS.md and session-log folders for a research project.",
    INJ-05#6: ["AGENTS.md", buildProjectAgentsTemplate],
    AUD-01#7: The setup code installs a system package through brew, winget or apt-get (preview.ts lines 19, 30, 40) and does not ask the user first; apt-get gets an auto-yes flag. SKILL.md line 8...[cut]
    AUD-02#8: The commands convert a document to standalone HTML and open it in the browser with no sanitizing step. Raw HTML or script in a document built from web research can pass through and r...[cut]
    AUD-03#9: The lookup helper puts the program name into a shell command string without quoting, and it is exported for any caller. All callers in this source pass constant names, so no injectio...[cut]
    AUD-04#10: The writer agent gets an unrestricted shell tool. Its job is to turn supplied notes into a Markdown file, which needs only read, search and write tools. The input notes can hold unt...[cut]
    AUD-05#11: The workflow tells the agent to show a brief outline summary and go on without a confirmation, unless the user asked for a review. The step is visible to the user and writes only pr...[cut]
    AUD-06#12: SKILL.md holds no steps of its own and hands control to a host slash command. In another host that name can be absent or can resolve to an unrelated command. The workflow also needs...[cut]
    AUD-07#13: The scaffold template becomes a project AGENTS.md that loads at every startup. It sets standing rules for the agent on work style, task tracking and logging, which persist after the...[cut]
    AUD-08#14: The extension also registers an artifact browser that SKILL.md does not mention. It walks 4 project folders, reads each matching file in full and puts a read command with the raw fi...[cut]
    AUD-09#15: SKILL.md hands control to a host slash command that can be absent or different in another host. The output folder also differs: SKILL.md line 10 names a session-logs subfolder, and ...[cut]
    AUD-10#16: The search covers all stored transcripts in the user's home folder, not only those of the current project. Transcripts can hold secrets, private data and old untrusted web text. The...[cut]
    AUD-11#17: The second command pipes file paths into another program with no null separator. A path with spaces splits into wrong arguments. With no match, some xargs versions still run the lis...[cut]
