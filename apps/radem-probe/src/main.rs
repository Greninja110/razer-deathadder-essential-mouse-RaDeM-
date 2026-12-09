//! radem-probe: read-only by default. `--write` also tests DPI/lighting writes and restores them.
//! `--read-buttons` lists onboard button assignments; `--reset-buttons` restores the
//! wheel click and side buttons to plain mouse buttons (writes to the mouse).
use radem_proto::command::{Command, Effect, Led, PollRate, Protocol};
use radem_proto::report::{ProtoError, Reply};
use radem_proto::transport::hid::{enumerate, HidTransport};
use radem_proto::transport::Transport;
use std::{thread, time::Duration};

const TXNS: [u8; 3] = [0x3F, 0x1F, 0xFF];

fn exchange(t: &mut dyn Transport, cmd: Command, p: &Protocol) -> Result<Reply, ProtoError> {
    let report = cmd.to_report(p);
    let mut last = ProtoError::NoReply;
    for _ in 0..5 {
        t.send(&report.encode())?;
        thread::sleep(Duration::from_micros(800));
        let bytes = t.receive()?;
        match report.parse_reply(&bytes) {
            Ok(r) => return Ok(r),
            Err(ProtoError::Busy) => thread::sleep(Duration::from_millis(10)),
            Err(e) => {
                last = e;
                thread::sleep(Duration::from_millis(10));
            }
        }
    }
    Err(last)
}

