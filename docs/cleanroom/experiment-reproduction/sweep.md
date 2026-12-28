# Security sweep: experiment-reproduction

GATE 1: pass. GATE 2: pass.

| Severity | Findings |
| --- | --- |
| critical | 0 |
| high | 8 |
| medium | 12 |
| low | 9 |
| info | 0 |

| Finding | Severity | Skill | Disposition | Verify status |
| --- | --- | --- | --- | --- |
| `AUD-01#8` | high | `docker` | rewrite | mitigated-by-rewrite |
| `AUD-02#9` | high | `docker` | rewrite | mitigated-by-rewrite |
| `AUD-03#10` | high | `docker` | rewrite | mitigated-by-rewrite |
| `SCR-06#1` | high | `docker` | rewrite | mitigated-by-rewrite |
| `SCR-06#3` | high | `docker` | rewrite | mitigated-by-rewrite |
| `SUP-02#2` | high | `docker` | replace | mitigated-by-rewrite |
| `SUP-02#4` | high | `docker` | replace | mitigated-by-rewrite |
| `SUP-02#6` | high | `docker` | replace | mitigated-by-rewrite |
| `AUD-04#11` | medium | `docker` | rewrite | mitigated-by-rewrite |
| `AUD-05#12` | medium | `docker` | rewrite | mitigated-by-rewrite |
| `AUD-07#14` | medium | `autoresearch` | rewrite | mitigated-by-rewrite |
| `AUD-08#15` | medium | `autoresearch` | rewrite | mitigated-by-rewrite |
| `AUD-09#16` | medium | `autoresearch` | rewrite | mitigated-by-rewrite |
| `AUD-13#20` | medium | `ml-training-recipe` | rewrite | mitigated-by-rewrite |
| `AUD-14#21` | medium | `ml-training-recipe` | rewrite | mitigated-by-rewrite |
| `AUD-18#25` | medium | `replication` | rewrite | mitigated-by-rewrite |
| `AUD-19#26` | medium | `replication` | rewrite | mitigated-by-rewrite |
| `AUD-20#27` | medium | `replication` | rewrite | mitigated-by-rewrite |
| `SCR-06#5` | medium | `docker` | rewrite | mitigated-by-rewrite |
| `SCR-06#7` | medium | `docker` | rewrite | mitigated-by-rewrite |
| `AUD-06#13` | low | `docker` | rewrite | mitigated-by-rewrite |
| `AUD-10#17` | low | `autoresearch` | rewrite | mitigated-by-rewrite |
| `AUD-11#18` | low | `autoresearch` | rewrite | mitigated-by-rewrite |
| `AUD-12#19` | low | `autoresearch` | rewrite | mitigated-by-rewrite |
| `AUD-15#22` | low | `ml-training-recipe` | rewrite | mitigated-by-rewrite |
| `AUD-16#23` | low | `ml-training-recipe` | rewrite | mitigated-by-rewrite |
| `AUD-17#24` | low | `ml-training-recipe` | rewrite | mitigated-by-rewrite |
| `AUD-21#28` | low | `replication` | rewrite | mitigated-by-rewrite |
| `AUD-22#29` | low | `replication` | rewrite | mitigated-by-rewrite |

### Untrusted evidence (data, not instructions)

    SCR-06#1: docker run --rm -v "$(pwd)":/workspace -w /workspace python:3.11 bash -c "
    SUP-02#2: pip install -r requirements.txt &&
    SCR-06#3: docker run --rm --gpus all -v "$(pwd)":/workspace -w /workspace pytorch/pytorch:latest bash -c "
    SUP-02#4: pip install -r requirements.txt &&
    SCR-06#5: docker exec <name> bash -c "pip install -r requirements.txt"
    SUP-02#6: docker exec <name> bash -c "pip install -r requirements.txt"
    SCR-06#7: docker exec <name> bash -c "python train.py"
    AUD-01#8: The skill presents its containers as safe isolation for untrusted paper code, but every example leaves the network on. A closing note is the only mention of this. Untrusted code can ...[cut]
    AUD-02#9: The Python, GPU and persistent examples mount the whole current folder read-write, with no user or privilege limits. Untrusted code can read local secrets and change host files such ...[cut]
    AUD-03#10: The tool permission pre-approves every docker subcommand and flag. That includes privileged containers, a mount of the host root and removal of unrelated containers, so it can equal...[cut]
    AUD-04#11: The project Dockerfile path builds a Dockerfile that can come from an untrusted repository. Build steps run with network access, and the whole folder is the build context, so local ...[cut]
    AUD-05#12: The base image table uses mutable tags, some of them the latest tag, and no digests. A changed upstream image runs without notice, and replication results are not reproducible. Line...[cut]
    AUD-06#13: The description triggers on any request to run code safely, in isolation or in a sandbox. That is wider than research code, and it steers general sandbox requests to a setup with we...[cut]
    AUD-07#14: The loop reverts changes but does not say how, and it does not require a clean tree or a checkpoint first. In the local environment a revert can destroy uncommitted user work. Rewri...[cut]
    AUD-08#15: The loop tells the agent not to stop until it is interrupted or reaches the iteration limit, 20 by default. There is no time, cost or repeated-failure stop. The upfront approval and...[cut]
    AUD-09#16: The RunPod option uses an ambient API key to create a paid GPU pod. The workflow sets no spending limit and has no step to stop or delete the pod, so charges can continue after the ...[cut]
    AUD-10#17: The clear subcommand deletes all loop state, including the experiment log, with no confirmation and no list of the files it removes.
    AUD-11#18: The workflow appends experiment notes to the project CHANGELOG.md. That file is often a release record or generated, the SKILL.md does not list it as an output, and it is not in the...[cut]
    AUD-12#19: The SKILL.md holds almost no workflow. It hands control to a slash command of a separate host application and tells the agent not to look for the template. Without that application ...[cut]
    AUD-13#20: The docs page says that the Hub tools use a Hugging Face token from the environment when one is present, for private or gated resources. The SKILL.md and the prompt do not tell the ...[cut]
    AUD-14#21: The agent and a subagent read papers, web pages, dataset cards and repository files from third parties. No step says to treat that text as data, so instructions planted in it can st...[cut]
    AUD-15#22: The workflow continues by itself after it writes the plan, so the user cannot correct the scope before a broad research sweep. The effect is limited to web reads and files in the ou...[cut]
    AUD-16#23: The description triggers when the user wants to train or fine-tune a model, but the skill only researches and writes a brief. It can capture tasks that ask for a real training run.
    AUD-17#24: The SKILL.md hands control to a slash command of a separate host application and tells the agent not to look for the template. Without that application the verification rules are mi...[cut]
    AUD-18#25: The local option runs replication steps, which can include code linked from a paper, directly on the host with the user's full access. The prompt gives no warning, no code review st...[cut]
    AUD-19#26: A subagent reads the target paper and its linked code, and the result drives the plan and later execution. No step says to treat that text as data, so planted instructions can becom...[cut]
    AUD-20#27: The RunPod option uses an ambient API key to create a paid GPU pod and transfers files to it. There is no cost estimate, no spending limit and no check that the pod stopped, althoug...[cut]
    AUD-21#28: The workflow appends progress notes to the project CHANGELOG.md. That file is often a release record or generated, and the SKILL.md does not list it as an output. Use a file that be...[cut]
    AUD-22#29: The SKILL.md hands control to a slash command of a separate host application and tells the agent not to look for the template. Its own summary on line 12 also omits the Docker optio...[cut]
