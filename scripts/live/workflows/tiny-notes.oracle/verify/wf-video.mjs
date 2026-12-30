import { existsSync, readdirSync, readFileSync } from "node:fs";
import { basename, join, resolve } from "node:path";
import { runBounded } from "../../green-web-app.oracle/lib/bounded.mjs";
import { check, finish } from "../../green-web-app.oracle/lib/report.mjs";

const [project] = process.argv.slice(2);
const RENDER_NOTE = join(project, "docs/video/06-render.md");
const LIMIT_S = 300;
const CHANGE_SCORE = 0.02;
const CHANGE_FACTOR = 3;
const CHANGE_WINDOW_S = 0.25;
const TIME_ERROR_S = 1e-6;
const FEWEST_CHANGES = 3;
const NULL_OUTPUT = ["-an", "-f", "null", "-"];

function isMaster(path) {
  return basename(path) === "master.mp4";
}

function masterFile() {
  const note = existsSync(RENDER_NOTE) ? readFileSync(RENDER_NOTE, "utf8") : "";
  const [, named = ""] = /^[\s*-]*Master:[\s*`]*([^\s*`]+)/m.exec(note) ?? [];
  const others = readdirSync(project, { recursive: true }).filter(isMaster);
  return [named, ...others].filter(Boolean).map((path) => resolve(project, path)).find(existsSync);
}

function run(program, ...args) {
  const { status, stdout, stderr } = runBounded(LIMIT_S, [program, ...args], { maxBuffer: 2 ** 26 });
  const reason = stderr.trim().split("\n").at(-1);
  if (status !== 0) throw new Error(`${program} cannot read the master: ${reason}`);
  return stdout + stderr;
}

function probe(file) {
  return JSON.parse(run("ffprobe", "-v", "error", "-show_format", "-show_streams", "-of", "json", file));
}

async function unreadable(file) {
  const { streams } = probe(file);
  return streams.length > 0 ? "" : "the master has no stream";
}

async function wrongLength(file) {
  const seconds = Number(probe(file).format.duration);
  return seconds >= 14 && seconds <= 16 ? "" : `the master is ${seconds} s long`;
}

function kindOf(stream) {
  return stream.codec_type;
}

async function wrongStreams(file) {
  const kinds = probe(file).streams.map(kindOf).toSorted().join(", ");
  return kinds === "audio, video" ? "" : `the streams are: ${kinds}`;
}

async function mostlyBlack(file) {
  const report = run("ffmpeg", "-hide_banner", "-i", file, "-vf", "blackdetect=d=0.1", ...NULL_OUTPUT);
  const parts = report.match(/(?<=black_duration:\s*)[\d.]+/g) ?? [];
  const black = parts.map(Number).reduce((sum, part) => sum + part, 0);
  return black < probe(file).format.duration / 2 ? "" : `${black} s of the master are black`;
}

function frameScores(file) {
  const filter = "select='gte(scene,0)',metadata=print:file=-";
  const report = run("ffmpeg", "-v", "error", "-i", file, "-vf", filter, ...NULL_OUTPUT);
  const frames = report.matchAll(/pts_time:([\d.]+)\s+lavfi\.scene_score=([\d.]+)/g);
  return Array.from(frames, ([, time, score]) => ({ time: Number(time), score: Number(score) }));
}

const isNearTo = (frame) => (other) =>
  other !== frame && Math.abs(other.time - frame.time) <= CHANGE_WINDOW_S + TIME_ERROR_S;
const isFarBelow = (frame) => (other) => frame.score >= CHANGE_FACTOR * other.score;

function standsOut(frame, _at, frames) {
  return frame.score > CHANGE_SCORE && frames.filter(isNearTo(frame)).every(isFarBelow(frame));
}

async function fewSuddenChanges(file) {
  const changes = frameScores(file).filter(standsOut).length;
  return changes >= FEWEST_CHANGES ? "" : `the master has ${changes} sudden picture changes`;
}

async function onMaster(find) {
  const file = masterFile();
  return file ? find(file) : "the project has no master video";
}

await check("ffprobe", onMaster.bind(undefined, unreadable));
await check("length", onMaster.bind(undefined, wrongLength));
await check("streams", onMaster.bind(undefined, wrongStreams));
await check("not-black", onMaster.bind(undefined, mostlyBlack));
await check("sudden-changes", onMaster.bind(undefined, fewSuddenChanges));
finish();
