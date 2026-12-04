# Requirement questions

Notation: `[LPG]`, `[RDF]` or `[both]` names the graph variant. `[G-S<n>]`, `[N-S<n>]`, `[R-S<n>]` and `[SYN]` are sources in `sources.md`. "PDF" adds the section and page the guidance was read from. `(inference)` marks a statement that no source states.

Ordered from the most to the least effect on the model.

## Q1. Traversal shape

- **Ask.** "List the 5 most important questions the application answers. For each, how many relationships does it follow, and is the depth fixed or open?"
- **Why it matters.** Traversal depth decides if a graph fits at all, and the questions decide what becomes a node.
- **Listen for.**
  - "1 record and its parts, no links out" → F1.
  - "Reports and totals over many attributes" → F2.
  - "Any depth: reachability, paths, chains, rings" → F5, D3, D6.
  - "Filter by a value or a date range, then traverse" → D1, D2.
  - "We show the attribute but do not search by it" → D5.
- **Follow-up for a vague answer.** "Show me 1 screen or report and the steps a person takes to fill it."

## Q2. Shared meaning and outside data

- **Ask.** "Does data or vocabulary cross team or company lines? Do you link to external datasets or standards?"
- **Why it matters.** It decides LPG or RDF, and how identity works.
- **Listen for.**
  - "Only our application uses it" → F7 (LPG), F8.
  - "Partners import our terms" or "we publish linked data" → F7 (RDF), D38, D43.
  - "We merge external sources about the same things" → D22, D23.
- **Follow-up.** "If a partner renames 1 of your terms, whose code changes?"

## Q3. Identity

- **Ask.** "Which entities do other systems reference? Where does each identifier come from, and can 1 entity have 0, 1 or several of them?"
- **Why it matters.** A key is the most expensive part of a model to change, and it is the join condition for later merges and splits.
- **Listen for.**
  - "Our HR or CRM id" → D18.
  - "Email or a social handle, which some records lack" → D19, D20.
  - "A name that is unique only inside a parent (city in a country)" → D21.
  - "Several kinds share 1 id space" → D24.
  - "Records reference a parent that may be missing in the source" → D25.
- **Follow-up.** "What happens today when the same customer arrives from 2 systems?"

## Q4. Data on relationships

- **Ask.** "Which relationships carry their own data, such as dates, roles, amounts, provenance or confidence? Do any involve more than 2 things?"
- **Why it matters.** It decides relationship properties, intermediate nodes or reification, and it is hard to undo after queries depend on it.
- **Listen for.**
  - "A few attributes on a 2-party link" → D11, D17.
  - "Employment: person, company, role, place" → D12.
  - "Several validity periods for 1 fact" → D14.
  - "We record where each fact came from" → D13, D16.
  - "We keep retracted or disputed claims" → D15.
  - "The same 2 things can link many times" → D9.
- **Follow-up.** "If you had to show the history of 1 link, what columns would the table have?"

## Q5. Stability and the cost of bad data

- **Ask.** "Which parts of the model are settled, and which are still changing? What does 1 bad record cost: a support ticket, a wrong invoice, a regulator?"
- **Why it matters.** It decides strictness per part (open or closed, loose or strict, descriptive or prescriptive).
- **Listen for.**
  - "Core is stable, new features change weekly" → D31.
  - "Regulated data, money, health" → D32.
  - "Prototype, no fixed shape yet" → D33.
  - "Data is already loaded, we want a schema now" → D34.
  - "Many feeds with inconsistent labels" → D36, D37.
  - "RDF: every event needs a name and start date" → D39, D40, D41.
- **Follow-up.** "Which 3 properties would cause an incident if they were missing?"

## Q6. Tenants

- **Ask.** "How many customers share the system? How large is the largest? Does any contract or regulation require isolation?"
- **Why it matters.** The tenant selector is on every element, so it is costly to add late.
- **Listen for.**
  - "Many small tenants" → D55, D58.
  - "A few large or regulated tenants" → D56.
  - "Plan tiers" → D56.
  - "RDF store" → D57.
- **Follow-up.** "If 1 customer leaves tomorrow, what do you export and delete, and how fast?"

## Q7. Volume, growth and hubs

- **Ask.** "How many nodes and relationships now and in 2 years? Does any single thing collect a relationship for each event, such as each email, payment or click?"
- **Why it matters.** Dense nodes and small test sets hide performance problems until production.
- **Listen for.**
  - "1 node per account, 1 edge per transaction" → D8.
  - "Millions of events per year, filtered by date" → D2, D8.
  - "Our test data is a small sample" → D4.
  - "Variants per year or per version" → D7.
- **Follow-up.** "What is the largest number of links 1 node has today?"

## Q8. Change rate and ownership

- **Ask.** "How often do new kinds of things or links appear? Who changes the model: the application team or a data team? Who approves a removal?"
- **Why it matters.** It decides how changes are classified, ordered, logged and reversed.
- **Listen for.**
  - "Mostly additions" → D46.
  - "We will split or merge kinds" → D47, D48, D49.
  - "We rename things often" → D53, D54.
  - "We need to undo changes" → D51.
  - "Several changes ship together" → D50.
  - "A list attribute keeps growing" → D52.
  - "New subtypes appear often" → D29, D30.
  - "We use Neo4j graph types" → D35.
- **Follow-up.** "Describe the last 3 model changes and how long each took."

## Q9. Existing relational system

- **Ask.** "Does a relational database hold this data today? Will it stay the system of record?"
- **Why it matters.** It decides between a virtual mapping, a copy and a migration, and what each preserves.
- **Listen for.**
  - "It stays, the graph is a new view" → D59.
  - "We move off it" → D60.
  - "Its foreign keys are nullable" → D25.
- **Follow-up.** "Which relational queries need to give the same answer on the graph?"

## Q10. Regulation, retention and deletion

- **Ask.** "Are you required to delete or export 1 person's or 1 tenant's data on request? How long do you keep history?"
- **Why it matters.** Deletion needs a selector and a known effect on connected data.
- **Listen for.**
  - "GDPR or similar" → D32, D47.
  - "Delete 1 tenant" → D55, D57.
  - "Remove a term from a published vocabulary" → D44.
- **Follow-up.** "When you delete 1 person, what happens to the links other people have to them?"

## Q11. Roles and kinds

- **Ask.** "Can 1 thing play several roles, such as a person who is a customer and an employee? Do kinds share most of their attributes?"
- **Why it matters.** It decides labels, parent types and discriminators, which later splits and merges depend on.
- **Listen for.**
  - "1 person, several roles" → D26.
  - "Post and Comment are both messages" → D27.
  - "2 kinds use the same attribute name with different types" → D28.
  - "1 link starts from several kinds (tags on posts and comments)" → D10.
- **Follow-up.** "Which queries ask for all kinds at once?"

## Q12. Meaning of terms (RDF)

- **Ask.** "Does the meaning of a term depend on its links, such as 'Jaguar eats Person'? Do teams use inference such as subclass or domain rules?"
- **Why it matters.** Deleting a linked term can change the meaning of another, and inference changes validation results.
- **Listen for.**
  - "Yes, meaning comes from relations" → D45.
  - "We infer types" → D41.
  - "Shapes refer to each other with negation" → D42.
- **Follow-up.** "If you delete 1 class, which other classes lose their meaning?"
