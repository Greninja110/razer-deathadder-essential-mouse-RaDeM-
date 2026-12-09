//! Low-level output events and the injector that performs them.
use radem_core::macros::MacroMouseButton;
use std::sync::{Arc, Mutex};

/// One synthetic input event (or OS action).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Out {
    Key {
        key: String,
        down: bool,
    },
    Button {
        button: MacroMouseButton,
        down: bool,
    },
    /// Wheel notches; positive = up / right.
    Wheel {
        notches: i32,
        horizontal: bool,
    },
    Text(String),
    MoveBy {
        dx: i32,
        dy: i32,
    },
    MoveTo {
        x: i32,
        y: i32,
    },
    Launch {
        target: String,
        args: Vec<String>,
    },
    Lock,
}

impl Out {
    /// The event that undoes a held press, if this is one.
    pub fn release(&self) -> Option<Out> {
        match self {
            Out::Key { key, down: true } => Some(Out::Key {
                key: key.clone(),
                down: false,
            }),
            Out::Button { button, down: true } => Some(Out::Button {
                button: *button,
                down: false,
            }),
            _ => None,
        }
    }
}

/// Performs output events (SendInput on Windows; a recorder in tests).
pub trait Injector: Send {
    fn send(&mut self, out: &Out);
}

/// Records everything it is asked to send. Clones share the log.
#[derive(Clone, Default)]
pub struct FakeInjector(Arc<Mutex<Vec<Out>>>);

impl FakeInjector {
    pub fn take(&self) -> Vec<Out> {
        std::mem::take(&mut *self.0.lock().unwrap())
    }
    pub fn len(&self) -> usize {
        self.0.lock().unwrap().len()
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl Injector for FakeInjector {
    fn send(&mut self, out: &Out) {
        self.0.lock().unwrap().push(out.clone());
    }
}
