//! Seam S1 (typed commands): each command's wire bytes match OpenRazer's documented
//! command layouts (razerchromacommon.c).
use xyz_proto::command::{Command, Effect, Led, PollRate, Protocol};

const PROTO: Protocol = Protocol {
    txn_default: 0x3F,
    txn_firmware: 0xFF,
};

/// status, txn, rem, rem, proto, size, class, id, args...
fn head(cmd: Command, n: usize) -> Vec<u8> {
    cmd.to_report(&PROTO).encode()[..n].to_vec()
}

#[test]
fn set_dpi_uses_class_04_id_05_with_big_endian_xy_and_varstore() {
    assert_eq!(
        head(Command::SetDpi { x: 1600, y: 800 }, 15),
        [0, 0x3F, 0, 0, 0, 0x07, 0x04, 0x05, 0x01, 0x06, 0x40, 0x03, 0x20, 0x00, 0x00]
    );
}

#[test]
fn get_dpi_uses_class_04_id_85() {
    assert_eq!(
        head(Command::GetDpi, 9),
        [0, 0x3F, 0, 0, 0, 0x07, 0x04, 0x85, 0x01]
    );
}

#[test]
fn polling_rates_map_to_openrazer_codes() {
    assert_eq!(
        head(Command::SetPollRate(PollRate::Hz1000), 9),
        [0, 0x3F, 0, 0, 0, 0x01, 0x00, 0x05, 0x01]
    );
    assert_eq!(head(Command::SetPollRate(PollRate::Hz500), 9)[8], 0x02);
    assert_eq!(head(Command::SetPollRate(PollRate::Hz125), 9)[8], 0x08);
    assert_eq!(
        head(Command::GetPollRate, 8),
        [0, 0x3F, 0, 0, 0, 0x01, 0x00, 0x85]
    );
}

#[test]
fn brightness_uses_extended_matrix_class() {
    assert_eq!(
        head(
            Command::SetBrightness {
                led: Led::LOGO,
                value: 0x80
            },
            11
        ),
        [0, 0x3F, 0, 0, 0, 0x03, 0x0F, 0x04, 0x01, 0x04, 0x80]
    );
    assert_eq!(
        head(Command::GetBrightness { led: Led::SCROLL }, 10),
        [0, 0x3F, 0, 0, 0, 0x03, 0x0F, 0x84, 0x01, 0x01]
    );
}

#[test]
fn effects_match_openrazer_extended_matrix_layouts() {
    let white = [0xFF, 0xFF, 0xFF];
    assert_eq!(
        head(
            Command::SetEffect {
                led: Led::LOGO,
                effect: Effect::Static(white)
            },
            17
        ),
        [
            0, 0x3F, 0, 0, 0, 0x09, 0x0F, 0x02, 0x01, 0x04, 0x01, 0x00, 0x00, 0x01, 0xFF, 0xFF,
            0xFF
        ]
    );
    assert_eq!(
        head(
            Command::SetEffect {
                led: Led::LOGO,
                effect: Effect::Breathing(white)
            },
            17
        ),
        [
            0, 0x3F, 0, 0, 0, 0x09, 0x0F, 0x02, 0x01, 0x04, 0x02, 0x01, 0x00, 0x01, 0xFF, 0xFF,
            0xFF
        ]
    );
    assert_eq!(
        head(
            Command::SetEffect {
                led: Led::LOGO,
                effect: Effect::Off
            },
            14
        ),
        [0, 0x3F, 0, 0, 0, 0x06, 0x0F, 0x02, 0x01, 0x04, 0x00, 0x00, 0x00, 0x00]
    );
}

#[test]
fn firmware_query_uses_its_own_transaction_id() {
    assert_eq!(
        head(Command::GetFirmware, 8),
        [0, 0xFF, 0, 0, 0, 0x02, 0x00, 0x81]
    );
}
