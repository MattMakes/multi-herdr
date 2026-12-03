# Issue triage 29: hark bank and refsets (#445, #446, #447)

The operator changed the scope to triage only. This branch has no code change, so no patch exists.

## #445 VALID

Evidence:

- `skills/hark/engine/hark/forge/bank/_build.py:54` still defines `KNOWN_WARNINGS` with the same 16 ids.
- `skills/hark/engine/hark/forge/bank/_build.py:631` (`_derived`) skips the sfx check for these ids, so `build --derive` keeps them in `forge_v2.json` without an audit.
- I rendered each id with `bank.render(sid)[1]["checks"]["ok"]` on the run branch. 9 ids still fail: `hover_tick/detent`, `logo_sting/reverse_bloom`, `logo_sting/zip_ping`, `pop/2`, `pro_hover_tick/air`, `pro_logo_sting/sweep_hit`, `pro_pop/bloop`, `pro_shimmer/m3`, `pro_zip/up_hi`. 7 ids now pass: `glitch/dropout`, `pro_hover_tick/glass`, `pro_typing_key/soft`, `pro_zip/arc`, `pro_zip/up`, `typing_key/laptop`, `typing_key/light`.
- The 7 passing ids can leave `KNOWN_WARNINGS` with no data change, because `_derived` then audits them and they pass.

Change: none.

Worth fixing: yes
Value: medium
Effort: medium
Reason: Removing the 7 passing ids is a small edit, but the 9 failing takes need new recipe params found by listening and re-rendering, then a bank rebuild.

## #446 VALID

Evidence:

- `skills/hark/engine/hark/forge/engine/refsets.py:39` defines `KIT_BENCH: list[str] = []`.
- Readers: `skills/hark/engine/hark/forge/engine/refsets.py:132` (`held_out`) and `skills/hark/engine/hark/surfaces/gallery_inputs.py:532` (`_held_names`). Both get an empty set outside tests.
- The specs require the mechanism: `docs/specs/hark/forge-core.md:78` ("fill it from our kit manifest where a kit file shares a source with a bench ref", default "empty list") and `docs/specs/hark/forge-core-refsets-viz.md:81` ("keep the mechanism").
- The kit manifest is local dev data: `skills/hark/engine/hark/forge/engine/eval/build_refsets.py:3` says the manifest and registry "stay local; nothing here is committed", and `build_refsets.py:25` reads `out/refs/kit_manifest.json`. No committed file names a kit file cut from a bench source, so the empty list is the correct committed value.
- `skills/hark/engine/tests/surfaces/test_gallery.py:26` and `:84` set the 8 G4.4 stems by monkeypatch, so the stem path is tested.

Change: none.

Worth fixing: no
Value: low
Effort: small
Reason: The empty list is the correct value while the kit manifest stays local, and removing the mechanism goes against 2 specs and the gallery tests for a gain of about 3 lines.

## #447 VALID

Evidence:

- `skills/hark/engine/tests/bank/conftest.py:199` (`OPEN_FORGE04`) and `:200` (`DROPPED_DERIVED`) still list the 2 and 6 ids. The `open_ids` fixture (`conftest.py:207`) feeds them to `tests/bank/test_bank.py:22`, `:462`, `tests/bank/test_sfx.py:134` and `tests/bank/test_kit.py:311`.
- The shipped data still has the gaps. `hark/forge/bank/data/forge_v2.json` lists under `dropped` the 6 ids `pro_typing_run/{blip,double,glass,soft,standard,tick}`. `hark/forge/bank/data/forge04.json` has 49 entries and holds neither `mallet/pluck` nor `whoosh_big/thump_deep`.
- The lists are not a test hack alone: they mirror the shipped files, and `test_bank.py:32` and `:464` assert that match. Removing an id needs the take or recipe fixed and the bank rebuilt first.
- Last data change: `git log -- skills/hark/engine/hark/forge/bank/data/` gives `e64bf896`.

Change: none.

Worth fixing: yes
Value: medium
Effort: medium
Reason: 8 catalog sounds are missing from the shipped bank, and closing them needs new takes or `pro_typing_run` recipe renders that pass sfx check, then a rebuild.

## Outside my scope

- `skills/hark/engine/README.md:73` names `OPEN_DERIVED`, but the constant is `DROPPED_DERIVED` (`skills/hark/engine/tests/bank/conftest.py:200`).
- The hark engine tests have no CI job and no project venv. I ran them with a new `uv` venv and `pip install -e ".[dev]"`. At machine load average 32 to 45, `pytest tests/bank` did not finish in 600 s, so I have no baseline result.
