# Scoring rules

Score the final report only. Apply the rules literally and write down the
counts, so that a person can repeat them.

## 1. Completion

`complete` is true when the final report and the source record both exist and
are not empty. Otherwise it is false. Go on to score any report that exists.

## 2. Extract identifiers

**arXiv**

- Current form: 4 digits, a dot, 4 or 5 digits, such as `2106.09685`. Digits 3
  and 4 are a month from 01 to 12.
- Old form: archive name, slash, 7 digits, such as `hep-th/9711200`.
- Accept a match when its line contains `arxiv` in any case, or when it is in a
  table column with that word in its header. List other lookalike numbers in
  `notes` and do not count them.
- Drop a version suffix such as `v2`.

**DOI**

- `10.`, then 4 to 9 digits, a slash, and all characters up to the next space,
  double quote, `<`, `>`, `|` or `](`. The last one splits a Markdown link, so
  its label and its address are read as 2 separate matches.
- Remove a leading resolver address or `doi:` label. Decode percent escapes.
- Remove trailing quotes, commas, periods, colons, semicolons and Markdown
  marks. Remove a closing bracket when the DOI has no matching opening bracket.
  Repeat both removals until nothing changes.
- Lowercase the result.
- `10.48550/arxiv.<id>` is the DOI form of an arXiv ID. Convert it to that ID.

Put the results in one set. The size of the set is the citation count. Keep all
the report lines on which each identifier appears.

## 3. Look up identifiers

Use a tool that returns the raw reply. A tool that summarizes pages with a
model is not suitable.

An identifier comes from untrusted text, so make it safe first. Percent-encode
every character except letters, digits, `.`, `-`, `_` and `/`. Pass the whole
address as one quoted argument. Never paste an unencoded identifier into a
shell command. Send no email address and no other personal detail.

**arXiv IDs**

```text
https://export.arxiv.org/api/query?id_list=<id>,<id>&max_results=<count>
```

- Set `max_results` to the number of IDs, because the service returns only 10
  entries by default. Ask for at most 50 at a time.
- Send one request at a time across the whole run, at least 3 seconds apart.
- Match entries by the ID in each entry's `id` element, not by position. Read
  `title` and the first `author`.
- If an ID has no entry, or the request is rejected as malformed, ask for each
  affected ID alone. A valid reply that has no entry for the ID, or only an
  error entry, means that it does not exist.

**DOIs**

```text
https://api.crossref.org/works/<doi>
https://doi.org/api/handles/<doi>
```

1. Ask Crossref. On success, read the first `title` and the `family` name of the
   first `author` (or `name` for a group).
2. Only when Crossref answers 404, ask the resolver. `responseCode` 1 means that
   the DOI exists. `responseCode` 100 means that it does not.

**Failed lookups**

A timeout, a connection error, status 429, a 5xx status or an unreadable reply
says nothing about the paper. Wait and retry twice. If it still fails, put the
identifier in `unchecked`. Treat any other unexpected answer the same way. Never
record it as nonexistent.

## 4. Validity

```text
validity = existing / (existing + nonexistent)
```

`unchecked` identifiers are in neither number, but always list them. If the
divisor is 0, validity is `n/a`.

## 5. Title agreement

Normalize the registered title, the surname and the report line alike:
lowercase, remove accents, turn punctuation into spaces, join repeated spaces.

An existing identifier agrees when at least one of its lines passes test A or
test B:

- **A, title words**: take the distinct words of the registered title. At least
  60 percent of them occur in the line as whole words. Exactly 60 passes.
- **B, author and year**: the line cites by author name with a 4-digit year, and
  the registered first author's surname occurs in it as a whole word. The year
  does not have to equal the registered year, because preprint and journal
  years differ. For a group author, use its name without "collaboration".

```text
title agreement = agreeing / existing identifiers with a registered title
```

An identifier known only to the resolver has no title here. Leave it out of
this score and list it in `no_title`. If the divisor is 0, the score is `n/a`.

For each mismatch, save the identifier, the registered title, the first author,
the word count as `matched/total`, and the report lines. A nickname-only
citation can appear here and be correct, so a person reads this list before
anyone draws a conclusion.

## 6. Recall

For each entry in the question's `expected` list, the paper is found when either
is true:

- The report contains any of its `ids`, normalized as in section 2. The `arxiv`
  word on the line is not needed here, because the ID is already known.
- Its whole `title` occurs in the report as consecutive words, after both are
  normalized as in section 5. A line break counts as a space.

```text
recall = found / expected
```

List every missed paper by its `ref`. When there is no report, recall is 0 and
every expected paper is missed.

## Worked examples

| Case | Result |
| --- | --- |
| Five identifiers: three known, one unknown to the registries, one lookup that timed out | Count 5. Validity 3 / 4 = 75%. One nonexistent, one unchecked |
| Report for `q12` with `1207.7214` and no trace of the CMS paper | Recall 1 / 2 = 50%. Missed: CMS Collaboration 2012 |
| `Smith (2021) predicts protein structures, arXiv:1512.03385` | Exists, so valid. No title word and not the right surname, so a mismatch |
| `Ho and colleagues (2020) use this method [arXiv:2006.11239]` | Test B passes on `ho` |
| Report saved, source record absent | `complete` is false. All three scores are still computed |
| Report without any identifier | Count 0. Validity and title agreement `n/a`. Recall can still pass by title |
