# Video frames and audio are computed from exact time

A video frame is a pure function of its time, so frames can be rendered in
any order and every run gives the same pixels.
`skills/video-motion/scripts/seek-timeline.js` is a paused, seekable
timeline with no imports, no network and no clock. `seek(t)` computes every
animated property from `t` alone and writes it.

## Consequences

- The capture sets the playback rate of CSS animations to 0. Only the
  injected virtual page clock moves them. Chrome's real clock would make
  frames differ between runs.
- The shutter of frame k opens at k and spans 1 frame, and the count of
  subframes is a power of 2, so every seek time is exact in binary.
- The Chrome launch flags remove the known sources of pixel drift between
  runs: software raster, a fixed device scale, sRGB output, grayscale font
  antialiasing and no background throttling.
- The audio is padded or cut to the exact sample count of the video. A mux
  that stops at the first stream end cut 3 frames off the film.
- Native ffmpeg aac raised the true peak by up to 4 dB. AudioToolbox
  `aac_at` (macOS) did not. The render uses `aac_at` when this ffmpeg lists
  it, and loudness is gated on the encoded MP4, not on the source WAV.
