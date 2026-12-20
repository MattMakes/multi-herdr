# Seams and dependency breaking in Rust

Addition (not in the book). The book has no Rust. This file maps each technique family to Rust. Every example compiles with `rustc --edition 2021` as a library, and its tests pass with `rustc --edition 2021 --test`.

Rust has no inheritance, no null, no overloads and no default arguments. A struct method cannot be replaced. So every "subclass and override" technique becomes 1 of 4 Rust seams:

| Rust seam | Enabling point | Use when |
|---|---|---|
| Trait with a generic parameter (`S: Store`) | the type argument at the creation site | the default. Zero run-time cost. The compiler checks every use |
| Trait object (`Box<dyn Store>`, `&dyn Store`) | the value passed at the creation site | the type must not appear in signatures, or you need a list of different fakes |
| Function field (`fn(..)` or `Box<dyn Fn(..)>`) | the value set at the creation site | 1 call is the problem (Extract and Override Call) |
| `#[cfg(test)]` | the test build of the same crate | private code, tested only from a `mod tests` in the same crate |

## Map of the catalog

| Book technique | Rust form | Maps? |
|---|---|---|
| Extract Interface | a trait with the used methods, `impl Trait for Real` | yes |
| Extract Implementer | rename the struct to `RealX`, add `trait X`, change uses to `T: X` or `dyn X` | yes, with more edits |
| Parameterize Constructor | `with_x(x)` plus `new()` that passes the real one | yes |
| Parameterize Method | `run_with(x)` plus `run()` that passes the real one | yes, a new name is required |
| Subclass and Override Method | a trait with default methods. The test type overrides some | partly |
| Extract and Override Call | a function field, or a trait method | yes |
| Extract and Override Factory Method | no constructor dispatch. Use Parameterize Constructor | no |
| Extract and Override Getter | a factory closure plus `OnceCell` for a lazy field | partly |
| Supersede Instance Variable | a `#[cfg(test)]` setter on a field that is generic or `Box<dyn ..>` | yes |
| Replace Global Reference with Getter | hold the dependency in a field set from the global in `new()` | yes |
| Introduce Static Setter | a `thread_local!` override. A `OnceLock` cannot be reset | partly, see "Globals" |
| Encapsulate Global References | gather `static` items into a struct and pass `&Struct` or `&dyn Trait` | yes |
| Introduce Instance Delegator | a unit struct that implements a trait by a call of the free functions | yes |
| Expose Static Method | an associated function with no `self`, or a free function | yes |
| Break Out Method Object | a struct that borrows its inputs, with a `run` method | yes, borrows can block it |
| Pull Up Feature | move the cluster and its state into a new struct held as a field | yes, as composition |
| Push Down Dependency | move the environment calls into a trait. The struct is generic over it | yes, as a trait |
| Adapt Parameter | a local trait implemented directly for the foreign type | yes, often easier than in the book |
| Primitivize Parameter | a free function over slices or small structs | yes |
| Pass Null | a fake whose methods panic with "not expected" | yes, as a stand-in |
| Link Substitution | a `cfg` module swap, a Cargo feature, or a `[patch]` to a fake crate | partly |
| Template Redefinition | a generic struct plus a type alias with the old name | yes, a strong match |
| Definition Completion | none. A type's methods are defined once | no |
| Text Redefinition | none. Methods cannot change at run time | no |
| Replace Function with Function Pointer | a function field in a struct. A mutable `static` pointer needs `unsafe` | yes, as a field |

## Trait extraction, generic or `dyn`, and Parameterize Constructor

Extract a trait with only the methods the code calls. Make the struct generic, with the real type as the default. Put `new()` in an `impl` block for the real type only, so every existing `Checker::new(..)` call still compiles and infers the type.

