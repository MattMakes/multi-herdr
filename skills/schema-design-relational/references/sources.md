# Sources

1 line per cited source: id, authors, title, venue, year, URL.
The prefix names the research report that lists the source, so ids from different reports do not collide:

- `RD`: the report on relational design.
- `RE`: the report on relational evolution.
- `ND`, `NE`, `GR`: the reports on NoSQL design, NoSQL evolution and graph databases. The fit statements cite them through the research synthesis.

## RD: relational design

- **RD-S2** P. P. Chen. "The Entity-Relationship Model: Toward a Unified View of Data." ACM Transactions on Database Systems 1(1), 9–36, 1976. https://doi.org/10.1145/320434.320440
- **RD-S3** W. Kent. "A Simple Guide to Five Normal Forms in Relational Database Theory." Communications of the ACM 26(2), 120–125, 1983. https://doi.org/10.1145/358024.358054
- **RD-S4** R. Fagin. "Multivalued Dependencies and a New Normal Form for Relational Databases." ACM Transactions on Database Systems 2(3), 262–278, 1977. https://doi.org/10.1145/320557.320571
- **RD-S5** H. Darwen. "Temporal Data and The Relational Model." Lecture notes, University of Warwick, 2004. https://www.dcs.warwick.ac.uk/~hugh/TTM/TemporalData.Warwick.pdf
- **RD-S7** L. Rönnbäck, O. Regardt, M. Bergholtz, P. Johannesson, P. Wohed. "Anchor Modeling – Agile Information Modeling in Evolving Data Environments." Data & Knowledge Engineering 69(12), 1229–1253, 2010. https://doi.org/10.1016/j.datak.2010.10.002
- **RD-S8** C. Giebler, C. Gröger, E. Hoos, H. Schwarz, B. Mitschang. "Modeling Data Lakes with Data Vault: Practical Experiences, Assessment, and Lessons Learned." ER 2019, Springer, 2019. https://www.ipvs.uni-stuttgart.de/departments/as/publications/giebleca/19_dataVault_ER.pdf
- **RD-S9** I. D. Nogueira, M. Romdhane, J. Darmont. "Modeling Data Lake Metadata with a Data Vault." arXiv:1807.04035, 2018. https://arxiv.org/abs/1807.04035
- **RD-S11** R. T. Snodgrass. Developing Time-Oriented Database Applications in SQL. Morgan Kaufmann, 1999. https://www2.cs.arizona.edu/~rts/tdbbook.pdf
- **RD-S12** K. Kulkarni, J.-E. Michels. "Temporal Features in SQL:2011." ACM SIGMOD Record 41(3), 34–43, 2012. https://doi.org/10.1145/2380776.2380786
- **RD-S13** V. Dinu, P. Nadkarni. "Guidelines for the Effective Use of Entity-Attribute-Value Modeling for Biomedical Databases." International Journal of Medical Informatics 76(11–12), 769–779, 2007. https://doi.org/10.1016/j.ijmedinf.2006.09.023
- **RD-S14** S. Aulbach, T. Grust, D. Jacobs, A. Kemper, J. Rittinger. "Multi-Tenant Databases for Software as a Service: Schema-Mapping Techniques." ACM SIGMOD 2008, 1195–1206. https://doi.org/10.1145/1376616.1376736
- **RD-S15** C. A. Curino, H. J. Moon, C. Zaniolo. "Graceful Database Schema Evolution: the PRISM Workbench." PVLDB 1(1), 761–772, 2008. https://doi.org/10.14778/1453856.1453939
- **RD-S17** K. Davis, B. Peabody, P. Leach. "Universally Unique IDentifiers (UUIDs)." RFC 9562, IETF, 2024. https://www.rfc-editor.org/rfc/rfc9562
- **RD-S18** PostgreSQL Global Development Group. "JSON Types." PostgreSQL 19 Documentation, section 8.14. https://www.postgresql.org/docs/current/datatype-json.html
- **RD-S19** PostgreSQL Global Development Group. "ALTER TABLE." PostgreSQL 19 Documentation. https://www.postgresql.org/docs/current/sql-altertable.html
- **RD-S20** PostgreSQL Global Development Group. "CREATE TABLE." PostgreSQL 19 Documentation. https://www.postgresql.org/docs/current/sql-createtable.html
- **RD-S21** PostgreSQL Global Development Group. "CREATE DOMAIN." PostgreSQL 19 Documentation. https://www.postgresql.org/docs/current/sql-createdomain.html
- **RD-S22** PostgreSQL Global Development Group. "Row Security Policies." PostgreSQL 19 Documentation, section 5.10. https://www.postgresql.org/docs/current/ddl-rowsecurity.html
- **RD-S23** Oracle. "Secondary Indexes and Generated Columns." MySQL 8.4 Reference Manual, section 15.1.20.9. https://dev.mysql.com/doc/refman/8.4/en/create-table-secondary-indexes.html
- **RD-S24** Microsoft. "Multitenant SaaS Patterns – Azure SQL Database." Microsoft Learn, 2025. https://learn.microsoft.com/en-us/azure/azure-sql/database/saas-tenancy-app-design-patterns
- **RD-S25** J. Xu. "Online Migrations at Scale." Stripe Engineering Blog, 2017. https://stripe.com/blog/online-migrations
- **RD-S26** P. Sadalage, M. Fowler. "Evolutionary Database Design." martinfowler.com, 2016. https://martinfowler.com/articles/evodb.html
- **RD-S27** D. Sato. "ParallelChange." martinfowler.com, 2014. https://martinfowler.com/bliki/ParallelChange.html
- **RD-S28** S. W. Ambler, P. J. Sadalage. Refactoring Databases: Evolutionary Database Design. Addison-Wesley, 2006. Catalog: https://databaserefactoring.com/
- **RD-S29** B. Karwin. SQL Antipatterns, Volume 1: Avoiding the Pitfalls of Database Programming. Pragmatic Bookshelf, 2022. https://pragprog.com/titles/bksap1/sql-antipatterns-volume-1/
- **RD-S30** B. Morrison II. "The Problem with Using a UUID Primary Key in MySQL." PlanetScale Blog, 2024. https://planetscale.com/blog/the-problem-with-using-a-uuid-primary-key-in-mysql

