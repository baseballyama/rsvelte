use super::with_scratch_arena;

#[test]
fn a_second_call_reuses_the_first_calls_chunk() {
    let first = with_scratch_arena(|allocator| {
        allocator.alloc_str(&"x".repeat(1 << 20));
        allocator.capacity()
    });
    let second = with_scratch_arena(|allocator| {
        assert_eq!(allocator.used_bytes(), 0);
        allocator.capacity()
    });
    assert!(first >= 1 << 20);
    assert!(
        second >= 1 << 20,
        "the reset arena kept its chunk: {second}"
    );
}

#[test]
fn a_component_fits_in_the_first_chunk() {
    // A new thread has no arena yet, so this one is new.
    let grew = std::thread::spawn(|| {
        with_scratch_arena(|allocator| {
            let before = allocator.capacity();
            for _ in 0..200 {
                allocator.alloc_str(&"x".repeat(1 << 10));
            }
            allocator.capacity() - before
        })
    });
    assert_eq!(grew.join().expect("the thread ends"), 0);
}

#[test]
fn a_nested_call_gets_its_own_arena() {
    with_scratch_arena(|outer| {
        let kept = outer.alloc_str("outer");
        with_scratch_arena(|inner| {
            assert!(!std::ptr::eq(outer, inner));
            inner.alloc_str("inner");
        });
        assert_eq!(kept, "outer");
    });
}

#[test]
fn a_build_that_fails_gives_its_arena_back() {
    let text = format!("let = ;{}", " ".repeat(1 << 20));
    let failed = crate::Tree::build(&text, |builder| {
        let whole =
            rsvelte_kernel::source::positions::Span::new(0, builder.source_text().len() as u32);
        (builder.program(whole, oxc_span::SourceType::mjs()))
            .map_err(rsvelte_kernel::diagnostics::Diagnostic::from)
    });
    failed.expect_err("the text does not parse");
    let capacity = with_scratch_arena(oxc_allocator::Allocator::capacity);
    assert!(
        capacity >= 1 << 20,
        "the failed build's arena came back: {capacity}"
    );
}
