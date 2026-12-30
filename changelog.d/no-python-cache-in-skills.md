- horch leaves `__pycache__` folders and `.pyc` files out of each skill and
  plugin that it builds, installs, copies or lists. A checkout in which a
  skill script ran now gives the same skill digest as a clean one.
- horch refuses a skill or a plugin that holds a `.pyc` file with no `.py`
  file beside it, and names the file. Before, it took the file as it was.