## RE: relational evolution

- **RE-S2** J. F. Roddick. "A Survey of Schema Versioning Issues for Database Systems." Information and Software Technology 37(7), 383–393, 1995. https://www.cs.ubc.ca/~rap/teaching/534P/2011/readings/evolution.pdf
- **RE-S4** C. A. Curino, H. J. Moon, L. Tanca, C. Zaniolo. "Schema Evolution in Wikipedia: Toward a Web Information System Benchmark." ICEIS 2008, 323–332. https://doi.org/10.5220/0001713003230332
- **RE-S5** C. A. Curino, H. J. Moon, A. Deutsch, C. Zaniolo. "Update Rewriting and Integrity Constraint Maintenance in a Schema Evolution Support System: PRISM++." PVLDB 4(2), 2010. https://www.vldb.org/pvldb/vol4/p117-curino.pdf
- **RE-S7** D. Qiu, B. Li, Z. Su. "An Empirical Analysis of the Co-evolution of Schema and Code in Database Applications." ESEC/FSE 2013. https://www.cs.ucdavis.edu/~su/publications/fse13-db-study.pdf
- **RE-S8** P. Vassiliadis, A. V. Zarras, I. Skoulis. "Gravitating to Rigidity: Patterns of Schema Evolution -and its Absence- in the Lives of Tables." Information Systems 63, 24–46, 2017. https://doi.org/10.1016/j.is.2016.06.010
- **RE-S10** K. Herrmann, H. Voigt, A. Behrend, J. Rausch, W. Lehner. "Living in Parallel Realities: Co-Existing Schema Versions with a Bidirectional Database Evolution Language." SIGMOD 2017. https://doi.org/10.1145/3035918.3064046
- **RE-S12** M. Stonebraker, D. Deng, M. L. Brodie. "Database Decay and How to Avoid It." IEEE International Conference on Big Data, 2016. https://doi.org/10.1109/BigData.2016.7840584
- **RE-S13** S. W. Ambler, P. J. Sadalage. "Refactoring Databases: The Process" (chapter 3 excerpt of Refactoring Databases). Simple Talk, 2007. https://www.red-gate.com/simple-talk/sql/database-administration/refactoring-databases-the-process/
- **RE-S14** P. Sadalage, M. Fowler. "Evolutionary Database Design." martinfowler.com, 2016. https://martinfowler.com/articles/evodb.html
- **RE-S15** D. Sato. "Parallel Change." martinfowler.com, 2014. https://martinfowler.com/bliki/ParallelChange.html
- **RE-S16** J. Xu. "Online migrations at scale." Stripe engineering blog, 2017. https://stripe.com/blog/online-migrations
- **RE-S17** S. Noach. "gh-ost: GitHub's online schema migration tool for MySQL." GitHub blog, 2016. https://github.blog/news-insights/company-news/gh-ost-github-s-online-migration-tool-for-mysql/
- **RE-S18** Percona. "pt-online-schema-change." Percona Toolkit documentation, undated. https://docs.percona.com/percona-toolkit/pt-online-schema-change.html
- **RE-S19** Xata. "pgroll" README. GitHub, undated. https://github.com/xataio/pgroll
- **RE-S20** Vitess. "Managed, Online Schema Changes." Vitess documentation, undated. https://vitess.io/docs/user-guides/schema-changes/managed-online-schema-changes/
- **RE-S21** Oracle. "Online DDL Operations." MySQL 8.0 Reference Manual, undated. https://dev.mysql.com/doc/refman/8.0/en/innodb-online-ddl-operations.html
- **RE-S22** PostgreSQL Global Development Group. "ALTER TABLE." PostgreSQL documentation (current), undated. https://www.postgresql.org/docs/current/sql-altertable.html
- **RE-S23** S. Steele. "How Figma's databases team lived to tell the scale." Figma blog, 2024. https://www.figma.com/blog/how-figmas-databases-team-lived-to-tell-the-scale/
- **RE-S24** G. Fidalgo. "Herding elephants: Lessons learned from sharding Postgres at Notion." Notion blog, 2021. https://www.notion.com/blog/sharding-postgres-at-notion
- **RE-S25** T. Maurer. "Partitioning GitHub's relational databases to handle scale." GitHub blog, 2021. https://github.blog/engineering/infrastructure/partitioning-githubs-relational-databases-scale/
- **RE-S26** GitLab. "Avoiding downtime in migrations." GitLab development documentation, undated. https://docs.gitlab.com/development/database/avoiding_downtime_in_migrations/
- **RE-S27** S. Pérez. "Safely Adding NOT NULL Columns to Your Database Tables." Shopify Engineering, 2022. https://shopify.engineering/add-not-null-colums-to-database
- **RE-S28** A. Chang. "Swappable migration backends in Rails." Rails at Scale (Shopify), 2025. https://railsatscale.com/2025-12-08-swappable-migration-backends-in-rails/

