//! Typed device commands and their wire encoding.
use crate::report::Report;

const VARSTORE: u8 = 0x01;

/// Per-device protocol parameters (from the device definition).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Protocol {
    /// Transaction id for DPI, polling and lighting commands.
    pub txn_default: u8,
    /// Transaction id for firmware / device-mode commands.
    pub txn_firmware: u8,
}

/// An LED id as used by the protocol.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Led(pub u8);

impl Led {
    pub const SCROLL: Led = Led(0x01);
    pub const LOGO: Led = Led(0x04);
}

/// Polling rate supported by the classic polling command.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PollRate {
    Hz125,
    Hz500,
    Hz1000,
}

impl PollRate {
    fn code(self) -> u8 {
        match self {
            PollRate::Hz1000 => 0x01,
            PollRate::Hz500 => 0x02,
            PollRate::Hz125 => 0x08,
        }
    }

    /// Decodes the device's polling-rate code.
    pub fn from_code(code: u8) -> Option<Self> {
        match code {
            0x01 => Some(PollRate::Hz1000),
            0x02 => Some(PollRate::Hz500),
            0x08 => Some(PollRate::Hz125),
            _ => None,
        }
    }

    pub fn hz(self) -> u16 {
        match self {
            PollRate::Hz125 => 125,
            PollRate::Hz500 => 500,
            PollRate::Hz1000 => 1000,
        }
    }

    pub fn from_hz(hz: u16) -> Option<Self> {
        match hz {
            125 => Some(PollRate::Hz125),
            500 => Some(PollRate::Hz500),
            1000 => Some(PollRate::Hz1000),
            _ => None,
        }
    }
}

/// A lighting effect. Single-colour devices ignore the colour but it must still be sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    Off,
    Static([u8; 3]),
    Breathing([u8; 3]),
}

/// A typed command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    GetFirmware,
    SetDpi {
        x: u16,
        y: u16,
    },
    GetDpi,
    SetPollRate(PollRate),
    GetPollRate,
    SetBrightness {
        led: Led,
        value: u8,
    },
    GetBrightness {
        led: Led,
    },
    SetEffect {
        led: Led,
        effect: Effect,
    },
    /// Reads a button's onboard assignment (class 0x02, id 0x8C).
    GetButton {
        profile: u8,
        button: u8,
        hypershift: bool,
    },
    /// Writes a button's onboard assignment (class 0x02, id 0x0C). `function` 0x01 =
    /// mouse button (`data[0]` = button code), 0x02 = key, 0x00 = off.
    SetButton {
        profile: u8,
        button: u8,
        hypershift: bool,
        function: u8,
        size: u8,
        data: [u8; 5],
    },
}

impl Command {
    /// Builds the request report for this command.
    pub fn to_report(&self, p: &Protocol) -> Report {
        let t = p.txn_default;
        match *self {
            Command::GetFirmware => Report::new(p.txn_firmware, 0x00, 0x81, &[0, 0]),
            Command::SetDpi { x, y } => {
                let [xh, xl] = x.to_be_bytes();
                let [yh, yl] = y.to_be_bytes();
                Report::new(t, 0x04, 0x05, &[VARSTORE, xh, xl, yh, yl, 0, 0])
            }
            Command::GetDpi => Report::new(t, 0x04, 0x85, &[VARSTORE, 0, 0, 0, 0, 0, 0]),
            Command::SetPollRate(r) => Report::new(t, 0x00, 0x05, &[r.code()]),
            Command::GetPollRate => Report::new(t, 0x00, 0x85, &[0]),
            Command::SetBrightness { led, value } => {
                Report::new(t, 0x0F, 0x04, &[VARSTORE, led.0, value])
            }
            Command::GetBrightness { led } => Report::new(t, 0x0F, 0x84, &[VARSTORE, led.0, 0]),
            Command::GetButton {
                profile,
                button,
                hypershift,
            } => Report::new(
                t,
                0x02,
                0x8C,
                &[profile, button, hypershift as u8, 0, 0, 0, 0, 0, 0, 0],
            ),
            Command::SetButton {
                profile,
                button,
                hypershift,
                function,
                size,
                data,
            } => {
                let [d0, d1, d2, d3, d4] = data;
                Report::new(
                    t,
                    0x02,
                    0x0C,
                    &[
                        profile,
                        button,
                        hypershift as u8,
                        function,
                        size,
                        d0,
                        d1,
                        d2,
                        d3,
                        d4,
                    ],
                )
            }
            Command::SetEffect { led, effect } => match effect {
                Effect::Off => Report::new(t, 0x0F, 0x02, &[VARSTORE, led.0, 0x00, 0, 0, 0]),
                Effect::Static([r, g, b]) => {
                    Report::new(t, 0x0F, 0x02, &[VARSTORE, led.0, 0x01, 0, 0, 0x01, r, g, b])
                }
                Effect::Breathing([r, g, b]) => Report::new(
                    t,
                    0x0F,
                    0x02,
                    &[VARSTORE, led.0, 0x02, 0x01, 0, 0x01, r, g, b],
                ),
            },
        }
    }
}
