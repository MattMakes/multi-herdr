# 08: Download the source PDFs of relational-evolution.md

<!-- horch-ticket: 1 -->
**Persona:** primary `sonnet`, fallback `opus` · **Parallel:** yes
**Kind:** report
**Review:** none
**Check:** none
**Own:** `docs/research/schema-design/pdfs/relational-evolution.md`
**Do not touch:** `docs/research/schema-design/relational-evolution.md`

## Goal

Download the PDF of each paper in the Bibliography of `docs/research/schema-design/relational-evolution.md`.
Write a manifest at `docs/research/schema-design/pdfs/relational-evolution.md`.

## Rules

- Save the PDFs to this absolute folder: `/Users/matthewscott/repo/multi-herdr/ai_docs/research/schema-design/pdfs/relational-evolution/`. Create it with `mkdir -p`.
- Do not save a PDF inside the git worktree. Do not commit a PDF. The repo is public, and most papers are copyrighted.
- Name each file `S<n>-<first-author-surname>-<year>.pdf`, for example `S2-chebotko-2015.pdf`.
- Download only from legal sources: arXiv, the publisher open-access page, the author's or university's page, DBLP links, Semantic Scholar, ACM or VLDB open-access copies. Do not use Sci-Hub, LibGen or other shadow libraries.
- Use `curl -L --fail -o <file> <url>`. Then run `file <file>`. The output must say "PDF document". If it does not, delete the file and try the next URL.
- Try tier 1, 2 and 3 sources first. Then try tier 4 and 5 sources only if their source is a PDF (for example, a whitepaper).
- Skip books, blog posts and web pages. Mark them `not a PDF`.
- If no legal free copy exists, mark the source `paywalled`.
- Spend at most 3 URLs on each source. Work fast.

## Steps

1. Read the Bibliography table of `docs/research/schema-design/relational-evolution.md`.
2. For each source, find a PDF URL and download it.
3. Write the manifest. It is 1 table with the columns: Id, Short citation, Status (`downloaded`, `paywalled`, `not a PDF`, `failed`), File name, Source URL.
4. Below the table, write the counts of each status.
5. Commit the manifest only.

## Done when

- Each Bibliography source of `relational-evolution.md` has 1 row in the manifest.
- Each `downloaded` row names a file in `/Users/matthewscott/repo/multi-herdr/ai_docs/research/schema-design/pdfs/relational-evolution/`, and `file` reports it as a PDF.
- No PDF is in the git worktree.