## ND, NE, GR: other database types

- **ND-S2** A. Chebotko, A. Kashlev, S. Lu. "A Big Data Modeling Methodology for Apache Cassandra." IEEE BigData Congress 2015, 238–245. https://ieeexplore.ieee.org/document/7207225
- **ND-S15** M. Fowler. "Aggregate Oriented Database." martinfowler.com bliki, 2012. https://www.martinfowler.com/bliki/AggregateOrientedDatabase.html
- **ND-S20** Amazon Web Services. "Data Modeling foundations in DynamoDB." Amazon DynamoDB Developer Guide, accessed 2026. https://docs.aws.amazon.com/amazondynamodb/latest/developerguide/data-modeling-foundations.html
- **ND-S23** MongoDB, Inc. "Embedded Data Versus References." MongoDB Manual, accessed 2026. https://www.mongodb.com/docs/manual/data-modeling/concepts/embedding-vs-references/
- **NE-S12** M. Overeem, M. Spoor, S. Jansen, S. Brinkkemper. "An Empirical Characterization of Event Sourced Systems and Their Schema Evolution: Lessons from Industry." arXiv:2104.01146, 2021. https://arxiv.org/abs/2104.01146
- **NE-S23** AxonIQ. "Event Versioning." Axon Framework Reference 4.10, undated. https://docs.axoniq.io/axon-framework-reference/4.10/events/event-versioning/
- **GR-S21** Neo4j. "Modeling designs." Neo4j Getting Started Guide, accessed 2026. https://neo4j.com/docs/getting-started/data-modeling/modeling-designs/
- **GR-S23** Neo4j. "Tutorial: Create a graph data model." Neo4j Getting Started Guide, accessed 2026. https://neo4j.com/docs/getting-started/data-modeling/guide-data-modeling/
