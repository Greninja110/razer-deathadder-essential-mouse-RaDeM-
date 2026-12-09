# The local API

The engine serves an HTTP + WebSocket API. **Studio uses exactly this API**, so anything Studio can do, your scripts can do too.

- **Address:** `http://127.0.0.1:29821`. The port can be changed in *Settings → API* or with `radem api --port N`.
- **Token:** every request except `/v1/health`, `/v1/openapi.json` and `/docs` needs the header
  `Authorization: Bearer <token>`. The token is in `%APPDATA%\radem\token`; `radem token show` prints it and `radem token rotate` replaces it.
- **Reference:**
  - interactive docs: `http://127.0.0.1:29821/docs`
  - the machine-readable spec: `/v1/openapi.json`
  - data shapes (JSON Schema): `schemas/`
- **LAN:**
  - off by default; turn it on in *Settings → API*
  - the engine then also listens on your network and adds a Windows Firewall rule limited to *private* networks
  - LAN clients still need the token
- **Browsers:** requests from web pages are refused (an Origin check), as are unknown Host names (DNS rebinding).

## Examples (PowerShell)
```powershell
$t = Get-Content "$env:APPDATA\radem\token"
$h = @{ Authorization = "Bearer $t" }
$api = "http://127.0.0.1:29821"

Invoke-RestMethod "$api/v1/status" -Headers $h
Invoke-RestMethod "$api/v1/dpi" -Method Put -Headers $h -ContentType application/json -Body '{"x":1600}'
Invoke-RestMethod "$api/v1/profiles/game/activate" -Method Post -Headers $h
Invoke-RestMethod "$api/v1/lighting/logo?persist=false" -Method Put -Headers $h -ContentType application/json -Body '{"effect":"breathing","brightness":80}'
```
`?persist=false` makes a change temporary: it isn't saved, and the next profile switch replaces it.

## Live events
Connect a WebSocket to `ws://127.0.0.1:29821/v1/events?token=<token>`. To receive only some events, send
`{"subscribe": ["dpi.*", "profile.activated"]}` after connecting. Each message is one JSON object with a `type`:
- `hello`, carrying the current status
- `device.connected`, `device.disconnected`
- `profile.activated`, `profile.created`, `profile.updated`, `profile.deleted`
- `dpi.changed`, `stage.changed`
- `lighting.changed`, `lighting.autoOff`
- `macro.started`, `macro.stopped`, `macro.recordStep`, `macro.changed`
- `remap.paused`, `inputGuard.engaged`
- `settings.changed`, `settings.apiChanged`, `theme.changed`
- `config.reloaded`, `config.invalid`
- `stats.tick`, `update.available`
- `error`
- `button.pressed` (`{"button":"back","down":true}`): **opt-in**, sent only to clients that subscribe to it by name (`"button.pressed"` or `"button.*"`). The engine produces it only while such a client is connected.

From a terminal: `radem events dpi.* profile.*`.

## Main endpoints
| Area | Endpoints |
|---|---|
| State | `GET /v1/status`, `GET /v1/device`, `GET /v1/health` |
| Profiles | `GET/POST /v1/profiles`, `GET/PUT/PATCH/DELETE /v1/profiles/{id}`, `POST /v1/profiles/{id}/activate`, `…/duplicate`, `POST /v1/profiles/import` |
| Quick controls | `PUT /v1/dpi`, `POST /v1/dpi/stage/{up,down,cycle}`, `PUT /v1/dpi/stage`, `PUT /v1/polling`, `PUT /v1/lighting/{zone}`, `POST /v1/lighting/off`, `…/on` |
| Buttons | `PUT/DELETE /v1/profiles/{id}/bindings/{layer}/{button}`, `POST /v1/actions/execute` |
| Macros | `GET/POST /v1/macros`, `PUT/DELETE /v1/macros/{id}`, `POST /v1/macros/{id}/run`, `…/stop`, `POST /v1/macros/record/start`, `…/stop` |
| Input safety | `GET /v1/input`, `POST /v1/remap/pause`, `…/resume`, `POST /v1/panic` |
| Apps | `GET/POST /v1/app-links`, `PUT/DELETE /v1/app-links/{exe}`, `GET/PUT /v1/anticheat`, `GET /v1/apps/running` |
| Settings | `GET/PATCH /v1/settings`, `PUT /v1/settings/api`, `POST /v1/settings/autostart`, `POST /v1/token/rotate` |
| Themes | `GET/POST /v1/themes`, `PUT/DELETE /v1/themes/{id}`, `PUT /v1/themes/active` |
| Stats | `GET /v1/stats?groupBy=day&from=…`, `GET /v1/stats/summary`, `GET /v1/stats/export?format=csv`, `DELETE /v1/stats?confirm=true` |
| Engine | `GET /v1/logs?tail=N`, `GET /v1/update`, `POST /v1/engine/shutdown`, `POST /v1/config/reload`, `POST /v1/device/reapply` |

The OpenAPI spec is the complete list. A test makes sure it matches the server's routes exactly.
