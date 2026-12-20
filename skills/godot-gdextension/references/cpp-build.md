# C++ build with SCons

The `SConstruct` for the godot-cpp layout in SKILL.md section 2. Back to [GDExtension](../SKILL.md).

## The SConstruct

Put this file in the project root. It is the file that the official godot-cpp tutorial links ("Getting started", [the SConstruct file we prepared](https://docs.godotengine.org/en/stable/_downloads/8df537a8866633825684515bce40faa6/SConstruct)), without its comments:

```python
#!/usr/bin/env python
import os
import sys

env = SConscript("godot-cpp/SConstruct")
env.Append(CPPPATH=["src/"])
sources = Glob("src/*.cpp")

lib_filename = "{}gdexample{}{}".format(env.subst('$SHLIBPREFIX'), env["suffix"], env.subst('$SHLIBSUFFIX'))

library = env.SharedLibrary(
    "project/bin/{}".format(lib_filename),
    source=sources,
)

Default(library)
```

## Build

- `scons platform=<platform>` builds the debug library (omit the platform to target the current one).
- `scons platform=<platform> target=template_release` builds the release library.
- `env["suffix"]` holds the feature tags (for example `.linux.template_debug.x86_64`), so the file name matches a `[libraries]` key of the `.gdextension` file in SKILL.md section 4.
- Then prove that the library loads: SKILL.md section 7.
