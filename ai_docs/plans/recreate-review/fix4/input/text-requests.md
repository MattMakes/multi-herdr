# From K5 (T-194): text

[opus-hardening-53] NOTE: 2 texts of skills/app-recreate/ need 1 sentence each. I did not edit them because they are not in my Own list.
1. skills/app-recreate/references/process.md, section 'status and next', after the sentence about drafts, add: 'When a handed-off spec does not match the package, it also prints handoff_lost: each unit with its reason. Hand off the draft of each such unit again.'
2. skills/app-recreate/roles/observer.md, after 'It is a JSON object with these keys and no other key:', add: 'Write the file as UTF-8 with no byte order mark. Settlement refuses a plan with a byte order mark or a repeated key.'
# From K1 (T-190, export): text

[opus-hardening-49] NOTE: K1 changes export behavior. The text skills/app-recreate/references/export-and-compare.md is not mine. Its owner must change 2 lines.
Line 118: replace 'and in `retained` each earlier file that stays in the repository but is not in `tree/`.' with 'and in `retained` each earlier file that stays in the committed tree but is not in `tree/`, with the digest and mode of the committed file.'
Line 126, exit 2 row: replace 'or a person changed a file that the export writes or removes' with 'a person changed or deleted a file that the export writes or removes, a person staged a change while the export ran, or an export record row for a file that git does not track in HEAD'.
SKILL.md does not change.
