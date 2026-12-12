//! Test 54 (shapes and maps contract): `physics::stream::bench::run` stays within its frozen
//! operation-count `BUDGETS`, and reports wall time without asserting it.

use physics::stream::bench::{BUDGETS, QUERIES, run};

#[test]
fn shapes_streaming_benchmark_within_budgets() {
    let report = run().unwrap();
    for (name, time) in &report.sections {
        println!("{name}: {time:?}");
    }
    let (c, b) = (report.counts, BUDGETS);
    println!("{c:?}");
    let queries = report.sections[3].1 / QUERIES as u32;
    let visits = c.index_nodes / QUERIES;
    println!("per layer query: {visits} index nodes, {queries:?}");
    let counts = [
        ("chunks_planned", c.chunks_planned, b.chunks_planned),
        ("commands", c.commands, b.commands),
        ("pairs_tested", c.pairs_tested, b.pairs_tested),
        ("index_nodes", c.index_nodes, b.index_nodes),
        ("bytes_encoded", c.bytes_encoded, b.bytes_encoded),
        ("shapes_imported", c.shapes_imported, b.shapes_imported),
    ];
    for (name, count, budget) in counts {
        assert!(
            count <= budget,
            "{name}: {count} over its budget of {budget}"
        );
        assert!(count > 0, "{name} counted nothing");
    }
    assert_eq!(c.shapes_imported, 10_000);
    assert_eq!(report.sections.len(), 4);
}
