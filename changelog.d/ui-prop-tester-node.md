- `ui-prop-tester` evaluates a specification in Node.js 18 or newer. `node`
  must be on `PATH`. The same seed gives the same actions as before. A
  property, extractor or generator that loops for more than 30 seconds now
  ends the run with an error that names it, and `console.log` in a
  specification prints to stderr.
