# Sources

1 line per cited source: id, authors, title, venue, year, URL.
`ND-` ids come from the NoSQL design research, `NE-` ids from the NoSQL evolution research, `GR-` ids from the graph research, and `SYN-` ids from the synthesis of the 3 reports.
The prefixes keep the ids unique: `ND-S1` and `NE-S1` are different sources.

## NoSQL design (ND)

- ND-S1. Fay Chang, Jeffrey Dean, Sanjay Ghemawat, Wilson C. Hsieh, Deborah A. Wallach, Mike Burrows, Tushar Chandra, Andrew Fikes, Robert E. Gruber. "Bigtable: A Distributed Storage System for Structured Data". OSDI, 2006. https://research.google/pubs/bigtable-a-distributed-storage-system-for-structured-data/
- ND-S2. Artem Chebotko, Andrey Kashlev, Shiyong Lu. "A Big Data Modeling Methodology for Apache Cassandra". IEEE BigData Congress, 2015. https://ieeexplore.ieee.org/document/7207225
- ND-S3. Michael J. Mior, Kenneth Salem, Ashraf Aboulnaga, Rui Liu. "NoSE: Schema Design for NoSQL Applications". ICDE, 2016 (technical report CS-2015-17). https://cs.uwaterloo.ca/sites/default/files/uploads/documents/cs-2015-17_0.pdf
- ND-S7. Stefanie Scherzinger, Meike Klettke, Uta Störl. "Managing Schema Evolution in NoSQL Data Stores". DBPL workshop, 2013. https://arxiv.org/abs/1308.0514
- ND-S8. Stefanie Scherzinger, Sebastian Sidortschuck. "An Empirical Study on the Design and Evolution of NoSQL Database Schemas". ER, 2020. https://doi.org/10.1007/978-3-030-62522-1_33
- ND-S9. Meike Klettke, Uta Störl, Manuel Shenavai, Stefanie Scherzinger. "NoSQL schema evolution and big data migration at scale". IEEE BigData, 2016. https://doi.org/10.1109/BigData.2016.7840924
- ND-S11. Felipe Pezoa, Juan L. Reutter, Fernando Suárez, Martín Ugarte, Domagoj Vrgoč. "Foundations of JSON Schema". WWW, 2016. https://doi.org/10.1145/2872427.2883029
- ND-S14. Martin Fowler. "Key Points from NoSQL Distilled". martinfowler.com, 2012. https://www.martinfowler.com/articles/nosqlKeyPoints.html
- ND-S15. Martin Fowler. "Aggregate Oriented Database". martinfowler.com bliki, 2012. https://www.martinfowler.com/bliki/AggregateOrientedDatabase.html
- ND-S17. Alex DeBrie. "The DynamoDB Book". Self-published, 2020. https://www.dynamodbbook.com/
- ND-S18. Alex DeBrie. "The What, Why, and When of Single-Table Design with DynamoDB". alexdebrie.com, 2020. https://www.alexdebrie.com/posts/dynamodb-single-table/
- ND-S19. Rick Houlihan. "DynamoDB deep dive: Advanced design patterns" (DAT333), slides. AWS re:Invent, 2021. https://d1.awsstatic.com/events/reinvent/2021/DynamoDB_deep_dive_Advanced_design_patterns_DAT333.pdf
- ND-S20. Amazon Web Services. "Data Modeling foundations in DynamoDB". Amazon DynamoDB Developer Guide, accessed 2026. https://docs.aws.amazon.com/amazondynamodb/latest/developerguide/data-modeling-foundations.html
- ND-S21. Ken W. Alger, Daniel Coupal. "Building with Patterns: A Summary". MongoDB blog, 2019. https://www.mongodb.com/blog/post/building-with-patterns-a-summary
- ND-S22. Ken W. Alger, Daniel Coupal. "Building with Patterns: The Schema Versioning Pattern". MongoDB blog, 2019. https://www.mongodb.com/blog/post/building-with-patterns-the-schema-versioning-pattern
- ND-S23. MongoDB, Inc. "Embedded Data Versus References". MongoDB Manual, accessed 2026. https://www.mongodb.com/docs/manual/data-modeling/concepts/embedding-vs-references/
- ND-S24. MongoDB, Inc. "Schema Validation". MongoDB Manual, accessed 2026. https://www.mongodb.com/docs/manual/core/schema-validation/
- ND-S25. MongoDB, Inc. "Specify Validation Level for Existing Documents". MongoDB Manual, accessed 2026. https://www.mongodb.com/docs/manual/core/schema-validation/specify-validation-level/
- ND-S26. The Apache Software Foundation. "Logical Data Modeling". Apache Cassandra 4.1 documentation, accessed 2026. https://cassandra.apache.org/doc/4.1/cassandra/data_modeling/data_modeling_logical.html
- ND-S27. Google Cloud. "Schema design best practices". Bigtable documentation, accessed 2026. https://docs.cloud.google.com/bigtable/docs/schema-design
- ND-S28. The Apache Software Foundation. "Apache HBase Reference Guide", chapter "HBase and Schema Design". HBase documentation, accessed 2026. https://hbase.apache.org/book.html
- ND-S29. Google Firebase. "Cloud Firestore Data model". Firebase documentation, accessed 2026. https://firebase.google.com/docs/firestore/data-model
- ND-S30. Redis Ltd. "Keys and values". Redis documentation, accessed 2026. https://redis.io/docs/latest/develop/using-commands/keyspace/
- ND-S31. MongoDB, Inc. "Schema Design Patterns". MongoDB Manual, accessed 2026. https://www.mongodb.com/docs/manual/data-modeling/design-patterns/

## NoSQL evolution (NE)

