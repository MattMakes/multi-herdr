# The impact map: template and worked example

Read this file when you write `impact-map.md`. Copy the template. Then compare your map with the worked example.

## Template

~~~markdown
# Impact map: <change in 1 sentence>

## Change
- Sentence: <the change in 1 sentence>
- Kind: feature | bug fix | refactoring | optimization
- Structure: moves | stays. Behavior: moves | stays. Resource use: moves | stays.
- Risk questions:
  1. Changes to make: <the change points, by id>
  2. How I know they are correct: <planned tests for new or changed behavior>
  3. How I know nothing else broke: <the test points of this map>
- Story (optional): <at most 3 sentences, then the simplifications>

## Invariant
- Must change: <the small set of behavior that changes>
- Must stay the same: all other behavior, in particular <the effects below>

## Change points
| Id | Where (file:function) | What changes |
|---|---|---|
| C1 | | |

## Use cases
| Id | Entry point | Path to the change point | Reaches |
|---|---|---|---|
| U1 | | | C1 |

## Effects by channel
| Channel | Effect | From | Reader | Rank |
|---|---|---|---|---|
| return values | | | | |
| parameters mutated | | | | |
| global and static data | | | | |
| language extras | | | | |
| files | | | | |
| databases | | | | |
| network | | | | |
| environment | | | | |
| stdout and stderr | | | | |
| exit codes | | | | |
| logs and telemetry | | | | |
| errors and panics | | | | |
| time | | | | |
| randomness | | | | |
| order of side effects | | | | |
| concurrency and timing | | | | |
| performance | | | | |
| serialized formats | | | | |
A channel with no effect has "none: <reason>" in the Effect column.

## Effect sketch
```text
change: <C1 in words>
<source> -> <target>   [channel]
<end> -> exit           [channel]
<end> -> test point T1
```

## Test points and pinch points
| Id | Test point | Covers change points | Arrows from change | Pinch point |
|---|---|---|---|---|
| T1 | | C1 | | yes or no |

## Sensing and separation needs
| Test point | Need | Blocking line or type |
|---|---|---|
| T1 | sensing, separation, both or none | |

## Risk rank
| Rank | Effect | Likelihood | Cost | Planned test |
|---|---|---|---|---|

## Break checks for characterization-tests
| Change point | Break to apply | Test point | Expected failure |
|---|---|---|---|

## Open risks
- <each unknown, each place not searched, each effect with no test point, each debt>

## Searches run
| Search | Tool | Hits | Result |
|---|---|---|---|
~~~

Rules for the template:

- Keep every section. Write "none" and a reason in an empty section.
- Each id (C, U, T) is unique and is used in the other sections.
- The "Searches run" section lists the exact command or tool action. A reviewer must be able to run it again.

## Worked example

The module below is invented. It is pseudo-code. It builds an invoice for an order.

```text
module invoice

global RATE_CACHE = empty map

function load_rate(region):
    if RATE_CACHE has region:
        return RATE_CACHE[region]
    text = read_file("rates/" + region + ".txt")
    rate = parse_number(text)
    RATE_CACHE[region] = rate
    return rate

function line_total(line):
    return line.qty * line.unit_price

function apply_discount(subtotal, code):
    if code == "TEN":
        return subtotal * 0.90
    if code == "BULK" and subtotal > 1000:
        return subtotal - 50
    return subtotal

function build_invoice(order):
    subtotal = 0
    for line in order.lines:
        subtotal = subtotal + line_total(line)
        line.billed = true
    discounted = apply_discount(subtotal, order.code)
    rate = load_rate(order.region)
    tax = round(discounted * rate, 2)
    total = discounted + tax
    log("invoice built", order.id, total)
    return Invoice(order.id, subtotal, discounted, tax, total)

function print_invoice(invoice, out):
    out.write_line("Order " + invoice.id)
    out.write_line("Subtotal " + format_money(invoice.subtotal))
    out.write_line("Discounted " + format_money(invoice.discounted))
    out.write_line("Tax " + format_money(invoice.tax))
    out.write_line("Total " + format_money(invoice.total))

command "invoice <order-id>":
    order = db.load_order(order_id)
    if order is missing:
        print_error("no such order")
        exit 2
    invoice = build_invoice(order)
    db.save_invoice(invoice)
    print_invoice(invoice, stdout)
    exit 0

job nightly_summary:
    sum = 0
    for order in db.orders_of_today():
        invoice = build_invoice(order)
        sum = sum + invoice.total
    send_email("finance", "Total today: " + format_money(sum))
```

The change: the "TEN" discount must round to whole cents. Today `subtotal * 0.90` can give a fraction of a cent.

~~~markdown
# Impact map: round the TEN discount to whole cents

## Change
- Sentence: apply_discount rounds the TEN result to 2 decimals.
- Kind: bug fix
- Structure: stays. Behavior: moves. Resource use: stays.
- Risk questions:
  1. Changes to make: C1.
  2. How I know they are correct: a new test, TEN on 10.05 gives the value that the ticket's rounding rule names (9.045 has a third decimal).
  3. How I know nothing else broke: T1 and T2 below.

## Invariant
- Must change: the discounted value for code TEN when subtotal * 0.90 has more than 2 decimals.
- Must stay the same: every other code, the BULK rule, tax, the saved invoice for other codes, the printed text format, the exit codes, line.billed.

## Change points
| Id | Where | What changes |
|---|---|---|
| C1 | invoice:apply_discount | TEN branch returns round(subtotal * 0.90, 2) |

## Use cases
| Id | Entry point | Path | Reaches |
|---|---|---|---|
| U1 | command "invoice <order-id>" | command -> build_invoice -> apply_discount | C1 |
| U2 | job nightly_summary | job -> build_invoice -> apply_discount | C1 |

