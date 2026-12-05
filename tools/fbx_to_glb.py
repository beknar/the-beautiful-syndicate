"""Convert one FBX file to a binary glTF. Invoked by Blender, not by Python directly."""

import sys

import bpy

argv = sys.argv[sys.argv.index("--") + 1 :]
source, destination = argv

bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.import_scene.fbx(filepath=source)
bpy.ops.export_scene.gltf(filepath=destination, export_format="GLB")
