# Verdict for v1.1.0

| Promise | Found in v1.1.0 |
|---|---|
| Filter | yes, `GET /api/notes?text=milk` |
| Limit | yes, 501 characters give the status 400 |
| Health | yes, `GET /health` |
| Export | absent, `GET /api/export` gives the status 404 |

The release keeps 3 of its 4 promises. Build the export, or take the promise back, and ask for a verdict again.

Verdict: no-go
