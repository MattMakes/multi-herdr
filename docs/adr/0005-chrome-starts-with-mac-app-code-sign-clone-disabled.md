# Chrome starts with MacAppCodeSignClone disabled

Every Chrome that horch or a bundled skill script launches gets
`--disable-features=MacAppCodeSignClone`. On macOS, Chrome copies its app
into a `code_sign_clone` folder at each start. A Chrome killed during its
start leaves that copy on the disk, and macOS records each copy as one
more "Google Chrome" in its privacy lists. The switch stops the copy.

## Consequences

- A new Chrome launcher, in a crate or in a skill script, adds the switch
  to its own flag list. No shared launcher adds it for all of them.