```rust
pub trait Receive {
    fn next_message(&mut self) -> Option<String>;
}

pub struct MailReceiver {
    host: String,
}

impl MailReceiver {
    pub fn connect(host: &str) -> Self {
        MailReceiver { host: host.to_string() }
    }
}

impl Receive for MailReceiver {
    fn next_message(&mut self) -> Option<String> {
        let _ = &self.host;
        None
    }
}

pub struct Checker<R: Receive = MailReceiver> {
    receiver: R,
    period: u32,
}

impl Checker<MailReceiver> {
    pub fn new(period: u32) -> Self {
        Checker::with_receiver(MailReceiver::connect("mail.example"), period)
    }
}

impl<R: Receive> Checker<R> {
    pub fn with_receiver(receiver: R, period: u32) -> Self {
        Checker { receiver, period }
    }

    pub fn count(&mut self) -> u32 {
        let mut n = 0;
        while self.receiver.next_message().is_some() && n < self.period {
            n += 1;
        }
        n
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Canned(Vec<String>);

    impl Receive for Canned {
        fn next_message(&mut self) -> Option<String> {
            self.0.pop()
        }
    }

    #[test]
    fn counts_up_to_the_period() {
        let fake = Canned(vec!["a".into(), "b".into(), "c".into()]);
        let mut checker = Checker::with_receiver(fake, 2);
        assert_eq!(checker.count(), 2);
    }
}
```

Choose `Box<dyn Receive>` in place of the generic when the type parameter would spread into many signatures. A trait is object-safe only if no method is generic and none returns `Self`. An `async fn` in a trait is not object-safe. Use the generic form then.

## Function field: Extract and Override Call

When 1 call is the problem, store the function in a field that defaults to the real one. The test passes a closure that records its arguments.

```rust
pub fn post_error(code: i32, text: &str) {
    eprintln!("{code}: {text}");
}

pub struct Billing {
    post_error: Box<dyn Fn(i32, &str)>,
}

impl Billing {
    pub fn new() -> Self {
        Billing::with_post_error(Box::new(post_error))
    }

    pub fn with_post_error(post_error: Box<dyn Fn(i32, &str)>) -> Self {
        Billing { post_error }
    }

    pub fn charge(&self, cents: i64) -> bool {
        if cents < 0 {
            (self.post_error)(7, "negative charge");
            return false;
        }
        true
    }
}

impl Default for Billing {
    fn default() -> Self {
        Billing::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[test]
    fn a_negative_charge_posts_error_7() {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let log = Rc::clone(&seen);
        let billing = Billing::with_post_error(Box::new(move |code, text| {
            log.borrow_mut().push((code, text.to_string()));
        }));
        assert!(!billing.charge(-5));
        assert_eq!(*seen.borrow(), vec![(7, "negative charge".to_string())]);
    }
}
```

A plain `fn(i32, &str)` pointer is enough for separation. Sensing needs a closure that captures, so use `Box<dyn Fn>`. Use `Arc<Mutex<..>>` in place of `Rc<RefCell<..>>` if the code moves the value to another thread.

## Trait default methods: Subclass and Override Method

Put the production behavior in the default methods of a trait. The test type overrides only the method with the side effect. This is the nearest Rust form of a test subclass.

```rust
pub trait Notify {
    fn deliver(&self, to: &str, body: &str) -> bool {
        let _ = (to, body);
        true
    }

    fn notify(&self, to: &str, total: i64) -> bool {
        let body = format!("total {total}");
        self.deliver(to, &body)
    }
}

pub struct SmtpNotify;

impl Notify for SmtpNotify {}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[derive(Default)]
    struct Recording {
        sent: RefCell<Vec<(String, String)>>,
    }

    impl Notify for Recording {
        fn deliver(&self, to: &str, body: &str) -> bool {
            self.sent.borrow_mut().push((to.to_string(), body.to_string()));
            true
        }
    }

    #[test]
    fn notify_builds_the_body_from_the_total() {
        let r = Recording::default();
        assert!(r.notify("ana", 42));
        assert_eq!(*r.sent.borrow(), vec![("ana".to_string(), "total 42".to_string())]);
    }
}
```

The limit is the same as in the book: an override that removes the behavior under test proves nothing.

## Template Redefinition: generic struct plus alias

```rust
pub trait Socket {
    fn send(&mut self, bytes: &[u8]) -> usize;
}

pub struct TcpSocket;

impl Socket for TcpSocket {
    fn send(&mut self, bytes: &[u8]) -> usize {
        bytes.len()
    }
}

pub struct PortImpl<S: Socket> {
    socket: S,
}

pub type Port = PortImpl<TcpSocket>;

impl<S: Socket> PortImpl<S> {
    pub fn from_socket(socket: S) -> Self {
        PortImpl { socket }
    }

    pub fn ping(&mut self) -> bool {
        self.socket.send(b"PING") == 4
    }
}

impl Port {
    pub fn open() -> Self {
        PortImpl::from_socket(TcpSocket)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Short;

    impl Socket for Short {
        fn send(&mut self, _bytes: &[u8]) -> usize {
            2
        }
    }

    #[test]
    fn a_short_write_is_a_failed_ping() {
        assert!(!PortImpl::from_socket(Short).ping());
        assert!(Port::open().ping());
    }
}
```

