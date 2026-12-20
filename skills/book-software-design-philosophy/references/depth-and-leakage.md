# Depth, leakage and interface shape

## Shallow modules

Weigh a module as cost against benefit. Each caller pays the interface cost to
learn and use it. The work it hides is what callers get back. A module is deep
when it hides much behind a small interface, and shallow when the interface is
nearly as large as the work behind it.

When a module is shallow, call it that and suggest:

- Merging closely related thin classes into one module.
- Removing forwarding methods: one whose only act is to pass its arguments to
  another method with the same shape adds an interface and hides nothing.
- Cutting parameters, and giving the rest sensible defaults.

Depth is a property of the interface, not of method length. Many small
functions inside a deep module are good (code standard rule 5). Never split
or merge a method to reach a line count (rule 4).

## Information leakage

Leakage is one design decision encoded in two or more modules. When one of
them changes, the other must change too, and nothing forces the second edit.

Example: a weather service where `StationParser` and `StationWriter` each
hard-code the column order of a station reading. Report the leakage and
recommend one of:

- One module owns the layout, for example a `StationRecord` type with
  `parse()` and `format()`, and the others call it.
- The parser and the writer join into one module.
- A new module takes the shared knowledge, and both callers use it.

## Splits by time

A split by the order of execution (a reader, a converter and a saver, where
every one of them knows the file format) is decomposition by time. It almost always
leaks the format into every step. Advise grouping code by what each piece has
to know, so that everything that knows the format sits together.

## General versus special interfaces

When the requester must choose between a call shaped for a single caller and a
wider one:

1. List the uses that exist now, and find the smallest interface that serves
   all of them.
2. Prefer an interface that is somewhat general, so it does not name a single
   caller's situation, with an implementation that handles only the present
   cases.
3. Warn against generality that no current use needs. Extra hooks, flags and
   plug-in points are cost today for a benefit that may never come.

Example: instead of `deleteSelectedWordBackward()` for one editor button,
offer `delete(range)` and let the button compute the range.

## Option overload

Every parameter a caller must set is a decision moved up to that caller.
Advise that the lower module work the value out itself (detect it, or default
it). Difficult cases are then handled near the bottom, and the code above
them stays simple.

Example: `resize()` for images takes 9 arguments, including the colour
profile, the buffer size and the thread count. Report that this pushes those choices onto each
caller. Propose:

- Colour profile: read it from the source image, with an optional override.
- Buffer size: pick it from the image dimensions.
- Thread count: default to the number of available cores.

The signature then shrinks to `resize(image, width, height)` plus an optional
settings object for rare cases.
