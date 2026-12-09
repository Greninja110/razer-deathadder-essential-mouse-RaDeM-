//! Seam S1: the report codec. Expected bytes come from OpenRazer's documented
//! examples (razerchromacommon.c), not from re-deriving the layout.
use radem_proto::report::Report;

/// OpenRazer comment for extended-matrix brightness:
/// "00 3f 0000 00 03 0f 04 0104b7" = status, txn, remaining, proto, size, class, id, args.
#[test]
fn encodes_extended_brightness_report_like_openrazer() {
    let bytes = Report::new(0x3F, 0x0F, 0x04, &[0x01, 0x04, 0xB7]).encode();

    assert_eq!(bytes.len(), 90);
    assert_eq!(
        &bytes[..11],
        &[0x00, 0x3F, 0x00, 0x00, 0x00, 0x03, 0x0F, 0x04, 0x01, 0x04, 0xB7]
    );
    assert!(
        bytes[11..88].iter().all(|&b| b == 0),
        "unused argument bytes must be zero"
    );
    // Worked example: CRC = XOR of bytes 2..=87 = 03^0F^04^01^04^B7 = 0xBA
    assert_eq!(bytes[88], 0xBA);
    assert_eq!(bytes[89], 0x00);
}

use radem_proto::report::{ProtoError, Reply};

/// A device reply to "get logo brightness": status 0x02 (success), echoing class 0x0F id 0x84,
/// args = varstore, led, brightness.
fn brightness_reply(status: u8) -> [u8; 90] {
    let mut b = [0u8; 90];
    b[..11].copy_from_slice(&[
        status, 0x3F, 0x00, 0x00, 0x00, 0x03, 0x0F, 0x84, 0x01, 0x04, 0xFF,
    ]);
    b
}

#[test]
fn decodes_successful_reply_arguments() {
    let request = Report::new(0x3F, 0x0F, 0x84, &[0x01, 0x04, 0x00]);
    let reply: Reply = request.parse_reply(&brightness_reply(0x02)).unwrap();
    assert_eq!(reply.args(), &[0x01, 0x04, 0xFF]);
}

#[test]
fn maps_failure_statuses_to_typed_errors() {
    let request = Report::new(0x3F, 0x0F, 0x84, &[0x01, 0x04, 0x00]);
    assert_eq!(
        request.parse_reply(&brightness_reply(0x01)),
        Err(ProtoError::Busy)
    );
    assert_eq!(
        request.parse_reply(&brightness_reply(0x03)),
        Err(ProtoError::Failure)
    );
    assert_eq!(
        request.parse_reply(&brightness_reply(0x04)),
        Err(ProtoError::Timeout)
    );
    assert_eq!(
        request.parse_reply(&brightness_reply(0x05)),
        Err(ProtoError::NotSupported)
    );
    assert_eq!(
        request.parse_reply(&brightness_reply(0x00)),
        Err(ProtoError::NoReply)
    );
}

#[test]
fn rejects_reply_for_a_different_command() {
    let request = Report::new(0x3F, 0x04, 0x85, &[0x01]); // get DPI
    assert_eq!(
        request.parse_reply(&brightness_reply(0x02)),
        Err(ProtoError::Mismatch)
    );
}

#[test]
fn rejects_short_buffers() {
    let request = Report::new(0x3F, 0x0F, 0x84, &[]);
    assert_eq!(
        request.parse_reply(&[0x02; 10]),
        Err(ProtoError::BadLength(10))
    );
}
