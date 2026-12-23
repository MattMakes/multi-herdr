- A Claude teammate on `haiku` or `claude-haiku-5-5` can set an effort, and
  `horch spawn --model haiku` keeps the effort. Before, horch refused or
  dropped it. A `claude-haiku-4-*` id still takes no effort.
- horch uses the 1M context window of Haiku 5.5, not 200,000 tokens. On pi and
  Prime it knows the window of every `anthropic/claude-*` model.
