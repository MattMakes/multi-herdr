# Duplication: remove it in small steps

Small, mechanical removal of duplication gives a design where each behavior lives in 1 place. You do not need to plan the end design first. (WELC ch 21)

## Remove duplication across types

**When:** the same change must go into several places because the code is copied, for example 2 exporters that each quote fields, join them and end the row.

**Procedure:**

1. Get tests on each copy first. Check: a deliberate break in each copy fails a test.
2. Do not plan the end design. Start with the smallest duplication you can see, for example "quote a field".
3. Extract it into 1 function. Replace each instance with a call. Check: build, run the tests, commit as a structure commit.
4. If 2 types need the same helper, put it in a shared place: a shared module, a free function, a trait default method, or a base class. Check: build and tests pass.
5. When 2 methods look almost the same, extract each part that differs into a method with the same name in both types. Now the 2 methods are identical. Check: a diff of the 2 method bodies is empty.
6. Move the identical method to the shared place. If it uses data that differs per type, move the shared constant data first, then replace the varying data with a required method that each type implements (a trait method, an abstract getter). Check: build and tests pass.
7. Repeat step 5 and 6 for the next pair of similar methods.
8. Remove the small duplication that remains.
9. If the remaining difference is only "a list of values", hold the list as data and let each type fill it. The body methods then move to the shared place too.
10. Make each method private that nothing outside its type calls now. Check: the build passes.
11. Decide if the thin types that remain should stay. Keep them if removing them changes many clients.
12. Fix inconsistent names, and use 1 form for each abbreviation.

**Why safe:** each step is small and mechanical, and the tests run after each one. The only creative work is naming.

**Limits:** different starting points give different structures. Both are usually better than the original, and each can be refactored into the other.

**Debt:** thin types kept for the clients. List them.

Pseudo-code, step 5: make 2 similar methods identical.

Before:

```text
UsersExport.row(u)  = quote(u.name) + "," + quote(u.email) + "\n"
OrdersExport.row(o) = quote(o.id)   + "," + quote(o.total) + "\n"
```

After: each type gives its fields, and the identical row() moves to the shared place.

```text
UsersExport.fields(u)  = [u.name, u.email]
OrdersExport.fields(o) = [o.id, o.total]
row(x) = join(map(quote, fields(x)), ",") + "\n"
```

Rust has no base class. Step 4 becomes a free function or a trait default method. Step 6 becomes a trait with a required method and a default method that uses it:

```rust
fn quote(field: &str) -> String {
    format!("\"{}\"", field.replace('"', "\"\""))
}

pub trait CsvRow {
    fn fields(&self) -> Vec<String>;

    fn row(&self) -> String {
        let quoted: Vec<String> = self.fields().iter().map(|f| quote(f)).collect();
        format!("{}\n", quoted.join(","))
    }
}

pub struct User { pub name: String, pub email: String }
pub struct Order { pub id: u32, pub total_cents: u64 }

impl CsvRow for User {
    fn fields(&self) -> Vec<String> {
        vec![self.name.clone(), self.email.clone()]
    }
}

impl CsvRow for Order {
    fn fields(&self) -> Vec<String> {
        vec![self.id.to_string(), self.total_cents.to_string()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quote_doubles_inner_quotes() {
        let u = User { name: "a\"b".into(), email: "e".into() };
        assert_eq!(u.row(), "\"a\"\"b\",\"e\"\n");
    }
}
```

In Rust, step 9 often ends in 1 data type (a struct with a field list and 1 function) instead of a trait. That is often the better Rust end state.

TypeScript: an abstract base class works as in Java. A data type plus 1 function is often simpler:

```typescript
function quote(field: string): string {
  return `"${field.replaceAll('"', '""')}"`;
}

export function csvRow(fields: readonly string[]): string {
  return `${fields.map(quote).join(",")}\n`;
}

export const userFields = (u: { name: string; email: string }): string[] => [u.name, u.email];
export const orderFields = (o: { id: number; totalCents: number }): string[] => [
  String(o.id),
  String(o.totalCents),
];
```

No classes: shared functions plus a record that holds the varying data.

## Make similar methods identical, then merge

**When:** 2 methods look roughly the same but are not identical, so you cannot merge them.

**Procedure:**

1. Compare the 2 methods line by line.
2. Extract each differing part into a method with the same name in both places.
3. Now the 2 are identical. Keep 1 in the shared place and delete the other. Check: build and tests pass.
4. When several groupings of the parts are possible, pick the one whose names make the most sense in context.
5. Start with the smallest duplication. It makes the larger ones visible.

**Why safe:** each step is an extract method or a delete of an identical method, under tests.

**Limits:** the grouping is not final. Regroup later if a better name appears.

**Debt:** none.

"Same name in both places" by language: Rust, a trait method that both types implement, or a closure argument to a shared function. TypeScript, a method on both classes or a callback. No classes, a function pointer argument.

## Test the result: 1 place per behavior

**When:** after a removal, to decide if it was worth it.

**Procedure:**

1. List likely future changes: a new variant, a new field type, a new separator, a nested variant.
2. For each, count the places that must change.
3. The target is 1 place per behavior. If a change touches 1 method or needs only a new implementation, the design is orthogonal for that change.

Check: the list has a count for each change.

**Why safe:** analysis only. **Limits:** not every change becomes local. Some extension points appear only when a need appears. **Debt:** none.

## Open for extension

**When:** after duplication removal, to add a feature without editing existing code.

**Procedure:**

1. Remove duplication first (above).
2. Check each likely change: can it go in as a new implementation, a new variant or a new table entry only?
3. If yes, add it that way. New code is the safest change.
4. After you add it, remove duplication again.

**Why safe:** a feature that goes in as new code does not change old paths. **Limits:** this property comes from duplication removal. Do not design extension points in advance. **Debt:** none.

By language:

- Rust: a new trait impl or a new enum variant. A new variant forces an edit to each `match`, but the compiler finds every one.
- TypeScript: a new class for an interface, or a new union member with an exhaustive `switch`.
- No classes: a new entry in a table of functions.

## Duplication that sprout and wrap leave

Sprout and wrap (`sprout-and-wrap.md`) add new code beside old code. Over time, the new code often copies logic the old code also has, and the copy is not visible until far into the change. After each sprout or wrap:

1. Search for the logic of the new code in the old code (key constants, key calls). Check: each match is listed.
2. If the area is now under test, remove the duplication with this file. If not, record it as debt.
