//! The upload gate (27 §7): a picture leaves the Mac only when cleared; with no text reader nothing is.
use std::path::Path;

pub const DIR: &str = "gate";
pub const CLEARED: &str = "cleared.txt";

/// Has the gate cleared this picture? Read from `gate/cleared.txt` in the state folder, one vault path a line.
pub fn cleared(state: &Path, file: &str) -> bool {
    std::fs::read_to_string(state.join(DIR).join(CLEARED)).is_ok_and(|t| t.lines().any(|l| l.trim() == file))
}