fn hex(b: &[u8]) -> String {
    b.iter()
        .map(|x| format!("{x:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let write = args.iter().any(|a| a == "--write");
    // `--logo-brightness N` (0-255): set static logo lighting at brightness N and exit.
    let set_brightness: Option<u8> = args
        .iter()
        .position(|a| a == "--logo-brightness")
        .and_then(|i| args.get(i + 1))
        .and_then(|v| v.parse().ok());
    println!(
        "{} probe {}  (write tests: {})",
        radem_brand::NAME,
        radem_brand::VERSION,
        write
    );
    let api = hidapi::HidApi::new().expect("hidapi init failed");
    if args.iter().any(|a| a == "--device-test") {
        device_test(&api);
        return;
    }
    let ifaces = enumerate(&api);
    if ifaces.is_empty() {
        println!("No Razer (VID 1532) HID interfaces found.");
        return;
    }
    println!("\n== Razer HID collections ==");
    for i in &ifaces {
        println!(
            "pid={:04X} if={} usage_page={:04X} usage={:04X} product={:?}\n   path={}",
            i.pid, i.interface, i.usage_page, i.usage, i.product, i.path
        );
    }

    println!("\n== Feature-report test per collection (GetFirmware, txn 0xFF) ==");
    let mut control = None;
    for i in &ifaces {
        let res = HidTransport::open(&api, &i.path).and_then(|mut t| {
            exchange(
                &mut t,
                Command::GetFirmware,
                &Protocol {
                    txn_default: 0x3F,
                    txn_firmware: 0xFF,
                },
            )
        });
        match &res {
            Ok(r) => println!(
                "OK   if={} usage={:04X}/{:04X} firmware v{}.{}",
                i.interface,
                i.usage_page,
                i.usage,
                r.args()[0],
                r.args()[1]
            ),
            Err(e) => println!(
                "FAIL if={} usage={:04X}/{:04X}: {e}",
                i.interface, i.usage_page, i.usage
            ),
        }
        if res.is_ok() && control.is_none() {
            control = Some(i.clone());
        }
    }
    let Some(ctl) = control else {
        println!("\nNo collection answered. Is another program (Synapse) holding the device?");
        return;
    };
    println!(
        "\nControl collection: if={} usage={:04X}/{:04X}",
        ctl.interface, ctl.usage_page, ctl.usage
    );
    let mut t = HidTransport::open(&api, &ctl.path).expect("reopen");

    println!("\n== Transaction-id discovery (read commands) ==");
    let reads: [(&str, Command); 4] = [
        ("GetDpi", Command::GetDpi),
        ("GetPollRate", Command::GetPollRate),
        (
            "GetBrightness logo",
            Command::GetBrightness { led: Led::LOGO },
        ),
        (
            "GetBrightness scroll",
            Command::GetBrightness { led: Led::SCROLL },
        ),
    ];
    let mut working_txn = None;
    for (name, cmd) in reads {
        for txn in TXNS {
            let p = Protocol {
                txn_default: txn,
                txn_firmware: 0xFF,
            };
            match exchange(&mut t, cmd, &p) {
                Ok(r) => {
                    println!("OK   {name:<22} txn={txn:02X} args={}", hex(r.args()));
                    if name == "GetDpi" && working_txn.is_none() {
                        working_txn = Some(txn);
                    }
                }
                Err(e) => println!("FAIL {name:<22} txn={txn:02X}: {e}"),
            }
        }
    }

    let Some(txn) = working_txn else { return };
    let p = Protocol {
        txn_default: txn,
        txn_firmware: 0xFF,
    };
    // Onboard button assignments (class 0x02). Factory: function 0x01 (mouse button)
    // with the button's own code. Ids: 1 left, 2 right, 3 middle, 4 back, 5 forward,
    // 9/10 wheel up/down.
    const BUTTONS: [(u8, &str); 7] = [
        (1, "left"),
        (2, "right"),
        (3, "middle"),
        (4, "back"),
        (5, "forward"),
        (9, "wheelUp"),
        (10, "wheelDown"),
    ];
    let read_buttons = |t: &mut dyn Transport| {
        for profile in [0u8, 1] {
            for hs in [false, true] {
                for (id, name) in BUTTONS {
                    let cmd = Command::GetButton {
                        profile,
                        button: id,
                        hypershift: hs,
                    };
                    match exchange(t, cmd, &p) {
                        Ok(r) => {
                            let a = r.args();
                            let fact = a.get(3) == Some(&1) && a.get(5) == Some(&id);
                            println!(
                                "OK   profile={profile} layer={} {name:<9} fn={:02X} size={:02X} data={}{}",
                                if hs { "hyper" } else { "std  " },
                                a.get(3).copied().unwrap_or(0),
                                a.get(4).copied().unwrap_or(0),
                                hex(&a[5.min(a.len())..10.min(a.len())]),
                                if fact { "  (factory)" } else { "" }
                            );
                        }
                        Err(e) => println!(
                            "--   profile={profile} layer={} {name:<9} {e}",
                            if hs { "hyper" } else { "std  " }
                        ),
                    }
                }
            }
        }
    };
    if args.iter().any(|a| a == "--read-buttons") {
        println!("\n== Onboard button assignments (read-only) ==");
        read_buttons(&mut t);
        return;
    }
    if args.iter().any(|a| a == "--reset-buttons") {
        println!("\n== Resetting middle/back/forward to plain mouse buttons (standard layer) ==");
        for profile in [0u8, 1] {
            for (id, name) in [(3u8, "middle"), (4, "back"), (5, "forward")] {
                let cmd = Command::SetButton {
                    profile,
                    button: id,
                    hypershift: false,
                    function: 0x01,
                    size: 0x01,
                    data: [id, 0, 0, 0, 0],
                };
                match exchange(&mut t, cmd, &p) {
                    Ok(_) => println!("OK   profile={profile} {name}"),
                    Err(e) => println!("--   profile={profile} {name}: {e}"),
                }
            }
        }
        println!("\n== Read back ==");
        read_buttons(&mut t);
        return;
    }
    if args.iter().any(|a| a == "--scan-leds") {
        println!("\n== LED id scan (GetBrightness, read-only) ==");
        for led in 0x00u8..=0x1F {
            match exchange(&mut t, Command::GetBrightness { led: Led(led) }, &p) {
                Ok(r) => println!("OK   led={led:02X} args={}", hex(r.args())),
                Err(ProtoError::Failure) | Err(ProtoError::NotSupported) => {}
                Err(e) => println!("ERR  led={led:02X}: {e}"),
            }
        }
        return;
    }
    if let Some(v) = set_brightness {
        let fx = exchange(
            &mut t,
            Command::SetEffect {
                led: Led::LOGO,
                effect: Effect::Static([0xFF; 3]),
            },
            &p,
        );
        let br = exchange(
            &mut t,
            Command::SetBrightness {
                led: Led::LOGO,
                value: v,
            },
            &p,
        );
        println!(
            "\nLogo static, brightness {v}: effect {:?}, brightness {:?}",
            fx.map(|_| "ok"),
            br.map(|_| "ok")
        );
        return;
    }
    if let Ok(r) = exchange(&mut t, Command::GetDpi, &p) {
        let a = r.args();
        println!(
            "\nCurrent DPI: x={} y={}",
            u16::from_be_bytes([a[1], a[2]]),
            u16::from_be_bytes([a[3], a[4]])
        );
    }
    if let Ok(r) = exchange(&mut t, Command::GetPollRate, &p) {
        println!(
            "Current polling: {:?}",
            PollRate::from_code(r.args()[0]).map(|r| r.hz())
        );
    }

    if !write {
        println!("\n(read-only run; pass --write to test writes)");
        return;
    }
    println!("\n== Write tests (txn {txn:02X}) ==");
    let orig_dpi = exchange(&mut t, Command::GetDpi, &p)
        .map(|r| r.args().to_vec())
        .ok();
    for dpi in [100u16, 150, 1234, 6400] {
        let set = exchange(&mut t, Command::SetDpi { x: dpi, y: dpi }, &p);
        let got = exchange(&mut t, Command::GetDpi, &p)
            .map(|r| u16::from_be_bytes([r.args()[1], r.args()[2]]));
        println!(
            "SetDpi {dpi:>5}: {:?} -> reads back {:?}",
            set.map(|_| "ok"),
            got
        );
    }
    if let Some(a) = orig_dpi {
        let x = u16::from_be_bytes([a[1], a[2]]);
        let y = u16::from_be_bytes([a[3], a[4]]);
        let _ = exchange(&mut t, Command::SetDpi { x, y }, &p);
        println!("DPI restored to {x}x{y}");
    }
    for rate in [PollRate::Hz125, PollRate::Hz500, PollRate::Hz1000] {
        let set = exchange(&mut t, Command::SetPollRate(rate), &p);
        let got = exchange(&mut t, Command::GetPollRate, &p)
            .map(|r| PollRate::from_code(r.args()[0]).map(|x| x.hz()));
        println!(
            "SetPollRate {:>4}: {:?} -> reads back {:?}",
            rate.hz(),
            set.map(|_| "ok"),
            got
        );
    }
    println!("Lighting: watch the logo. off -> 25% static -> 100% breathing (3s) -> 100% static");
    let white = [0xFF, 0xFF, 0xFF];
    let steps: [(&str, Command); 5] = [
        (
            "effect off",
            Command::SetEffect {
                led: Led::LOGO,
                effect: Effect::Off,
            },
        ),
        (
            "static",
            Command::SetEffect {
                led: Led::LOGO,
                effect: Effect::Static(white),
            },
        ),
        (
            "brightness 64",
            Command::SetBrightness {
                led: Led::LOGO,
                value: 64,
            },
        ),
        (
            "brightness 255",
            Command::SetBrightness {
                led: Led::LOGO,
                value: 255,
            },
        ),
        (
            "breathing",
            Command::SetEffect {
                led: Led::LOGO,
                effect: Effect::Breathing(white),
            },
        ),
    ];
    for (name, cmd) in steps {
        println!("  {name:<16} {:?}", exchange(&mut t, cmd, &p).map(|_| "ok"));
        thread::sleep(Duration::from_millis(1500));
    }
    thread::sleep(Duration::from_millis(1500));
    println!(
        "  restore static   {:?}",
        exchange(
            &mut t,
            Command::SetEffect {
                led: Led::LOGO,
                effect: Effect::Static(white)
            },
            &p
        )
        .map(|_| "ok")
    );
    println!(
        "  brightness 0     {:?}",
        exchange(
            &mut t,
            Command::SetBrightness {
                led: Led::LOGO,
                value: 0
            },
            &p
        )
        .map(|_| "ok")
    );
    thread::sleep(Duration::from_millis(1500));
    println!(
        "  brightness 255   {:?}",
        exchange(
            &mut t,
            Command::SetBrightness {
                led: Led::LOGO,
                value: 255
            },
            &p
        )
        .map(|_| "ok")
    );
}

/// Exercises the typed `Device` API (the code the engine uses) on real hardware.
fn device_test(api: &hidapi::HidApi) {
    use radem_proto::device::{Device, EffectKind, Timing};
    let defs = radem_proto::device_def::builtin_devices();
    let Some((def, t)) = radem_proto::transport::hid::open_first(api, &defs) else {
        println!("No supported device found.");
        return;
    };
    println!("\n== Device API test: {} ({:?}) ==", def.name, def.status);
    let zone = def.lighting.zones[0].id.clone();
    let mut d = Device::new(def, t, Timing::hardware());
    let fw = d.firmware();
    let dpi0 = d.dpi();
    let poll0 = d.poll_rate();
    let br0 = d.brightness(&zone);
    println!("firmware {fw:?}, dpi {dpi0:?}, polling {poll0:?}, {zone} brightness {br0:?}%");
    let mut ok = true;
    let mut check = |name: &str, pass: bool| {
        println!("{} {name}", if pass { "PASS" } else { "FAIL" });
        ok &= pass;
    };
    check(
        "set_dpi 2000x1000",
        d.set_dpi(2000, 1000).is_ok() && d.dpi().ok() == Some((2000, 1000)),
    );
    check("set_dpi 6401 rejected", d.set_dpi(6401, 6401).is_err());
    check(
        "set_poll_rate 500",
        d.set_poll_rate(500).is_ok() && d.poll_rate().ok() == Some(500),
    );
    check(
        "set_brightness 50%",
        d.set_brightness(&zone, 50).is_ok() && d.brightness(&zone).ok() == Some(50),
    );
    check(
        "set_effect breathing",
        d.set_effect(&zone, EffectKind::Breathing).is_ok(),
    );
    check(
        "set_effect static",
        d.set_effect(&zone, EffectKind::Static).is_ok(),
    );
    check(
        "unknown zone rejected",
        d.set_brightness("scroll", 10).is_err(),
    );
    // restore
    if let Ok((x, y)) = dpi0 {
        let _ = d.set_dpi(x, y);
    }
    if let Ok(p) = poll0 {
        let _ = d.set_poll_rate(p);
    }
    if let Ok(b) = br0 {
        let _ = d.set_brightness(&zone, b);
    }
    println!(
        "restored: dpi {:?}, polling {:?}, brightness {:?}%",
        d.dpi(),
        d.poll_rate(),
        d.brightness(&zone)
    );
    println!("{}", if ok { "ALL PASS" } else { "SOME FAILED" });
}
