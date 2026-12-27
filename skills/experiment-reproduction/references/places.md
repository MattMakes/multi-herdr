# Places to run

## Probes

These only look. They install nothing and start nothing.

| Choice | Probe | Unavailable when |
| --- | --- | --- |
| Host | `python3 --version` | The needed runtime is missing |
| Virtual environment | `python3 -m venv --help` | The `venv` module is missing |
| Docker | `docker info` | The command is missing or the daemon does not answer |
| Modal | `modal --version`, then `modal app list` | The command is missing, or the listing reports no account |
| RunPod | `runpodctl version`, and the key probe below | The command is missing or the key is absent |
| Plan only | none | Never |

The key probe prints one word and never the value:

```sh
if [ -n "${RUNPOD_API_KEY:-}" ]; then echo present; else echo absent; fi
```

Write an unavailable choice like this: `4. Modal - unavailable: the modal
command is not installed`. If the user wants that choice, they set up the tool
and the account themselves, outside this conversation. Do not install it for
them, and never invite anyone to paste a key into a message.

## Third-party code review

Do this before the first run on the host or in a virtual environment. Read the
entry points, the install hooks (`setup.py`, build scripts), shell scripts,
notebooks and anything that is downloaded and then executed. Pickled model
files can execute code when loaded, so treat them as code.

Save the review as `notes/code-review.md`, tied to the commit you read, and
send this summary:

- **Files:** what it reads, writes and deletes outside its own folder
- **Network:** the hosts it contacts, and what it sends
- **Credentials:** the tokens, key files and variables it looks for
- **Not reviewed:** dependencies and binaries you did not read

Then ask for the go-ahead. The earlier choice of a place does not cover it. If
the code changes to another commit, review the difference and ask again.

## Pinned copy of the authors' code

After a place is chosen, fetch the repository archive of one commit from
`github.com` with a short `python3` script and unpack it in `upstream/`. Do not
execute it at this point. Record the commit in `SOURCES.md`. Put your changes
in `scripts/` as patches or wrappers, so that `upstream/` stays identical to
the published code.

## 1. Host machine

1. Finish the code review and get the go-ahead if third-party code is used.
2. Use the runtimes and packages that are already there. If a package is
   missing, do not add it to the system Python. Report it and offer the choices
   again.
3. Run from the target's folder, and direct caches and output into it.

## 2. Python virtual environment

1. Finish the code review and get the go-ahead if third-party code is used.
2. Create a fresh environment for this target:

   ```sh
   python3 -m venv reproductions/<slug>/venv
   ```

3. Call its interpreter by path for every install and run, so that nothing
   lands elsewhere:

   ```sh
   reproductions/<slug>/venv/bin/python -m pip freeze
   ```

4. Save the freeze output as `env/requirements.lock.txt`. Do not commit
   `venv/`.
5. For runs, direct library caches into `cache/`.

## 3. Docker container

Pick a base image that is already on the machine if one fits. If the image has
to be pulled, name the registry and get agreement first.

**Build step.** Installing packages needs the network. Tell the user so, list
the packages, and get agreement before you build. Use `env/` as the build
context. It has the `Dockerfile`, the requirements and small run records, but no
data, raw output or keys:

```sh
docker build -t repro-<slug> reproductions/<slug>/env
```

Put no key in the `Dockerfile` or in a build argument.

**Experiment runs.** Mount one folder and keep the network off:

```sh
docker run --rm --name repro-<slug>-<run-id> \
  --network none \
  --cap-drop ALL --security-opt no-new-privileges \
  --user "$(id -u):$(id -g)" -e HOME=/work/cache \
  --mount "type=bind,src=$PWD/reproductions/<slug>,dst=/work" \
  -w /work \
  repro-<slug> python scripts/<script>.py
```

- Create `cache/` in the target's folder beforehand, so that libraries have a
  place for their caches.
- Add `--gpus all` only for GPU work.
- Mount nothing else: not the home folder, the whole project or the Docker
  socket. Pass no credential variables or files, and do not use `--privileged`.
- If one step needs the network, such as a dataset download, say which step
  and which hosts. Once the user agrees, run that step alone with the network
  on, store the data in the target's folder, and turn the network off again
  for the next run.
- Record the image id from `docker image inspect` in `env/`.

## 4 and 5. Modal and RunPod

Read `references/paid-runs.md` in full before you act.

## 6. Plan only

Save `PLAN.md`, `criteria.json` and `SOURCES.md`. Set the plan's status line to
`plan only, nothing was run`. Every claim is `not tested`. Finish there.
