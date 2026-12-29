# npm registry documents are read gzipped under a byte cap

`horch update` reads each npm package's registry document for the publish
time of each release (the release-cooldown lookup). It asks for gzip,
because the largest document (`opencode-ai`'s) shrinks from about 25 MB to
4 MB, which keeps the lookup within its timeout.

## Consequences

- horch reads at most a fixed number of bytes of 1 registry document,
  before and after gzip. The cap on the decoded stream bounds a gzip bomb.
- The reader decides gzip by the magic bytes `0x1f 0x8b`, not by the
  Content-Encoding header, since JSON never starts with them.
