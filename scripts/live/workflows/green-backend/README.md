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
