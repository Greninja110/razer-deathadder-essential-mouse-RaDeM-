//! Transports move raw 90-byte reports to and from a device.
use crate::report::{ProtoError, REPORT_LEN};

/// A raw feature-report channel to one device interface.
pub trait Transport: Send {
    /// Sends one 90-byte request (the HID report-ID byte is added by the transport).
    fn send(&mut self, report: &[u8; REPORT_LEN]) -> Result<(), ProtoError>;
    /// Reads the 90-byte reply.
    fn receive(&mut self) -> Result<[u8; REPORT_LEN], ProtoError>;
}

#[cfg(feature = "hid")]
pub mod hid {
    //! hidapi-backed transport.
    use super::*;
    use hidapi::{HidApi, HidDevice};

    /// Razer USB vendor id.
    pub const RAZER_VID: u16 = 0x1532;

    /// One HID interface/collection of a Razer device.
    #[derive(Debug, Clone)]
    pub struct InterfaceInfo {
        pub path: String,
        pub vid: u16,
        pub pid: u16,
        pub interface: i32,
        pub usage_page: u16,
        pub usage: u16,
        pub product: String,
    }

    /// Lists every HID collection with the Razer vendor id.
    pub fn enumerate(api: &HidApi) -> Vec<InterfaceInfo> {
        api.device_list()
            .filter(|d| d.vendor_id() == RAZER_VID)
            .map(|d| InterfaceInfo {
                path: d.path().to_string_lossy().into_owned(),
                vid: d.vendor_id(),
                pid: d.product_id(),
                interface: d.interface_number(),
                usage_page: d.usage_page(),
                usage: d.usage(),
                product: d.product_string().unwrap_or_default().to_string(),
            })
            .collect()
    }

    /// Finds the control collection of the first connected device that has a definition,
    /// and opens it.
    pub fn open_first(
        api: &HidApi,
        defs: &[crate::device_def::DeviceDef],
    ) -> Option<(crate::device_def::DeviceDef, HidTransport)> {
        for i in enumerate(api) {
            let Some(def) = defs.iter().find(|d| d.vid == i.vid && d.pid == i.pid) else {
                continue;
            };
            let p = &def.protocol;
            if i.interface == p.interface && i.usage_page == p.usage_page && i.usage == p.usage {
                if let Ok(t) = HidTransport::open(api, &i.path) {
                    return Some((def.clone(), t));
                }
            }
        }
        None
    }

    /// Feature-report transport over one HID collection.
    pub struct HidTransport {
        dev: HidDevice,
    }

    impl HidTransport {
        pub fn open(api: &HidApi, path: &str) -> Result<Self, ProtoError> {
            let c = std::ffi::CString::new(path).map_err(|e| ProtoError::Io(e.to_string()))?;
            let dev = api
                .open_path(&c)
                .map_err(|e| ProtoError::Io(e.to_string()))?;
            Ok(Self { dev })
        }
    }

    fn io(e: hidapi::HidError) -> ProtoError {
        ProtoError::Io(e.to_string())
    }

    impl Transport for HidTransport {
        fn send(&mut self, report: &[u8; REPORT_LEN]) -> Result<(), ProtoError> {
            let mut buf = [0u8; REPORT_LEN + 1];
            buf[1..].copy_from_slice(report);
            self.dev.send_feature_report(&buf).map_err(io)
        }

        fn receive(&mut self) -> Result<[u8; REPORT_LEN], ProtoError> {
            let mut buf = [0u8; REPORT_LEN + 1];
            let n = self.dev.get_feature_report(&mut buf).map_err(io)?;
            if n < REPORT_LEN {
                return Err(ProtoError::BadLength(n));
            }
            // hidapi includes the report-id byte in the buffer.
            let mut out = [0u8; REPORT_LEN];
            out.copy_from_slice(&buf[1..=REPORT_LEN]);
            Ok(out)
        }
    }
}

impl<T: Transport + ?Sized> Transport for Box<T> {
    fn send(&mut self, report: &[u8; REPORT_LEN]) -> Result<(), ProtoError> {
        (**self).send(report)
    }
    fn receive(&mut self) -> Result<[u8; REPORT_LEN], ProtoError> {
        (**self).receive()
    }
}
