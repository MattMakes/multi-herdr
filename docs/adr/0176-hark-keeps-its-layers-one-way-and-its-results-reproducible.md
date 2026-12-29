# hark keeps its layers one-way and its results reproducible

hark (`skills/hark/engine/`) is built in layers, and a module never imports
a layer above it or code that it does not need. A surface such as a gallery
page then builds without core or forge code, and a low layer does not pull
in the search layer.

A hark result that a user tuned or that a cache holds must come out the
same in a later version. Seeds, tie-breaking orders and recorded constants
stay fixed, and float rounding is guarded where it would move a bound.

## Consequences

- `forge/engine/viz.py` sits below the search layer, so it matches
  references by spectral balance only, not by the search descriptor
  distance.
- `surfaces/gallery_sound.py` keeps its own copy of the K-weighting filter.
  The copy must match `k_weight` in `hark.core.features`.
- The per-key seed formula of the typing recipe never changes, because a
  changed seed changes every typed run that users already tuned. A test
  pins the first draw of 1 key.
- The order of the derive candidates of a bank breaks distance ties, so a
  change to it changes which member a derived bank entry gets.
- Cached frame-diff and scene results are keyed by a version constant,
  which is bumped whenever the format or the meaning of a cached result
  changes. Constants measured on 1 model checkpoint are regenerated for
  another one.
- A window bound is clamped after `exp`, because `exp(log(hi))` can round
  past `hi`. The last sample of a taper is set to exactly 0.0, because the
  float cosine of pi/2 is a little above 0 and the taper would not end in
  true silence.
- The bank file `fit.json` ships only after the operator allows the
  downloads of its CC0 sources. Until then no test requires the file: the
  bank tests check its entries only when it is present.
