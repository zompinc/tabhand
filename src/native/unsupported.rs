//! Platforms without native input yet (macOS). `Session::begin` refuses
//! before any of the others is reached; they exist so the module compiles.

use std::time::Duration;

use super::Point;

pub fn idle() -> Duration {
    Duration::ZERO
}
pub fn locked() -> bool {
    true
}
pub fn foreground_pid() -> Option<u32> {
    None
}
pub fn pid_at(_point: Point) -> Option<u32> {
    None
}
pub fn parent_of(_pid: u32) -> Option<u32> {
    None
}
pub fn cursor() -> Option<Point> {
    None
}
pub fn move_to(_point: Point) -> bool {
    false
}
pub fn left_button(_down: bool) -> bool {
    false
}
pub fn key(_vk: u16, _down: bool) -> bool {
    false
}
pub fn type_char(_ch: char) -> bool {
    false
}
pub fn end_keys() {}
pub fn grabbed(_pointer: bool) -> Option<&'static str> {
    None
}
#[expect(
    clippy::unnecessary_wraps,
    reason = "the same signature as the Windows and X11 backends, where it can be None"
)]
pub fn unavailable() -> Option<String> {
    Some("it is only available on Windows and Linux (X11) so far.".to_owned())
}
