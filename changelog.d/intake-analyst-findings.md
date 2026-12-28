- `intake cr scan` now reports a draft that `intake cr handoff` would refuse on
  its form, so the analyst can fix it before the sanitizer runs.
- The skill-intake analyst is told to keep audit findings out of
  `replace_or_remove`, and to leave a removed behaviour out of the whole spec.
