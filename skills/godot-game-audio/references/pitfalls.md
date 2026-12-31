# Pitfalls: the full table

## Files and wiring

| Symptom | Cause | Fix |
| --- | --- | --- |
| A 48 kHz file reports 9 % too long | The report tool assumed 44.1 kHz | Read the rate from the header, or pass it |
| A one-shot feels late | Leading silence (for example 36 ms) in the recipe | Trim the start under 1 ms |
| A cue sounds harsh | Too much high energy | Compare the energy share above 3 kHz with a known soft cue |
| A focused file test passes, the suite fails | Rules in other audio tests | Run the whole audio folder |
| An audio timer runs in pause | Audio nodes process in pause | Stop the timer on pause |
| A typed read fails on event data | The field holds a different type | Read it untyped; report the contract mismatch |
| A latency probe passes in CI | Headless gives a dummy 0 ms latency; some drivers read 0.0 | Make the probe fail in headless and on 0.0 |

## Loops and import

| Symptom | Cause | Fix |
| --- | --- | --- |
| A loop clicks once per cycle | Seam step above the 99th-percentile step | Render as a circular buffer; match the end values |
| WAV seams pass but the game clicks | Codec error at the edges of the encoded file | Measure the decoded file; render again |
| An 8 s loop stops at about 3 s | A fixed loop end after a compressed import | Set the loop end from the stream length at run time |
| Each new loop file breaks tests | Hard-coded loop tables in tests | One name rule for loops |
| A new file fails to load | First import pass | Import twice; judge the second pass |

## Mix recording and meter

| Symptom | Cause | Fix |
| --- | --- | --- |
| The mix recording is all zeros | A real-time record effect on a multi-channel device | Use Movie Maker mode |
| A recording runs far too long | Movie Maker time keeps the results screen open | Meter only the play part |
| A recorded fight never reaches its later phases, so their cues are not metered | The scripted player deals too little damage | Lower boss health at set times in the recorder |
| A capture writes no result once | A flaky capture run | Retry once and record the retry |
| Session WAV too big to load | A whole-file meter | Use a streaming meter or ffmpeg |
| The meter is off by more than 0.1 LU | A filter shape that does not match BS.1770 | Use the bilinear K-weighting form; check with the sine |
| Reward tiers do not rise in loudness | Gated loudness on short cues; peak normalization | Use momentary max; normalize by loudness |
| The cue log misses physics-step cues | Entries keyed by frame number | Key log entries by identity |
| A duck still fires with its source muted | A muted bus still feeds a sidechain | Bypass the compressor to switch a duck off |
| A drum stem disappears in the mix | Stem never measured alone | Measure each stem alone first |
| The bus file shows a large diff | The editor rewrote it in its own format | Commit the rewritten file with its `.uid` |

## Reporting

| Symptom | Cause | Fix |
| --- | --- | --- |
| Notes state wrong seam results | Written from memory | Check each number with a script |
