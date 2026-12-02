//! Phase 12.3: Multithreading tests.

#[test]
fn thread_count_check() {
    // Verify that rayon is operational by checking the thread pool.
    let pool = rayon::ThreadPoolBuilder::new().build().unwrap();
    let thread_count = pool.current_num_threads();
    assert!(
        thread_count >= 1,
        "rayon should have at least 1 thread, got {thread_count}"
    );
}
