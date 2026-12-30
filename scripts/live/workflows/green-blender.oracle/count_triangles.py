import sys

import bpy


def triangles(item):
    item.data.calc_loop_triangles()
    return len(item.data.loop_triangles)


bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.import_scene.gltf(filepath=sys.argv[-1])
for item in bpy.data.objects:
    if item.type == "MESH":
        print(f"MESH {item.name} {triangles(item)}")
print("LOADED")
