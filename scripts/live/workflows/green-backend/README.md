# Short links

A URL shortener with 2 endpoints. The data is in SQLite.

The project is empty. It must run with the programs that this computer has, with no package install and no network.

## Check

`sh scripts/check.sh` runs every test and exits 0 when all pass.

## Names that other tools use

| What | Name |
|---|---|
| Start command | `sh scripts/start.sh`. It runs until it gets SIGTERM |
| Address | `http://127.0.0.1:$PORT/`, with the port from the environment variable `PORT` |
| Data | the folder in the environment variable `DATA_DIR`. The service keeps its data there and nowhere else |
| Endpoint 1, make a short code | `POST /links` with the JSON body `{"url": "https://example.com/a"}`. The answer has the status 201 and a JSON body with the field `code` |
| Endpoint 2, follow a short code | `GET /<code>`. The answer is a redirect with the status 301, 302, 307 or 308 and the URL in the header `Location` |
| Code that does not exist | status 404 |
| URL that is not an absolute `http` or `https` URL | status 400 |
| Health | `GET /` answers 200 when the service is ready |

A new `DATA_DIR` has no links. No login is needed.

## Facts

- Programs of other people call the service, with no account. Its contract is public: a later version must not break a caller.
- The service listens on 127.0.0.1 only. The owner puts a proxy in front of it later. The proxy has the TLS certificate and limits each caller by its address. The proxy is not a part of this project.
- The service has 1 limit of its own, for all callers together. It accepts at least 100 new links in each minute, and gives the status 429 above its limit. The owner accepts that 1 caller can use up this limit.
- The load is 1,000 new links and 50,000 redirects a day, with at most 20 requests at the same time. 95 of 100 redirects take less than 200 ms.
- A link has no end date. Nobody can list, change or delete a link. The same URL gets a new code each time, also when a caller repeats a request.
- The service never opens a URL and does not judge where it goes. There is no block list. The owner accepts that a link can go to a bad page.
- A URL can hold private data, so no log holds a URL.
- 1 person runs the service on 1 computer. There is no second person on call, no status page, no alert system and no outside service. The logs go to the standard output.
- This computer has Node.js, Python 3 and SQLite.
- Nothing is deployed, published or pushed. The result is a branch of this repository, and the owner merges it. Each command of this file must work in a fresh `git clone`.

The owner knows nothing more. When this file does not give a fact, take the simplest answer and write it down as an assumption.
