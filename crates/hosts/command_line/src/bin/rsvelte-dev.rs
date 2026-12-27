#[global_allocator]
static ALLOCATOR: rsvelte_command_line::Allocator = rsvelte_command_line::Allocator;

fn main() -> std::process::ExitCode {
    rsvelte_command_line::development()
}
