# TD-01: triage precision and the GATE 1 hold of findings outside product code

## Design

- Command: `recreate triage --task <C>`. No new command. `recreate gate1` keeps its present acknowledgement mechanism.
- Inputs: `C/inventory.json` (the role of each file), `C/quarantine/src`, `C/capabilities.json`, each read with
  `authority.trusted` as before.
- Records: `C/sweep/app-triage.json` and `C/gate1-packet.json`, both recorded with `authority.record` as before.
  Each finding gets 2 fields:
  - `path_class`: `product`, `test`, `fixture`, `tooling`, `docs` or `unknown`.
  - `held` (only on a held finding): `{"severity": <the severity before the hold>, "reason": <text>}`.
- Rule SCR-07 (decode then run) is a `malicious` finding only when 1 flow joins a decode step and a run step:
  the 2 steps are in 1 statement, or the decode statement binds 1 name (a variable or a file that it writes)
  and a later run statement of the same code unit names it. A statement is a part of a line between `;`
  separators outside quotes.
  - A decode step is a match of `sweep.DECODE`. A compress or deflate call is not a decode step.
  - A run step is dynamic code (`sweep.DYNAMIC`), a pipe into an interpreter, or a command that runs a file.
  - A hit whose line holds no decode step and no run step (evidence such as `);` or `{`) is not a finding.
  - A hit on a step line without a 1-hop flow is a `high` finding that needs acknowledgement.
- Rule SCR-04 with a credential file or the keychain is a `malicious` finding only when 1 flow joins a read and
  a network call (`NETWORK_CALL`): both in 1 statement, or the read binds 1 name that the network statement uses.
  - A read is a statement with a read operation (`open(`, `readFileSync(`, `cat`, `tar`, `security find-...`)
    whose text names the credential path, or names a variable bound to a statement that names the path.
  - A string literal that names a dotfile and is not read is not a read. With no read in the file, the hit is
    not a finding. A read with no 1-hop flow is a `high` finding that needs acknowledgement.
  - The whole-environment flow analysis of SCR-04 does not change.
- Path class, from the inventory role of the file and its path, in this order:
  1. no inventory role for the file: `unknown`.
  2. role `vendor` or `generated`: `product`.
  3. a folder named `fixtures`, `fixture`, `__fixtures__`, `testdata`, `test-data`, `test_data`, `__mocks__`,
     `__snapshots__`: `fixture`.
  4. role `test`: `test`.
  5. a first folder named `scripts`, `script`, `tools`, `tooling`, `.github`, `.circleci`, `.husky`, `ci`:
     `tooling`.
  6. a folder named `docs`, `doc` or `documentation`, or a text file (`.md`, `.rst`, `.txt`): `docs`.
  7. role `unknown`: `unknown`. Each other role: `product`.
- The hold: a `malicious` finding whose path class is `test`, `fixture` or `tooling` becomes `malicious: false`,
  `severity: high`, `requires_ack: true`, with `held`. Its id is in `security.acknowledge`. A `malicious`
  finding in `product`, `docs` or `unknown` code stays and aborts the triage.
- Exit codes of `recreate triage`: 0 awaiting the operator, 4 abort, 2 refusal. They do not change.
- Limits: the present limits stay (4 MiB per scanned file, 10000 characters per statement split). A line over
  10000 characters is 1 statement, so a decode and a run on it stay 1 flow (fail closed).
- The scan that `gate2` runs on the clean side gets the precise rules and `path_class`. It holds nothing: the
  hold is a GATE 1 step only.
- Not done: see the end of this file.

## Use

- The operator runs `recreate triage --task <C>`. Exit 4 still means a `malicious` finding in product, docs or
  unknown code, or a quarantine integrity problem. The operator does not overrule an exit 4.
- With exit 0, stderr names each held finding: `recreate triage: 1 malicious finding(s) of test, fixture or
  tooling files are held for acknowledgement: app-0003`. The packet lists each id in `security.acknowledge`.
- The operator reads each held finding in `C/gate1-packet.json` (`path_class`, `held.severity`, `held.reason`,
  `evidence`). To continue, the operator names each id in `acknowledged_findings` of the GATE 1 decision file.
  `recreate gate1` refuses an approval that leaves out 1 id. To stop, the operator writes `"proceed": false`.

## Example

A developer script `scripts/dev.mjs` runs `node -e` with text that `Buffer.from(..., 'base64')` decodes. SCR-07
finds 1 flow in 1 statement. The path class is `tooling`, so the finding is held:

```json
{"id": "app-0002", "rule": "SCR-07", "severity": "high", "malicious": false, "class": "threat",
 "requires_ack": true, "file": "scripts/dev.mjs", "role": "source", "path_class": "tooling",
 "held": {"severity": "critical", "reason": "a malicious finding in a tooling file: ..."}}
```

The same file at `src/dev.mjs` is `product`, stays `malicious`, and `recreate triage` exits 4.

## Limits

- A flow has at most 1 named hop: a variable, a `with ... as` name, or a file that a `>` redirect writes.
  A flow through 2 names is not proven: the finding is `high` and needs acknowledgement.
- A statement ends at `;` outside quotes. A statement over several lines is seen line by line.
- A credential path in a variable is followed 1 more hop: the variable that names the path, into a read.
- The tooling folders are checked only as the first folder of the path.
- The read operations are a fixed list. A read through another call is not seen as a read, so a literal path
  passed to an unknown loader with no read operation is not a finding.

## Not done

- SCR-03 (the API key variable in a unit with a network call) keeps its unit-wide join. The ticket names only
  the decode-then-run rule and the credential join.
- `sweep.py` is not changed. The rules still find their hits there, and the triage confirms or drops each hit.
  `sweep.py` is not in the Own list of this task, and `skill-intake` uses it too.
- `gate1.py` and `gate1-decision.schema.json` are not changed. The present `acknowledged_findings` mechanism
  covers a held finding by its id, so no new field is needed.
- The `app_audit` entries of an auditor keep their `malicious` flag with no path class. `app_audit.py` is not in the Own list of this task.
- The `gate2` scan of the clean side holds nothing. A malicious finding in our own tests must still stop a unit.
