# Worked example

Notation: `[LPG]`, `[RDF]` or `[both]` names the graph variant. `[G-S<n>]`, `[N-S<n>]`, `[R-S<n>]` and `[SYN]` are sources in `sources.md`. "PDF" adds the section and page the guidance was read from. `(inference)` marks a statement that no source states.

A training company builds a course-recommendation application for its client companies.

## Interview answers

| Question | Answer | Statements triggered |
|---|---|---|
| Q1 | "We recommend courses that fill a learner's missing skills, and follow prerequisite chains to any depth. Managers ask which teams lack a skill." | F5, D3, D6 |
| Q4 | "An enrolment has a start date, a status and a score. A learner can retake a course." | D11, D9 |
| Q3 | "Employees arrive with an HR id. Contractors have only an email address." | D18, D19 |
| Q5 and Q11 | "The course catalogue is stable. The skills taxonomy changes each month, and its 3 kinds of skill share most fields." | D31, D27, D29 |
| Q6 | "We have 40 client companies. Most are small. 1 bank requires its own environment." | D55, D56, D58 |
| Q7 | "200,000 learners, 2,000 courses, 5 million enrolments over 3 years. Managers filter enrolments by quarter." | D2, D8, DT6 |

## Choices

1. F5: prerequisite chains of open depth and skill gaps fit a labeled property graph.
2. D6: specific types `REQUIRES`, `TEACHES`, `HAS_SKILL`, `ENROLLED`, not a generic `RELATED_TO`.
3. D11 and D9 (option C): an `Enrolment` node for each attempt, so a retake is a second node with its own status and score.
4. D18 and D19: an opaque `personId` as IDENTIFIER. `hrId` is EXCLUSIVE only, because contractors do not have one. `email` is EXCLUSIVE MANDATORY.
5. D31 (option A), D27 and D29: a LOOSE graph type. The course types are closed. The skill types are OPEN under 1 parent `Skill` label that holds the key and the `TEACHES` edge, so a new kind of skill is an expansive change.
6. D2 (option A): a `Quarter` node per quarter, so a manager's filter starts at 1 quarter and traverses to its enrolments. D8: an average course has about 2,500 enrolments. That is not a hub yet, so the model keeps direct `IN_COURSE` edges, and DT6 checks the largest courses before launch.
7. D55 (option A), D56 (option B) and D58: a pool with a `tenantId` property on every node and edge, filtered in 1 query layer. The bank gets a silo with the same graph type.

## Resulting model

PG-Schema style sketch ([G-S1] PDF §4.1, §4.4):

```
CREATE GRAPH TYPE learningGraph LOOSE {
  (personType: Person {personId STRING, email STRING, OPTIONAL hrId STRING,
                       name STRING, tenantId STRING}),
  (courseType: Course {courseId STRING, title STRING, tenantId STRING}),
  ABSTRACT (skillType: Skill OPEN {skillId STRING, name STRING, tenantId STRING, OPEN}),
  (technicalType: skillType & Technical),
  (softType: skillType & Soft),
  (complianceType: skillType & Compliance),
  (enrolmentType: Enrolment {status STRING, OPTIONAL score INT, tenantId STRING}),
  (quarterType: Quarter {year INT, quarter INT}),

  (:personType)-[enrolledType: ENROLLED]->(:enrolmentType),
  (:enrolmentType)-[inCourseType: IN_COURSE]->(:courseType),
  (:enrolmentType)-[startedType: STARTED_IN]->(:quarterType),
  (:courseType)-[requiresType: REQUIRES]->(:courseType),
  (:courseType)-[teachesType: TEACHES]->(:skillType),
  (:personType)-[hasSkillType: HAS_SKILL {level INT}]->(:skillType),

  FOR (x:personType) EXCLUSIVE MANDATORY SINGLETON x.personId,
  FOR (x:personType) EXCLUSIVE MANDATORY x.email,
  FOR (x:personType) EXCLUSIVE x.hrId,
  FOR (x:courseType) EXCLUSIVE MANDATORY SINGLETON x.courseId,
  FOR (x:skillType)  EXCLUSIVE MANDATORY SINGLETON x.skillId,
  FOR (x:enrolmentType) MANDATORY y WITHIN (y:personType)-[:enrolledType]->(x)
}
```

What the model leaves open: tenant ids are not part of the keys, so 2 tenants can share a `courseId` only in separate silos. If shared catalogue courses appear, read D21 and D24 again (inference).
