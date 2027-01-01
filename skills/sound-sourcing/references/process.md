# The process: roles, commands, thresholds

The lead runs 11 steps. One writer per file stops lost edits and fixes that cancel each other out. The step table
(owner, output, gate) and the rules for rounds, stopping and a blocked step are in `SKILL.md` only.

## Placeholders

A sub-agent never sees `{{...}}`: the lead fills each one first.

| placeholder | value |
|---|---|
| `{{PY}}`, `{{HARK}}`, `{{SKILL}}`, `{{ROOT}}` | as in `SKILL.md`, Setup |
| `{{CATEGORY}}`, `{{PREFIX}}` | the agent's category and its name prefix (Names) |
| `{{FILM}}`, `{{VIDEO}}`, `{{CUES}}` | film name, rendered video, cue file |
| `{{ROUND}}` | critique round number |
| `{{RENDER}}`, `{{REPORT}}`, `{{TRACE}}`, `{{QA_JSON}}` | the render folder under review, its mix report, trace and QA report |
| `{{CHANGED}}`, `{{FIXED}}` | what changed since the last round (check it hardest); what is fixed (do not raise it again) |
| `{{BAR_REFERENCE}}` | the quality target in 1 line |
| `{{NEEDS}}`, `{{NEED_DESCRIPTION}}`, `{{SINGLE_EVENT_DESCRIPTION}}`, `{{EVENTS}}` | the needs, query texts and cue classes of 1 agent |
| `{{KEY}}`, `{{BPM}}`, `{{BEATS_PER_BAR}}`, `{{BAR}}`, `{{FILM_BARS}}`, `{{DROP_T}}`, `{{DROP_BAR}}`, `{{BREAKDOWN}}`, `{{LOGO_T}}`, `{{DURATION}}` | music facts and key moments |
| `{{CRITIC_REPORTS}}` | the critics' JSON, for the fixer |

## Names

A design item's name starts with its category's prefix: `ui.` for `ui`, `kb.` for `keyboard`, `mo.` for `motion`,
`im.` for `impacts`, `am.` for `ambience`, `mu.` for `music`. `foley` or any added category gets 2 letters of your
choice, stated in the brief.

A downloaded file's name and manifest `id` start with its library's code: `fs-<id>_<slug>.<ext>` for Freesound,
`mk-<id>_<slug>.<ext>` for Mixkit, and for any other library a short code of your choice, stated in the
brief. `rights_audit.py` compares the number in an `fs-` or `mk-` id with the download URL. The manifest field
`source` holds the library's name (`freesound`), not the code.

## File layout (relative to the film root)

```
audio/SOUND_BRIEF.md                      the contract
audio/assets/<category>/                  downloads <source>-<id>_<slug>.<ext>; never commit or publish them
audio/assets/manifests/<category>.json    1 entry per recording (templates/manifest_entry.json)
audio/assets/manifests/rights.json        the rights audit (+ rights.md, rights.prev.json)
audio/assets/manifests/music_choice.json  the music decision record
audio/sounddesign.json                    top level: include, buses, master
audio/design/<category>.json              1 designer's fragment
out/cues.json                             cue events from the picture
out/audio/soundtrack.wav, premaster.wav, stems/, cache/
out/qa/                                   mix_report.json, master.json, adds.json, cues_sounded.json, qa.json
out/audio-review/                         per category and critic: dumps, variants, backups
CREDITS.md, out/CREDITS_description.txt
```

## Ownership

| role | brief | writes | reads |
|---|---|---|---|
| lead | `SKILL.md` | the brief, `audio/sounddesign.json`, final reports | everything |
| sourcing agent | `role-sourcing.md` | `audio/assets/<cat>/`, its manifest, `out/audio-review/<cat>/` | the brief |
| rights auditor | `role-rights-audit.md` | the agent fields of `rights.json`; manifest corrections it reports | manifests, item pages |
| music supervisor | `role-music.md` | `music_choice.json`, `audio/design/music.json`, `out/audio-review/music/` | candidates, the picture map |
| designer | `role-designer.md` | `audio/design/<cat>.json`, `out/audio-review/<cat>/` | its manifest, cues, solo renders |
| critic (1 per lens) | `role-critic-<lens>.md` | only `out/audio-review/critic_<lens>/` | render, design, trace |
| fixer | `role-fixer.md` | every fragment, top-level buses and master, in the fix round only | every critic report |

## Commands per step

Sourcing (step 2):

```
{{PY}} -I {{SKILL}}/scripts/analyze.py audio/assets/ui/* --png out/audio-review/ui --out out/audio-review/ui.json
{{HARK}} realness audio/assets/ui/
{{HARK}} rank "one dry laptop touchpad tap" audio/assets/ui/ --top 5
{{HARK}} match <file> "a wine bottle cork popping" --alts "a cap gun" "a paper bag burst"
{{HARK}} find <long take> "one press of a mechanical switch key" --top 8
```

