// On Linux, glibc's malloc: a run is short and has many threads, and mimalloc keeps pages for each
// size on each thread, which was over half of the memory of `format`.
#[cfg(any(feature = "metrics", not(all(target_os = "linux", target_env = "gnu"))))]
#[global_allocator]
static ALLOCATOR: rsvelte_command_line::Allocator = rsvelte_command_line::Allocator;

fn main() -> std::process::ExitCode {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    share_heaps();
    rsvelte_command_line::release()
}

/// Limits glibc to a heap for each worker and one for the main thread, so that the threads that
/// only list files do not get heaps of their own.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
#[expect(unsafe_code, reason = "glibc has no other interface for this")]
fn share_heaps() {
    let workers = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    let heaps = libc::c_int::try_from(workers + 1).unwrap_or(libc::c_int::MAX);
    // SAFETY: `mallopt` takes any value, and no other thread runs yet.
    unsafe {
        libc::mallopt(libc::M_ARENA_MAX, heaps);
    }
}
