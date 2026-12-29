# Bundled skill scripts write no bytecode and import only their own code

The build bundles every file under `skills/`, and the digest of a skill
folder covers every file in it. So a script there must not leave files in a
skill folder: a `__pycache__` would change the digest and could break the
size budget of the skill. A script must also import the modules beside it,
not ones from the working directory.

## Consequences

- A Python script in a skill, and a test that imports one, sets
  `sys.dont_write_bytecode` before its imports. This also holds for a
  script that imports from another skill: the `.pyc` would land in that
  skill.
- A script that runs with `python3 -I` inserts its own directory into
  `sys.path`, because isolated mode does not add the script directory.
- The `hark` launcher exports `PYTHONSAFEPATH=1`, so `python -m hark` does
  not put the current folder first on `sys.path`. The engine beside the
  script wins over any `hark` package in the working directory.
