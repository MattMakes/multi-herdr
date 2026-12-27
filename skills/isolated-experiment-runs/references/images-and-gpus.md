# Images and GPUs

## Choose a base image

Use this table when the project has no Dockerfile. Prefer the exact version
that the project states in its documents or lock. Use the default only when
the project states none.

| Work | Image | Default version |
|---|---|---|
| PyTorch models | `pytorch/pytorch` | the tag that matches the project's PyTorch and CUDA versions |
| TensorFlow models | `tensorflow/tensorflow` | the tag that matches the project, with `-gpu` for a GPU |
| Other Python | `python` | 3.11 |
| Node.js | `node` | 24 |
| R, also for statistical analysis | `rocker/r-ver` | 4 |
| Programs written in Julia | `julia` | 1.10 |
| Several languages | `ubuntu` | 24.04, plus the tools (see below) |

Choose a full tag such as `3.11.9-slim`, not `latest`. A `slim` image has no
compiler, so take the full image when a package must be compiled.

For several languages, write a short Dockerfile that starts at `ubuntu` and
adds the tools. It goes through the same review and build steps as a project
Dockerfile. Its package installation needs the network, so ask for that one
build and name the Ubuntu package hosts in the question.

## Pin it

```text
docker pull <image>:<tag>
docker image inspect --format "{{json .RepoDigests}}" <image>:<tag>
```

Report the `<image>@sha256:<value>` that the second command prints. Write it
to `records/image.txt`. Use this value for the fetch, the install and every
run of the experiment. The tag is not used again.

Before a later session continues the experiment, inspect the recorded digest.
If Docker does not have it, pull by digest. If that fails, or a digest differs
from `records/image.txt`, stop and ask. Do not take the current tag instead.

## A Dockerfile from the project

Building runs the author's instructions, so handle the file like research
code. Read all of it, then report these points and ask:

- every `FROM` line and `COPY --from=<image>`: which image, tag or digest
- a `# syntax=` line at the top, which loads an outside build program
- `ADD` with a web address or a git address. The builder fetches these itself,
  even when the build steps have no network
- each step that downloads something, and above all a step that downloads a
  script and executes it. Quote that line, and advise a pinned and checked
  file instead
- `RUN --mount=type=secret`, `type=ssh`, `--security=insecure` or
  `--network=host`: these ask for host secrets or more rights. Refuse them
- package installation without versions

A request to "build the image" is not the approval. The approval follows your
report of these points.

After approval:

1. Create the `build/` folder of the experiment with the Dockerfile and only
   the files that its `COPY` and `ADD` lines use. Take them from the stage.
2. Put a `.dockerignore` file in that folder:

   ```text
   .git
   .hg
   .svn
   .env*
   **/.env*
   **/*.pem
   **/*.key
   **/id_*
   **/credentials*
   ai_docs/research
   out
   results
   ```

3. In this copy, pin each `FROM` line to a digest. Remove a `# syntax=` line,
   unless it was approved. Show the changes.
4. Build:

   ```text
   docker build --network none --pull=false
     --label research-image.experiment=<name>
     --iidfile <records>/image-id.txt
     --build-arg HTTP_PROXY= --build-arg http_proxy=
     --build-arg HTTPS_PROXY= --build-arg https_proxy=
     --build-arg FTP_PROXY= --build-arg ftp_proxy=
     --build-arg NO_PROXY= --build-arg no_proxy=
     --build-arg ALL_PROXY= --build-arg all_proxy=
     --file <build>/Dockerfile <build>
   ```

   The empty build arguments matter: a Docker client that is configured with a
   proxy otherwise passes the proxy address, and a password in it, to the build.

   Keep `research-run.*` labels off the image. Containers inherit image
   labels, so the list of this experiment would also show one that the user
   started.

5. If a step stops for lack of a connection, name the step and what it wants.
   Ask for network access for this one build. With approval, repeat it with
   `--network default`, and record the approval as a loosened limit.

Do not add `--secret`, `--ssh`, `--allow` or `--security-opt` to a build.

Build steps run as root inside the builder and without the memory and process
limits of a run. Say so in the plan. Docker offers no equal limits there.

The value in `image-id.txt` starts with `sha256:`. Give it to `docker_args.py`
as `--image`. The script sets the numeric user, the limits and the program
itself, so a `USER root` line or an entry point in the Dockerfile has no
effect. If the program lies in a folder that only root can read, ask the user
to accept a corrected Dockerfile. Do not run as root.

## GPUs

Only NVIDIA GPUs are supported. For another vendor, say that this skill does
not cover it, and offer a run on the processor.

1. Look for the NVIDIA runtime:

   ```text
   docker info --format "{{json .Runtimes}}"
   ```

   No `nvidia` entry means that the NVIDIA Container Toolkit is missing or not
   configured. Report that, and offer a processor-only run with a smaller
   setup. Do not work around it with device
   mounts or privileged mode.
2. Put the GPU numbers in the plan. Take the numbers that the user gave. If
   the user gave none, ask. Never request all GPUs.
3. Say in the plan that the code can then talk to the GPU driver of the host,
   which widens what an attack could reach.
4. Fetch and install packages first, on the same image digest. Those
   containers get no GPU, and `docker_args.py` refuses one.
5. Run with `--gpu <number>`, repeated for each GPU. The network stays off and
   all other limits stay on.

After approval, a short check run with `-- nvidia-smi` as the program shows if
the container sees the right GPU.

PyTorch data loaders with several workers use shared memory. If the log names
`/dev/shm`, ask to set `--shm-size`, for example `2g`.

A PyTorch or TensorFlow image already contains the framework. See "Packages
that the image already has" in `packages-and-data.md`.
