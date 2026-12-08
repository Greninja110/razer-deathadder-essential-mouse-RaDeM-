//! A typed, validated handle to one physical device.
use crate::command::{Command, Effect, Protocol};
use crate::device_def::DeviceDef;
use crate::report::{ProtoError, Reply};
use crate::transport::Transport;
use std::time::Duration;

/// Timing of the request/reply exchange.
#[derive(Debug, Clone, Copy)]
pub struct Timing {
    /// Wait between sending a request and reading the reply.
    pub reply_wait: Duration,
    /// Wait before retrying a busy/garbled exchange.
    pub retry_wait: Duration,
    /// Maximum attempts per command.
    pub attempts: u32,
}

impl Timing {
    /// Real hardware timing (OpenRazer waits ~600 µs; retries every 10 ms, 5 attempts).
    pub fn hardware() -> Self {
        Self {
            reply_wait: Duration::from_micros(800),
            retry_wait: Duration::from_millis(10),
            attempts: 5,
        }
    }
    /// No waiting, for tests.
    pub fn instant() -> Self {
        Self {
            reply_wait: Duration::ZERO,
            retry_wait: Duration::ZERO,
            attempts: 5,
        }
    }
}

/// Lighting effect kinds (colour is implied for single-colour devices).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EffectKind {
    Off,
    Static,
    Breathing,
}

impl EffectKind {
    pub fn name(self) -> &'static str {
        match self {
            EffectKind::Off => "off",
            EffectKind::Static => "static",
            EffectKind::Breathing => "breathing",
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum DeviceError {
    #[error("value out of range: {0}")]
    OutOfRange(String),
    #[error("unknown lighting zone: {0}")]
    UnknownZone(String),
    #[error("not supported by this device: {0}")]
    Unsupported(String),
    #[error(transparent)]
    Proto(#[from] ProtoError),
}

/// Converts 0–100 % to the device's 0–255 brightness.
pub fn percent_to_raw(pct: u8) -> u8 {
    ((pct as u32 * 255 + 50) / 100) as u8
}

/// Converts the device's 0–255 brightness to 0–100 %.
pub fn raw_to_percent(raw: u8) -> u8 {
    ((raw as u32 * 100 + 127) / 255) as u8
}

pub struct Device<T: Transport> {
    def: DeviceDef,
    proto: Protocol,
    transport: T,
    timing: Timing,
}

impl<T: Transport> Device<T> {
    pub fn new(def: DeviceDef, transport: T, timing: Timing) -> Self {
        let proto = def.protocol.txn.to_protocol();
        Self {
            def,
            proto,
            transport,
            timing,
        }
    }

    pub fn def(&self) -> &DeviceDef {
        &self.def
    }

    fn exchange(&mut self, cmd: Command) -> Result<Reply, DeviceError> {
        let report = cmd.to_report(&self.proto);
        let bytes = report.encode();
        let mut last = ProtoError::NoReply;
        for attempt in 0..self.timing.attempts.max(1) {
            if attempt > 0 {
                std::thread::sleep(self.timing.retry_wait);
            }
            self.transport.send(&bytes)?;
            std::thread::sleep(self.timing.reply_wait);
            let reply = self.transport.receive()?;
            match report.parse_reply(&reply) {
                Ok(r) => return Ok(r),
                Err(e @ (ProtoError::Failure | ProtoError::NotSupported)) => return Err(e.into()),
                Err(e) => last = e,
            }
        }
        Err(last.into())
    }

    fn zone_led(&self, zone: &str) -> Result<crate::command::Led, DeviceError> {
        self.def
            .lighting
            .zones
            .iter()
            .find(|z| z.id == zone)
            .map(|z| z.led)
            .ok_or_else(|| DeviceError::UnknownZone(zone.to_string()))
    }

    pub fn firmware(&mut self) -> Result<(u8, u8), DeviceError> {
        let r = self.exchange(Command::GetFirmware)?;
        Ok((r.args()[0], r.args()[1]))
    }

    pub fn set_dpi(&mut self, x: u16, y: u16) -> Result<(), DeviceError> {
        let r = &self.def.dpi;
        for v in [x, y] {
            if v < r.min || v > r.max {
                return Err(DeviceError::OutOfRange(format!(
                    "DPI {v} not in {}..={}",
                    r.min, r.max
                )));
            }
        }
        self.exchange(Command::SetDpi { x, y }).map(drop)
    }

    pub fn dpi(&mut self) -> Result<(u16, u16), DeviceError> {
        let r = self.exchange(Command::GetDpi)?;
        let a = r.args();
        if a.len() < 5 {
            return Err(ProtoError::BadLength(a.len()).into());
        }
        Ok((
            u16::from_be_bytes([a[1], a[2]]),
            u16::from_be_bytes([a[3], a[4]]),
        ))
    }

    pub fn set_poll_rate(&mut self, hz: u16) -> Result<(), DeviceError> {
        let rate = crate::command::PollRate::from_hz(hz)
            .filter(|_| self.def.polling_rates.contains(&hz))
            .ok_or_else(|| DeviceError::OutOfRange(format!("polling rate {hz} Hz")))?;
        self.exchange(Command::SetPollRate(rate)).map(drop)
    }

    pub fn poll_rate(&mut self) -> Result<u16, DeviceError> {
        let r = self.exchange(Command::GetPollRate)?;
        crate::command::PollRate::from_code(r.args().first().copied().unwrap_or(0))
            .map(|p| p.hz())
            .ok_or(DeviceError::Proto(ProtoError::Failure))
    }

    /// Sets brightness in percent (0–100).
    pub fn set_brightness(&mut self, zone: &str, pct: u8) -> Result<(), DeviceError> {
        let led = self.zone_led(zone)?;
        if pct > 100 {
            return Err(DeviceError::OutOfRange(format!("brightness {pct}%")));
        }
        self.exchange(Command::SetBrightness {
            led,
            value: percent_to_raw(pct),
        })
        .map(drop)
    }

    /// Reads brightness in percent (0–100).
    pub fn brightness(&mut self, zone: &str) -> Result<u8, DeviceError> {
        let led = self.zone_led(zone)?;
        let r = self.exchange(Command::GetBrightness { led })?;
        Ok(raw_to_percent(r.args().get(2).copied().unwrap_or(0)))
    }

    pub fn set_effect(&mut self, zone: &str, kind: EffectKind) -> Result<(), DeviceError> {
        let led = self.zone_led(zone)?;
        if !self.def.lighting.effects.iter().any(|e| e == kind.name()) {
            return Err(DeviceError::Unsupported(format!("effect {}", kind.name())));
        }
        let white = [0xFF; 3];
        let effect = match kind {
            EffectKind::Off => Effect::Off,
            EffectKind::Static => Effect::Static(white),
            EffectKind::Breathing => Effect::Breathing(white),
        };
        self.exchange(Command::SetEffect { led, effect }).map(drop)
    }
}