Every existing use of the type `Port` keeps the same concrete type.

## `#[cfg(test)]`: module swap and test-only setters

```rust
#[cfg(not(test))]
mod real_clock {
    pub fn now_secs() -> u64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0)
    }
}

#[cfg(test)]
mod fake_clock {
    pub fn now_secs() -> u64 {
        1_000
    }
}

#[cfg(not(test))]
use real_clock as clock;
#[cfg(test)]
use fake_clock as clock;

pub fn is_expired(deadline_secs: u64) -> bool {
    clock::now_secs() > deadline_secs
}

pub struct Session {
    token: Box<dyn Fn() -> String>,
}

impl Session {
    pub fn new() -> Self {
        Session { token: Box::new(|| "real".to_string()) }
    }

    #[cfg(test)]
    pub(crate) fn supersede_token(&mut self, token: Box<dyn Fn() -> String>) {
        self.token = token;
    }

    pub fn header(&self) -> String {
        format!("Bearer {}", (self.token)())
    }
}

impl Default for Session {
    fn default() -> Self {
        Session::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_deadline_compares_with_the_fake_clock() {
        assert!(is_expired(999));
        assert!(!is_expired(1_000));
    }

    #[test]
    fn a_superseded_token_reaches_the_header() {
        let mut s = Session::new();
        s.supersede_token(Box::new(|| "t1".to_string()));
        assert_eq!(s.header(), "Bearer t1");
    }
}
```

Warnings:

- `cfg(test)` is set only when the crate compiles its own unit tests. Integration tests in `tests/` and other crates get the production code. For them, use a Cargo feature, or a trait parameter.
- The `real_clock` module is not compiled in the test build, and the fake is not compiled in production. A `#[cfg]` that is off hides code from the compiler. Build both configurations.
- A `#[cfg(test)]` setter cannot be called from production code. This is the Rust form of the book's "guard the test setter".
- Assigning a field drops the old value and runs its `Drop`. A drop that closes a connection is a side effect.

## Globals: `static`, `OnceLock`, thread-local

A `static` with `OnceLock` is set once and cannot be reset, so a test cannot replace it. To keep a global and still give tests a seam, add a thread-local override that the accessor reads first. Each test thread then has its own override.

```rust
use std::cell::RefCell;
use std::sync::OnceLock;

pub trait Rates {
    fn rate(&self, code: &str) -> f64;
}

struct LiveRates;

impl Rates for LiveRates {
    fn rate(&self, _code: &str) -> f64 {
        1.0
    }
}

static LIVE: OnceLock<LiveRates> = OnceLock::new();

thread_local! {
    static OVERRIDE: RefCell<Option<Box<dyn Rates>>> = const { RefCell::new(None) };
}

pub fn with_rates<T>(f: impl FnOnce(&dyn Rates) -> T) -> T {
    OVERRIDE.with(|o| match o.borrow().as_deref() {
        Some(r) => f(r),
        None => f(LIVE.get_or_init(|| LiveRates)),
    })
}

#[cfg(test)]
pub(crate) fn set_rates_for_this_thread(r: Option<Box<dyn Rates>>) {
    OVERRIDE.with(|o| *o.borrow_mut() = r);
}

pub fn convert(cents: i64, code: &str) -> i64 {
    with_rates(|r| (cents as f64 * r.rate(code)).round() as i64)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Double;

    impl Rates for Double {
        fn rate(&self, _code: &str) -> f64 {
            2.0
        }
    }

    #[test]
    fn convert_uses_the_override_of_this_thread() {
        set_rates_for_this_thread(Some(Box::new(Double)));
        assert_eq!(convert(150, "EUR"), 300);
        set_rates_for_this_thread(None);
        assert_eq!(convert(150, "EUR"), 150);
    }
}
```

The thread-local form is safe under parallel tests only when the code under test does not move work to another thread. Work on another thread, or in an async task on a thread pool, reads the global and not the override. Then pass the dependency in, or run those tests serially. Read [hidden-inputs.md](hidden-inputs.md).

## Pass Null in Rust

Rust has no null. Do not add an `Option` parameter for a test, because that changes the signature. Pass a fake whose methods panic. Any use fails at once, with a message that names the method.

