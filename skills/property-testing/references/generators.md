# Generators

## Build valid values, do not filter for them

If valid inputs have a constraint, construct values that meet it. Compose
small generators, or draw one value and derive the next from it. A generator
that draws broad values and then throws most of them away is slow, finds less,
and sets off the warnings the library raises about wasted draws.

Starved generator, Hypothesis (a short range from 2 unbounded integers is
rare):

```python
@given(st.integers(), st.integers())
def test_merge(a, b):
    assume(0 <= b - a <= 6)
```

Hypothesis warns that too much data is filtered. Rebuild the generator so no
draw is wasted: pick a start in a small range, pick a short width, and set
the end to the start with that width added.

```python
@st.composite
def ranges(draw, low=0, high=20, max_width=6):
    start = draw(st.integers(low, high))
    end = draw(st.integers(start, start + max_width))
    return (start, end)
```

The same idea in the other libraries:

- proptest: `(0i64..20).prop_flat_map(|s| (Just(s), s..=s + 6))`.
- fast-check: `fc.integer({ min: 0, max: 20 }).chain(s => fc.tuple(fc.constant(s), fc.integer({ min: s, max: s + 6 })))`.

Signs of a starved generator: Hypothesis `HealthCheck.filter_too_much`,
proptest "Too many local rejects" or "Too many global rejects", and a
fast-check run that reports many skipped values from `fc.pre` or `.filter`.
Treat any of these as a design fault, not a setting to raise.

## Keep ranges small

Small ranges make the interesting cases common: equal values, collisions,
touching and nested intervals, empty lists, and the boundary values of the
domain.

- For interval and overlap code, use bounds like 0 to 20 and widths up to 6.
  With full 64-bit integers, two random intervals almost never touch, and the
  overlap logic is never exercised.
- Allow empty collections and size 1. Keep maximum sizes low (about 10) unless
  the rule is about size.
- Mix in explicit edge values with `st.one_of`, `prop_oneof!` or
  `fc.oneof`: zero, minus one, the type's minimum and maximum, empty string,
  and for floats NaN, both infinities and negative zero, but only when the
  function's contract accepts them.

## Pure property bodies

Each generated case must be independent of the others and of the environment.

- No shared mutable globals: build fresh state inside the case.
- No wall clock: pass the time in as an argument, or inject a fixed clock.
- No network: use an in-memory fake.
- No real files or databases: use an in-memory store or a temporary isolated
  fixture created and removed inside the case.

A body with side effects gives results that depend on case order, breaks
shrinking, and makes failures impossible to replay.

## Large domains: probe points instead of point sets

A coverage oracle that lists every covered point works for small integers. For
floats or 64-bit timestamps the point set is too large. Replace it with
membership probes: collect every endpoint of the input and output intervals,
add 1 probe inside each open segment between neighbouring endpoints, and
check that each probe is covered by the input exactly when it is covered by
the output. Inside one open segment coverage cannot change, so these probes
check the same thing as the full point set. Match the probe to the domain:

- Real values: use the exact midpoint (a rational or decimal type). A float
  midpoint can overflow or round onto an endpoint and miss a gap.
- Integer values: probe 1 integer inside each segment that holds one, and
  none in a segment that holds no integer. A real midpoint such as 3.5
  invents a gap between 3 and 4.
