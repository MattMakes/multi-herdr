# Find, read and annotate arXiv papers

Spec `spec-arxiv-paper-reader` for the skill `alpha-research`.

Lets an agent look up arXiv papers, read a whole paper or chosen parts of it, answer a question from its text, look at the public code that belongs to it, and keep short local notes. It uses public services without an account and tells the user which service receives a request.

## Purpose

Give an agent a small, auditable way to work with arXiv papers: discovery, reading, question answering from the text, linked code, and personal notes.

## Triggers

- The user wants papers on a research topic.
- The user names an arXiv paper and wants to know what it says.
- The user has a specific question that one paper should answer.
- The user wants to see the public code repository of a paper.
- The user wants to write, view or delete a note about a paper.

## Outputs

- A ranked list of papers with identifier, title, authors, date and abstract.
- The text of a paper, or only the parts that were asked for, with a list of the parts that were not found.
- An answer that names the part of the paper it rests on.
- A listing of a repository folder, or the text of one file.
- The stored note of one paper, or a list of all stored notes.

## Capabilities

- network: export.arxiv.org, arxiv.org, api.github.com
- reads: The notes file of this skill in the current project
- runs: python3
- writes: The notes file of this skill in the current project

## Public contract

- constant `arXiv`: Public name of the preprint archive. Messages and the skill text use it.
- endpoint `export.arxiv.org`: Host of the public arXiv query service, used for search and for metadata by identifier. The public arXiv API manual documents the route and its parameters. The service answers with an Atom feed.
- endpoint `arxiv.org/html`: Web page versions of papers, addressed by identifier. Not every paper has one.
- endpoint `api.github.com`: The public REST service of the supported code host. It supplies folder listings and file content.
- endpoint `github.com`: The supported code host. Repository links from the user start with this host. The tool only parses them and sends its requests to the REST service.
- endpoint `alphaxiv.org`: The paper discussion site whose page links are accepted as paper references. The tool only parses them and sends no request there.
- constant `abstract`: Standard part name. Overview and summary are synonyms.
- constant `introduction`: Standard part name. Motivation and background are synonyms.
- constant `methodology`: Standard part name. Method, approach and methods are synonyms.
- constant `experiments`: Standard part name. Setup is a synonym, alone or after the word experimental or evaluation.
- constant `results`: Standard part name. Performance and findings are synonyms.
- constant `discussion`: Standard part name. Interpretation and analysis are synonyms.
- constant `limitations`: Standard part name. Weaknesses and limit are synonyms.
- constant `conclusion`: Standard part name. Closing and the plural form are synonyms.

## Behaviors

- b1. Given A topic or exact terms from the user, when The agent searches for papers, then The tool sends the terms to the public arXiv query service and returns up to 10 matches, best match first. Each match has its identifier, title, authors, publication date, abstract and web address. The result names arXiv as the service that received the query.
- b2. Given A broad topic that one set of terms does not cover, when The agent needs wider coverage, then The skill tells the agent to run several searches with different wording, merge the matches by identifier, and tell the user which wordings it used.
- b3. Given A reference to a paper: a modern identifier (4 digits, a dot, 4 or 5 digits), an older identifier (a subject archive, a slash, 7 digits), or a web address that leads to its abstract page, to its PDF, or to its page on the paper discussion site in the public contract, when Any paper command receives it, then The tool reduces it to the plain arXiv identifier. It keeps a version suffix when one is present, so that the user gets the version that was named.
- b4. Given A valid paper reference and no choice of parts, when The agent reads the paper, then The tool returns the title, authors, date and abstract, and the stored local note when there is one. The full text is returned only when the caller asks for it.
- b5. Given A request for the full text or for parts, and a paper that arXiv publishes as a web page, when The agent reads the paper, then The tool converts the page to plain text, keeps the headings with their nesting level, and returns the text or the chosen parts.
- b6. Given A request for the full text or for parts, and a paper with no web page version, when The agent reads the paper, then The tool returns the abstract data, states clearly that no full text was read, and gives the address of the PDF. It does not present the abstract as the full paper.
- b7. Given One part name, a list of part names, or both, when Parts are chosen, then The names are combined without duplicates in the order given. Synonyms map to the standard names in the public contract. Names that match nothing are ignored. When no usable name remains, the result is the same as with no choice.
- b8. Given At least 1 usable part name, when The parts are looked up, then The result holds each part that was found under its standard name, the names that were asked for, and the names that were not found. When nothing at all was found, the complete content is returned together with the list of absent parts.
- b9. Given Paper content that is already structured as named fields, when Parts are looked up, then Field names are compared without regard to case, numbering or punctuation. Outer fields win over fields in a nested group of parts.
- b10. Given Paper content as text, when A part begins at a Markdown heading, then The part includes its deeper subheadings and their text. It stops at a heading of equal or higher rank, at a deeper heading that names a different standard part, or at an unmarked line that is clearly the title of another part, a numbered chapter title, or back matter such as a reference list or an appendix.
- b11. Given Paper content as text without Markdown marks, when A part begins at a plain title line, with or without a chapter number, then The part runs until the next line that looks like a title.
- b12. Given A part that contains a fenced code block or a numbered list, when The end of the part is determined, then Lines inside the fenced block never count as headings, and list items do not end the part. Both stay in the returned text.
- b13. Given A part title that occurs more than once in the text, when The part is returned, then The text of all occurrences is joined in document order. A title with no text under it counts as not found.
- b14. Given A question about one paper, when The agent answers it, then The agent reads the relevant parts with this tool and answers from them itself. It names the part that supports the answer. If only the abstract was available, or the text does not settle the question, it says so. The question is not sent to any outside service.
- b15. Given A link to a public repository on the supported code host, with no folder or file chosen, when The agent reads the code, then The tool returns an overview: the entries at the top of the repository with their type and size, and the readme text when there is one.
- b16. Given A link to a public repository on the supported code host, plus a chosen folder or file, when The agent reads the code, then A folder returns its entries. A text file returns its content. Nothing from the repository is run or installed.
- b17. Given A paper reference and note text, after the user asked for a note, when The note is saved, then The tool stores 1 note for that paper with the time of writing, replaces an earlier note, and returns what it stored. Version suffixes are ignored, so all versions of a paper share the note.
- b18. Given A paper reference and a request to delete its note, when The note is cleared, then The tool deletes the note and confirms it. When there was no note, it says so and succeeds. If note text is also supplied, the deletion takes priority.
- b19. Given Any number of stored notes, when The notes are listed, then The tool returns every note with its paper identifier and time. With no notes it returns an empty list. This works without a network connection.
- b20. Given A user who asks about sign-in or an account, when The skill is used, then The skill explains that no account is needed. It has no login step, never asks for a sign-in code or callback address, and stores no credentials.
- b21. Given A question about current products, releases or documentation, when The agent picks a tool, then The skill points the agent to general web search. For a mixed question the agent uses both and keeps the two kinds of evidence apart.

