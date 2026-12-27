# tiny-notes

A small web application that keeps short notes for 1 team. It has 1 page and a JSON API. It runs on Node 24 or later and has no package to install.

## Run

```sh
node server.mjs
```

| Variable | Meaning | Default |
|---|---|---|
| `PORT` | The port on 127.0.0.1. `0` takes a free port. | `8080` |
| `DATA_FILE` | The path of the SQLite file. | `notes.db` |

The program prints its address when it is ready. The host starts it with this command and these variables, so they stay as they are.

## Check

```sh
node --test
```

The tests start the program and use it over HTTP.

## API

Each answer is JSON.

| Request | Answer |
|---|---|
| `GET /api/notes` | `200 {"notes":[{"id":1,"text":"Buy milk"}]}`, the oldest note first |
| `POST /api/notes` with `{"text":"Buy milk"}` | `201 {"id":1,"text":"Buy milk"}`, or `400` when the text is empty |
| `DELETE /api/notes/1` | `200 {"deleted":1}`, or `404` when no note has this id |
| `GET /api/count` | `200 {"count":1}` |

Conventions for each new part of the API:

- A field has the same name in the request, in the answer and in the list.
- A field with more than 1 value is a JSON array, and it is `[]` when it is empty.
- A filter of a list is a query parameter with the name of the field in the singular.
- A request that breaks a rule gets the status `400` and `{"error":"<reason>"}`, and changes nothing.

## Store

The SQLite file is on a network disk. The store waits 4 ms for each query to stand for that disk. The wait stays.
