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
