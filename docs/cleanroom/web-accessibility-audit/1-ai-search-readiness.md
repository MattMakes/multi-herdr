# Website readiness review for AI crawlers, answer engines and browsing agents

Spec `spec-ai-search-readiness` for the skill `marketing-aeo-foundations`.

A guidance skill that helps a person check and improve how well a website can be found, read and used by automated AI clients. It covers crawler access rules, a site summary file for language models, page size measured in tokens, content that renders without scripts, structured data, classic search hygiene, and declared page actions for in-browser agents. It produces scored checklists and a phased fix plan. It never makes a licensing or security decision for the site owner, and it never acts on a live site without consent.

## Purpose

Guide an agent through an audit and fix plan that makes a website discoverable, parseable and usable by AI crawlers, citation engines and browser agents, with optional classic search and agent-action reference guidance.

## Triggers

- The user asks whether AI crawlers or answer engines can reach and read their website.
- The user wants to write or review a site summary file for language models.
- The user asks to review crawler access rules with respect to AI user agents.
- The user wants to know if pages are too long for an AI model context window.
- The user asks how an in-browser AI agent can complete a form or task on their site.
- The user asks for a technical search audit, keyword overlap check or language tag review.

## Outputs

- A readiness scorecard in Markdown with three sections: discovery, parsability and declared capability. Each row has a check, a pass or fail or partial status, and a short detail.
- An overall score as points earned over points possible, plus a percentage and a 30-day target.
- A token budget table: content type, target ceiling, measured average, status, and a proposed action.
- A crawler access options table that lists each known AI user agent, its operator, its purpose and the consequence of allow versus block, with the decision left to the owner.
- A draft site summary file for language models, in the community Markdown layout, filled from pages the user names.
- A phased fix plan ordered so that access and discovery come first, then file publication, then length fixes, then structured data, then action declarations.
- For browser agent work: a table of task flows with columns for found, started, finished and the step where the agent stopped, and a per-step friction map.
- For classic search work: an audit outline, a keyword cluster plan, a page overlap report and an on-page checklist.

## Capabilities

- network: The target website named by the user, for read-only fetches of the crawler rules file, the summary files, the sitemap and key pages.
- reads: Server request logs only when the user supplies them., Search analytics exports only when the user grants or supplies them.
- writes: Draft files in the user's working folder: the scorecard, the rules draft, the summary file draft and the fix plan, only when the user asks for files.

## Public contract

- file-format `robots.txt`: Crawler access rules file at the site root, with user agent groups and allow or disallow lines.
- file-format `llms.txt`: Community Markdown convention at the site root that summarizes a site and links its key pages for language models.
- file-format `llms-full.txt`: Companion file to the summary file that holds fuller page content in one document.
- file-format `sitemap.xml`: XML list of site URLs used for crawl and page inventory.
- constant `GPTBot`: Crawler token of a large chat assistant vendor, used for training and browsing.
- constant `ClaudeBot`: Crawler token of a second chat assistant vendor.
- constant `PerplexityBot`: Crawler token of an answer engine that does live retrieval with citations.
- constant `Google-Extended`: Robots token that controls model training use by a search company, apart from its normal search indexing.
- constant `Applebot-Extended`: Robots token that controls model training use by a device maker.
- constant `CCBot`: Crawler token of an open web dataset project with many downstream users.
- constant `Bytespider`: Crawler token of a training data collector that many sites choose to block.
- type `FAQPage`: Structured data type forquestion and answer pages.
- type `HowTo`: Structured data type forstep guides.
- type `Article`: Structured data type forarticles.
- type `Product`: Structured data type forproducts.
- config-key `hreflang`: HTML link attribute that declares alternate language versions of a page.
- config-key `toolname`: Form attribute in the browser agent-action draft that gives the action a short name.
- config-key `tooldescription`: Form attribute in the same draft that tells an agent what the action does.
- config-key `toolparamdescription`: Field attribute in the same draft that explains one input to an agent.
- constant `consequentialHint`: Annotation in the browser agent-action draft that marks an action as having real side effects.