- NE-S1. Stefanie Scherzinger, Meike Klettke, Uta Störl. "Managing Schema Evolution in NoSQL Data Stores". DBPL, 2013. https://arxiv.org/abs/1308.0514
- NE-S2. Meike Klettke, Uta Störl, Manuel Shenavai, Stefanie Scherzinger. "NoSQL schema evolution and big data migration at scale". IEEE BigData, 2016. https://doi.org/10.1109/BigData.2016.7840924
- NE-S3. Andrea Hillenbrand, Uta Störl, Shamil Nabiyev, Meike Klettke. "Self-adapting data migration in the context of schema evolution in NoSQL databases". Distributed and Parallel Databases 40, 2022. https://doi.org/10.1007/s10619-021-07334-1
- NE-S4. Uta Störl, Meike Klettke. "Darwin: A Data Platform for NoSQL Schema Evolution Management and Data Migration". EDBT/ICDT Workshops, 2022. https://epub.uni-regensburg.de/59830/1/dataplat_short3.pdf
- NE-S5. Mark Lukas Möller. "Data evolution and migration strategies for NoSQL databases". GI-Workshop Grundlagen von Datenbanken, 2018. https://ceur-ws.org/Vol-2126/paper2.pdf
- NE-S6. Meike Klettke, Uta Störl, Stefanie Scherzinger. "Schema extraction and structural outlier detection for JSON-based NoSQL data stores". BTW, 2015. https://dl.gi.de/handle/20.500.12116/2420
- NE-S7. Mohamed-Amine Baazizi, Houssem Ben Lahmar, Dario Colazzo, Giorgio Ghelli, Carlo Sartiani. "Schema Inference for Massive JSON Datasets". EDBT, 2017. https://doi.org/10.5441/002/edbt.2017.21
- NE-S9. Diego Sevilla Ruiz, Severino Feliciano Morales, Jesús García Molina. "Inferring Versioned Schemas from NoSQL Databases and Its Applications". ER, 2015. https://doi.org/10.1007/978-3-319-25264-3_35
- NE-S10. Stefanie Scherzinger, Sebastian Sidortschuck. "An Empirical Study on the Design and Evolution of NoSQL Database Schemas". ER, 2020. https://doi.org/10.1007/978-3-030-62522-1_33
- NE-S11. Michiel Overeem, Marten Spoor, Slinger Jansen. "The Dark Side of Event Sourcing: Managing Data Conversion". IEEE SANER, 2017. https://doi.org/10.1109/SANER.2017.7884621
- NE-S12. Michiel Overeem, Marten Spoor, Slinger Jansen, Sjaak Brinkkemper. "An Empirical Characterization of Event Sourced Systems and Their Schema Evolution: Lessons from Industry". arXiv preprint, 2021. https://arxiv.org/abs/2104.01146
- NE-S14. Martin Kleppmann. "Schema evolution in Avro, Protocol Buffers and Thrift". Author blog, 2012. https://martin.kleppmann.com/2012/12/05/schema-evolution-in-avro-protocol-buffers-thrift.html
- NE-S15. Apache Software Foundation. "Apache Avro 1.11.1 Specification", section Schema Resolution. Avro documentation, accessed 2026. https://avro.apache.org/docs/1.11.1/specification/
- NE-S16. Google. "Language Guide (proto 3)", section Updating a Message Type. Protocol Buffers documentation, accessed 2026. https://protobuf.dev/programming-guides/proto3/
- NE-S17. Google. "Proto Best Practices: Dos and Don'ts". Protocol Buffers documentation, accessed 2026. https://protobuf.dev/best-practices/dos-donts/
- NE-S18. Confluent. "Schema Evolution and Compatibility for Schema Registry on Confluent Platform". Confluent documentation, accessed 2026. https://docs.confluent.io/platform/current/schema-registry/fundamentals/schema-evolution.html
- NE-S19. Ken W. Alger, Daniel Coupal. "Building with Patterns: The Schema Versioning Pattern". MongoDB blog, 2019. https://www.mongodb.com/blog/post/building-with-patterns-the-schema-versioning-pattern
- NE-S20. Danilo Sato. "ParallelChange". martinfowler.com, 2014. https://martinfowler.com/bliki/ParallelChange.html
- NE-S21. Martin Fowler. "TolerantReader". martinfowler.com, 2011. https://martinfowler.com/bliki/TolerantReader.html
- NE-S23. AxonIQ. "Event Versioning". Axon Framework Reference 4.10, accessed 2026. https://docs.axoniq.io/axon-framework-reference/4.10/events/event-versioning/
- NE-S24. Bitol. "Open Data Contract Standard (ODCS)", Fundamentals, v3.2.0. Bitol project, accessed 2026. https://bitol-io.github.io/open-data-contract-standard/latest/fundamentals/

## Graph (GR)

- GR-S21. Neo4j. "Modeling designs". Neo4j Getting Started Guide, accessed 2026. https://neo4j.com/docs/getting-started/data-modeling/modeling-designs/
- GR-S23. Neo4j. "Tutorial: Create a graph data model". Neo4j Getting Started Guide, accessed 2026. https://neo4j.com/docs/getting-started/data-modeling/guide-data-modeling/

## Synthesis (SYN)

These ids name findings of the synthesis across the 3 research reports. They have no authors or URL.

- SYN-P4. Research synthesis. Principle P4: "Give each entity a stable identity that carries no change-prone meaning". Cross-report synthesis, 2026. No URL.
- SYN-G4. Research synthesis. Gap G4: no report has a source on per-tenant layout for document or wide-column stores, beyond key prefixes. Cross-report synthesis, 2026. No URL.
