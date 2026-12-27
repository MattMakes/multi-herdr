# Packages and data

The order is always: lock, fetch online, install offline, run offline. Build
each container command below with `docker_args.py`, always with `--records`.
Only the part after `--` is shown. Execute it through `run_limited.py`. A fetch is online by design, so
pass `--relaxed "network: package fetch, no project in view"` there. A `run`
container always needs an empty `--out` folder, also for a short check.

The helper scripts of this skill use only the Python standard library. For
Python packages, `pip` in the image downloads the wheels, and
`script-install-wheels.md` unpacks them.

## 1. Check the lock

```text
python3 <tools>/lock_tool.py check <lock>/requirements.txt
```

Copy the project's `requirements.txt` into `lock/` first. Exit 0 means that
each listed package has an exact version and a SHA-256 value. Show the list in
the plan, then go on to the fetch.

Exit 1 means that nothing gets installed from this file. Make a proposal:

1. Save the wanted package names as `lock/requested.txt`. Keep the version
   ranges of the project, and leave out index options and web addresses.
2. Ask to look up versions online. This step sees the names and no project
   file.
3. Start a `fetch` container with `--lock <lock>` and an empty folder such as
   `resolve/` as `--downloads`:

   ```text
   -- python -m pip download --isolated --no-cache-dir --only-binary=:all:
      --dest /downloads -r /lock/requested.txt
   ```

   This saves the wheels that `pip` selects, with their dependencies. Wheels
   are the only format it accepts, so no package code runs. Nothing is
   installed from this folder.
4. Turn the saved wheels into a lock:

   ```text
   python3 <tools>/lock_tool.py from-wheels <resolve> <lock>/requested.txt
     <lock>/requirements.txt
   ```

   If the project's own file is already there, keep that one under another
   name first.
5. Show each package, direct and indirect, next to what the project asked for.
   Ask for approval of this lock. Do not fetch before the answer.

The lock fits only the image digest and processor type that made it.

## 2. Fetch

Use an empty `downloads/`, the `fetch` kind, `--lock` and `--downloads`:

```text
-- python -m pip download --isolated --no-cache-dir --require-hashes
   --only-binary=:all: --dest /downloads -r /lock/requirements.txt
```

`pip` compares each wheel with the lock. It stops when a checksum is wrong, or
when a wheel needs a package that the lock does not list.

- Wrong checksum: delete everything in `downloads/`, name the package to the
  user, and stop. No experiment starts.
- Missing indirect package: the lock is incomplete. Go back to step 1.

Confirm that no online container is left:

```text
docker ps --all --filter label=research-run.experiment=<name>
  --format "{{.Names}} {{.Status}}"
```

## 3. Install

Create a new `deps-<n>/`, save `install_wheels.py` in `scripts/`, and use the
`install` kind with `--lock`, `--downloads`, `--scripts` and `--deps`:

```text
-- python /scripts/install_wheels.py locked /lock/requirements.txt
   /downloads /deps
```

The script compares each wheel with the lock a second time, then unpacks it.
If it refuses a file, install nothing by another route: report the file.

Then give `deps-<n>/` to each run with `--deps`. It is read-only there, and
Python finds it through `PYTHONPATH`. A command that a package brings is in
`/deps/bin`.

A changed lock always gets a new `downloads/` and a new `deps-<n>/`. Do not
install into a folder that a run already uses.

## Packages that the image already has

A PyTorch or TensorFlow image brings its framework, and a second copy would be
large and could be the wrong build. In that case:

1. Print the packages of the image with an offline `run` container and
   `-- python -m pip list --format json`.
2. Leave those packages out of the lock, and name them with their versions in
   the plan. The image digest pins them.
3. Add `--no-deps` to the fetch.
4. Afterwards start an offline `run` container with `--deps` and
   `-- python -m pip check`. Each package that it reports as missing goes into
   the lock, with a new approval.

## Packages without a wheel, and install hooks

Name every such package in a question and say that its build runs the author's
code. After approval:

1. Write `lock/files.txt` with the archive address, its SHA-256 and the file
   name (`script-fetch-file.md` has the format). The approval must show the
   version and the checksum.
2. Fetch it into a separate empty folder with a `fetch` container, `--scripts`
   and `-- python /scripts/fetch_file.py /lock/files.txt /downloads`. This
   saves the archive and does not open it.
