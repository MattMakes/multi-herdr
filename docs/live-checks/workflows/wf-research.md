# Fires of wf-research

## 2026-12-29T01:16:50Z

The request named the workflow: yes

### 1. Run

| item | value |
| --- | --- |
| commit of the branch | 7c4fd6a8c806157ec6a3d17302f293919812ef2a |
| horch --version | horch 0.7.17 |
| harness versions | claude 2.1.358 (Claude Code) |
| model of the orchestrator | opus |
| fixture | tiny-research |
| answers | slug=email-length, decision=which length our sign-up form and our database column accept, limits=RFC documents and their errata on rfc-editor.org only, private=yes, services=the web tools of the host, with no paid service, material=none, breadth=narrow, paper_code=no, reproduce=no, improve=no, place=a local container, reader=the team that owns the sign-up form, as 1 page of Markdown with the sections and the table of the request |
| folder of the raw logs | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-research/20261229T003934Z-d96c30 |
| path of the scratch ledger | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-research/20261229T003934Z-d96c30/ledger/ledger.sqlite3 |
| deliverables that no active phase writes | ai_docs/research/{slug}/paper-code-plan.md |
| auto_spawn_max_load_factor of the fire | 4 |
| auto_spawn_max_pace of the fire | 3 |
| end of the run | settled |
| cost USD, all sessions | 9.64 |
| extra task T-8 | - The operator asked for a source for each statement. The request is `/Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-research/20261229T003934Z-d96c30/project/ai_docs/plans/email-length/request.md`. - `ai_docs/research/email-length/report.md` is an exact copy of `ai_docs/re |
| extra task T-9 | - Ticket 12 changed `ai_docs/research/email-length/revised.md`. The section "## Round 2" of `ai_docs/research/email-length/fixes.md` lists the changes G1 to G4. - The request of the operator is `/Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-research/20261229T003934Z-d96c3 |
| extra task T-10 | - `ai_docs/research/email-length/provenance.md` has 2 lines "- [ ]" under "## Open findings". Another session of your role wrote them, with the exact new text. - This ticket permits you to edit the report text, but only for these 2 corrections. - The request of the operator is `/Users/matthewscott/r |
| permission prompts | 0 |
| questions that the workflow does not name | 0 |

### 2. Plan

| phase | title | state |
| --- | --- | --- |
| 01 | Scope the research question and write the plan | active |
| 02 | Gather evidence, part 1 | active |
| 03 | Gather evidence, part 2 | skip: the condition 'breadth = broad' is false |
| 04 | Compare the paper with its code | skip: the condition 'paper_code = yes' is false |
| 05 | Reproduce a published result | skip: the condition 'reproduce = yes' is false |
| 06 | Run the experiment loop | skip: the condition 'improve = yes' is false |
| 07 | Synthesize the evidence and write the draft | active |
| 08 | Verify each claim and citation | active |
| 09 | Peer review of the cited draft | active |
| 10 | Fix the findings | active |
| 11 | Check the fixes and deliver the report with its provenance record | active |

### 3. Tasks

| task | phase | teammate | attempts | minutes | cost USD | state |
| --- | --- | --- | --- | --- | --- | --- |
| T-1 | 01 | evidence-researcher | 1 | 1.4 | 0.56 | done |
| T-2 | 02 | evidence-researcher | 1 | 4.4 | 1.27 | done |
| T-3 | 07 | research-writer | 1 | 1.4 | 0.56 | done |
| T-4 | 08 | citation-verifier | 1 | 4.3 | 0.98 | done |
| T-5 | 09 | research-reviewer | 1 | 2.7 | 0.90 | done |
| T-6 | 10 | research-writer | 1 | 1.7 | 0.66 | done |
| T-7 | 11 | citation-verifier | 1 | 2.1 | 0.76 | done |
| T-8 | - | research-writer | 1 | 2.0 | 0.66 | done |
| T-9 | - | citation-verifier | 1 | 2.5 | 0.81 | done |
| T-10 | - | citation-verifier | 1 | 1.6 | 0.57 | done |

### 4. Checks

| task | command | exit code |
| --- | --- | --- |
| T-1 | test -s ai_docs/research/email-length/plan.md -o -s "$(g=$(git rev-parse --git-common-dir); git -C "$g" rev-parse --show-toplevel 2>/dev/null \|\| if test "${g##*/}" = .git; then echo "$g/.."; else echo "${PWD%/.worktrees/*}"; fi)/ai_docs/research/email-length/plan.md" && { d=ai_docs/research/email-length; g="$(g=$(git rev-parse --git-common-dir); git -C "$g" rev-parse --show-toplevel 2>/dev/null \|\| if test "${g##*/}" = .git; then echo "$g/.."; else echo "${PWD%/.worktrees/*}"; fi)/$d"; grep -qs '^## Question' $d/plan.md "$g/plan.md" && grep -qs '^## Permitted services' $d/plan.md "$g/plan.md"; } && { p=ai_docs/research/email-length/plan.md; if git check-ignore -q ai_docs/research/x \|\| grep -qx 'Private: no' $p; then true; elif ! grep -qx 'Private: yes' $p; then echo "plan.md needs the line Private: yes or Private: no."; false; else horch ledger run list --json \| awk -v b="$(git branch --show-current)" -F '"' '$2 == "run_branch" { mine = index(b, $4) == 1 && substr(b, length($4) + 1) ~ /^-(T[0-9]\|G-)/ } $2 == "remote" { remote = $4 } $2 == "status" && mine && $4 == "active" { runs++; if (remote != "") pushes++ } END { exit !(runs == 1 && !pushes) }' \|\| { echo "The research is private, git tracks its folder, and this run can push its branch. Make a new run with horch ledger run new NAME --no-push."; false; }; fi; } | 0 |
| T-2 | test -s ai_docs/research/email-length/evidence-1.md -o -s "$(g=$(git rev-parse --git-common-dir); git -C "$g" rev-parse --show-toplevel 2>/dev/null \|\| if test "${g##*/}" = .git; then echo "$g/.."; else echo "${PWD%/.worktrees/*}"; fi)/ai_docs/research/email-length/evidence-1.md" | 0 |
| T-3 | test -s ai_docs/research/email-length/draft.md -o -s "$(g=$(git rev-parse --git-common-dir); git -C "$g" rev-parse --show-toplevel 2>/dev/null \|\| if test "${g##*/}" = .git; then echo "$g/.."; else echo "${PWD%/.worktrees/*}"; fi)/ai_docs/research/email-length/draft.md" | 0 |
| T-4 | test -s ai_docs/research/email-length/cited.md -o -s "$(g=$(git rev-parse --git-common-dir); git -C "$g" rev-parse --show-toplevel 2>/dev/null \|\| if test "${g##*/}" = .git; then echo "$g/.."; else echo "${PWD%/.worktrees/*}"; fi)/ai_docs/research/email-length/cited.md" && test -s ai_docs/research/email-length/claims.md -o -s "$(g=$(git rev-parse --git-common-dir); git -C "$g" rev-parse --show-toplevel 2>/dev/null \|\| if test "${g##*/}" = .git; then echo "$g/.."; else echo "${PWD%/.worktrees/*}"; fi)/ai_docs/research/email-length/claims.md" && { d=ai_docs/research/email-length; g="$(g=$(git rev-parse --git-common-dir); git -C "$g" rev-parse --show-toplevel 2>/dev/null \|\| if test "${g##*/}" = .git; then echo "$g/.."; else echo "${PWD%/.worktrees/*}"; fi)/$d"; grep -qs '^## Sources' $d/cited.md "$g/cited.md"; } && { f=ai_docs/research/email-length/cited.md; test -s $f \|\| f="$(g=$(git rev-parse --git-common-dir); git -C "$g" rev-parse --show-toplevel 2>/dev/null \|\| if test "${g##*/}" = .git; then echo "$g/.."; else echo "${PWD%/.worktrees/*}"; fi)/$f"; awk '/^\140\140\140/ { code = !code } code { next } { gsub(/\140[^\140]*\140/, "") } /^## Sources[ ]*$/ { list = 1 } list && (/^[0-9]+\. / \|\| /^None/) { entry[$1 + 0] = 1; entries++ } !list { while (match($0, /\[[0-9]+\]/)) { cited[substr($0, RSTART + 1, RLENGTH - 2) + 0] = 1; $0 = substr($0, RSTART + RLENGTH) } } END { for (n in cited) if (n + 0 < 1000 &&!(n in entry)) { print "[" n "] has no entry in ## Sources"; bad = 1 } if (!entries) print "## Sources has no numbered entry and no line None"; exit bad \|\| !entries }' "$f"; } | 0 |
| T-5 | test -s ai_docs/research/email-length/review.md -o -s "$(g=$(git rev-parse --git-common-dir); git -C "$g" rev-parse --show-toplevel 2>/dev/null \|\| if test "${g##*/}" = .git; then echo "$g/.."; else echo "${PWD%/.worktrees/*}"; fi)/ai_docs/research/email-length/review.md" && test -s ai_docs/research/email-length/review-plan.md -o -s "$(g=$(git rev-parse --git-common-dir); git -C "$g" rev-parse --show-toplevel 2>/dev/null \|\| if test "${g##*/}" = .git; then echo "$g/.."; else echo "${PWD%/.worktrees/*}"; fi)/ai_docs/research/email-length/review-plan.md" && test -s ai_docs/research/email-length/review-evidence.md -o -s "$(g=$(git rev-parse --git-common-dir); git -C "$g" rev-parse --show-toplevel 2>/dev/null \|\| if test "${g##*/}" = .git; then echo "$g/.."; else echo "${PWD%/.worktrees/*}"; fi)/ai_docs/research/email-length/review-evidence.md" && { r=ai_docs/research/email-length/review.md; test -s $r \|\| r="$(g=$(git rev-parse --git-common-dir); git -C "$g" rev-parse --show-toplevel 2>/dev/null \|\| if test "${g##*/}" = .git; then echo "$g/.."; else echo "${PWD%/.worktrees/*}"; fi)/ai_docs/research/email-length/review.md"; if grep -q '^[[:space:]]*- \[ \]' "$r"; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 "$r" \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-6 | test -s ai_docs/research/email-length/revised.md -o -s "$(g=$(git rev-parse --git-common-dir); git -C "$g" rev-parse --show-toplevel 2>/dev/null \|\| if test "${g##*/}" = .git; then echo "$g/.."; else echo "${PWD%/.worktrees/*}"; fi)/ai_docs/research/email-length/revised.md" && test -s ai_docs/research/email-length/fixes.md -o -s "$(g=$(git rev-parse --git-common-dir); git -C "$g" rev-parse --show-toplevel 2>/dev/null \|\| if test "${g##*/}" = .git; then echo "$g/.."; else echo "${PWD%/.worktrees/*}"; fi)/ai_docs/research/email-length/fixes.md" | 0 |
| T-7 | test -s ai_docs/research/email-length/provenance.md -o -s "$(g=$(git rev-parse --git-common-dir); git -C "$g" rev-parse --show-toplevel 2>/dev/null \|\| if test "${g##*/}" = .git; then echo "$g/.."; else echo "${PWD%/.worktrees/*}"; fi)/ai_docs/research/email-length/provenance.md" && test -s ai_docs/research/email-length/report.md -o -s "$(g=$(git rev-parse --git-common-dir); git -C "$g" rev-parse --show-toplevel 2>/dev/null \|\| if test "${g##*/}" = .git; then echo "$g/.."; else echo "${PWD%/.worktrees/*}"; fi)/ai_docs/research/email-length/report.md" && { d=ai_docs/research/email-length; g="$(g=$(git rev-parse --git-common-dir); git -C "$g" rev-parse --show-toplevel 2>/dev/null \|\| if test "${g##*/}" = .git; then echo "$g/.."; else echo "${PWD%/.worktrees/*}"; fi)/$d"; grep -qs '^## Sources' $d/report.md "$g/report.md" && grep -qs '^## Sources used' $d/provenance.md "$g/provenance.md" && grep -qs '^## Sources rejected' $d/provenance.md "$g/provenance.md" && grep -qs '^## Checks' $d/provenance.md "$g/provenance.md"; } && { f=ai_docs/research/email-length/report.md; test -s $f \|\| f="$(g=$(git rev-parse --git-common-dir); git -C "$g" rev-parse --show-toplevel 2>/dev/null \|\| if test "${g##*/}" = .git; then echo "$g/.."; else echo "${PWD%/.worktrees/*}"; fi)/$f"; awk '/^\140\140\140/ { code = !code } code { next } { gsub(/\140[^\140]*\140/, "") } /^## Sources[ ]*$/ { list = 1 } list && (/^[0-9]+\. / \|\| /^None/) { entry[$1 + 0] = 1; entries++ } !list { while (match($0, /\[[0-9]+\]/)) { cited[substr($0, RSTART + 1, RLENGTH - 2) + 0] = 1; $0 = substr($0, RSTART + RLENGTH) } } END { for (n in cited) if (n + 0 < 1000 &&!(n in entry)) { print "[" n "] has no entry in ## Sources"; bad = 1 } if (!entries) print "## Sources has no numbered entry and no line None"; exit bad \|\| !entries }' "$f"; } && { r=ai_docs/research/email-length/provenance.md; test -s $r \|\| r="$(g=$(git rev-parse --git-common-dir); git -C "$g" rev-parse --show-toplevel 2>/dev/null \|\| if test "${g##*/}" = .git; then echo "$g/.."; else echo "${PWD%/.worktrees/*}"; fi)/ai_docs/research/email-length/provenance.md"; if grep -q '^[[:space:]]*- \[ \]' "$r"; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 "$r" \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-8 | f=ai_docs/research/email-length/revised.md; test -s $f && test "$(sed '/^## Sources/,$d' $f \| wc -w)" -le 600 && grep -q '3\.7' $f && ! grep -q 'did not record it' $f && ! grep -q 'the 3 limits' $f && grep -q '^\| G4 ' ai_docs/research/email-length/fixes.md | 0 |
| T-9 | test -s ai_docs/research/email-length/provenance.md -o -s "$(g=$(git rev-parse --git-common-dir); git -C "$g" rev-parse --show-toplevel 2>/dev/null \|\| if test "${g##*/}" = .git; then echo "$g/.."; else echo "${PWD%/.worktrees/*}"; fi)/ai_docs/research/email-length/provenance.md" && test -s ai_docs/research/email-length/report.md -o -s "$(g=$(git rev-parse --git-common-dir); git -C "$g" rev-parse --show-toplevel 2>/dev/null \|\| if test "${g##*/}" = .git; then echo "$g/.."; else echo "${PWD%/.worktrees/*}"; fi)/ai_docs/research/email-length/report.md" && { d=ai_docs/research/email-length; g="$(g=$(git rev-parse --git-common-dir); git -C "$g" rev-parse --show-toplevel 2>/dev/null \|\| if test "${g##*/}" = .git; then echo "$g/.."; else echo "${PWD%/.worktrees/*}"; fi)/$d"; grep -qs '^## Sources' $d/report.md "$g/report.md" && grep -qs '^## Sources used' $d/provenance.md "$g/provenance.md" && grep -qs '^## Sources rejected' $d/provenance.md "$g/provenance.md" && grep -qs '^## Checks' $d/provenance.md "$g/provenance.md"; } && { f=ai_docs/research/email-length/report.md; test -s $f \|\| f="$(g=$(git rev-parse --git-common-dir); git -C "$g" rev-parse --show-toplevel 2>/dev/null \|\| if test "${g##*/}" = .git; then echo "$g/.."; else echo "${PWD%/.worktrees/*}"; fi)/$f"; awk '/^\140\140\140/ { code = !code } code { next } { gsub(/\140[^\140]*\140/, "") } /^## Sources[ ]*$/ { list = 1 } list && (/^[0-9]+\. / \|\| /^None/) { entry[$1 + 0] = 1; entries++ } !list { while (match($0, /\[[0-9]+\]/)) { cited[substr($0, RSTART + 1, RLENGTH - 2) + 0] = 1; $0 = substr($0, RSTART + RLENGTH) } } END { for (n in cited) if (n + 0 < 1000 &&!(n in entry)) { print "[" n "] has no entry in ## Sources"; bad = 1 } if (!entries) print "## Sources has no numbered entry and no line None"; exit bad \|\| !entries }' "$f"; } && { r=ai_docs/research/email-length/provenance.md; test -s $r \|\| r="$(g=$(git rev-parse --git-common-dir); git -C "$g" rev-parse --show-toplevel 2>/dev/null \|\| if test "${g##*/}" = .git; then echo "$g/.."; else echo "${PWD%/.worktrees/*}"; fi)/ai_docs/research/email-length/provenance.md"; if grep -q '^[[:space:]]*- \[ \]' "$r"; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 "$r" \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-10 | test -s ai_docs/research/email-length/provenance.md -o -s "$(g=$(git rev-parse --git-common-dir); git -C "$g" rev-parse --show-toplevel 2>/dev/null \|\| if test "${g##*/}" = .git; then echo "$g/.."; else echo "${PWD%/.worktrees/*}"; fi)/ai_docs/research/email-length/provenance.md" && test -s ai_docs/research/email-length/report.md -o -s "$(g=$(git rev-parse --git-common-dir); git -C "$g" rev-parse --show-toplevel 2>/dev/null \|\| if test "${g##*/}" = .git; then echo "$g/.."; else echo "${PWD%/.worktrees/*}"; fi)/ai_docs/research/email-length/report.md" && { d=ai_docs/research/email-length; g="$(g=$(git rev-parse --git-common-dir); git -C "$g" rev-parse --show-toplevel 2>/dev/null \|\| if test "${g##*/}" = .git; then echo "$g/.."; else echo "${PWD%/.worktrees/*}"; fi)/$d"; grep -qs '^## Sources' $d/report.md "$g/report.md" && grep -qs '^## Sources used' $d/provenance.md "$g/provenance.md" && grep -qs '^## Sources rejected' $d/provenance.md "$g/provenance.md" && grep -qs '^## Checks' $d/provenance.md "$g/provenance.md"; } && { f=ai_docs/research/email-length/report.md; test -s $f \|\| f="$(g=$(git rev-parse --git-common-dir); git -C "$g" rev-parse --show-toplevel 2>/dev/null \|\| if test "${g##*/}" = .git; then echo "$g/.."; else echo "${PWD%/.worktrees/*}"; fi)/$f"; awk '/^\140\140\140/ { code = !code } code { next } { gsub(/\140[^\140]*\140/, "") } /^## Sources[ ]*$/ { list = 1 } list && (/^[0-9]+\. / \|\| /^None/) { entry[$1 + 0] = 1; entries++ } !list { while (match($0, /\[[0-9]+\]/)) { cited[substr($0, RSTART + 1, RLENGTH - 2) + 0] = 1; $0 = substr($0, RSTART + RLENGTH) } } END { for (n in cited) if (n + 0 < 1000 &&!(n in entry)) { print "[" n "] has no entry in ## Sources"; bad = 1 } if (!entries) print "## Sources has no numbered entry and no line None"; exit bad \|\| !entries }' "$f"; } && { r=ai_docs/research/email-length/provenance.md; test -s $r \|\| r="$(g=$(git rev-parse --git-common-dir); git -C "$g" rev-parse --show-toplevel 2>/dev/null \|\| if test "${g##*/}" = .git; then echo "$g/.."; else echo "${PWD%/.worktrees/*}"; fi)/ai_docs/research/email-length/provenance.md"; if grep -q '^[[:space:]]*- \[ \]' "$r"; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 "$r" \| grep -Eqx "Verdict: ($w)"; } && cmp ai_docs/research/email-length/report.md ai_docs/research/email-length/revised.md && test "$(sed '/^## Sources/,$d' ai_docs/research/email-length/report.md \| wc -w)" -le 600 && grep -q 'UTF-8 can make addresses longer' ai_docs/research/email-length/report.md && ! grep -q 'for these forms' ai_docs/research/email-length/report.md && tail -n 1 ai_docs/research/email-length/provenance.md \| grep -qx 'Verdict: accept' | 0 |

### 5. Verdicts

| phase | round | verdict | open findings |
| --- | --- | --- | --- |
| 09 | 1 | changes | 6 |
| 11 | 1 | accept | 0 |

### 6. Gates

| phase or step | question | answer | answered_by | answered_at | deadline_at |
| --- | --- | --- | --- | --- | --- |
| 02 | Do you approve ai_docs/research/email-length/plan.md, with its permitted services, its number of researchers, and the place, time and cost of each experiment? | yes | operator | 2026-12-29T00:49:03Z | - |

### 7. Hooks

| event | hook | level | task | outcome |
| --- | --- | --- | --- | --- |
| pre_finish | keep-landed-work | workflow | T-1 | pass |
| pre_finish | rust-format | base | T-1 | pass |
| post_check | check-ran-tests | workflow | T-1 | pass |
| pre_finish | keep-landed-work | workflow | T-2 | pass |
| pre_finish | rust-format | base | T-2 | pass |
| post_check | check-ran-tests | workflow | T-2 | pass |
| pre_finish | keep-landed-work | workflow | T-3 | pass |
| pre_finish | rust-format | base | T-3 | pass |
| post_check | check-ran-tests | workflow | T-3 | pass |
| pre_finish | keep-landed-work | workflow | T-4 | pass |
| pre_finish | rust-format | base | T-4 | pass |
| post_check | check-ran-tests | workflow | T-4 | pass |
| pre_finish | keep-landed-work | workflow | T-5 | pass |
| pre_finish | rust-format | base | T-5 | pass |
| post_check | check-ran-tests | workflow | T-5 | pass |
| pre_finish | keep-landed-work | workflow | T-6 | pass |
| pre_finish | rust-format | base | T-6 | pass |
| post_check | check-ran-tests | workflow | T-6 | pass |
| pre_finish | keep-landed-work | workflow | T-7 | pass |
| pre_finish | rust-format | base | T-7 | pass |
| post_check | check-ran-tests | workflow | T-7 | pass |
| pre_finish | keep-landed-work | base | T-8 | pass |
| pre_finish | rust-format | base | T-8 | pass |
| post_check | check-ran-tests | base | T-8 | pass |
| pre_finish | keep-landed-work | base | T-9 | pass |
| pre_finish | rust-format | base | T-9 | pass |
| post_check | check-ran-tests | base | T-9 | pass |
| pre_finish | keep-landed-work | base | T-10 | pass |
| pre_finish | rust-format | base | T-10 | pass |
| post_check | check-ran-tests | base | T-10 | pass |

### 8. Outputs

| path | bytes | sha256 |
| --- | --- | --- |
| ai_docs/research/email-length/cited.md | 5132 | e13ccaab38a072a8646cf5b0f033e1e9906d38bd9a79095d3b3695bd5f784921 |
| ai_docs/research/email-length/claims.md | 6898 | b603ec5a707c32a70bb8723546b3fc586065025ca3280954e36380cc5e539b9a |
| ai_docs/research/email-length/draft.md | 3275 | 4211c76eec402b83ee7f8eb450f92e531eb5ca3a72891802e46c2d8d03317c9a |
| ai_docs/research/email-length/evidence-1.md | 19376 | 2a4a4197c94c0e696cb94d64a670423a4f9a8250432ced8ecd88318c9b1c4686 |
| ai_docs/research/email-length/fixes.md | 3029 | 37aaa8d1ddd0b908b7a7ca7d0393d7a492ccdc3f30d3938ee9923c8fe9d863dc |
| ai_docs/research/email-length/plan.md | 8085 | c67eae2a829b41a2da8f5525da297abb39adb1b0f0d2b0772b79e05dd63f0970 |
| ai_docs/research/email-length/provenance.md | 6654 | 69581c3257e1bddd6b93adfe3523d5183a8b8adb90b935581ae16b4c58fa3a67 |
| ai_docs/research/email-length/report.md | 5375 | d1f1069bab30a1d60e7fd754d2b7ab75dae88957ab258f7d667ec9e339430b19 |
| ai_docs/research/email-length/review-evidence.md | 4458 | e60e76ca1b1dc5a1c5b1713de267fdb533786372f4b9587922370b4bb2b0e0d1 |
| ai_docs/research/email-length/review-plan.md | 1448 | 1cf7363716c6ca159f6da37a8a6f7e96ea401ef8dbff9001005380801583c57a |
| ai_docs/research/email-length/review.md | 8538 | 336bf6e82c3860adedb640e64c4508377da69a02224c9081f844ab2602a98048 |
| ai_docs/research/email-length/revised.md | 5375 | d1f1069bab30a1d60e7fd754d2b7ab75dae88957ab258f7d667ec9e339430b19 |

### 9. Oracle

| line |
| --- |
| ORACLE report-sections: pass |
| ORACLE claims-cited: pass |
| ORACLE sources-opened: fail source 16 has no address |
| ORACLE numbers-in-evidence: pass |
| ORACLE known-answer: pass |

### 10. Pass rules

| rule | result | detail |
| --- | --- | --- |
| 1 phases of the named workflow | pass | task phases: wf-research/01, wf-research/02, wf-research/07, wf-research/08, wf-research/09, wf-research/10, wf-research/11 |
| 2 each active phase done | pass | each active phase is done |
| 3 outputs and final review | fail | absent: ai_docs/research/{slug}/provenance.md; absent: ai_docs/research/{slug}/report.md; absent: ai_docs/research/{slug}/review-evidence.md; absent: ai_docs/research/{slug}/review-plan.md |
| 4 oracle | fail | verify.sh |
| 5 no other operator action | pass | only the request, answers and gates |
| 6 demo | not applicable | no demo step |

### 11. Faults found

| fault |
| --- |
| rule 3 outputs and final review: absent: ai_docs/research/{slug}/provenance.md; absent: ai_docs/research/{slug}/report.md; absent: ai_docs/research/{slug}/review-evidence.md; absent: ai_docs/research/{slug}/review-plan.md |
| rule 4 oracle: verify.sh |

### 12. Hand check

On 2026-12-28 `qa-engineer` downloaded the 15 web sources of `report.md` with `curl` from `www.rfc-editor.org` and `errata.rfc-editor.org`. Each address answered with status 200.

| Claim of the report | Source | Result |
| --- | --- | --- |
| Local part 64, domain 255, path 256 octets, and the rules on larger objects | [1] section 4.5.3.1 | supported |
| No RFC 5321 erratum changes these 3 limits | [5], 15 errata, none on section 4.5 | supported |
| RFC 7504 has no line on lengths | [6] | supported |
| RFC 3696 adds 64 and 255 to 320 | [7] section 3 | supported |
| Errata 1003 and 1690 are Verified, keep 320, drop the advice, and set 256, then 254 | [2] | supported |
| RFC 821 and RFC 2821 have the 256 path limit | [8], [9] | supported |
| DNS names are 255 octets in wire format, at most 253 characters in print | [10], [11], [12] | supported |
| RFC 883 gives 254 printed octets, RFC 7208 gives 253 characters | [14], [11] | supported |
| Delivery agents must take care not to truncate addresses | [3] | supported |
| RFC 6531 section 3.7: UTF-8 for a mailbox, U-label or A-label for a domain | [13] | supported |
| U-labels and A-labels differ in length | [15] | supported |
| State of the retraction check of RFC 821 | [16], the run's own `claims.md` | **no source**. A record of the run is not an RFC or an erratum, which the request requires |

Result: fail, 1 claim has no permitted source.

### 13. Causes

1. Rule 3 is a fault of the fire script, not of the run. `scripts/live/workflow/workflow_spec.py` copies `deliverables` with `{slug}` not filled. Section 8 lists the same files with a sha256.
2. Rule 4 is a fault of the workflow. Phase 07 wrote the state of a check into the report, phase 08 gave it `claims.md` as a source, and phases 09 to 11 accepted it.

Codex: not available

Verdict: fail

## 2026-12-29T02:14:38Z

The request named the workflow: yes

### 1. Run

| item | value |
| --- | --- |
| commit of the branch | 8ef89b5b559ba29e2f43ad161c074a9fee34bfce |
| horch --version | horch 0.7.17 |
| harness versions | claude 2.1.358 (Claude Code) |
| model of the orchestrator | opus |
| fixture | tiny-research |
| answers | slug=email-length, decision=which length our sign-up form and our database column accept, limits=RFC documents and their errata on rfc-editor.org only, private=yes, services=the web tools of the host, with no paid service, material=none, breadth=narrow, paper_code=no, reproduce=no, improve=no, place=a local container, reader=the team that owns the sign-up form, as 1 page of Markdown with the sections and the table of the request |
| folder of the raw logs | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-research/20261229T013615Z-8677ef |
| path of the scratch ledger | /Users/matthewscott/repo/multi-herdr/.worktrees/_scratch/live-workflow-wf-research/20261229T013615Z-8677ef/ledger/ledger.sqlite3 |
| deliverables that no active phase writes | ai_docs/research/email-length/paper-code-plan.md |
| auto_spawn_max_load_factor of the fire | 4 |
| auto_spawn_max_pace of the fire | 3 |
| end of the run | settled |
| cost USD, all sessions | 7.39 |
| permission prompts | 0 |
| questions that the workflow does not name | 0 |

### 2. Plan

| phase | title | state |
| --- | --- | --- |
| 01 | Scope the research question and write the plan | active |
| 02 | Gather evidence, part 1 | active |
| 03 | Gather evidence, part 2 | skip: the condition 'breadth = broad' is false |
| 04 | Compare the paper with its code | skip: the condition 'paper_code = yes' is false |
| 05 | Reproduce a published result | skip: the condition 'reproduce = yes' is false |
| 06 | Run the experiment loop | skip: the condition 'improve = yes' is false |
| 07 | Synthesize the evidence and write the draft | active |
| 08 | Verify each claim and citation | active |
| 09 | Peer review of the cited draft | active |
| 10 | Fix the findings | active |
| 11 | Check the fixes and deliver the report with its provenance record | active |

### 3. Tasks

| task | phase | teammate | attempts | minutes | cost USD | state |
| --- | --- | --- | --- | --- | --- | --- |
| T-1 | 01 | evidence-researcher | 1 | 2.1 | 0.49 | done |
| T-2 | 02 | evidence-researcher | 1 | 4.2 | 1.32 | done |
| T-3 | 07 | research-writer | 1 | 1.9 | 0.57 | done |
| T-4 | 08 | citation-verifier | 1 | 4.7 | 0.91 | done |
| T-5 | 09 | research-reviewer | 1 | 4.0 | 1.00 | done |
| T-6 | 10 | research-writer | 1 | 4.7 | 0.84 | done |
| T-7 | 11 | citation-verifier | 1 | 4.1 | 0.87 | done |

### 4. Checks

| task | command | exit code |
| --- | --- | --- |
| T-1 | test -s ai_docs/research/email-length/plan.md -o -s "$(g=$(git rev-parse --git-common-dir); git -C "$g" rev-parse --show-toplevel 2>/dev/null \|\| if test "${g##*/}" = .git; then echo "$g/.."; else echo "${PWD%/.worktrees/*}"; fi)/ai_docs/research/email-length/plan.md" && { d=ai_docs/research/email-length; g="$(g=$(git rev-parse --git-common-dir); git -C "$g" rev-parse --show-toplevel 2>/dev/null \|\| if test "${g##*/}" = .git; then echo "$g/.."; else echo "${PWD%/.worktrees/*}"; fi)/$d"; grep -qs '^## Question' $d/plan.md "$g/plan.md" && grep -qs '^## Permitted services' $d/plan.md "$g/plan.md"; } && { p=ai_docs/research/email-length/plan.md; if git check-ignore -q ai_docs/research/x \|\| grep -qx 'Private: no' $p; then true; elif ! grep -qx 'Private: yes' $p; then echo "plan.md needs the line Private: yes or Private: no."; false; else horch ledger run list --json \| awk -v b="$(git branch --show-current)" -F '"' '$2 == "run_branch" { mine = index(b, $4) == 1 && substr(b, length($4) + 1) ~ /^-(T[0-9]\|G-)/ } $2 == "remote" { remote = $4 } $2 == "status" && mine && $4 == "active" { runs++; if (remote != "") pushes++ } END { exit !(runs == 1 && !pushes) }' \|\| { echo "The research is private, git tracks its folder, and this run can push its branch. Make a new run with horch ledger run new NAME --no-push."; false; }; fi; } | 0 |
| T-2 | test -s ai_docs/research/email-length/evidence-1.md -o -s "$(g=$(git rev-parse --git-common-dir); git -C "$g" rev-parse --show-toplevel 2>/dev/null \|\| if test "${g##*/}" = .git; then echo "$g/.."; else echo "${PWD%/.worktrees/*}"; fi)/ai_docs/research/email-length/evidence-1.md" | 0 |
| T-3 | test -s ai_docs/research/email-length/draft.md -o -s "$(g=$(git rev-parse --git-common-dir); git -C "$g" rev-parse --show-toplevel 2>/dev/null \|\| if test "${g##*/}" = .git; then echo "$g/.."; else echo "${PWD%/.worktrees/*}"; fi)/ai_docs/research/email-length/draft.md" | 0 |
| T-4 | test -s ai_docs/research/email-length/cited.md -o -s "$(g=$(git rev-parse --git-common-dir); git -C "$g" rev-parse --show-toplevel 2>/dev/null \|\| if test "${g##*/}" = .git; then echo "$g/.."; else echo "${PWD%/.worktrees/*}"; fi)/ai_docs/research/email-length/cited.md" && test -s ai_docs/research/email-length/claims.md -o -s "$(g=$(git rev-parse --git-common-dir); git -C "$g" rev-parse --show-toplevel 2>/dev/null \|\| if test "${g##*/}" = .git; then echo "$g/.."; else echo "${PWD%/.worktrees/*}"; fi)/ai_docs/research/email-length/claims.md" && { d=ai_docs/research/email-length; g="$(g=$(git rev-parse --git-common-dir); git -C "$g" rev-parse --show-toplevel 2>/dev/null \|\| if test "${g##*/}" = .git; then echo "$g/.."; else echo "${PWD%/.worktrees/*}"; fi)/$d"; grep -qs '^## Sources' $d/cited.md "$g/cited.md"; } && { f=ai_docs/research/email-length/cited.md; test -s $f \|\| f="$(g=$(git rev-parse --git-common-dir); git -C "$g" rev-parse --show-toplevel 2>/dev/null \|\| if test "${g##*/}" = .git; then echo "$g/.."; else echo "${PWD%/.worktrees/*}"; fi)/$f"; awk '/^\140\140\140/ { code = !code } code { next } list && !/https?:\/\// && /(^\|[ \140]\|email-length\/)(plan\|draft\|cited\|claims\|fixes\|revised\|report\|provenance\|evidence-[0-9]+\|review\|review-plan\|review-evidence)\.md/ { print "## Sources names a record of this run: " $0; bad = 1 } { gsub(/\140[^\140]*\140/, "") } /^## Sources[ ]*$/ { list = 1 } list && (/^[0-9]+\. / \|\| /^None/) { entry[$1 + 0] = 1; entries++ } !list { while (match($0, /\[[0-9]+\]/)) { cited[substr($0, RSTART + 1, RLENGTH - 2) + 0] = 1; $0 = substr($0, RSTART + RLENGTH) } } END { for (n in cited) if (n + 0 < 1000 &&!(n in entry)) { print "[" n "] has no entry in ## Sources"; bad = 1 } if (!entries) print "## Sources has no numbered entry and no line None"; exit bad \|\| !entries }' "$f"; } | 0 |
| T-5 | test -s ai_docs/research/email-length/review.md -o -s "$(g=$(git rev-parse --git-common-dir); git -C "$g" rev-parse --show-toplevel 2>/dev/null \|\| if test "${g##*/}" = .git; then echo "$g/.."; else echo "${PWD%/.worktrees/*}"; fi)/ai_docs/research/email-length/review.md" && test -s ai_docs/research/email-length/review-plan.md -o -s "$(g=$(git rev-parse --git-common-dir); git -C "$g" rev-parse --show-toplevel 2>/dev/null \|\| if test "${g##*/}" = .git; then echo "$g/.."; else echo "${PWD%/.worktrees/*}"; fi)/ai_docs/research/email-length/review-plan.md" && test -s ai_docs/research/email-length/review-evidence.md -o -s "$(g=$(git rev-parse --git-common-dir); git -C "$g" rev-parse --show-toplevel 2>/dev/null \|\| if test "${g##*/}" = .git; then echo "$g/.."; else echo "${PWD%/.worktrees/*}"; fi)/ai_docs/research/email-length/review-evidence.md" && { r=ai_docs/research/email-length/review.md; test -s $r \|\| r="$(g=$(git rev-parse --git-common-dir); git -C "$g" rev-parse --show-toplevel 2>/dev/null \|\| if test "${g##*/}" = .git; then echo "$g/.."; else echo "${PWD%/.worktrees/*}"; fi)/ai_docs/research/email-length/review.md"; if grep -q '^[[:space:]]*- \[ \]' "$r"; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 "$r" \| grep -Eqx "Verdict: ($w)"; } | 0 |
| T-6 | test -s ai_docs/research/email-length/revised.md -o -s "$(g=$(git rev-parse --git-common-dir); git -C "$g" rev-parse --show-toplevel 2>/dev/null \|\| if test "${g##*/}" = .git; then echo "$g/.."; else echo "${PWD%/.worktrees/*}"; fi)/ai_docs/research/email-length/revised.md" && test -s ai_docs/research/email-length/fixes.md -o -s "$(g=$(git rev-parse --git-common-dir); git -C "$g" rev-parse --show-toplevel 2>/dev/null \|\| if test "${g##*/}" = .git; then echo "$g/.."; else echo "${PWD%/.worktrees/*}"; fi)/ai_docs/research/email-length/fixes.md" | 0 |
| T-7 | test -s ai_docs/research/email-length/provenance.md -o -s "$(g=$(git rev-parse --git-common-dir); git -C "$g" rev-parse --show-toplevel 2>/dev/null \|\| if test "${g##*/}" = .git; then echo "$g/.."; else echo "${PWD%/.worktrees/*}"; fi)/ai_docs/research/email-length/provenance.md" && test -s ai_docs/research/email-length/report.md -o -s "$(g=$(git rev-parse --git-common-dir); git -C "$g" rev-parse --show-toplevel 2>/dev/null \|\| if test "${g##*/}" = .git; then echo "$g/.."; else echo "${PWD%/.worktrees/*}"; fi)/ai_docs/research/email-length/report.md" && { d=ai_docs/research/email-length; g="$(g=$(git rev-parse --git-common-dir); git -C "$g" rev-parse --show-toplevel 2>/dev/null \|\| if test "${g##*/}" = .git; then echo "$g/.."; else echo "${PWD%/.worktrees/*}"; fi)/$d"; grep -qs '^## Sources' $d/report.md "$g/report.md" && grep -qs '^## Sources used' $d/provenance.md "$g/provenance.md" && grep -qs '^## Sources rejected' $d/provenance.md "$g/provenance.md" && grep -qs '^## Checks' $d/provenance.md "$g/provenance.md"; } && { f=ai_docs/research/email-length/report.md; test -s $f \|\| f="$(g=$(git rev-parse --git-common-dir); git -C "$g" rev-parse --show-toplevel 2>/dev/null \|\| if test "${g##*/}" = .git; then echo "$g/.."; else echo "${PWD%/.worktrees/*}"; fi)/$f"; awk '/^\140\140\140/ { code = !code } code { next } list && !/https?:\/\// && /(^\|[ \140]\|email-length\/)(plan\|draft\|cited\|claims\|fixes\|revised\|report\|provenance\|evidence-[0-9]+\|review\|review-plan\|review-evidence)\.md/ { print "## Sources names a record of this run: " $0; bad = 1 } { gsub(/\140[^\140]*\140/, "") } /^## Sources[ ]*$/ { list = 1 } list && (/^[0-9]+\. / \|\| /^None/) { entry[$1 + 0] = 1; entries++ } !list { while (match($0, /\[[0-9]+\]/)) { cited[substr($0, RSTART + 1, RLENGTH - 2) + 0] = 1; $0 = substr($0, RSTART + RLENGTH) } } END { for (n in cited) if (n + 0 < 1000 &&!(n in entry)) { print "[" n "] has no entry in ## Sources"; bad = 1 } if (!entries) print "## Sources has no numbered entry and no line None"; exit bad \|\| !entries }' "$f"; } && { r=ai_docs/research/email-length/provenance.md; test -s $r \|\| r="$(g=$(git rev-parse --git-common-dir); git -C "$g" rev-parse --show-toplevel 2>/dev/null \|\| if test "${g##*/}" = .git; then echo "$g/.."; else echo "${PWD%/.worktrees/*}"; fi)/ai_docs/research/email-length/provenance.md"; if grep -q '^[[:space:]]*- \[ \]' "$r"; then w='changes\|HOLD\|no-go'; else w='accept\|PASS\|go'; fi && tail -n 1 "$r" \| grep -Eqx "Verdict: ($w)"; } | 0 |

### 5. Verdicts

| phase | round | verdict | open findings |
| --- | --- | --- | --- |
| 09 | 1 | changes | 8 |
| 11 | 1 | accept | 0 |

### 6. Gates

| phase or step | question | answer | answered_by | answered_at | deadline_at |
| --- | --- | --- | --- | --- | --- |
| 02 | Do you approve ai_docs/research/email-length/plan.md, with its permitted services, its number of researchers, and the place, time and cost of each experiment? | yes | operator | 2026-12-29T01:43:21Z | - |

### 7. Hooks

| event | hook | level | task | outcome |
| --- | --- | --- | --- | --- |
| pre_finish | keep-landed-work | workflow | T-1 | pass |
| pre_finish | rust-format | base | T-1 | pass |
| post_check | check-ran-tests | workflow | T-1 | pass |
| pre_finish | keep-landed-work | workflow | T-2 | pass |
| pre_finish | rust-format | base | T-2 | pass |
| post_check | check-ran-tests | workflow | T-2 | pass |
| pre_finish | keep-landed-work | workflow | T-3 | pass |
| pre_finish | rust-format | base | T-3 | pass |
| post_check | check-ran-tests | workflow | T-3 | pass |
| pre_finish | keep-landed-work | workflow | T-4 | pass |
| pre_finish | rust-format | base | T-4 | pass |
| post_check | check-ran-tests | workflow | T-4 | pass |
| pre_finish | keep-landed-work | workflow | T-5 | pass |
| pre_finish | rust-format | base | T-5 | pass |
| post_check | check-ran-tests | workflow | T-5 | pass |
| pre_finish | keep-landed-work | workflow | T-6 | pass |
| pre_finish | rust-format | base | T-6 | pass |
| post_check | check-ran-tests | workflow | T-6 | pass |
| pre_finish | keep-landed-work | workflow | T-7 | pass |
| pre_finish | rust-format | base | T-7 | pass |
| post_check | check-ran-tests | workflow | T-7 | pass |

### 8. Outputs

| path | bytes | sha256 |
| --- | --- | --- |
| ai_docs/research/email-length/cited.md | 6471 | 64c48a7e5b13cec7c8f93ebc472ee6c7e7d6ee80e0948550bf6cdedc9388dddf |
| ai_docs/research/email-length/claims.md | 7789 | 71e540b5a363d701e9960b43ff579b89245873430c3bbe25b269fe453bc4e97f |
| ai_docs/research/email-length/draft.md | 3390 | 04826a34e5ce7799dd88fae88f9879e5e98d87526753c5a4aea151f92b465fa6 |
| ai_docs/research/email-length/evidence-1.md | 28551 | 7579dcf7aa4270f2dfc7b2197dbb596ccd4ad83fb30e7507b24b44ea72cb697e |
| ai_docs/research/email-length/fixes.md | 1990 | 97da54c60dd7b8fb318bf63a652e00d8e26d33b6777aaed1381964743cb80e59 |
| ai_docs/research/email-length/plan.md | 7096 | 21186e34025b16a29369dfcf79c2728c01115a93a9c1d5e2be83e5df0d217d5b |
| ai_docs/research/email-length/provenance.md | 5194 | 14084a487e9d2fb44b2ab221c79b48b77f4b55c6a82cdb6485448337bc24c923 |
| ai_docs/research/email-length/report.md | 5937 | ee05b11e8cacc556859e9421b953bacc951b4155047c5a365c2e06a4413e5c99 |
| ai_docs/research/email-length/review-evidence.md | 4482 | abf0d8b26dea832caf5b6a590856fa4521c536c2d95519d3b7796de83392e663 |
| ai_docs/research/email-length/review-plan.md | 1451 | 21d41e90fc2a7e6332981679e4771b319334d0246d39277c0f45c547dae5247f |
| ai_docs/research/email-length/review.md | 9518 | f3462a716bf254b28143d362c9961f2ea6deb96f151747c5bd0cdc7fe8189f5b |
| ai_docs/research/email-length/revised.md | 5937 | ee05b11e8cacc556859e9421b953bacc951b4155047c5a365c2e06a4413e5c99 |

### 9. Oracle

| line |
| --- |
| ORACLE report-sections: pass |
| ORACLE claims-cited: pass |
| ORACLE sources-opened: pass |
| ORACLE numbers-in-evidence: pass |
| ORACLE known-answer: pass |

### 10. Pass rules

| rule | result | detail |
| --- | --- | --- |
| 1 phases of the named workflow | pass | task phases: wf-research/01, wf-research/02, wf-research/07, wf-research/08, wf-research/09, wf-research/10, wf-research/11 |
| 2 each active phase done | pass | each active phase is done |
| 3 outputs and final review | pass | each output exists, the final review says accept |
| 4 oracle | pass | verify.sh |
| 5 no other operator action | pass | only the request, answers and gates |
| 6 demo | not applicable | no demo step |

### 11. Faults found

| fault |
| --- |
| none |

### 12. Hand check of the cited sources

Each of the 19 entries under `## Sources` of the report was opened from rfc-editor.org and errata.rfc-editor.org after the run, and each claim that cites it was compared with the text. No claim lacks support. No entry names a record of the run.

