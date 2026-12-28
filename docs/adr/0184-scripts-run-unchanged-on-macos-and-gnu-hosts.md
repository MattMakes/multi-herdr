# Scripts run unchanged on macOS and GNU hosts

The live checks, the install scripts and the skill-intake tests run on the
operator's Mac as well as on Linux, so they use no tool or path rule that
exists on only 1 of them. A script bounds a command with
`perl -e 'alarm shift; exec @ARGV'`, because macOS has no `timeout(1)`.
Replacing it with `timeout` breaks the scripts on macOS.

## Consequences

- `scripts/remove-zsh-fleet-function` does not use a bare `sed -i`, whose
  syntax differs between macOS and GNU. It copies the startup file with `cp -p`
  into a temp file in the same directory, so the replacement keeps the mode
  and the final `mv` is a rename. When the startup file is a symlink it
  writes through it with `cat`, because `mv` would replace the symlink with
  a regular file.
- The same script removes only a `herdr-fleet()` function that closes on
  its first line. Deleting the first line of a longer function would leave
  a broken shell startup file, so for any other shape it refuses and asks
  for manual removal.
- A test resolves its temp dir, because on macOS `/var` is a symlink to
  `/private/var` and unresolved paths fail comparisons against the resolved
  paths of the code under test.
- AF_UNIX socket paths are short on macOS (about 104 bytes). A test binds
  its Unix socket with a relative path after `chdir`, not with a long
  absolute temp path.
