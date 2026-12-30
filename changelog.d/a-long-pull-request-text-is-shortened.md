- The `pr` step of a run with many tasks keeps the text of the pull request
  under 250,000 bytes. It shortens the oldest task sections first: to the
  title and the first paragraph of "What changes", then to the title. The
  `Closes #<n>` lines, the section of the current task and the text outside
  the task sections stay complete.
