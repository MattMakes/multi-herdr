- `horch skills install <dir>` now stops at once with a clear message when the
  horch data folder is inside `<dir>`. Before, it copied the folder into itself
  until a file name was too long.
- A launch does the same when the horch state folder is inside an operator
  skill folder or a plugin folder that it copies.
