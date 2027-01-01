- `just gate` and the CI of a pull request run only the tests that the change
  can affect, and print the reason for each suite. `just gate --all` runs every
  suite, and `just gate <commit>` compares with that commit.
