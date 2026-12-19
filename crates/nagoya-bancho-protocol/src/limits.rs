//! Configurable size limits bounding all allocation driven by wire data.

/// Limits applied while decoding untrusted input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DecodeLimits {
    /// Maximum payload size of a single packet, in bytes.
    pub max_packet_size: usize,
    /// Maximum byte length of a single string.
    pub max_string_size: usize,
    /// Maximum number of elements in a length-prefixed list.
    pub max_list_len: usize,
    /// Maximum number of packets decoded from a single buffer.
    pub max_packets_per_buffer: usize,
}

impl Default for DecodeLimits {
    fn default() -> Self {
        Self {
            max_packet_size: 64 * 1024,
            max_string_size: 4 * 1024,
            max_list_len: 4 * 1024,
            max_packets_per_buffer: 4 * 1024,
        }
    }
}

/// Limits applied while encoding outgoing data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EncodeLimits {
    /// Maximum payload size of a single packet, in bytes.
    pub max_packet_size: usize,
    /// Maximum byte length of a single string.
    pub max_string_size: usize,
    /// Maximum number of elements in a length-prefixed list.
    pub max_list_len: usize,
    /// Maximum total bytes accumulated in one output buffer.
    pub max_buffer_size: usize,
}

impl Default for EncodeLimits {
    fn default() -> Self {
        Self {
            max_packet_size: 64 * 1024,
            max_string_size: 4 * 1024,
            max_list_len: 4 * 1024,
            max_buffer_size: 1024 * 1024,
        }
    }
}