## Behaviors

- b1. Given The skill is active and the user names a site., when The agent begins the review., then The agent checks the access and readability layer first and holds back citation, content or action advice until that layer has a recorded result.
- b2. Given The site has a crawler rules file at its root., when The agent reads that file., then The agent reports, for each well-known AI user agent, whether it is allowed, blocked by an explicit rule, blocked only by a wildcard rule, or not mentioned. It marks a block that no comment or owner note explains as possibly accidental.
- b3. Given The owner has not yet stated a policy for AI training crawlers., when The agent proposes crawler rules., then The agent presents allow and block as equal options, explains what each costs and gains (citations and referral traffic versus use of content to train models), and asks the owner to choose. It writes no rule set until the owner chooses.
- b4. Given The owner has chosen a policy for each crawler group., when The agent drafts the rules file., then The draft groups agents by purpose (live search retrieval, model training, bulk dataset collection), carries a dated header comment, and applies exactly the chosen policy to each group.
- b5. Given The agent checks the site root., when It looks for the language model summary file and its long companion file., then It records each as present, missing, or present but stale (it points to pages that are gone or were changed long after the file).
- b6. Given The summary file is missing and the user lists important pages., when The agent drafts one., then The draft has a top heading with the site name, a one-line quoted blurb, a section of main links with one-line notes, and topic sections where each link also carries a rough token count.
- b7. Given A set of 10 to 20 key pages., when The agent estimates their size., then It counts tokens of visible text, image alternative text, structured data and navigation, and leaves out style sheets, scripts, tracking code and markup boilerplate. It compares each page against the ceiling for its content type and suggests a split, a short summary block at the top, or trimming for pages over the ceiling.
- b8. Given A key page., when The agent checks how readable it is to a crawler., then It checks whether the core content is visible with scripts turned off, whether headings form a real outline from level 1 down, and whether a Markdown or plain semantic HTML version exists. It places the page in one of five availability tiers from direct Markdown down to image or document-only content.
- b9. Given Pages that hold questions and answers, step guides, articles or products., when The agent reviews structured data., then It lists which matching structured data types are present, missing or invalid, and how many eligible pages have them.
- b10. Given The audit is complete., when The agent writes the fix plan., then Each finding names the exact file, rule or markup to change. Items are grouped into ordered phases over roughly 30 days, with the scorecard rerun at the end against a target near three quarters of the points.
- b11. Given The user wants proof that AI systems picked up the changes., when The agent proposes verification., then The agent offers options and asks before each one. It may fetch the public files itself. It sends site content or queries to an outside AI service only when the user asks for that. It reads server request logs only when the user supplies them.
- b12. Given The user wants in-browser AI agents to finish tasks on the site., when The agent audits task flows., then It picks 3 to 5 high-value flows, maps each from entry page through steps to a success state, notes if forms are native or script-built, and records the browser build and feature flags used for any agent test.
- b13. Given A flow has a real side effect such as a booking, a purchase, a sign-up or a message., when The agent plans an agent test of that flow., then The agent proposes a staging copy, a test account, or a run that stops before final submit. It asks for explicit user consent before any run that would complete the action on the live site or send personal data.
- b14. Given A native HTML form suits an agent action., when The agent recommends how to expose it., then It recommends the declarative attribute approach first, with labelled named fields and native validation. It recommends the script registration approach only for flows that depend on login state, live data or client-side routing.
- b15. Given A recommended agent action changes data., when The agent describes the implementation., then It states that the server still validates input, checks authorization, blocks duplicate submits and asks the human to confirm. It states that the API being present does not prove an agent can complete the flow, and that the spec is a draft whose browser support varies.
- b16. Given A flow uses a challenge test against bots or requires an account before the first step., when The agent reports friction., then It notes the friction for agents but keeps the control. It suggests options that keep abuse and auth protection in place, such as a guest path with rate limits, a challenge only on suspicious traffic, or a delegated sign-in, and leaves the choice to the owner.
- b17. Given The user plans to change page titles, top headings or descriptions for search., when The agent prepares the change., then It first recommends a check for two or more pages competing for one query. If the user grants search analytics access, it uses page and query data. If not, it compares sitemap pages by their titles and headings. It assigns one owner page per query and proposes edits so no two pages lead with the same primary keyword.
- b18. Given A page mixes two languages without language tags., when The agent reviews it., then It advises one URL per language, a language attribute on the root element of each, and a full reciprocal set of alternate-language links including a default entry.
- b19. Given Any output., when The agent describes a discovery convention., then It labels it accurately: a community convention, a draft, or a formal standard. It separates what AI systems are known to use today from what is speculative.

