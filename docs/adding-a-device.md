# Adding a Razer mouse

Most Razer mice speak the same 90-byte USB protocol. What differs is the product ID, the DPI range, the polling
rates, the lighting zones (LED ids) and the transaction id. All of that lives in one JSON file per mouse in
`devices/`.

## 1. Find out what your mouse supports
Close Synapse (it would fight over the device), then build and run the probe. It is **read-only** unless you pass `--write`:
```
cargo run -p radem-probe --release              # lists Razer interfaces, firmware, serial, DPI, polling rate
cargo run -p radem-probe --release -- --scan-leds   # which LED ids answer (0x00–0x1F)
cargo run -p radem-probe --release -- --write       # also tests DPI and lighting writes, then restores them
```
Note:
- the PID
- which interface and usage page answered (`OK if=… usage=…`)
- which transaction ids work
- the LED ids that answered
- whether writing DPI and lighting worked

## 2. Write the definition
Copy `devices/deathadder-essential-2021.json` to `devices/<your-mouse>.json` and edit it:

| Field | Meaning |
|---|---|
| `id` | file name without `.json` |
| `name` | shown in the app |
| `pid` | USB product id from the probe, e.g. `"0x0098"` |
| `status` | `"experimental"` until someone confirms every feature works, then `"tested"` |
| `dpi` | `min`, `max`, `step` |
| `pollingRates` | the rates the mouse accepts |
| `lighting.zones` | one entry per LED id: `id` (a name such as `logo`), `led` (hex id), `label` |
| `lighting.effects` | the effects to offer: `static`, `breathing`, `off` |
| `lighting.color` | `"fixed"` for single-colour mice, `"rgb"` for Chroma mice |
| `buttons` | the physical buttons, using the names `left right middle wheelUp wheelDown back forward` (plus `dpiUp dpiDown` if present) |
| `protocol.interface`, `usagePage`, `usage` | the control interface the probe found |
| `protocol.txn` | the transaction ids that work (`default`, and `firmware` if different) |

The schema is in `schemas/device.schema.json`, so editors such as VS Code will autocomplete and validate the file.

## 3. Register it and test
Add your file to the `BUILTIN` list in `crates/radem-proto/src/device_def.rs` (one `include_str!` line), then:
```
cargo test --workspace
```
The tests load every built-in definition. Then run the engine and check DPI, lighting and buttons with your mouse.

## 4. Open a pull request
Include the probe output, with the serial number removed, and what you tested.
