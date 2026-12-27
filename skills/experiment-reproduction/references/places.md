# Places to run

## Probes

These only look. They install nothing and start nothing. In every command below,
`<target folder>` is the absolute path of the target's folder.

| Choice | Probe | Unavailable when |
| --- | --- | --- |
| Host | `python3 --version` | The needed runtime is missing |
| Virtual environment | `python3 -m venv --help` | The `venv` module is missing |
| Docker | `docker version --format "{{.Server.Version}}"` | The command is missing, or no server version comes back |
| Modal | `modal --version`, then `modal app list` | The command is missing, or the listing reports no account |
| RunPod | `runpodctl version`, and the key probe below | The command is missing or the key is absent |
| Plan only | none | Never |

The key probe prints one word and never the value. The key can be in a variable
or in the settings file of the tool. Do not open that file:

```sh
if [ -n "${RUNPOD_API_KEY:-}" ] || [ -s "$HOME/.runpod/config.toml" ]; then echo present; else echo absent; fi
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

Give each finding 1 severity: `Critical` when the code can harm the machine or
leak a secret, `Important` when it can make the result wrong or misleading, and
`Minor` for the rest. Do not run code that has an open Critical finding.

Then ask for a yes to run this commit in this place, unless the approved plan
names both. If the code changes to another commit, review the difference and ask
again.

## Pinned copy of the authors' code

After a place is chosen, fetch the repository archive of one commit from
`github.com` with a short `python3` script and unpack it in `upstream/`. Do not
execute it at this point. Record the commit in `SOURCES.md`. Put your changes
in `scripts/` as patches or wrappers, so that `upstream/` stays identical to
the published code.

## 1. Host machine

1. Finish the code review and get its yes if third-party code is used.
2. Use the runtimes and packages that are already there. If a package is
   missing, never add it to the system Python. Report it, and recommend a
   container or a virtual environment.
3. Run from the target's folder, and direct caches and output into it.

## 2. Python virtual environment

1. Finish the code review and get its yes if third-party code is used.
2. Create a fresh environment for this target:

   ```sh
   python3 -m venv <target folder>/venv
   ```

3. Call its interpreter by path for every install and run, so that nothing
   lands elsewhere. Do not commit `venv/`.
4. If the scripts need packages, install them as below.
5. For runs, direct library caches into `cache/`.

### Install packages from a lock

An install happens only in the virtual environment or in an image, after a yes
that names the packages, and from a lock. If the user does not agree, install
nothing: report each absent package, and mark the claims that need it
`not tested`.

1. Write the wanted packages to `env/requested.txt`. Ask for a yes to download
   them from `pypi.org` and to install them. The yes covers their dependencies
   too, and you show that list in step 4.
2. Download wheels only. This runs no package code and installs nothing:

   ```sh
   <target folder>/venv/bin/python -m pip download --only-binary=:all: --dest <target folder>/cache/wheels -r <target folder>/env/requested.txt
   ```

3. Compute the SHA-256 value of each wheel:

   ```sh
   <target folder>/venv/bin/python -m pip hash <target folder>/cache/wheels/*.whl
   ```

4. Write `env/requirements.lock.txt` with 1 line per wheel, in the form
   `<name>==<version> --hash=sha256:<value>`. Send the list of packages. If it
   holds something that the yes did not cover, ask again.
5. Install from the lock, without the network:

   ```sh
   <target folder>/venv/bin/python -m pip install --require-virtualenv --require-hashes --only-binary=:all: --no-index --find-links <target folder>/cache/wheels -r <target folder>/env/requirements.lock.txt
   ```

`pip` stops when a checksum is wrong or a dependency is not in the lock. Do not
work around that. `pip freeze` prints versions without checksums, so its output
is a record and not a lock. A package that has no wheel runs the author's build
code when it is installed: use a container for it.

The lock fits only the system and the Python version that made it. For a Linux
image, add the values of that image to step 2:
`--platform <platform> --python-version <version> --implementation cp --abi <abi>`,
for example `manylinux2014_x86_64`, `3.12` and `cp312`.

## 3. Docker container

This is the default place. For third-party code, use the skill
`isolated-experiment-runs` if you have it: it adds stricter limits, a time limit
and a run record. The short form below suits your own scripts.

Pick a base image that is already on the machine if one fits. If the image has
to be pulled, name the registry and get a yes first.

**Build step.** Installing packages needs the network. Say so, list the
packages, and get a yes before you build. Make a lock for the image as in
"Install packages from a lock", then use `env/` as the build context. It has the
`Dockerfile`, the lock and small run records, but no data, raw output or keys:

```dockerfile
FROM <image>@sha256:<digest>
COPY requirements.lock.txt /tmp/requirements.lock.txt
RUN python -m pip install --no-cache-dir --require-hashes --only-binary=:all: -r /tmp/requirements.lock.txt
```

```sh
docker build --pull=false \
  --build-arg HTTP_PROXY= --build-arg http_proxy= \
  --build-arg HTTPS_PROXY= --build-arg https_proxy= \
  --build-arg FTP_PROXY= --build-arg ftp_proxy= \
  --build-arg NO_PROXY= --build-arg no_proxy= \
  --build-arg ALL_PROXY= --build-arg all_proxy= \
  -t repro-<target> <target folder>/env
```

Put no key in the `Dockerfile` or in a build argument. The empty arguments stop a
Docker client that has a proxy in its settings from passing that address, which
can hold a password, to the build.

**Experiment runs.** Mount one folder and keep the network off:

```sh
docker run --rm --pull never --name repro-<target>-<run-id> \
  --network none \
  --cap-drop ALL --security-opt no-new-privileges=true \
  --memory 4g --memory-swap 4g --cpus 2 --pids-limit 256 \
  --user "$(id -u):$(id -g)" --env HOME=/work/cache \
  --env HTTP_PROXY= --env http_proxy= --env HTTPS_PROXY= --env https_proxy= \
  --env FTP_PROXY= --env ftp_proxy= --env NO_PROXY= --env no_proxy= \
  --env ALL_PROXY= --env all_proxy= \
  --mount "type=bind,source=<target folder>,target=/work" \
  --workdir /work \
  repro-<target> python scripts/<script>.py
```

- Create `cache/` in the target's folder beforehand, so that libraries have a
  place for their caches.
- Pass a variable only as `--env NAME=value`, and only one that the user named.
  `--env NAME` without a value copies the value from the host.
- Add `--gpus "device=<number>"` only for GPU work, with the GPU that the user
  named.
- Mount nothing else: not the home folder, the whole project or the Docker
  socket. Pass no credential variables or files, and do not use `--privileged`.
- If one step needs the network, such as a dataset download, say which step
  and which hosts. Once the user agrees, run that step alone with the network
  on, store the data in the target's folder, and turn the network off again
  for the next run.
- Record the image id in `env/`. This command prints it:
  `docker image inspect --format "{{.Id}}" repro-<target>`.

## 4 and 5. Modal and RunPod

Read `references/paid-runs.md` in full before you act.

## 6. Plan only

Save `PLAN.md`, `criteria.json` and `SOURCES.md`. Set the plan's status line to
`plan only, nothing was run`. Every claim is `not tested`. Finish there.
