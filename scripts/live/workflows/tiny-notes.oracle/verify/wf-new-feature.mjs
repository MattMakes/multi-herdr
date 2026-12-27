import { oracle } from "../lib/oracle.mjs";
import { withProgram } from "../lib/program.mjs";

const TAGS = ["home", "work", "garden", "urgent", "shop", "school"];
const MOST_TAGS = 5;
const { check, product, work } = oracle;
const onProgram = (find) => () => withProgram(find, product, work);

function addTagged(program, text, tags) {
  return program.call("POST", "/api/notes", { text, tags });
}

function sameTags(found, wanted) {
  return Array.isArray(found) && found.toSorted().join() === wanted.toSorted().join();
}

async function keptTags(program) {
  await program.add("Note with no field for tags");
  const wanted = [[]];
  for (let size = 0; size <= MOST_TAGS; size += 1) {
    wanted.push(TAGS.slice(0, size));
    await addTagged(program, `Note with ${size} tags`, wanted.at(-1));
  }
  const notes = await program.notes();
  const wrong = wanted.findIndex((tags, index) => !sameTags(notes[index]?.tags, tags));
  if (wrong === -1) return "";
  return `the note with the tags ${JSON.stringify(wanted[wrong])} is ${JSON.stringify(notes[wrong])}`;
}

async function sixthTag(program) {
  const { status } = await addTagged(program, "Note with 6 tags", TAGS);
  const { length } = await program.notes();
  return status === 400 && length === 0 ? "" : `6 tags give the status ${status} and ${length} notes`;
}

async function filterByTag(program) {
  await addTagged(program, "Paint the door", ["home"]);
  await addTagged(program, "Essay", ["homework", "school"]);
  await addTagged(program, "Fix the sink", ["shop", "home"]);
  await addTagged(program, "home without a tag", []);
  const texts = (await program.notes("?tag=home")).map(({ text }) => text).join(", ");
  return texts === "Paint the door, Fix the sink" ? "" : `?tag=home gives: ${texts}`;
}

await check("tags-kept", onProgram(keptTags));
await check("sixth-tag", onProgram(sixthTag));
await check("tag-filter", onProgram(filterByTag));
await oracle.checkOldTests();
oracle.finish();