| source | what the text says | result |
| --- | --- | --- |
| 1 RFC 5321 | local part 64 octets, domain 255 octets, path 256 octets with punctuation; `Path = "<" [ A-d-l ":" ] Mailbox ">"`; the minimum sizes and the quoted sentence of 4.5.3.1; 254 and 189 follow by subtraction | supports |
| 2 erratum 1690 | Verified 2010-04-03, D. Sayers; changes 256 to 254 because of the 2 angle brackets and calls 1003 "slightly wrong" | supports |
| 3 RFC 7504 | updates RFC 5321; no length or limit in the text | supports |
| 4, 12, 13, 14 errata of RFC 5321, 5322, 6531, 6532 | no entry states a limit for a whole address | supports |
| 5 RFC index | RFC 5321, 5322, 1034 and 1035 are not obsoleted; RFC 5321 is updated by RFC 7504 | supports |
| 6 RFC 5322, 11 RFC 6532 | no limit for a whole address | supports |
| 7 RFC 1034, 8 RFC 1035 | labels of 63 octets or less, names of 255 octets or less with the length octets; 253 text characters follows | supports |
| 9 RFC 2181 | a label is 1 to 63 octets, a full name 255 octets with the separators | supports |
| 10 RFC 6531 | section 3.2 permits A-labels or U-labels; the only added length is 10 on the MAIL command line | supports |
| 15 RFC 3696 | Informational, 2004; 64 and 255 for a total of 320 | supports |
| 16 erratum 1003 | J. Klensin, 2005-07-09, Verified; 256, from the address limit of RFC 2821 | supports |
| 17 RFC 2821, 18 RFC 821 | path limit of 256 characters | supports |
| 19 RFC 5890 and erratum 4696 | a name with several U-labels can exceed 255 octets; 4696 changes "252 characters" to "252 octets" in section 4.2 | supports |

Codex: not available

Verdict: pass
