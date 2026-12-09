//! The 90-byte Razer feature report.
//!
//! Layout (offsets): 0 status · 1 transaction id · 2-3 remaining packets (BE) ·
//! 4 protocol type · 5 data size · 6 command class · 7 command id ·
//! 8..88 arguments (80) · 88 CRC (XOR of bytes 2..=87) · 89 reserved.

/// Length of a Razer report, excluding the HID report-ID byte.
pub const REPORT_LEN: usize = 90;
/// Maximum number of argument bytes.
pub const MAX_ARGS: usize = 80;

/// A request (host → device) report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub transaction_id: u8,
    pub class: u8,
    pub id: u8,
    pub args: Vec<u8>,
}

impl Report {
    /// Builds a request. Panics if `args` is longer than [`MAX_ARGS`] (a programming error).
    pub fn new(transaction_id: u8, class: u8, id: u8, args: &[u8]) -> Self {
        assert!(
            args.len() <= MAX_ARGS,
            "razer report args exceed {MAX_ARGS} bytes"
        );
        Self {
            transaction_id,
            class,
            id,
            args: args.to_vec(),
        }
    }

    /// Serialises to the 90-byte wire format, including the CRC.
    pub fn encode(&self) -> [u8; REPORT_LEN] {
        let mut b = [0u8; REPORT_LEN];
        b[1] = self.transaction_id;
        b[5] = self.args.len() as u8;
        b[6] = self.class;
        b[7] = self.id;
        b[8..8 + self.args.len()].copy_from_slice(&self.args);
        b[88] = crc(&b);
        b
    }
}

/// Errors produced while talking to a device.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ProtoError {
    #[error("device is busy")]
    Busy,
    #[error("device reported failure")]
    Failure,
    #[error("device timed out")]
    Timeout,
    #[error("command not supported by device")]
    NotSupported,
    #[error("device did not answer the command")]
    NoReply,
    #[error("reply belongs to a different command")]
    Mismatch,
    #[error("reply has {0} bytes, expected 90")]
    BadLength(usize),
    #[error("device disconnected")]
    Disconnected,
    #[error("I/O error: {0}")]
    Io(String),
}

/// A successful device reply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reply {
    args: Vec<u8>,
}

impl Reply {
    /// The reply's argument bytes (length = the reply's data-size field).
    pub fn args(&self) -> &[u8] {
        &self.args
    }
}

impl Report {
    /// Validates a device reply to this request and extracts its arguments.
    pub fn parse_reply(&self, bytes: &[u8]) -> Result<Reply, ProtoError> {
        if bytes.len() != REPORT_LEN {
            return Err(ProtoError::BadLength(bytes.len()));
        }
        match bytes[0] {
            0x02 => {}
            0x01 => return Err(ProtoError::Busy),
            0x03 => return Err(ProtoError::Failure),
            0x04 => return Err(ProtoError::Timeout),
            0x05 => return Err(ProtoError::NotSupported),
            _ => return Err(ProtoError::NoReply),
        }
        if bytes[6] != self.class || (bytes[7] & 0x7F) != (self.id & 0x7F) {
            return Err(ProtoError::Mismatch);
        }
        let size = (bytes[5] as usize).min(MAX_ARGS);
        Ok(Reply {
            args: bytes[8..8 + size].to_vec(),
        })
    }
}

/// XOR of bytes 2..=87.
fn crc(b: &[u8; REPORT_LEN]) -> u8 {
    b[2..88].iter().fold(0, |acc, x| acc ^ x)
}
