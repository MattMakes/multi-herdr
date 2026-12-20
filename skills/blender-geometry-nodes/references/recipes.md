# gn_builder recipes (specs verified on 5.2)

Pass these as `spec=` (MCP) or save them as JSON for `--spec`. Run `--describe` to check socket names when you change node types.

## Scatter instances on a surface
```json
{"name": "GN_Scatter",
 "inputs": [["Geometry","GEOMETRY"], ["Density","FLOAT",10,{"min":0}], ["Seed","INT",0],
            ["Instance","OBJECT"], ["Scale Min","FLOAT",0.8], ["Scale Max","FLOAT",1.2]],
 "outputs": [["Geometry","GEOMETRY"]],
 "nodes": {
   "dist": ["GeometryNodeDistributePointsOnFaces", {"distribute_method":"RANDOM"}],
   "obj":  ["GeometryNodeObjectInfo", {"transform_space":"RELATIVE"}],
   "rnd":  ["FunctionNodeRandomValue", {"data_type":"FLOAT"}],
   "inst": ["GeometryNodeInstanceOnPoints"],
   "join": ["GeometryNodeJoinGeometry"]},
 "links": [["in.Geometry","dist.Mesh"], ["in.Density","dist.Density"], ["in.Seed","dist.Seed"],
           ["in.Instance","obj.Object"], ["dist.Points","inst.Points"], ["obj.Geometry","inst.Instance"],
           ["dist.Rotation","inst.Rotation"],
           ["in.Scale Min","rnd.Min"], ["in.Scale Max","rnd.Max"], ["in.Seed","rnd.Seed"], ["rnd.Value","inst.Scale"],
           ["inst.Instances","join.Geometry"], ["in.Geometry","join.Geometry"], ["join.Geometry","out.Geometry"]]}
```
5.2: Random Value has dynamic sockets (`Min`, `Max`, `ID`, `Seed` → `Value`) whose type follows `data_type`. Older tutorials use index-based duplicates, which no longer exist. Distribute Points outputs `Rotation` (aligned to the normal) directly.

## Pipe / cable along a curve
```json
{"name": "GN_Pipe",
 "inputs": [["Geometry","GEOMETRY"], ["Radius","FLOAT",0.05], ["Resolution","INT",12]],
 "outputs": [["Geometry","GEOMETRY"]],
 "nodes": {"circle": ["GeometryNodeCurvePrimitiveCircle"],
           "c2m": ["GeometryNodeCurveToMesh", {}, {"Fill Caps": true}],
           "smooth": ["GeometryNodeSetShadeSmooth"]},
 "links": [["in.Resolution","circle.Resolution"], ["in.Radius","circle.Radius"],
           ["in.Geometry","c2m.Curve"], ["circle.Curve","c2m.Profile Curve"],
           ["c2m.Mesh","smooth.Geometry"], ["smooth.Geometry","out.Geometry"]]}
```
Apply to a curve object (`bpy.data.curves.new(..., "CURVE")`). Add `Resample Curve` for even segments.

## Repeat zone (iterative subdivide)
```json
{"name": "GN_Repeat", "inputs": [["Geometry","GEOMETRY"], ["Count","INT",3]], "outputs": [["Geometry","GEOMETRY"]],
 "nodes": {"rin": ["GeometryNodeRepeatInput"], "rout": ["GeometryNodeRepeatOutput"],
           "sub": ["GeometryNodeSubdivideMesh", {}, {"Level": 1}]},
 "pairs": [["rin","rout"]],
 "links": [["in.Count","rin.Iterations"], ["in.Geometry","rin.Geometry"], ["rin.Geometry","sub.Mesh"],
           ["sub.Mesh","rout.Geometry"], ["rout.Geometry","out.Geometry"]]}
```
The repeat output starts with one `Geometry` item. Add more state with the 4th node field: `{"repeat_items": [["GEOMETRY","Geometry"], ["FLOAT","Value"]]}`.

