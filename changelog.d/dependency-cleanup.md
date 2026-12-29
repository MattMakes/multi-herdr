- horch is built from far fewer third-party crates, so there are fewer
  security alerts. `Cargo.lock` holds 93 packages, down from 317.
- `horch`, `herdr-install` and `herdr-docs-sync` fetch with the `curl` of the
  operating system. A Linux without `curl` needs it installed. Plain HTTP is
  allowed only for a loopback IP address, also for `--manifest-url`,
  `HORCH_RELEASE_API` and `HORCH_NPM_REGISTRY`.
- A YAML parse error names the line and the column. A number or a boolean in a
  text key of a rule file, such as `id: 5`, is read as text and is no longer
  an error.
- hark needs newer packages: pillow 13, torch 2.13, transformers 5.25, mcp
  2.2, pytest 9.0.3 and setuptools 84.1. Upgrade an existing hark
  environment.
- 9 teammates use `@upstash/context7-mcp` 4.9.15, and `blender-artist` has
  newer MCP pins.
- A build from source needs Rust 1.91 or newer.
