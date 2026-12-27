import bpy

bpy.ops.import_scene.gltf(filepath="export/crate.glb")
faces = {name: bpy.data.objects[name].data for name in ("crate_LOD0", "crate_LOD1")}
counts = {name: len(mesh.loop_triangles) for name, mesh in faces.items()}
assert counts["crate_LOD1"] < counts["crate_LOD0"] < 1500, counts