```rust
pub trait Audit {
    fn record(&self, event: &str);
}

pub struct Unused;

impl Audit for Unused {
    fn record(&self, event: &str) {
        panic!("Audit::record not expected on this path: {event}");
    }
}

pub fn total(items: &[i64], _audit: &dyn Audit) -> i64 {
    items.iter().sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn total_does_not_touch_the_audit() {
        assert_eq!(total(&[2, 3], &Unused), 5);
    }
}
```

## Adapt Parameter: a local trait on a foreign type

The orphan rule allows your own trait on a foreign type. So you can often extract the interface directly, with no wrapper.

```rust
use std::collections::HashMap;

pub trait ParamSource {
    fn first(&self, name: &str) -> Option<String>;
}

impl ParamSource for HashMap<String, Vec<String>> {
    fn first(&self, name: &str) -> Option<String> {
        self.get(name).and_then(|v| v.first().cloned())
    }
}

pub fn greeting(params: &dyn ParamSource) -> String {
    match params.first("name") {
        Some(n) => format!("hello {n}"),
        None => "hello".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct One(&'static str);

    impl ParamSource for One {
        fn first(&self, _name: &str) -> Option<String> {
            Some(self.0.to_string())
        }
    }

    #[test]
    fn greeting_uses_the_first_value() {
        assert_eq!(greeting(&One("ana")), "hello ana");
        let mut real = HashMap::new();
        real.insert("name".to_string(), vec!["bo".to_string(), "cy".to_string()]);
        assert_eq!(greeting(&real), "hello bo");
        assert_eq!(greeting(&HashMap::new()), "hello");
    }
}
```

## Break Out Method Object and borrows

A method that takes `&mut self` cannot hand all of `self` to a helper struct while it also borrows other fields. Split the borrow: pass the individual fields the moved code uses.

```rust
pub struct Canvas {
    points: Vec<(i32, i32)>,
    scale: i32,
    log: Vec<String>,
}

pub struct Render<'a> {
    points: &'a [(i32, i32)],
    scale: i32,
    log: &'a mut Vec<String>,
}

impl<'a> Render<'a> {
    pub fn run(&mut self) -> i32 {
        let mut area = 0;
        for (x, y) in self.points {
            area += x * y * self.scale;
        }
        self.log.push(format!("area {area}"));
        area
    }
}

impl Canvas {
    pub fn new(points: Vec<(i32, i32)>, scale: i32) -> Self {
        Canvas { points, scale, log: Vec::new() }
    }

    pub fn render(&mut self) -> i32 {
        Render { points: &self.points, scale: self.scale, log: &mut self.log }.run()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn render_logs_the_area() {
        let mut log = Vec::new();
        let area = Render { points: &[(2, 3)], scale: 2, log: &mut log }.run();
        assert_eq!(area, 12);
        assert_eq!(log, vec!["area 12".to_string()]);
        assert_eq!(Canvas::new(vec![(1, 1)], 3).render(), 3);
    }
}
```

## Notes for each family

- **Expose Static Method:** remove `self` and make an associated function, or move the body to a free function. A child `mod tests` can call private items, so you often need no visibility change at all.
- **Preserve Signatures:** copy `&`, `&mut`, owned types and lifetimes exactly. `String` to `&str` is a signature change. `&mut self` becomes an explicit `&mut Type` parameter in a free function.
- **Lean on the Compiler:** strong in Rust, with 5 traps: a trait method with the same name can resolve when you remove an inherent method; a trait default runs when you remove an impl method; `Deref` can resolve a method on the target type; a `_` arm hides a new enum variant; code under an inactive `#[cfg]` is not checked. Read [safe-edit-disciplines.md](safe-edit-disciplines.md).
- **Mock crates:** a mock generator (for example `mockall`) creates fakes from a trait. It does not create the seam. You still need the trait.
- **Link Substitution:** for a whole crate, a `[patch]` or a path dependency in the manifest can point the test build at a fake crate. That changes the build for every test, so prefer a trait. For `extern "C"` symbols, a test build can link a different C object.
- **Macros and generated code:** a `macro_rules!` call that expands to a direct function call is not a seam. Its expansion is. Make the macro expand to a call through a trait or a function field, or put the `#[cfg]` swap on the function it calls. Code that a build script generates is a seam only through its inputs: a feature or an environment value the build script reads selects the generated code. Build both outputs.
- **Visibility:** widen to `pub(crate)`, not `pub`. `pub(crate)` keeps the debt inside the crate.
