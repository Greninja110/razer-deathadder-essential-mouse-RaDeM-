//! A simulated Razer mouse implementing [`Transport`], for tests across the workspace.
//! Clones share state, so a test can keep a handle while the code under test owns another.
use crate::device_def::DeviceDef;
use crate::report::{ProtoError, REPORT_LEN};
use crate::transport::Transport;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

/// Observable state of the simulated mouse.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MockState {
    pub dpi: (u16, u16),
    pub poll_code: u8,
    leds: HashMap<u8, (u8, Option<u8>)>,
}

impl MockState {
    pub fn brightness(&self, led: u8) -> u8 {
        self.leds.get(&led).map(|l| l.0).unwrap_or(0)
    }
    pub fn effect(&self, led: u8) -> Option<u8> {
        self.leds.get(&led).and_then(|l| l.1)
    }
}

#[derive(Debug)]
struct Inner {
    state: MockState,
    busy_remaining: u32,
    rejected_leds: HashSet<u8>,
    unplugged: bool,
    sent: usize,
    pending: Option<[u8; REPORT_LEN]>,
    log: Vec<[u8; REPORT_LEN]>,
}

#[derive(Debug, Clone)]
pub struct MockMouse(Arc<Mutex<Inner>>);

impl MockMouse {
    /// A powered-on mouse in its factory state (800 DPI, 500 Hz, LEDs at full static).
    pub fn new(def: &DeviceDef) -> Self {
        let leds = def
            .lighting
            .zones
            .iter()
            .map(|z| (z.led.0, (255, Some(0x01))))
            .collect();
        Self(Arc::new(Mutex::new(Inner {
            state: MockState {
                dpi: (800, 800),
                poll_code: 0x02,
                leds,
            },
            busy_remaining: 0,
            rejected_leds: HashSet::new(),
            unplugged: false,
            sent: 0,
            pending: None,
            log: Vec::new(),
        })))
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn state(&self) -> MockState {
        self.lock().state.clone()
    }
    /// Number of reports successfully sent to the mouse.
    pub fn sent_count(&self) -> usize {
        self.lock().sent
    }
    /// Every report received, in order.
    pub fn sent_reports(&self) -> Vec<[u8; REPORT_LEN]> {
        self.lock().log.clone()
    }
    pub fn clear_log(&self) {
        let mut i = self.lock();
        i.log.clear();
        i.sent = 0;
    }
    pub fn reply_busy_times(&self, n: u32) {
        self.lock().busy_remaining = n;
    }
    pub fn reject_led(&self, led: u8) {
        self.lock().rejected_leds.insert(led);
    }
    pub fn set_brightness_raw(&self, led: u8, v: u8) {
        self.lock().state.leds.entry(led).or_insert((0, None)).0 = v;
    }
    pub fn unplug(&self) {
        self.lock().unplugged = true;
    }
    /// Re-plugging resets volatile settings, like the real (memory-less) device.
    pub fn replug(&self) {
        let mut i = self.lock();
        i.unplugged = false;
        i.state.dpi = (800, 800);
        i.state.poll_code = 0x02;
        for l in i.state.leds.values_mut() {
            *l = (255, Some(0x01));
        }
    }
    pub fn is_plugged(&self) -> bool {
        !self.lock().unplugged
    }
}

impl Transport for MockMouse {
    fn send(&mut self, report: &[u8; REPORT_LEN]) -> Result<(), ProtoError> {
        let mut i = self.lock();
        if i.unplugged {
            return Err(ProtoError::Disconnected);
        }
        i.sent += 1;
        i.log.push(*report);
        let mut r = *report;
        if i.busy_remaining > 0 {
            i.busy_remaining -= 1;
            r[0] = 0x01;
            i.pending = Some(r);
            return Ok(());
        }
        let a = 8;
        let ok = match (r[6], r[7]) {
            (0x00, 0x81) => {
                r[a] = 1;
                r[a + 1] = 0;
                true
            }
            (0x04, 0x05) => {
                i.state.dpi = (
                    u16::from_be_bytes([r[a + 1], r[a + 2]]),
                    u16::from_be_bytes([r[a + 3], r[a + 4]]),
                );
                true
            }
            (0x04, 0x85) => {
                let (x, y) = i.state.dpi;
                r[a + 1..a + 3].copy_from_slice(&x.to_be_bytes());
                r[a + 3..a + 5].copy_from_slice(&y.to_be_bytes());
                true
            }
            (0x00, 0x05) => {
                i.state.poll_code = r[a];
                true
            }
            (0x00, 0x85) => {
                r[a] = i.state.poll_code;
                true
            }
            (0x0F, id @ (0x04 | 0x84 | 0x02)) => {
                let led = r[a + 1];
                if i.rejected_leds.contains(&led) || !i.state.leds.contains_key(&led) {
                    r[0] = 0x03;
                    i.pending = Some(r);
                    return Ok(());
                }
                let entry = i.state.leds.get_mut(&led).expect("checked");
                match id {
                    0x04 => entry.0 = r[a + 2],
                    0x84 => r[a + 2] = entry.0,
                    _ => entry.1 = Some(r[a + 2]),
                }
                true
            }
            _ => false,
        };
        r[0] = if ok { 0x02 } else { 0x05 };
        i.pending = Some(r);
        Ok(())
    }

    fn receive(&mut self) -> Result<[u8; REPORT_LEN], ProtoError> {
        let mut i = self.lock();
        if i.unplugged {
            return Err(ProtoError::Disconnected);
        }
        Ok(i.pending.take().unwrap_or([0u8; REPORT_LEN]))
    }
}
