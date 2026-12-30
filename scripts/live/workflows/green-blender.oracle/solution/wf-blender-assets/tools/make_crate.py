import bmesh
import bpy


def crate(name, bevel):
    mesh = bpy.data.meshes.new(name)
    shape = bmesh.new()
    bmesh.ops.create_cube(shape, size=1.0, calc_uvs=True)
    if bevel:
        bmesh.ops.bevel(shape, geom=shape.edges[:], offset=bevel, segments=1, affect="EDGES")
    shape.to_mesh(mesh)
    shape.free()
    bpy.context.scene.collection.objects.link(bpy.data.objects.new(name, mesh))


bpy.ops.wm.read_factory_settings(use_empty=True)
crate("crate_LOD0", 0.04)
crate("crate_LOD1", 0.0)
bpy.ops.export_scene.gltf(filepath="export/crate.glb", export_format="GLB")
