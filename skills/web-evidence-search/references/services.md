# Search services and the settings file

## Services

| Name | Needs | Limits the service applies itself |
|---|---|---|
| `exa` | Nothing, or a key | With a key: count, age, domains. Hosted endpoint: count |
| `brave` | Key | Count, age |
| `tavily` | Key | Count, age, domains |
| `perplexity` | Key | Count, age, domains |
| `openai` | Key | Domains to keep |
| `gemini` | Key | None |
| `searxng` | Base address | Age, as day, month or year |
| `duckduckgo` | Nothing | Age, as day, week, month or year |
| Custom | Description in the settings | None |

The helper applies each other limit to the reply, and prints a `Note:` line.
A filtered reply can hold fewer hits than you asked for. `exa` and `perplexity`
take domains to keep or domains to leave out in 1 request, not both. The helper
filters the rest.

Points to know:

- `openai` and `gemini` answer through a model, so their extracts are the words
  of that model. Read the page before you quote it.
- `gemini` gives redirect addresses at a Google host. `read` shows the address
  where the page really is.
- `searxng` must have the JSON format switched on in its own configuration.
  Without it, the instance answers HTTP 403.
- `duckduckgo` has no official interface for this use. The helper reads its
  plain HTML result page, and the service can block it.
- The request formats were written from general knowledge, with no check against
  live services. If a service answers HTTP 400, 404 or 422, or the reply has an
  unexpected form, report it. Do not guess at a new format.

## Settings file

`status` prints the location. The file is a JSON object. The helper keeps
entries that it does not know, and it refuses to save over a file that it
cannot parse.

```json
{
  "service": "auto",
  "review": false,
  "searxng_url": "https://searx.example.org",
  "keys": {},
  "models": {"openai": "gpt-5-mini", "gemini": "gemini-flash-latest"},
  "custom": {
    "team-index": {
      "url": "https://search.example.net/api",
      "method": "GET",
      "query_field": "q",
      "hits": "data.items",
      "title": "name",
      "address": "link",
      "extract": "summary"
    }
  }
}
```

- `models` is optional. Set it only when a service has retired the default
  model.
- `keys` is filled by the `key` command. If `status` lists a stored key, do not
  open this file yourself. Ask the orchestrator to have the operator edit it.

## Custom services

Every field above is needed, except `query_field` (default `q`) and `extract`.

- `GET` puts the query in the address. `POST` sends a JSON object with 1 field.
- `hits`, `title`, `address` and `extract` are paths. A dot goes 1 level
  deeper, and a number selects a list entry.
- A name has only `a-z`, `0-9` and `-`, does not begin with `-`, and differs
  from `auto`, `all` and each service in the table.
- A custom service takes no key. Do not put a secret in its address.
- `searxng` and custom addresses may be inside a private network, because the
  operator put them there. Pages from their hits may not.

After the edit, run `use team-index`. It prints what is missing from the
description. A search with an incomplete service sends no query.