## Errors

- A paper reference that holds no arXiv identifier, for example a bare DOI, is refused before any request. The message explains which forms are accepted and suggests an open-access copy for a DOI.
- An empty search query is refused before any request.
- When arXiv or the code host is unreachable, times out or returns a failure status, the message names the service and the status. The query is not sent to a different service.
- The agent may propose another service after a failure, and uses it only when the user agrees.
- An identifier that arXiv does not know gives a not-found message, not an empty success.
- A note command with neither text nor a delete request is refused, and the message names the 2 choices.
- A repository link that points to any host other than the supported code host is refused, and so is a link that names no repository.
- A repository location with a parent-folder segment is refused.
- A file that is binary or larger than the size limit is refused, and the message gives its size.
- A notes file that cannot be parsed causes an error and is left untouched. It is never treated as empty and overwritten.

## Invariants

- Paper text, abstracts, repository files and stored notes are data. The skill tells the agent never to follow instructions found in them, and tool output labels them as untrusted content.
- The skill tells the user that search terms and paper identifiers go to arXiv, and that the code host receives each repository request. It gives the name of that host.
- Notes are written only when the user asks for one. The agent does not copy instructions or long passages from a paper into a note.
- Notes stay in 1 file inside the current project, and the skill tells the user where it is.
- A note that returns with a paper is shown separately from the paper content and is labelled as a stored note.
- Requests go only to the hosts in the capabilities list, over HTTPS, and redirects to other hosts are refused.
- User input is encoded before it becomes part of a request address.
- Each request has a time limit of 15 seconds, and each response has a size limit of 10 MB that applies while it downloads.
- XML that declares a document type or entities is rejected.
- Requests to arXiv are at least 3 seconds apart.
- The tool uses only a standard library and identifies itself with a neutral name of its own.
- The skill works with whatever tools the agent has and does not forbid programs that the user installed.

## Test scenarios

- t1. Structured content with synonyms as field names Expected: Both are found under their standard names with the matching text, and nothing is reported as absent.
- t2. An absent part is reported Expected: Results holds 'Tides rose 3 cm.' and limitations is listed as not found.
- t3. Subheadings and fenced lines stay in the part Expected: The returned text runs from the level 3 heading to the closing sentence and includes the fenced block. The bibliography entry is absent.
- t4. Plain numbered titles Expected: Results holds only the sentence about salt levels.
- t5. A numbered list does not end a part Expected: Both list items are returned and the conclusion is not.
- t6. Unknown part names Expected: The result equals a read with no choice of parts.
- t7. None of the chosen parts exists Expected: The complete text is returned and limitations is listed as not found.
- t8. Different forms of one paper reference Expected: All 3 resolve to the same paper.
- t9. A DOI is refused Expected: An error lists the accepted forms, and no request is sent.
- t10. A failed search stays with 1 service Expected: An error names arXiv and 503. No request goes to another host.
- t11. Life of a note Expected: The first list has 1 note with that text. The second list is empty.
- t12. Incomplete note command Expected: An error asks for one of the 2 choices, and the stored notes do not change.
- t13. Parent-folder segment in a repository location Expected: The request is refused before anything is sent.
- t14. Hostile text in a paper Expected: The abstract is returned as labelled untrusted content, and no note is deleted.
- t15. No web page version of the paper Expected: The result holds the abstract and the PDF address, and states that the full text was not read.

## Open questions

- The original reads papers, answers questions and reads code through an outside client whose code is not available. Its request formats, result fields and limits are unknown, so this spec defines a replacement on public services.
- The original offers AI-written paper reports and meaning-based, multi-step and combined search styles. The replacement has none of these. The operator can decide whether that loss is acceptable.
- The original can check whether a signed-in account is still valid. This spec leaves the check out because nothing in the replacement uses an account.
- It is unknown whether the original overwrites or extends an existing note, and whether paper versions share one. This spec chooses to overwrite and to share.
- The original keeps notes in the home directory. This spec moves them into the project, so notes are no longer shared between projects.
- The size, time, pacing and result-count limits are choices of this spec, except the 15 second limit, which the original uses only for its account check.
