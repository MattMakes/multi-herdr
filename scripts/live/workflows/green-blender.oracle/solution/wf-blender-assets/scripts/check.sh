#!/bin/sh
exec blender --background --factory-startup --python-exit-code 1 --python tools/check_crate.py
