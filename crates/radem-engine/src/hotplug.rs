//! Finds, opens and tracks the mouse. Runs on the engine thread.
use crate::engine::{Engine, Input};
use hidapi::HidApi;
use radem_proto::device_def::DeviceDef;
use radem_proto::transport::hid::{enumerate, HidTransport};

pub struct Hotplug {
    api: Option<HidApi>,
    defs: Vec<DeviceDef>,
    path: Option<String>,
}

impl Hotplug {
    pub fn new(defs: Vec<DeviceDef>) -> Self {
        Self {
            api: None,
            defs,
            path: None,
        }
    }

    /// Re-enumerates HID devices and connects/disconnects the engine's device.
    pub fn scan(&mut self, engine: &mut Engine) {
        if self.api.is_none() {
            match HidApi::new() {
                Ok(a) => self.api = Some(a),
                Err(e) => {
                    tracing::error!("hidapi init: {e}");
                    return;
                }
            }
        }
        let api = self.api.as_mut().expect("initialised");
        if let Err(e) = api.refresh_devices() {
            tracing::warn!("hid refresh: {e}");
        }
        let present = enumerate(api);

        if let Some(path) = &self.path {
            let still_there = present.iter().any(|i| &i.path == path);
            if !still_there {
                tracing::info!("device removed");
                self.path = None;
                let _ = engine.handle(Input::DeviceDisconnected);
            } else if engine.status().connected {
                return;
            } else {
                // The engine dropped the device after an I/O error: reopen it.
                self.path = None;
            }
        }

        for i in &present {
            let Some(def) = self.defs.iter().find(|d| d.vid == i.vid && d.pid == i.pid) else {
                continue;
            };
            let p = &def.protocol;
            if i.interface != p.interface || i.usage_page != p.usage_page || i.usage != p.usage {
                continue;
            }
            match HidTransport::open(api, &i.path) {
                Ok(t) => {
                    tracing::info!(device = %def.name, "device connected");
                    self.path = Some(i.path.clone());
                    if let Err(e) = engine.handle(Input::DeviceConnected {
                        def: Box::new(def.clone()),
                        transport: Box::new(t),
                    }) {
                        tracing::warn!("applying profile: {e}");
                    }
                    return;
                }
                Err(e) => tracing::warn!(device = %def.name, "open failed: {e}"),
            }
        }
    }
}
