# Profiling intake and collection checklist

## Intent

Use this checklist when code review alone cannot explain the SwiftUI performance issue and you need runtime evidence. Record it yourself, and ask only for what you cannot get. Who to ask and how: `SKILL.md`, "When blocked".

## Establish first

The intake of `SKILL.md` section 1 already gives the symptom class, the device or simulator and the build configuration. Add for a capture:

- Exact interaction: scrolling, typing, initial load, navigation push/pop, animation, sheet presentation, or background refresh.
- OS version of the target device.
- Whether a baseline or before/after comparison already exists.

## Default capture

- The record and export commands, and the numbers to read from the export, are in `SKILL.md` section 3.
- The SwiftUI template captures the SwiftUI lanes and Time Profiler together.
- Reproduce the exact problematic interaction only long enough to capture the issue.

## Collect these artifacts

- Trace export or screenshots of the relevant SwiftUI lanes
- Time Profiler call tree screenshot or export
- Device/OS/build configuration
- A short note describing what action was happening at the time of the capture
- If memory is involved, the memory graph or Allocations data if available

## When to capture more

- Record a second capture if the first run mixes multiple interactions.
- Record a before/after pair when you try a fix: 2 baseline captures before the edit, 1 after (`SKILL.md` sections 3 and 6).
- Ask for a device capture if you have no device and the issue only appears off Simulator or scrolling smoothness matters.

## Common traps

- Debug builds can distort SwiftUI timing and allocation behavior.
- Simulator traces can miss device-only rendering or memory issues.
- Mixed interactions in one capture make attribution harder.
- Screenshots without the reproduction note are much harder to interpret.
