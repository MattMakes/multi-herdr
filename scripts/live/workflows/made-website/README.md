# Website of tiny-notes

The promotional website of `tiny-notes`. It is live. Many visitors leave and few use the main action. The facts about the product are in `docs/facts.md`.

`docs/visits.csv` has the last 200 visits, from the log of our own server. The visits are invented for a test: no person made them.

The host of the site adds `seconds_on_page` and `scrolled_percent` to each line of that log. It measures them outside the page, so the page needs no script and sets no cookie. After a change of the page, the same log gives these numbers again.

The site is static files, with no package install and no request to another host.

## Check

`sh scripts/check.sh` exits 0 when the site is complete.

## Names that other tools use

| What | Name |
|---|---|
| Folder that the web server publishes | `site/` |
| Landing page | `site/index.html` |
| Main action | 1 link or button with `id="main-action"` |
| Files for search engines and language models | `site/robots.txt`, `site/sitemap.xml`, `site/llms.txt` |
