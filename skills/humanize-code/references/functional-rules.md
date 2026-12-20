# Functional rules for Rust

Keep the laws and the visible effects. Drop the notation. A functional construct helps when it removes plumbing that the reader must trace. It hurts when it removes names and intermediate types from the page. Apply these rules to the code that you edit in step 5. `code-standard` wins when it says something else.

## 1. A pure core and an effectful edge

Put each decision in a function that takes plain values and returns plain values. Keep the file system, the network, the clock, the process and the output in a thin outer function that calls the core.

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

Do not turn every function into a `Result` chain. Inside the module, a function that cannot fail returns a plain value.

## 3. 1 effect wrapper in each signature

A signature has at most 1 wrapper of effect or failure. When 2 stack, collapse them into 1 type of the application, or move the region behind a plain-value function.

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

## 4. `async` stays at the edge

`async` is 1 effect. Keep it in the outer function. Keep the decisions in synchronous functions over plain values.

Before:

```rust
async fn next_retry(client: &Client, job: &Job) -> Option<Duration> {
    let status = client.status(job.id).await.ok()?;
    if status.failures >= 5 { return None; }
    Some(Duration::from_secs(2u64.pow(status.failures)))
}
```

After:

```rust
async fn next_retry(client: &Client, job: &Job) -> Option<Duration> {
    let status = client.status(job.id).await.ok()?;
    retry_delay(status.failures)
}

fn retry_delay(failures: u32) -> Option<Duration> {
    (failures < 5).then(|| Duration::from_secs(2u64.pow(failures)))
}
```

## 5. 1 wrapper for a concern that crosses every call site

When the alternative is to edit every call site for 1 concern (logging, timing, error mapping, a transaction), put the concern in 1 wrapper function or type. Do not use a wrapper for a concern that only 1 call site has.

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

## 6. Bind configuration once, not to make a call shorter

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

## 7. Point-free style only for a linear pipeline of named stages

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

## 8. No project operators

Do not implement an operator trait (`Add`, `BitOr`, `Shr`) for a meaning that the operator does not have in arithmetic or in sets. Do not add a macro that acts as an operator. Use a method with a name.

Before:

```rust
let pipeline = parse >> validate >> store;
```

After:

```rust
let record = store(validate(parse(input)?)?)?;
```

## 9. Names and intermediate types stay on the page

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
