# Symptom to fix

Match the reported symptom to a first fix.

| Symptom | Fix |
|---|---|
| Text feels cramped | Raise `line-height` (1.5 to 1.7 for body) and add space between paragraphs. |
| Lines run too long | Cap the text column with `max-width` around `65ch`. |
| Headings float away from their section | Reduce the space above the heading, keep the space below it small. |
| Text looks blurry | Try a heavier weight or a larger size. Check font smoothing and hinting on the target platform. |
| Fonts load slowly | Subset the files, use `font-display: swap`, preload the 2 or 3 files used on first paint. |
| Body copy too small | Set body to 18px (1.125rem). |
| Hierarchy is weak | Make the size steps bigger, or add a weight step between levels. |
| Faces clash | Drop to 1 family, or choose 2 faces with clear structural contrast. |
| Design was judged with filler text | Replace it with real content and judge again. |

After the first fix, run the checklist in `checklist-and-scoring.md` to
find what else fails.
