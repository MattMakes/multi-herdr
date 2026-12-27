import os
import shlex
import subprocess
import sys
import tempfile
import unittest

from script_page import unpack_script

TOOL = unpack_script("isolated-experiment-runs", "docker-args")
DIGEST = "python@sha256:" + "b" * 64
BIND_SOCKET = "import socket; socket.socket(socket.AF_UNIX).bind('docker.sock')"


class DockerArgs(unittest.TestCase):
    def setUp(self):
        holder = tempfile.TemporaryDirectory()
        self.addCleanup(holder.cleanup)
        self.root = os.path.realpath(holder.name)
        self.records = os.path.join(self.root, "records")
        for name in ("code", "data", "deps", "lock", "downloads", "scripts", "out", "records"):
            os.mkdir(os.path.join(self.root, name))

    def tool(self, kind, *extra, folders=(), program=("python", "/code/a.py"), **change):
        base = {
            "experiment": "plants", "id": "r1", "image": DIGEST, "user": "1000:1000",
            "records": self.records,
        }
        argv = [sys.executable, TOOL, kind]
        for option, value in {**base, **change}.items():
            argv += [f"--{option}", value]
        for name in folders:
            argv += [f"--{name}", os.path.join(self.root, name)]
        argv += extra
        if program:
            argv += ["--", *program]
        return subprocess.run(argv, capture_output=True, text=True)

    def command(self, *args, **kwargs):
        result = self.tool(*args, **kwargs)
        self.assertEqual(result.returncode, 0, result.stderr)
        return shlex.split(result.stdout)

    def refuse(self, text, *args, **kwargs):
        result = self.tool(*args, **kwargs)
        self.assertEqual(result.returncode, 2, result.stdout)
        self.assertIn(text, result.stderr)

    def values(self, command, option):
        return [command[i + 1] for i, item in enumerate(command) if item == option]

    def assert_limits(self, command, network):
        self.assertEqual(self.values(command, "--network"), [network])
        self.assertEqual(self.values(command, "--user"), ["1000:1000"])
        self.assertEqual(self.values(command, "--cap-drop"), ["ALL"])
        self.assertEqual(self.values(command, "--security-opt"), ["no-new-privileges=true"])
        self.assertEqual(self.values(command, "--memory"), ["4g"])
        self.assertEqual(self.values(command, "--cpus"), ["2"])
        self.assertEqual(self.values(command, "--pids-limit"), ["256"])
        self.assertIn("--read-only", command)
        self.assertIn(
            "research-run.owner=isolated-experiment-runs", self.values(command, "--label")
        )

    def writable(self, command):
        mounts = self.values(command, "--mount")
        return [m.split("target=")[1] for m in mounts if not m.endswith(",readonly")]

    def test_run_is_offline_and_writes_only_to_out(self):
        command = self.command("run", folders=["code", "data", "deps", "out"])
        self.assert_limits(command, "none")
        self.assertEqual(self.writable(command), ["/out"])
        self.assertIn("--rm", command)
        self.assertEqual(command[-4:], ["--entrypoint", "python", DIGEST, "/code/a.py"])

    def test_fetch_is_online_and_never_sees_the_project(self):
        command = self.command("fetch", folders=["lock", "downloads"])
        self.assert_limits(command, "bridge")
        self.assertEqual(self.writable(command), ["/downloads"])
        self.refuse("does not accept --code", "fetch", folders=["code", "downloads"])

    def test_install_is_offline(self):
        command = self.command("install", folders=["lock", "downloads", "deps"])
        self.assert_limits(command, "none")
        self.assertEqual(self.writable(command), ["/deps"])

    def test_keep_idles_with_the_same_limits(self):
        command = self.command("keep", folders=["code", "out"], program=())
        self.assert_limits(command, "none")
        self.assertIn("--detach", command)
        self.assertEqual(command[-3:], ["sleep", DIGEST, "infinity"])
        self.refuse("takes no program", "keep", folders=["out"])

    def test_gpu_only_for_experiments(self):
        one = self.command("run", "--gpu", "0", folders=["out"])
        self.assertEqual(self.values(one, "--gpus"), ["device=0"])
        self.assert_limits(one, "none")
        two = self.command("run", "--gpu", "0", "--gpu", "1", folders=["out"])
        self.assertEqual(self.values(two, "--gpus"), ['"device=0,1"'])
        self.refuse("must name 1 GPU", "run", "--gpu", "all", folders=["out"])
        self.refuse("gets no GPU", "install", "--gpu", "0", folders=["downloads", "deps"])

    def test_network_for_a_run_needs_the_approval_text(self):
        online = self.command("run", "--allow-network", "user, for the API", folders=["out"])
        self.assertEqual(self.values(online, "--network"), ["bridge"])
        self.refuse("as text", "run", "--allow-network", " ", folders=["out"])
        self.refuse("1 run only", "keep", "--allow-network", "x", folders=["out"], program=())

    def test_tags_root_and_host_values_are_refused(self):
        self.refuse("not a tag", "run", folders=["out"], image="python:3.11")
        self.refuse("not be root", "run", folders=["out"], user="0:0")
        self.refuse("NAME=value", "run", "--env", "HOME", folders=["out"])
        self.refuse("credential", "run", "--env", "API_TOKEN=x", folders=["out"])

    def test_docker_records_the_id_of_the_container(self):
        id_file = os.path.join(self.records, "plants-r1.cid")
        for kind, folders, program in (
            ("run", ["out"], ("python",)),
            ("keep", ["out"], ()),
            ("fetch", ["downloads"], ("python",)),
            ("install", ["deps"], ("python",)),
        ):
            with self.subTest(kind=kind):
                command = self.command(kind, folders=folders, program=program)
                self.assertEqual(self.values(command, "--cidfile"), [id_file])
        with open(id_file, "w", encoding="utf-8"):
            pass
        self.refuse("choose another --id", "run", folders=["out"])

    def test_no_container_sees_the_records(self):
        visible = os.path.join(self.root, "code", "records")
        os.mkdir(visible)
        self.refuse("--records and --code overlap", "run", folders=["code", "out"], records=visible)

    def test_control_socket_is_refused_at_any_depth(self):
        for place in ("code", "code/run/deep/er"):
            with self.subTest(place=place):
                folder = os.path.join(self.root, place)
                os.makedirs(folder, exist_ok=True)
                subprocess.run([sys.executable, "-c", BIND_SOCKET], cwd=folder, check=True)
                self.refuse("control socket", "run", folders=["code", "out"])
                os.unlink(os.path.join(folder, "docker.sock"))
        self.command("run", folders=["code", "out"])

    def test_credential_folders_are_refused(self):
        for name in (".ssh", ".aws", ".config/gcloud", ".docker/contexts"):
            with self.subTest(name=name):
                folder = os.path.join(self.root, name)
                os.makedirs(folder)
                self.refuse("credentials", "run", folders=["out"], data=folder)

    def test_unsafe_folders_are_refused(self):
        self.refuse("needs --out", "run", folders=["code"])
        self.refuse("above it", "run", folders=["out"], code=os.path.expanduser("~"))
        self.refuse("above it", "run", folders=["out"], code="/")
        self.refuse("overlap", "run", folders=["out"], code=self.root)
        with open(os.path.join(self.root, "out", "old.txt"), "w", encoding="utf-8"):
            pass
        self.refuse("not empty", "run", folders=["out"])


if __name__ == "__main__":
    unittest.main()
