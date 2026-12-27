- Workflows can now live as `workflows/<id>/workflow.yaml` with a `guide.md`,
  built into horch. The workflows inside the skills still list and plan.
- `horch workflow show <id>` prints the guide, the questions, the phases, the
  final steps and the toolchain. `--yaml` prints the file.
- `horch workflow check [<id>]` validates workflows for each combination of
  answers and exits 1 on a problem. `--tools` also looks for each program on
  this host.
- `horch workflow plan --answer key=value` switches phases on and off. The
  output names each default that was used and each question that was dropped.
  `MAP.md` records the answers, and `--next` reads them.
- `horch workflow list` has the new columns `WEB` and `TOOLCHAIN`.
- `list`, `show`, `check` and `plan` read another folder with `--dir <path>`.
