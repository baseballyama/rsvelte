/// Whether a worker of `pool` can run a task over a text of `len` bytes without a new segment.
fn room_for(pool: rayon::ThreadPoolBuilder, len: usize) -> bool {
    let pool = pool.build().expect("thread pool");
    pool.install(|| stacker::remaining_stack().expect("stack bounds") >= super::need(len))
}

#[test]
fn a_worker_has_room_for_a_large_document() {
    let len = 8 << 10;
    assert!(room_for(super::pool(Some(1)), len));
    assert!(room_for(super::pool(None), len));
    // With rayon's default stack, the same document needs a segment.
    let default = rayon::ThreadPoolBuilder::new()
        .num_threads(1)
        .stack_size(2 << 20);
    assert!(!room_for(default, len));
}

#[test]
fn zero_threads_is_one_per_core() {
    let cores = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    let pool = super::pool(Some(0)).build().expect("thread pool");
    assert_eq!(pool.current_num_threads(), cores);
    let pool = super::pool(Some(3)).build().expect("thread pool");
    assert_eq!(pool.current_num_threads(), 3);
}