## Effects by channel
| Channel | Effect | From | Reader | Rank |
|---|---|---|---|---|
| return values | discounted, tax, total differ for TEN | apply_discount() | build_invoice() | 1 |
| parameters mutated | none: C1 mutates no argument. line.billed is set before C1 and does not depend on it | | | |
| global and static data | none: C1 does not read or write RATE_CACHE | | | |
| language extras | none: pseudo-code has none | | | |
| files | none: rates file is read by region, not by amount | | | |
| databases | saved invoice holds new discounted, tax, total | command | db.save_invoice | 2 |
| network | email text total differs | nightly_summary | send_email | 3 |
| environment | none: C1 reads no environment | | | |
| stdout and stderr | printed Discounted, Tax, Total lines differ | print_invoice() | user, scripts | 4 |
| exit codes | none: exit codes do not depend on amounts | | | |
| logs and telemetry | log line total differs | build_invoice() | log readers | 6 |
| errors and panics | none: round cannot fail on a finite number | | | |
| time | none: C1 reads no clock | | | |
| randomness | none: the same order gives the same amounts | | | |
| order of side effects | none: no write moves | | | |
| concurrency and timing | none: single thread | | | |
| performance | none: 1 extra round per call | | | |
| serialized formats | invoice row values; format unchanged | db.save_invoice | finance reports | 5 |

## Effect sketch
```text
change: C1, TEN branch rounds
apply_discount() -> build_invoice().discounted   [return value]
build_invoice().discounted -> tax                [local]
tax -> total                                     [local]
discounted, tax, total -> Invoice                [return value]
total -> log line                                [logs]
Invoice -> db.save_invoice -> exit               [database]
Invoice -> print_invoice() -> exit               [stdout]
Invoice.total -> nightly sum -> send_email -> exit  [network]
build_invoice() -> test point T1
print_invoice() -> test point T2
```

## Test points and pinch points
| Id | Test point | Covers | Arrows from change | Pinch point |
|---|---|---|---|---|
| T1 | build_invoice(order) returns Invoice | C1 via U1 and U2 | 1 | yes |
| T2 | print_invoice(invoice, out) text | the text format only | 3 | no |

T1 is the pinch point: U1 and U2 both pass through build_invoice, and the Invoice carries every effect. T2 is not needed for C1, because print_invoice does not change. It pins the format as a cheap guard.

## Sensing and separation needs
| Test point | Need | Blocking line or type |
|---|---|---|
| T1 | separation | load_rate: read_file("rates/" + region + ".txt"), and the global RATE_CACHE |
| T2 | none | out is a parameter; the test passes a recording writer |

## Risk rank
| Rank | Effect | Likelihood | Cost | Planned test |
|---|---|---|---|---|
| 1 | discounted for TEN | high | high (money) | T1: TEN on a subtotal with a third decimal |
| 2 | saved invoice values | high | high | covered by T1 (same Invoice) |
| 3 | email total | medium | medium | covered by T1; sum of many orders |
| 4 | printed lines | high | medium | T2 with a fixed Invoice |
| 5 | report readers | medium | medium | open risk |
| 6 | log line | high | low | none: log text is not a contract here |

## Break checks for characterization-tests
| Change point | Break to apply | Test point | Expected failure |
|---|---|---|---|
| C1 | return subtotal for TEN (no discount) | T1 | discounted, tax, total differ for a TEN order |
| C1 | swap 0.90 to 0.80 | T1 | discounted differs |

## Open risks
- Finance reports read the saved invoice rows. No code in the repository reads them. Unknown whether they round again.
- RATE_CACHE is global. Tests that call build_invoice share it. A test order with a region from another test can hit a cached rate.
- BULK threshold uses subtotal > 1000 with the unrounded subtotal. Not in scope. Not changed.

## Searches run
| Search | Tool | Hits | Result |
|---|---|---|---|
| callers of apply_discount | find references | 1 | build_invoice |
| callers of build_invoice | find references | 2 | command, nightly_summary |
| "apply_discount" as a string | text search | 0 | no dynamic call |
| "build_invoice" as a string | text search | 0 | no dynamic call |
| readers of invoice table | text search for the table name | 1 | db.save_invoice writes; no reader in code |
~~~

What the example shows:

- 1 change point gives 2 use cases. Both meet at 1 pinch point.
- The table lists all 18 channels. Most are "none" with a reason.
- The rates file is not an effect of the change, but it is a separation need at the test point.

## Rust note on the example

- `build_invoice(order: &mut Order)` would show the `line.billed` write in the signature. With `&Order` and a `Cell<bool>` field, it would not. Search for interior mutability types.
- `RATE_CACHE` would be a `static` with a `Mutex<HashMap<..>>` or a `OnceLock`. `cargo test` runs tests in parallel in 1 process, so the cache is shared between tests. Write this as an open risk or a separation need.
- The read of the rates file is a separation need. A function parameter, a trait, or a generic parameter for the rate source removes it. That work belongs to `seams-and-dependency-breaking`.
- Money as `f64` makes "round to 2 decimals" a separate effect: `9.045` has no exact binary form. Integer cents remove the effect. Record the type in the map.

## TypeScript note on the example

- `order` is passed by reference. `line.billed = true` changes the caller's object. A `readonly` type on `lines` does not stop it, because `readonly` is shallow.
- `RATE_CACHE` would be a module-level `Map`. Each test file in most runners gets a fresh module, but tests in 1 file share it.
- `number` is a binary float, so rounding is an effect, as in Rust.
- The file read through `fs` at import time or inside `loadRate` is a separation need. A parameter for the rate source, or module mocking in the test runner, removes it.
