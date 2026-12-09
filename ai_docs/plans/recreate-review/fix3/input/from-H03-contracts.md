# From H03 (authority, GATE 1) for H11 and H12

For H11 (export), findings W11-F4 and W13-F4: gate1 now writes the stop under `state.transition`. Export must hold `state.transition` from its recheck of O through delivery, so that a GATE 1 stop cannot fall between the selection and the delivery.

For all: `authority.check` and `authority.trusted` take `retry=False`. An interrupted record (key `previous`) refuses by default. Only a writer that reads a file before it writes it again passes `retry=True` (cmd_graph, cmd_curate). `authority.record` refuses a body over `MAX_BYTES` before any write (W06-F3). `state.create` refuses a base inside `runner.MAC_READ` or `runner.LINUX_READ` (W04-F2). The stored GATE 1 decision now requires `graph_sha256`.

Known limit (W04-F4): the authority write does not take the pinned run folder of the runner; no caller uses such an API.

For H12, lines for `references/authority.md`: "A record is written in 3 steps: the A entry with the key previous, the file, the A entry without previous. While previous is present, a gate refuses the file and names the step to run again. Only a writer that reads the file before it writes it again accepts the previous digest."
