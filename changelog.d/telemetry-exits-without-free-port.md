- `horch telemetry` exits when it is stopped, also when the machine has no free
  local port. Before, it could wait with no limit. The server of `horch review`
  had the same defect.
