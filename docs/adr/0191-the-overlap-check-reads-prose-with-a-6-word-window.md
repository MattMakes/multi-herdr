# The overlap check reads prose with a 6-word window

`scripts/dev/overlap_check.py` reads prose (the `.md` and `.txt` files of
the repository) with a 6-word n-gram window, not the 8-word window that it
uses elsewhere. A phrase of 6 words is already enough to be someone's
wording, and a window of 8 let copied phrases of 6 and 7 words through.

## Consequences

- Other word text keeps the window of 8 words, and code keeps its window
  of 12 tokens.
