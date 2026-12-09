//! Seam S2: `Device` driving a simulated mouse through the `Transport` trait.
use radem_proto::device::{Device, DeviceError, EffectKind, Timing};
use radem_proto::device_def::builtin_devices;
use radem_proto::mock::MockMouse;
use radem_proto::report::ProtoError;

fn essential() -> (Device<MockMouse>, MockMouse) {
    let def = builtin_devices()
        .into_iter()
        .find(|d| d.pid == 0x0098)
        .unwrap();
    let mouse = MockMouse::new(&def);
    (Device::new(def, mouse.clone(), Timing::instant()), mouse)
}

#[test]
fn sets_and_reads_dpi() {
    let (mut dev, mouse) = essential();
    dev.set_dpi(1234, 800).unwrap();
    assert_eq!(mouse.state().dpi, (1234, 800));
    assert_eq!(dev.dpi().unwrap(), (1234, 800));
}

#[test]
fn rejects_dpi_outside_the_device_range_without_sending() {
    let (mut dev, mouse) = essential();
    assert!(matches!(
        dev.set_dpi(6401, 6401),
        Err(DeviceError::OutOfRange(_))
    ));
    assert!(matches!(
        dev.set_dpi(99, 400),
        Err(DeviceError::OutOfRange(_))
    ));
    assert_eq!(mouse.sent_count(), 0);
}

#[test]
fn sets_and_reads_polling_rate_in_hz() {
    let (mut dev, mouse) = essential();
    dev.set_poll_rate(500).unwrap();
    assert_eq!(mouse.state().poll_code, 0x02);
    assert_eq!(dev.poll_rate().unwrap(), 500);
    assert!(matches!(
        dev.set_poll_rate(250),
        Err(DeviceError::OutOfRange(_))
    ));
}

#[test]
fn brightness_percent_maps_like_synapse() {
    let (mut dev, mouse) = essential();
    dev.set_brightness("logo", 100).unwrap();
    assert_eq!(mouse.state().brightness(0x04), 255);
    dev.set_brightness("logo", 0).unwrap();
    assert_eq!(mouse.state().brightness(0x04), 0);
    dev.set_brightness("logo", 50).unwrap();
    assert_eq!(mouse.state().brightness(0x04), 128);
    // Observed on the real mouse: raw 2 is what Synapse displayed as "1".
    mouse.set_brightness_raw(0x04, 2);
    assert_eq!(dev.brightness("logo").unwrap(), 1);
}

#[test]
fn unknown_zone_is_an_error() {
    let (mut dev, _) = essential();
    assert!(matches!(
        dev.set_brightness("scroll", 10),
        Err(DeviceError::UnknownZone(_))
    ));
    assert!(matches!(
        dev.set_brightness("logo", 101),
        Err(DeviceError::OutOfRange(_))
    ));
}

#[test]
fn sets_effects() {
    let (mut dev, mouse) = essential();
    dev.set_effect("logo", EffectKind::Breathing).unwrap();
    assert_eq!(mouse.state().effect(0x04), Some(0x02));
    dev.set_effect("logo", EffectKind::Off).unwrap();
    assert_eq!(mouse.state().effect(0x04), Some(0x00));
    dev.set_effect("logo", EffectKind::Static).unwrap();
    assert_eq!(mouse.state().effect(0x04), Some(0x01));
}

#[test]
fn reads_firmware() {
    let (mut dev, _) = essential();
    assert_eq!(dev.firmware().unwrap(), (1, 0));
}

#[test]
fn retries_while_the_device_is_busy() {
    let (mut dev, mouse) = essential();
    mouse.reply_busy_times(3);
    dev.set_dpi(800, 800).unwrap();
    assert_eq!(mouse.state().dpi, (800, 800));
}

#[test]
fn gives_up_after_five_attempts() {
    let (mut dev, mouse) = essential();
    mouse.reply_busy_times(10);
    assert!(matches!(
        dev.set_dpi(800, 800),
        Err(DeviceError::Proto(ProtoError::Busy))
    ));
}

#[test]
fn reports_unsupported_commands_without_retrying_forever() {
    let (mut dev, mouse) = essential();
    mouse.reject_led(0x04);
    assert!(matches!(
        dev.set_brightness("logo", 5),
        Err(DeviceError::Proto(ProtoError::Failure))
    ));
}

#[test]
fn disconnect_is_reported_immediately() {
    let (mut dev, mouse) = essential();
    mouse.unplug();
    let before = mouse.sent_count();
    assert!(matches!(
        dev.dpi(),
        Err(DeviceError::Proto(ProtoError::Disconnected))
    ));
    assert_eq!(mouse.sent_count(), before, "no retries after a disconnect");
}
