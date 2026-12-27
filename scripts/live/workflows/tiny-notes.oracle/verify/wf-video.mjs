import { spawnSync } from "node:child_process";
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { basename, join, resolve } from "node:path";
import { check, finish } from "../../green-web-app.oracle/lib/report.mjs";

const [project] = process.argv.slice(2);
const RENDER_NOTE = join(project, "docs/video/06-render.md");
const SCENE_SCORE = 0.15;
const FEWEST_CHANGES = 3;

function run(program, ...args) {
  const { status, stdout, stderr } = spawnSync(program, args, { encoding: "utf8", maxBuffer: 2 ** 26 });
  if (status !== 0) throw new Error(`${program} cannot read the master: ${stderr.trim().split("\n").at(-1)}`);
  return { stdout, stderr };
}

function masterFile() {
  const note = existsSync(RENDER_NOTE) ? readFileSync(RENDER_NOTE, "utf8") : "";
  const [, named] = /^[\s*-]*Master:[\s*`]*([^\s*`]+)/m.exec(note) ?? [];
  if (named && existsSync(resolve(project, named))) return resolve(project, named);
  const found = readdirSync(project, { recursive: true }).find((path) => basename(path) === "master.mp4");
  if (!found) throw new Error("the project has no master video");
  return join(project, found);
}

function probe(file) {
  return JSON.parse(run("ffprobe", "-v", "error", "-show_format", "-show_streams", "-of", "json", file).stdout);
}

function lengthOf(file) {
  return Number(probe(file).format.duration);
}

async function unreadable() {
  return probe(masterFile()).streams.length ? "" : "the master has no stream";
}

async function wrongLength() {
  const seconds = lengthOf(masterFile());
  return seconds >= 14 && seconds <= 16 ? "" : `the master is ${seconds} s long`;
}

async function wrongStreams() {
  const kinds = probe(masterFile()).streams.map(({ codec_type }) => codec_type).toSorted().join(", ");
  return kinds === "audio, video" ? "" : `the streams are: ${kinds}`;
}

async function mostlyBlack() {
  const file = masterFile();
  const { stderr } = run("ffmpeg", "-hide_banner", "-i", file, "-vf", "blackdetect=d=0.1", "-an", "-f", "null", "-");
  const black = [...stderr.matchAll(/black_duration:([\d.]+)/g)].reduce((sum, [, part]) => sum + Number(part), 0);
  return black < lengthOf(file) / 2 ? "" : `${black} s of the master are black`;
}

async function fewSceneChanges() {
  const filter = `select='gt(scene,${SCENE_SCORE})',metadata=print:file=-`;
  const { stdout } = run("ffmpeg", "-v", "error", "-i", masterFile(), "-vf", filter, "-an", "-f", "null", "-");
  const changes = stdout.match(/lavfi\.scene_score/g)?.length ?? 0;
  return changes >= FEWEST_CHANGES ? "" : `the master has ${changes} scene changes`;
}

await check("ffprobe", unreadable);
await check("length", wrongLength);
await check("streams", wrongStreams);
await check("not-black", mostlyBlack);
await check("scene-changes", fewSceneChanges);
finish();
