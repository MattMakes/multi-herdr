import { checkAll, oldTests, onProgram } from "../lib/oracle.mjs";

const TAGS = ["home", "work", "garden", "urgent", "shop", "school"];
const SIZES = [0, 1, 2, 3, 4, 5];
const NOTES = [
  { text: "Paint the door", tags: ["home"] },
  { text: "Essay", tags: ["homework", "school"] },
  { text: "Fix the sink", tags: ["shop", "home"] },
  { text: "home without a tag", tags: [] },
];

function addTagged(program, note) {
  return program.call("POST", "/api/notes", note);
}

function noteWithTags(size) {
  return { text: `Note with ${size} tags`, tags: TAGS.slice(0, size) };
}

function tagsOf(note) {
  return Array.isArray(note.tags) ? note.tags.toSorted() : "no array";
}

function textOf(note) {
  return note.text;
}

async function lostTags(program) {
  const notes = [{ text: "Note with no field for tags" }, ...SIZES.map(noteWithTags)];
  await Array.fromAsync(notes, addTagged.bind(undefined, program));
  const wanted = JSON.stringify([[], ...SIZES.map(noteWithTags).map(tagsOf)]);
  const found = JSON.stringify((await program.notes()).map(tagsOf));
  return found === wanted ? "" : `the tags of the notes are ${found}`;
}

async function keptSixthTag(program) {
  const { status } = await addTagged(program, noteWithTags(TAGS.length));
  const { length } = await program.notes();
  return status === 400 && length === 0 ? "" : `6 tags give the status ${status} and ${length} notes`;
}

async function wrongFilter(program) {
  await Array.fromAsync(NOTES, addTagged.bind(undefined, program));
  const texts = (await program.notes("?tag=home")).map(textOf).join(", ");
  return texts === "Paint the door, Fix the sink" ? "" : `?tag=home gives: ${texts}`;
}

await checkAll({
  "tags-kept": onProgram(lostTags),
  "sixth-tag": onProgram(keptSixthTag),
  "tag-filter": onProgram(wrongFilter),
  "old-tests": oldTests,
});
