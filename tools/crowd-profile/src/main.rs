#![forbid(unsafe_code)]

#[global_allocator]
static ALLOC: &stats_alloc::StatsAlloc<std::alloc::System> = &stats_alloc::INSTRUMENTED_SYSTEM;

fn main() {
    crowd_fixture::run(Some(|| {
        let stats = ALLOC.stats();
        stats.allocations + stats.reallocations
    }));
}
