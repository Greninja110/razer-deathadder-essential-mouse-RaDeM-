//! Turns captured input into macro steps.
use radem_core::macros::{MacroMouseButton, Step};

#[derive(Default)]
pub struct Recorder {
    active: bool,
    steps: Vec<Step>,
    last_ms: Option<u64>,
}

impl Recorder {
    pub fn start(&mut self) {
        *self = Self {
            active: true,
            ..Default::default()
        };
    }
    pub fn is_active(&self) -> bool {
        self.active
    }
    fn push(&mut self, step: Step, t_ms: u64) -> Option<Step> {
        if !self.active {
            return None;
        }
        if let Some(last) = self.last_ms {
            let d = t_ms.saturating_sub(last);
            if d > 0 {
                self.steps.push(Step::Delay(d.min(60_000) as u32));
            }
        }
        self.last_ms = Some(t_ms);
        self.steps.push(step.clone());
        Some(step)
    }
    pub fn key(&mut self, key: &str, down: bool, t_ms: u64) -> Option<Step> {
        let s = if down {
            Step::KeyDown(key.into())
        } else {
            Step::KeyUp(key.into())
        };
        self.push(s, t_ms)
    }
    pub fn button(&mut self, b: MacroMouseButton, down: bool, t_ms: u64) -> Option<Step> {
        let s = if down {
            Step::MouseDown(b)
        } else {
            Step::MouseUp(b)
        };
        self.push(s, t_ms)
    }
    pub fn stop(&mut self) -> Vec<Step> {
        self.active = false;
        self.last_ms = None;
        std::mem::take(&mut self.steps)
    }
}
