# Build: `shape` and new work

## `shape`: plan a surface, write no code

1. Question the user in batches of two to three. Usually a single batch is enough. Run another batch only if some answer leaves an important point unclear.
2. Cover these topics across the questions: why the surface exists, who uses it, how you will know it works, the real range of its content (shortest and longest names, empty lists, huge numbers), the states it must show, and where it ends.
3. Write a compact brief with these parts:
   - **Job:** what the visitor comes to do.
   - **Outcome:** what is true when the surface works.
   - **Direction:** the surface mode (Persuade, Operate, Read or Experience) and the intended feel.
   - **Scope:** what is in and what is out.
   - **States:** each state the surface must show.
   - **Interaction:** what moves, what responds and how.
   - **Open constraints:** the questions still not answered.
4. Show the brief to the user and ask them to confirm it. With no answer, the brief stands as written, with each unanswered point under **Open constraints**. The `shape` command stops here and writes no code.
5. Save the confirmed brief in `.ui-refine/briefs/<target-slug>.md`, after you show it in chat.

## New work: a fresh screen or a fresh visual world

1. If `PRODUCT.md` is missing, run `init` first (`references/project-files.md`), then come back.
2. Classify the surface mode (`SKILL.md` section 3).
3. Ask 2 or 3 product questions that fit the mode:
   - Persuade: what decision the visitor makes, and what doubt stops them.
   - Operate: the most frequent task, and the costliest mistake.
   - Read: how the reader arrives, and what they must leave knowing.
   - Experience: what the work must feel like, and what must stay out of its way.
4. Propose a few structures that differ in substance, not in color. Derive each from the content and the task. Let the user choose one. With no answer, take the structure that fits the job best and say why.
5. Choose a color strategy:

   | Strategy | Use |
   |---|---|
   | Restrained | Neutrals with one small accent. Good for Operate and Read. |
   | Single hue | One hue leads and its tints carry the surface. |
   | Wide palette | Several hues with distinct jobs. |
   | Full color | Color covers the whole surface, as material, not trim. |

6. Choose light or dark. Write one sentence about the physical scene of use (who, where, which light, how long). Decide from that sentence, not from the product category.
7. Record the picked direction in `.ui-refine/briefs/<target-slug>.md` (the surface brief), then start code.
8. Build to the floor in `references/quality-floor.md`, then finish as `SKILL.md` section 6 says.

## New work inside an existing visual world

A new section or an extension of a current surface inherits the world and its composition. Decide only these: what it is for, its content, its hierarchy, its states, and how it responds to input. Hold no direction contest. Do not change `DESIGN.md` unless the user approves.

## Mode notes

- **Persuade:** one clear claim per view. Proof sits near the claim. The primary action is obvious, with one at most per view.
- **Operate:** density follows frequency of use. Familiar controls beat novel ones. Keyboard paths matter.
- **Read:** measure, rhythm and contrast come first. Navigation stays out of the way of the text.
- **Experience:** the work is the hero. Interface chrome is quiet and can step back.
