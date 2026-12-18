# A release archive carries the complexity analyser as 1 nested archive

The complexity-sweep step runs a Node analyser on TypeScript, JavaScript and
Python. Its source is in `MattMakes/skill-marketplace`, and horch found it
only in a Claude plugin folder, so a machine that had only a release had no
analyser. `scripts/build-analyser.sh` now builds it from a pinned commit of
that repository into 1 JavaScript file plus the wasm grammars, and
`release.yml` adds it to every archive as the single file
`complexity-sweep.tar.gz` (`complexity-sweep.zip` on Windows).

The analyser goes in as 1 nested archive, not as a folder, because
`selfupdate::extract` of every released horch refuses an archive entry that
is not a flat file. A folder would stop `horch self-update` on every
installed version. An extra flat file passes: the old horch extracts it and
runs the new `horch install`, which unpacks it.

## Consequences

- `analyser::install` unpacks the nested archive that sits next to the
  running `horch` into `<install dir>/complexity-sweep/`. `install.sh`,
  `install.ps1`, `horch self-update` and the update before `horch fleet`
  all run `horch install` from the extracted release, so they need no
  change of their own.
- The unpack goes to `.complexity-sweep.new` first. An archive without
  `code/cli/dist/index.js`, with a link, or with a path outside its folder is
  refused, and the installed analyser stays.
- The analyser is looked up in this order: `HORCH_COMPLEXITY_CLI`, the
  folder next to the running `horch`, then the plugin folders and the skill
  store. A release therefore runs the analyser it was built with.
- A source build (`just install`) has no nested archive next to `horch` and
  installs no analyser. It uses the plugin or `HORCH_COMPLEXITY_CLI`.
- The analyser is the same for every target: it has no native module. It
  still needs `node` on `PATH`.
- A newer analyser ships when `COMMIT` in `scripts/build-analyser.sh` changes.
