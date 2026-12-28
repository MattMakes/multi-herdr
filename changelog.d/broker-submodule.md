- A worker that asks horch for its git commands can now commit and land in a
  project that is a submodule or that has a separate git folder. horch records
  the git folder of the project before the worker starts, and refuses a request
  when the project uses another one. If horch cannot be certain of the folder,
  the refusal names the file in which the operator records it.
