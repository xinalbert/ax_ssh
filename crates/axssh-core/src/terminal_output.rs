use std::time::Instant;

/// One bounded output batch crossing a transport/application boundary.
///
/// `received_at` is captured by the transport as close as practical to the
/// underlying read. The application layer may use it for presentation latency
/// and diagnostics without coupling the UI to a worker or runtime handle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TerminalOutputChunk {
    pub data: Vec<u8>,
    pub received_at: Instant,
}

impl TerminalOutputChunk {
    pub fn new(data: Vec<u8>) -> Self {
        Self {
            data,
            received_at: Instant::now(),
        }
    }

    pub fn with_received_at(data: Vec<u8>, received_at: Instant) -> Self {
        Self { data, received_at }
    }
}