Rights (step 3): `{{PY}} -I {{SKILL}}/scripts/rights_audit.py --root . --report out/qa/mix_report.json [--fetch]`.

Music (step 4): write `audio/arc.json` first, then
`{{PY}} -I {{SKILL}}/scripts/arrange.py <track> --cues out/cues.json --film-bpm 120 --arc audio/arc.json --out out/audio-review/music/arrange.json`.
On LOW downbeat confidence it prints 2 grids: pick one by the first note, the section entries and the chord changes,
and rerun with `--phase N`.

Solo verification (step 5), per fragment:

```
{{PY}} -I {{SKILL}}/scripts/mix.py --only ui --dump out/audio-review/ui/dump
{{PY}} -I {{SKILL}}/scripts/mix.py --only ui --trace out/audio-review/ui/adds.json --out out/audio-review/ui/solo.wav
{{PY}} -I {{SKILL}}/scripts/qa.py --only ui --report out/audio-review/ui/solo_report.json --stems out/audio-review/ui/solo_stems --trace out/audio-review/ui/adds.json --out out/audio-review/ui/qa.json
{{HARK}} timeline out/audio-review/ui/solo.wav --cues out/cues.json
```

Integrate (step 6): `mix.py --root . --design audio/sounddesign.json --cues out/cues.json --trace out/qa/adds.json`.
Clear missing files and a failed gate before the critique.

QA and listening (step 7):

```
{{PY}} -I {{SKILL}}/scripts/qa.py --layers
{{PY}} -I {{SKILL}}/scripts/qa.py --listen --realness --video out/film.mp4
{{HARK}} critique out/audio/soundtrack.wav --video out/film.mp4
{{HARK}} sheet out/audio/soundtrack.wav -o out/qa/sheet.png --video out/film.mp4 --cues out/qa/cues_sounded.json
```

Fix (step 9): 1 fixer merges the operations, checks the merged variant against the last `qa.json`, then runs
`variant.py --ops ... --apply --backup out/audio-review/backup_round<N>`. A confirmed deliberate exception gets
`"qa_ok": "<reason>"`.

Finish (step 10), once the master gate passes (thresholds below):

```
{{PY}} -I {{SKILL}}/scripts/rights_audit.py --report out/qa/mix_report.json
{{PY}} -I {{SKILL}}/scripts/credits.py --root . --design audio/sounddesign.json --rights audio/assets/manifests/rights.json
{{PY}} -I {{SKILL}}/scripts/mux.py --video out/film.mp4 --audio out/audio/soundtrack.wav --out out/film_sound.mp4
{{HARK}} timeline out/film_sound.mp4 --cues out/qa/cues_sounded.json
```

## Critic lenses

| lens | question | key evidence | brief |
|---|---|---|---|
| sync | does each sound land on its cause? | QA sync, frames, sample envelopes | `role-critic-sync.md` |
| edges | is anything cut, clicking or chopped? | QA clicks and edges, dumps, master ends | `role-critic-edges.md` |
| masking | can every effect be heard; is the layer too dense? | QA audibility (`--layers`), density | `role-critic-masking.md` |
| tonal | is the mix comfortable on phones and laptops? | QA harshness, band levels, low end, key | `role-critic-tonal.md` |
| director | does the soundtrack alone tell the story? | timeline, sheet, critique, loudness curve | `role-critic-director.md` |

## Thresholds and where they come from

| threshold | value | origin |
|---|---|---|
| master | -14 LUFS, ceiling 0.77, gate +-0.5 LU and <= -1.5 dBTP | web delivery practice; the ceiling leaves room for AAC overshoot |
| sync | lead <= 45 ms; impact peak <= +75 ms; whoosh apex +-45 ms; riser end -250..+30 ms (checked -300..+60) | measured norm of professional launch films: accents land -45..+75 ms, median +8 |
| audibility | read >= 6 clear, 3-6 ok, 0-3 barely, < 0 masked | 1/3-octave margin of the effect over everything else |
| harshness | 2-6 kHz 5 ms RMS more than 6 dB over the music's loudest presence peak | phones make that band painful first |
| density | about 5 designed effects per 10 s | launch-film norm (range 0-28) |
| LRA | 5-9 LU target, warn outside 4-10 | launch-film norm |

## Variants

A variant is a full copy of the design in its own folder. `variant.py --out DIR` patches only the changed values,
so `diff -r` shows exactly what a critic tried. `--render --qa` renders it and writes `DIR/qa.json`. Compare that
with `out/qa/qa.json` section by section. `--ops []` gives a bit-identical render of the base design. Interactions
show up only in a render: a high-shelf cut followed by `norm_peak_db` can make the cut band louder, because the
peak is normalised again after the EQ.

## Expected scale

On a good 60 s mix expect a handful of clicks inside recordings (their own transients), a few masked events
where layers stack, a few harsh events, 1-2 deliberate edge findings, and 1-2 cue events with no sound.
