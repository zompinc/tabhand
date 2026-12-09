//! Platforms without native input yet. `Session::begin` refuses before any of
//! these is reached; they exist so the module compiles everywhere.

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
pub fn unicode(_unit: u16) -> bool {
    false
}
