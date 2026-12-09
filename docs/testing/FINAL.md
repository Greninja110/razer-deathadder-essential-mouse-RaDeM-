# Final test session (M7): everything in one sitting, about 45 minutes

This is the one session you asked for. Do it in order: later steps rely on earlier ones.
The detailed tables are in `M2.md` … `M6.md`; this page says which rows to do, and when.
Write the results (✔ / ✘ + a note) in the "Result" columns of those files, or just tell me.

**You'll see 2 UAC prompts in total** if you install for everyone: one when installing, one when uninstalling. (LAN needs none: the engine already runs elevated.)

## 0. Before you start
- Razer Synapse is already removed (done on 2026-12-08), so there's nothing to close.
- Have Notepad and Task Manager handy.

## 1. Install (M6 #1–5)
Run `D:\razer-replacement\target\release\bundle\nsis\radem_0.1.0_x64-setup.exe`
(SmartScreen: More info → Run anyway). Choose **"Install for anyone using this computer"**, accept the UAC prompt, and keep the default folder `C:\Program Files\radem`.
Then, in PowerShell:
```
powershell -ExecutionPolicy Bypass -File D:\razer-replacement\scripts\verify-install.ps1
```
Expect every line to say PASS.

## 2. Studio tour (M5 #1–14)
Open **radem** from the Start menu. The welcome dialog appears once. Then go through M5's table.
M5 #1 ("engine not running") comes **last** in this step: stop the engine with `radem.exe shutdown`
from `C:\Program Files\radem`, check the screen, then press Start engine.

## 3. Remapping and macros, now elevated (M4 #1–9)
Use Studio's Buttons and Macros tabs instead of the `raw` commands in M4.md.
**M4 #9 matters most:** a remap must work while Task Manager (an admin window) is focused.
Also try **Ctrl+Alt+Pause** (panic): remaps stop and Studio shows a "paused" banner with Resume.

## 4. Engine behaviour on the real mouse (M2)
Use your own profiles instead of the `target\testdata` ones. Rows to do:
- **unplug and replug:** settings come back within a second
- **sleep and wake:** settings come back
- **idle auto-off:** set it to 1 minute in Lighting
- **display off:** Win+P or wait for the screen to sleep
- **per-app profile:** link `notepad.exe`
- **memory:** under 10–15 MB in Task Manager → Details

## 5. API and LAN (M3)
- `radem.exe status`, `radem.exe dpi 800`, then `radem.exe dpi 1600`.
- Open `http://127.0.0.1:29821/docs` in a browser: the reference loads.
- **Optional LAN** (needs the engine elevated, which it is now): Studio → Settings → API → "Allow devices on my network".
  - `verify-install.ps1` should now report the firewall rule as present
  - from your phone on the same Wi-Fi, open `http://<PC-IP>:29821/v1/health`
  - turn LAN off again: the rule is removed

## 6. Reboot (M6 #6)
Restart Windows and sign in. **No UAC prompt.** Before opening Studio, the mouse already has your DPI and lighting.
Run `verify-install.ps1` once more.

## 7. Upgrade and uninstall (M6 #7, #10–12)
- Run the installer again (upgrade).
- Uninstall **without** ticking delete-data, then reinstall: your profiles are back.
- (Optional) Uninstall **with** the box ticked to see a clean removal, then reinstall to keep using it.

## 8. Tell me
- Anything that said ✘, with the note.
- Send your Razer Synapse screenshots if you want your old presets as profiles.
- The engine log, if anything misbehaved: `radem.exe logs`, or `%LOCALAPPDATA%\radem\logs`.
