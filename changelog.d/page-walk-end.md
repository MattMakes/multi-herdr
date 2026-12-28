- `ui-prop-tester` no longer reports a property with a `.within` limit as failed
  only because the run ended. At the action limit, and at the end of a replay,
  it takes more states without an action until each such property settles or its
  own limit passes. A pending property with no limit still fails at the end.
