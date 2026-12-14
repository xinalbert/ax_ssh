//! Shared limits for terminal input batches and paste requests.

pub const TERMINAL_INPUT_CHUNK_BYTES: usize = 16 * 1024;
pub const TERMINAL_PASTE_MAX_BYTES: usize = 4 * 1024 * 1024;
