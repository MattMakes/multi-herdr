# Shader warm-up

Use this when the game stalls the first time a material draws, or the first frames of a run hitch.
The warm-up must stay complete as the game grows, so it needs a guard test.

Forward+ and Mobile have automatic ubershader and pipeline precompilation since Godot 4.4. On
those renderers, read the pipeline compilation monitors (`Performance.PIPELINE_COMPILATIONS_*`) on
the hitch frame to find the missing path. Loading and instantiating the hidden effect can be
enough. Only the Compatibility renderer needs a first-draw warm-up of every variant, as below.

1. Scan the code for every `.gdshader`, every script that builds a material in code, and every
   MultiMesh or instanced draw (each is a separate shader variant). List the materials of each scene:
   meshes, ground, lights, masks, post-process, transitions.
2. Write the warm-up as one list of material sources in named groups, one group per shader variant.
   Draw one heavy group per frame, at load only, never at a key moment.
3. Hold a reference to each warmed material. The engine frees an unheld shader and the compile
   comes back.
4. Write a guard test. It fails when a file that builds a material or a MultiMesh is not drawn by a
   group and not listed as skipped.
5. Prove the guard. Plant a new shader file and check that the test fails. Run it against the old
   warm-up list and check that it fails.
6. Pause title-screen animations until the warm-up ends.
7. Measure the boot frame and the run start in A/B pairs on each driver. Count frames over 60 ms
   and the worst frame. Use a control run that skips the warm-up, because the engine prints no line
   per compile.
8. When you add a material, add one row to its group. Remove rows for deleted placeholders.
9. Measure the first render frame on its own. Part of its cost is not shader compile.

## Checks

- Step 1: the list names every `.gdshader`, every material built in code and every MultiMesh.
- Steps 2 and 3: each group draws at load, and the warm-up node holds a reference to each material.
- Steps 4 and 5: the guard test fails on a planted shader file and on the old list, then passes.
- Step 6: no title-screen animation moves before the warm-up ends.
- Step 7: the A/B table has frames over 60 ms and the worst frame, with and without the warm-up.
- Step 8: the guard test passes after each new material.
- Step 9: the first render frame has its own row in the notes.