3. Put the build tools that it needs (often `setuptools` and `wheel`) in the
   normal lock, and install those first.
4. Build it with the `install` kind, which is offline and has the usual limits.
   `--deps` is the same folder, `--downloads` is the separate one, and
   `--scripts` is needed too:

   ```text
   -- python /scripts/install_wheels.py source /downloads/<archive> <sha256> /deps
   ```

   This handles `.tar.gz` archives on Python 3.11.4 or later. For another
   archive type or an older Python, the build is not available here. Say so,
   and propose a version of the package that has a wheel, or a newer image.

## Node.js, R and Julia

The same 4 stages apply. The package hosts of these languages are not in this
skill's host list, so name them in the question. Before you use an option,
confirm with the tool's own help in the pinned image that it exists.

**Node.js** (`registry.npmjs.org`). `lock/` holds `package.json` and
`package-lock.json`. Check the lock with `lock_tool.py check`. npm needs a
writable working folder, so put 2 small scripts in `scripts/`:

- Fetch: copy both files to `/tmp/work`, go there, then run
  `npm ci --ignore-scripts --cache /downloads/npm`. It checks each integrity
  value and runs no hook.
- Install: copy both files to `/deps` and `/downloads/npm` to `/tmp/npm`, go
  to `/deps`, then run `npm ci --offline --ignore-scripts --cache /tmp/npm`.

Name each package whose lock entry has `hasInstallScript`. Its hook runs only
after approval, with `npm rebuild <package>` in an `install` container.
`require` finds the packages through `NODE_PATH`. `import` does not read that
variable, so for such code use the private copy in `failures.md` and link
`/deps/node_modules` into it.

**R.** An `renv.lock` file fixes versions but has no checksum of the archive.
Most R images, `rocker/r-ver` among them, have no Python, and `fetch_file.py`
needs it. So use 2 images:

1. Fetch with a pinned `python` image. It gets its own approval and digest,
   like the R image. The files land in `downloads/` on the host, so the R
   container can read them.
2. List the archive addresses in `files.txt` with `-` as the checksum, fetch
   them once, and propose the printed SHA-256 values as the lock. Tell the user
   that the first download is not verified against another source.
3. After approval of that lock, fetch again into an empty `downloads/` with the
   SHA-256 values in `files.txt`.
4. Install with the R image, offline, in an `install` container. Most R
   archives are source packages, so this executes the author's code, and the
   approval for packages without a wheel applies. Name the archives in the
   order in which they depend on each other:

   ```text
   -- R CMD INSTALL --library=/deps /downloads/<archive> /downloads/<archive>
   ```

5. Set `--env R_LIBS=/deps` for the runs.

If the user does not agree to the `python` image, report the absent packages.
Do not install Python in the R image during a run.

**Julia.** `Manifest.toml` fixes versions and content hashes, and Julia checks
them. Fetch with `--env JULIA_DEPOT_PATH=/downloads`, with
`--env JULIA_PKG_PRECOMPILE_AUTO=0`, which stops precompilation, and with
package builds turned off. If that version of Julia cannot turn builds
off, do not fetch this way: handle the packages as source archives. Copy the
depot to `/deps` in an `install` container, do the builds there after approval,
and set `--env JULIA_DEPOT_PATH=/tmp/depot:/deps` for the runs.

## Data from the internet

1. List each file with its address in a separate `files.txt`. Use the
   checksum that the publisher states. If there is none, use `-` and record
   the value that the script prints.
2. Ask, and name the hosts and the expected size.
3. Fetch into an empty `data/` folder: the `fetch` kind with
   `--downloads <data>`, `--lock <folder with files.txt>` and `--scripts`. The
   image must have Python. If the image of the experiment has none, use a
   pinned `python` image for this step. No research code is in view.
4. Mount it with `--data`. Change the command or a setting so that the code
   reads `/data` and does not download.

Some code cannot work like that, for example when it calls a live service.
Then explain that any file the container can read could be sent to someone
else, list those folders, and ask for access for one run. With approval, add
`--allow-network "<approval>"` to `docker_args.py` and the same text as
`--relaxed` to `run_limited.py`. The next run is offline again.