## Store a mask attribute for shaders/export
```json
{"name": "GN_HeightMask", "inputs": [["Geometry","GEOMETRY"]], "outputs": [["Geometry","GEOMETRY"]],
 "nodes": {"pos": ["GeometryNodeInputPosition"], "sep": ["ShaderNodeSeparateXYZ"],
           "store": ["GeometryNodeStoreNamedAttribute", {"data_type":"FLOAT","domain":"POINT"}, {"Name":"_height"}]},
 "links": [["in.Geometry","store.Geometry"], ["pos.Position","sep.Vector"], ["sep.Z","store.Value"],
           ["store.Geometry","out.Geometry"]]}
```
Read it in a material with an Attribute node (`attribute_name="_height"`). glTF exports `_`-prefixed attributes with `export_attributes=True`.

## Shader tree with the same builder
```json
{"tree": "shader", "material": "M_Rust",
 "nodes": {"out": ["ShaderNodeOutputMaterial"], "bsdf": ["ShaderNodeBsdfPrincipled"],
           "noise": ["ShaderNodeTexNoise", {}, {"Scale": 8.0}], "ramp": ["ShaderNodeValToRGB"]},
 "links": [["noise.Fac","ramp.Fac"], ["ramp.Color","bsdf.Base Color"], ["bsdf.BSDF","out.Surface"]]}
```

## Compositor node group, set as the scene compositor
```json
{"name": "CMP_Glow", "tree": "compositor", "scene": true,
 "inputs": [["Image","RGBA"]], "outputs": [["Image","RGBA"]],
 "nodes": {"glare": ["CompositorNodeGlare", {}, {"Threshold": 1.0}]},
 "links": [["in.Image","glare.Image"], ["glare.Image","out.Image"]]}
```
`"scene": true` assigns the group to `scene.compositing_node_group` (5.x; `scene.node_tree` is gone). Without it the group only exists in `bpy.data.node_groups`. Render settings and passes are in `blender-rendering`.

## Node tool (an operator in the 3D View menus)
```json
{"name": "GN_Tool_Offset", "flags": {"is_tool": true, "is_modifier": false, "is_mode_edit": true, "is_type_mesh": true},
 "inputs": [["Geometry","GEOMETRY"], ["Offset","FLOAT",0.1]], "outputs": [["Geometry","GEOMETRY"]],
 "nodes": {"sel": ["GeometryNodeToolSelection"], "nrm": ["GeometryNodeInputNormal"],
           "scale": ["ShaderNodeVectorMath", {"operation":"SCALE"}], "set": ["GeometryNodeSetPosition"]},
 "links": [["in.Geometry","set.Geometry"], ["sel.Selection","set.Selection"], ["nrm.Normal","scale.Vector"],
           ["in.Offset","scale.Scale"], ["scale.Vector","set.Offset"], ["set.Geometry","out.Geometry"]]}
```
`flags` sets any boolean of the group (`is_tool`, `is_modifier`, `is_mode_edit`, `is_mode_object`, `is_mode_sculpt`, `is_type_mesh`, `is_type_curve`) after the builder's default `is_modifier = True`. Check: the result's `tree` exists with `is_tool` True. A tool runs from the 3D View menus in a UI session, not headless.

## Bake a simulation zone, then convert to plain objects
Build a tree with a paired `GeometryNodeSimulationInput` and `GeometryNodeSimulationOutput` (`pairs`), apply it with `--apply`, then bake in the same session:
```python
ob = bpy.data.objects["Cube"]; mod = ob.modifiers["GN_Sink"]
with bpy.context.temp_override(object=ob, active_object=ob, selected_objects=[ob], selected_editable_objects=[ob]):
    bpy.ops.object.geometry_node_bake_single(session_uid=ob.session_uid, modifier_name=mod.name,
                                             bake_id=mod.bakes[0].bake_id)
    bpy.ops.object.visual_geometry_to_objects()
```
Check: both calls return `{'FINISHED'}`, the evaluated mesh at `scene.frame_end` differs from frame 1, and `visual_geometry_to_objects` adds a new object with no modifiers (the original keeps its modifier). Save the .blend after the bake (`--save`), or the bake is lost.
