# Functional rules for Rust

Keep the laws and the visible effects. Drop the notation. A functional construct helps when it removes plumbing that the reader must trace. It hurts when it removes names and intermediate types from the page. Apply these rules to the code that you edit. `code-standard` wins when it says something else.

Each rule has a label. `evidence`: a controlled study. `testimony`: the experience of the people who built or used the technique. `inference`: the reasoning of the researchers. No rule here has controlled evidence. Do not present testimony or inference as a measured result. Do not cite language-level defect studies as a reason to refactor: the evidence is contested.

## 1. A pure core and an effectful edge

Label: testimony (Carmack) for partial purity; inference for the split as an architecture.

Put decision logic in functions whose M6 set is empty or only `fallible`. Put the effects in an outer shell that calls the core. Pass plain values across module boundaries. A pure core plus 2 effect kinds in 1 function is not a validated split signal (inference).

Before:

```rust
fn rotate_logs(dir: &Path) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if fs::metadata(&path)?.len() > 1_000_000 {
            fs::rename(&path, path.with_extension("old"))?;
        }
    }
    Ok(())
}
```

After:

```rust
fn rotate_logs(dir: &Path) -> io::Result<()> {
    let sizes = file_sizes(dir)?;
    for path in files_to_rotate(&sizes, 1_000_000) {
        fs::rename(path, path.with_extension("old"))?;
    }
    Ok(())
}

fn files_to_rotate(sizes: &[(PathBuf, u64)], limit: u64) -> Vec<&PathBuf> {
    sizes.iter().filter(|(_, size)| *size > limit).map(|(path, _)| path).collect()
}
```

`files_to_rotate` is pure. A test calls it with plain values.

## 2. Expected failures go in the type at a boundary

Label: testimony (Wlaschin).

A failure that a caller can act on is a `Result` at the module or API boundary. A bug is a panic, and the program handles it once, at the top. Use `Option` for an absence that needs no reason.

Before:

```rust
pub fn parse_port(text: &str) -> u16 {
    text.trim().parse().expect("bad port")
}
```

After:

```rust
pub fn parse_port(text: &str) -> Result<u16, PortError> {
    text.trim().parse().map_err(|_| PortError::NotANumber(text.to_owned()))
}
```

Do not turn every function into a `Result` chain. Inside the module, a function that cannot fail returns a plain value. Wlaschin names 3 exceptions where a panic or an exception is correct: the caller needs diagnostics, the program must fail fast, or the code serves a caller that is not functional.

## 3. 1 application context type

Label: testimony (FP Complete, the ReaderT pattern; History of Haskell).

Use 1 application context type for effects and failure. Use extra wrappers only in small regions, preferably pure ones. When 2 wrappers stack, collapse them into the 1 type, or move the region behind a plain-value function. Reason: a cross-cutting change is cheap only after each site already goes through 1 wrapper.

Before:

```rust
fn load_user(id: UserId) -> Result<Option<Result<User, ParseError>>, io::Error>
```

After:

```rust
fn load_user(id: UserId) -> Result<User, LoadError>

enum LoadError {
    Io(io::Error),
    Missing(UserId),
    Parse(ParseError),
}
```

## 4. 1 shared wrapper for a concern that crosses every call site

Label: testimony (Wadler 1992).

When the alternative is to edit every call site for 1 concern (logging, timing, error mapping, a transaction), put the concern in 1 shared wrapper: a middleware, a decorator function or a trait method. Do not use a wrapper for a concern that only 1 call site has.

Before:

```rust
fn create(req: Request) -> Response {
    match create_inner(req) {
        Ok(body) => Response::ok(body),
        Err(error) => Response::from_error(error),
    }
}
fn delete(req: Request) -> Response {
    match delete_inner(req) {
        Ok(body) => Response::ok(body),
        Err(error) => Response::from_error(error),
    }
}
```

After:

```rust
fn respond(result: Result<Body, AppError>) -> Response {
    result.map_or_else(Response::from_error, Response::ok)
}

fn create(req: Request) -> Response { respond(create_inner(req)) }
fn delete(req: Request) -> Response { respond(delete_inner(req)) }
```

## 5. Bind configuration once, not to make a call shorter

Label: inference.

Capture configuration and dependencies in a struct or a closure 1 time, where the program is put together. Do not make a closure or a curried function only to make a call site shorter.

Before:

```rust
let send = |body| post(&client, &config.url, config.timeout, body);
send(a)?;
```

After:

```rust
struct Sender { client: Client, url: Url, timeout: Duration }

impl Sender {
    fn send(&self, body: Body) -> Result<(), SendError> {
        post(&self.client, &self.url, self.timeout, body)
    }
}
```

## 6. Point-free style only for a linear pipeline of named stages

Label: testimony (the Haskell wiki, Gibbons).

An iterator chain of named functions is good. When a stage needs reordered arguments, a nested closure or a combinator, write the closure with named parameters, or use a `for` loop.

Before:

```rust
let total = orders.iter().map(Order::lines).flatten().filter_map(Line::price)
    .fold(Money::zero(), |acc, p| acc.add(p.scale(tax.rate().inverse().unwrap_or(ONE))));
```

After:

```rust
let tax_factor = tax.rate().inverse().unwrap_or(ONE);
let prices = orders.iter().flat_map(Order::lines).filter_map(Line::price);
let total = prices.fold(Money::zero(), |sum, price| sum.add(price.scale(tax_factor)));
```

## 7. No project operators

Label: testimony (Czaplicki, Elm) for user-defined operators; inference for the Rust form.

Rust has no user-defined symbolic operators. The Rust form of the rule: do not overload an operator trait (`Add`, `BitOr`, `Shr`) for a meaning that the operator does not have in arithmetic or in sets. Do not add a macro that acts as an operator. Use a method with a name.

Before:

```rust
let pipeline = parse >> validate >> store;
```

After:

```rust
let record = store(validate(parse(input)?)?)?;
```

## 8. Names and intermediate types stay on the page

Label: inference (shown for point-free style only).

A merge, a split or a pipeline must not hide what a value is. When a step makes a value that the reader needs, bind it to a name. Use the laws (associativity, identity, map fusion) to prove that a refactoring keeps behavior. Do not write the dense notation of the law in the code.

Before:

```rust
fn report(rows: &[Row]) -> String {
    render(&summarise(&rows.iter().filter(|r| r.active).cloned().collect::<Vec<_>>()))
}
```

After:

```rust
fn report(rows: &[Row]) -> String {
    let active: Vec<Row> = rows.iter().filter(|row| row.active).cloned().collect();
    let summary = summarise(&active);
    render(&summary)
}
```

## 9. Substitution rules for a `battery-duck` pair

Label: testimony (Liskov and Wing).

2 functions can share 1 trait or 1 extracted core only when each one can stand in for the other. Check the 4 rules of Liskov and Wing by reading:

- Signature: the arguments and the result fit the shared type. The exception rule is part of it: a copy must not fail in a way that the shared type does not declare. The Rust compiler checks the types. It does not check the error and panic cases.
- Methods: a copy must not ask more of its input, and must not promise less about its output.
- Invariants: a copy keeps each fact that the shared type keeps.
- History: a copy must not change state in a way that the shared type cannot.

An implementation can add methods. Each extra method must still keep the invariants and the history rule of the shared type.
