| Project files | Stack check |
|---|---|
| `Cargo.toml` (also with `project.godot`) | `cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings` |
| `rust/Cargo.toml`, none in the root (also with `project.godot`) | `cargo test --workspace --manifest-path rust/Cargo.toml && cargo clippy --workspace --all-targets --manifest-path rust/Cargo.toml -- -D warnings` |
| `project.godot` | `bash "$(horch skills path godot-build-verify --script scripts/godot-check.sh)"` |
| `godot/project.godot`, none in the root | `(cd godot && bash "$(horch skills path godot-build-verify --script scripts/godot-check.sh)")` |
| `Package.swift` | `swift test` |

`rust` and `godot` stand for any folder in the root. More than 1 such folder: join the commands with `&&`.

The Godot check needs a `horch` on `PATH` that bundles `godot-build-verify`. Put `--check` in single quotes: in double quotes your shell expands `$(...)` before the run stores it.

In a Godot+Rust project, also run the Godot check when a task changes scenes or scripts. Do not use bare `godot --headless`.