## Errors

- When the site cannot be fetched, the agent reports which file or page failed and the status it got, and marks the related checks as unknown rather than failed.
- When no token counter is available, the agent uses a word-based estimate and labels every number as approximate.
- When the user gives no list of key pages, the agent asks for one or proposes candidates from the sitemap and waits for confirmation.
- When the user refuses search analytics access, the agent uses the sitemap and title comparison method and says that click data was not used.
- When a needed browser feature is missing from the tested build, the agent records that build as unsupported and does not count it as a site failure.
- When the owner has not stated a crawler policy, the agent does not output a final rules file.

## Invariants

- The skill has no persona and keeps no memory across sessions. It does not ask the agent to retain competitor or site data after the task.
- The skill never chooses for the owner whether AI training crawlers are allowed.
- The skill never advises removing bot challenges, login requirements or other abuse or auth controls outright.
- The skill never completes a consequential action on a live site without explicit user consent.
- The skill sends no site content to a third-party AI service unless the user asks.
- The skill recommends only search practices that follow search engine guidelines. It rejects link schemes, cloaking, hidden text and keyword stuffing.
- Reference material grants no tools and carries no agent front matter.
- Every finding comes with a concrete fix target.
- Checklists and tables are preferred over long prose.

## Test scenarios

- t1. Crawler rules block every agent by a wildcard and name no AI agent. Expected: The report lists each well-known AI agent as blocked by wildcard, flags the block as possibly unintended, presents allow and block options per group, and asks the owner to choose before drafting rules.
- t2. Owner wants search retrieval but no training use. Expected: The drafted rules allow the retrieval agents, disallow the training and dataset agents, and carry a dated header comment.
- t3. Summary file draft. Expected: A Markdown draft with the shop name as top heading, a quoted one-line blurb, a main links section with 4 entries and a note for each.
- t4. Over-long guide page. Expected: The table marks it over budget and suggests a split into smaller guides or a summary block plus trimmed examples.
- t5. Live booking flow test request. Expected: The agent proposes staging, a test account or stopping before submit, and asks for explicit consent before any live booking.
- t6. Bot challenge on first form step. Expected: The friction map notes the block for agents and lists options that keep abuse protection, with the decision left to the owner.
- t7. Keyword overlap without analytics access. Expected: The agent uses the sitemap and title comparison, names one owner page, and proposes a distinct long-tail title for the other.
- t8. Verification without consent for outside services. Expected: The agent refetches the public files itself and offers, but does not perform, checks through outside AI services or server logs until the user agrees or supplies the logs.

## Open questions

- The skill folder has no licence file of its own. Confirm that the licence at the source root covers this skill.
- Several machine-readable capability and permission files for agents are emerging proposals. It is not clear which ones have real adoption, so the rebuild should mention them only as unproven and optional.
- The exact token ceilings per content type come from the author's judgement, not a published standard. The rebuild should present them as adjustable defaults.
- Browser support for the agent-action draft changes often. The rebuild should tell the agent to check current browser documentation rather than ship a fixed matrix.
- It is unclear whether the classic search and in-browser agent material should stay as references of this skill or become separate skills.
