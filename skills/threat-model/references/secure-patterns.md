# Secure patterns

The examples are Python. Port them to the requester's stack before you give
them. Each section shows the vulnerable form first, then the
fixed form.

## Secrets (applies to every example)

- Never put a secret in source, committed config, logs or code that runs in
  the browser or on a device.
- Fetch secrets from a secrets manager. When the platform reads the secret
  from a secrets manager and places it in the process environment at
  runtime, reading the environment is fine. Say so in the answer.
- Do not log a token, key or password, also not in an error message.

## Access control on an object endpoint

Vulnerable: any signed-in user reads any record by id.

```python
@app.get("/rentals/<int:rental_id>")
def get_rental(rental_id):
    require_login()
    return db.fetch_rental(rental_id)
```

Fixed: authenticate, then look up, then check ownership or role before
any part of the record is returned.

```python
SIGNING_KEY = secrets_client.get("rentals-token-key")

@app.get("/rentals/<int:rental_id>")
def get_rental(rental_id):
    try:
        claims = jwt.decode(
            bearer_token(request),
            SIGNING_KEY,
            algorithms=["RS256"],
            audience="rentals-api",
            issuer="https://auth.example.com",
            options={"require": ["exp", "iss", "aud", "sub"]},
        )
    except (MissingToken, jwt.InvalidTokenError):
        return error(401)
    rental = db.fetch_rental(rental_id)
    if rental is not None and rental.owner_id != claims["sub"] and "admin" not in claims.get("roles", []):
        return error(403)
    if rental is None:
        return error(404)
    return rental
```

Order of answers: 401 for a missing or bad token, 403 when the caller is not
the owner and not an admin, 404 when the object does not exist. Token checks
pin the allowed algorithms and verify expiry, issuer and audience. If
revealing that an id exists is itself a leak, answer 404 for both the 403 and
404 cases and say why.

## Injection

Vulnerable: input becomes part of the query text.

```python
rows = db.execute("SELECT * FROM rentals WHERE city = '" + city + "'")
```

Fixed: bound parameters, input limits and a row cap.

```python
MAX_ROWS = 100

def search_rentals(city):
    if not city or len(city) > 80:
        return error(400)
    return db.execute(
        "SELECT id, city, price FROM rentals WHERE city = ? LIMIT ?",
        (city, MAX_ROWS),
    )
```

The same rule holds for shell calls: pass an argument list, never a string
built from input.

## Password storage

Vulnerable: fast hash, no salt, plain comparison.

```python
stored = hashlib.sha256(password.encode()).hexdigest()
ok = stored == hashlib.sha256(attempt.encode()).hexdigest()
```

Fixed: slow salted hash from a proven library, a fresh salt per password,
the cost parameters stored with the hash, shape check and constant-time
comparison. The cost below (N = 2^17, r = 8, p = 1) follows the OWASP
Password Storage Cheat Sheet profile for scrypt. Benchmark it on the
production hosts before use.

```python
import base64, hashlib, hmac, os

N, R, P, SALT_BYTES, KEY_BYTES, MAXMEM = 2**17, 8, 1, 16, 32, 2**28

def derive(password, salt, n, r, p):
    return hashlib.scrypt(password.encode(), salt=salt, n=n, r=r, p=p, maxmem=MAXMEM, dklen=KEY_BYTES)

def encode(raw):
    return base64.b64encode(raw).decode()

def hash_password(password):
    salt = os.urandom(SALT_BYTES)
    return f"scrypt${N}${R}${P}${encode(salt)}${encode(derive(password, salt, N, R, P))}"

def check_password(password, stored):
    parts = stored.split("$")
    if len(parts) != 6 or parts[0] != "scrypt":
        return False
    try:
        n, r, p = (int(value) for value in parts[1:4])
        salt, key = base64.b64decode(parts[4], validate=True), base64.b64decode(parts[5], validate=True)
        if len(salt) != SALT_BYTES or len(key) != KEY_BYTES:
            return False
        return hmac.compare_digest(derive(password, salt, n, r, p), key)
    except ValueError:
        return False
```

Each stored hash names its own cost. After a successful check of a hash
whose cost is below the current `N`, `R`, `P`, hash the password again and
store the new value. Argon2id from a maintained library, with settings from
the same cheat sheet, is an equally good choice.

## Untrusted structured input

- Never run input as code (no dynamic evaluation of strings, no template compilation of user
  text).
- Do not feed untrusted data to a language's own serialization format when
  it can construct any class (for example Python `pickle`, Java native
  serialization, .NET `BinaryFormatter`).
- A normal JSON parser executes nothing. The danger after parsing is data
  that was never validated. Check every value against a strict schema: types,
  lengths, ranges, allowed values, and reject unknown fields.
- YAML: use the loader mode of the library that builds only plain data
  (maps, lists, strings, numbers, booleans). The name and the default of that
  mode differ between libraries and versions, so tell the user to confirm it
  in the docs of the version they use. Do not name a function you cannot be
  sure exists in their version.
- Uploaded files: limit the size, check the type from content, store outside
  the web root under a generated name.
