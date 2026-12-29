# Godot C# checks run only on the .NET engine

A Godot C# project is built and run only by the Godot .NET engine.
`skills/godot-build-verify/scripts/godot-run.sh` gives a C# project (C# in
`config/features` or a `*.csproj`) only the .NET engine and never falls
back to the standard engine, which cannot build or run C#.
`scripts/godot/live_csharp.sh` checks C# tests on that engine.

## Consequences

- The C# tests run through the `dotnet test` adapter of gdUnit4Net, at the
  newest stable api and adapter versions that resolve together. gdUnit4Net
  states older Godot versions only, so this run is the check that it works
  on the Godot version of the fleet.
- The adapter rebuilds the Godot project before each run and kills the
  rebuild at a short default timeout. Under CPU load that ended the run
  with exit 137, so the script writes a `.runsettings` with a
  `CompileProcessTimeout` of 5 minutes.
- The test host targets an older .NET than a host may have. The script
  exports `DOTNET_ROLL_FORWARD=Major`, without which the test host does not
  start.
- `scripts/godot/csharp_blocks_check.py` runs several builds. csc stops at
  the first stage with errors (syntax, then declarations, then method
  bodies), so 1 build cannot report every code form. Each pass removes the
  forms that got errors, and the next pass goes deeper.
