# Dataset checks

Answer three questions for each dataset, and note the page that gave each
answer.

## 1. Can it be obtained?

For a dataset on the Hub, with `<id>` as `owner/name`, read these anonymously:

| Address | Gives |
|---|---|
| `https://huggingface.co/datasets/<id>` | the card, the licence, and the viewer with sample rows |
| `https://huggingface.co/api/datasets/<id>` | JSON metadata: `private`, `gated`, `lastModified`, file list, card fields |
| `https://huggingface.co/datasets/<id>/tree/main` | files and sizes |

- `gated` with any value other than `false` means that files need an approved
  account, even though the card is public.
- A 401, 403 or 404 on the metadata can mean private, gated, renamed or absent.
  Write the response you got. Do not guess which.
- If the files are gated, or the response is 401 or 403, go to "Private and gated
  resources" in `SKILL.md`. On a 404, log it and label the dataset `blocked`.

For data hosted elsewhere, open the download page. Note the licence, any form or
fee, and the size. Do not submit a form, and do not download the dataset.

## 2. What does it contain?

List the configurations, the splits with row counts, and the columns with types.
Look at a few sample rows in the viewer. Card text alone shows what the author
says, not what the rows hold, so label a layout read only from the card as
`unverified`.

Check that the split used for the reported score is not also training data.

## 3. Does a record suit the method?

| Method | A record normally needs |
|---|---|
| Supervised fine-tuning | a message list, or a prompt with its completion, or one full text field |
| Preference tuning on pairs (DPO, reward models) | a chosen and a rejected answer, usually with the prompt |
| Preference tuning on single answers (KTO) | prompt, completion, and a good or bad flag |
| Reinforcement learning with a reward (GRPO, PPO) | a prompt, plus whatever the reward needs, such as a reference answer |
| Text classification | text and a label |
| Token tagging | a token list and a tag list of equal length |
| Speech recognition | audio and its transcript |
| Continued pretraining | raw text |

These are common shapes. The documentation of the chosen trainer decides.

Record one result:

- **Fits**: the columns match as they are.
- **Fits after conversion**: name the columns and the change.
- **Does not fit**: name what is missing.
- **Not seen**: no rows or schema were visible. Label the dataset `unverified`
  or `blocked`, and list it under the gaps of the brief.
