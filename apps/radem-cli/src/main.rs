//! `radem`: command-line control for the engine, through the local API.
use clap::{Parser, Subcommand};
use radem_client::{Client, ClientError};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Parser)]
#[command(
    name = "radem",
    version,
    about = "Control the mouse engine from the command line"
)]
struct Cli {
    /// Data directory (default: %APPDATA%\radem)
    #[arg(long, global = true)]
    data_dir: Option<PathBuf>,
    /// API port (default: from settings.json)
    #[arg(long, global = true)]
    port: Option<u16>,
    /// Print raw JSON
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Show device, profile, DPI and state
    Status,
    /// Profiles
    #[command(subcommand)]
    Profile(ProfileCmd),
    /// Show DPI, or set it: `radem dpi 1600` / `radem dpi 1600 1200`
    Dpi {
        x: Option<u16>,
        y: Option<u16>,
        /// Don't save (lost on profile switch / restart)
        #[arg(long)]
        temp: bool,
    },
    /// Change DPI stage: up, down, cycle or a stage number (1-based)
    Stage { to: String },
    /// Show or set the polling rate (125, 500, 1000)
    Poll {
        hz: Option<u16>,
        #[arg(long)]
        temp: bool,
    },
    /// Lighting: `radem light`, `radem light off|on`, `radem light logo --brightness 50 --effect breathing`
    Light {
        zone: Option<String>,
        #[arg(long)]
        brightness: Option<u8>,
        #[arg(long)]
        effect: Option<String>,
        #[arg(long)]
        temp: bool,
    },
    /// API token
    #[command(subcommand)]
    Token(TokenCmd),
    /// API port and LAN access
    Api {
        #[arg(long)]
        port: Option<u16>,
        /// on | off
        #[arg(long)]
        lan: Option<String>,
    },
    /// Re-read all files in the data directory
    Reload,
    /// Show the last log lines
    Logs {
        #[arg(default_value_t = 40)]
        lines: usize,
    },
    /// Print live events (optionally filtered: `radem events dpi.* profile.*`)
    Events { filters: Vec<String> },
    /// Stop the engine
    Shutdown,
    /// Any API call: `radem raw GET /v1/status`, `radem raw PUT /v1/dpi '{"x":800}'`
    Raw {
        method: String,
        path: String,
        body: Option<String>,
    },
}

#[derive(Subcommand)]
enum ProfileCmd {
    /// List profiles (* = active)
    List,
    /// Activate a profile
    Use {
        id: String,
    },
    Next,
    Prev,
    /// Save a profile to a file
    Export {
        id: String,
        file: Option<PathBuf>,
    },
    /// Load a profile from a file
    Import {
        file: PathBuf,
        #[arg(long)]
        overwrite: bool,
    },
    /// Delete a profile
    Delete {
        id: String,
    },
}

#[derive(Subcommand)]
enum TokenCmd {
    /// Print the API token
    Show,
    /// Replace the token (programs using the old one must update)
    Rotate,
}

fn q(temp: bool) -> &'static str {
    if temp {
        "?persist=false"
    } else {
        ""
    }
}

fn run(cli: Cli) -> Result<Option<Value>, ClientError> {
    let mut c = Client::discover(cli.data_dir.as_deref())?;
    if let Some(p) = cli.port {
        c = Client::new(&format!("http://127.0.0.1:{p}"), c.token());
    }
    let pretty = !cli.json;
    Ok(match cli.cmd {
        Cmd::Status => {
            let s = c.get("/v1/status")?;
            if pretty {
                let device = if s["connected"] == true {
                    s["device"].as_str().unwrap_or("?")
                } else {
                    "not connected"
                };
                println!("device   {device}");
                println!("profile  {}", s["activeProfile"].as_str().unwrap_or("?"));
                println!("dpi      {} x {}", s["dpi"][0], s["dpi"][1]);
                println!("polling  {} Hz", s["pollingRate"]);
                if s["lightsAutoOff"] == true {
                    println!("lights   off (auto)");
                }
                if s["inputGuard"] == true {
                    println!(
                        "guard    remapping paused for {}",
                        s["foreground"].as_str().unwrap_or("?")
                    );
                }
                None
            } else {
                Some(s)
            }
        }
        Cmd::Profile(p) => match p {
            ProfileCmd::List => {
                let list = c.get("/v1/profiles")?;
                let active = c.get("/v1/status")?["activeProfile"].clone();
                if pretty {
                    for p in list.as_array().into_iter().flatten() {
                        let mark = if p["id"] == active { "*" } else { " " };
                        println!(
                            "{mark} {:<20} {}",
                            p["id"].as_str().unwrap_or(""),
                            p["name"].as_str().unwrap_or("")
                        );
                    }
                    None
                } else {
                    Some(list)
                }
            }
            ProfileCmd::Use { id } => Some(c.post(&format!("/v1/profiles/{id}/activate"), None)?),
            ProfileCmd::Next => Some(c.post("/v1/profiles/next", None)?),
            ProfileCmd::Prev => Some(c.post("/v1/profiles/previous", None)?),
            ProfileCmd::Export { id, file } => {
                let p = c.get(&format!("/v1/profiles/{id}/export"))?;
                let file = file.unwrap_or_else(|| PathBuf::from(format!("{id}.json")));
                std::fs::write(&file, serde_json::to_string_pretty(&p).unwrap_or_default())
                    .map_err(|e| ClientError::Other(e.to_string()))?;
                println!("saved {}", file.display());
                None
            }
            ProfileCmd::Import { file, overwrite } => {
                let text = std::fs::read_to_string(&file)
                    .map_err(|e| ClientError::Other(e.to_string()))?;
                let v: Value = serde_json::from_str(&text)
                    .map_err(|e| ClientError::Other(format!("{}: {e}", file.display())))?;
                let path = if overwrite {
                    "/v1/profiles/import?overwrite=true"
                } else {
                    "/v1/profiles/import"
                };
                Some(c.post(path, Some(v))?)
            }
            ProfileCmd::Delete { id } => Some(c.delete(&format!("/v1/profiles/{id}"))?),
        },
        Cmd::Dpi { x: None, .. } => {
            let d = c.get("/v1/dpi")?;
            if pretty {
                println!(
                    "{} x {} (stage {})",
                    d["x"],
                    d["y"],
                    d["stage"].as_u64().map_or(0, |s| s + 1)
                );
                None
            } else {
                Some(d)
            }
        }
        Cmd::Dpi {
            x: Some(x),
            y,
            temp,
        } => Some(c.put(
            &format!("/v1/dpi{}", q(temp)),
            json!({ "x": x, "y": y.unwrap_or(x) }),
        )?),
        Cmd::Stage { to } => match to.as_str() {
            "up" | "down" | "cycle" => Some(c.post(&format!("/v1/dpi/stage/{to}"), None)?),
            n => {
                let n: usize = n.parse().map_err(|_| {
                    ClientError::Other("use up, down, cycle or a stage number".into())
                })?;
                Some(c.put("/v1/dpi/stage", json!({ "index": n.saturating_sub(1) }))?)
            }
        },
        Cmd::Poll { hz: None, .. } => {
            let p = c.get("/v1/polling")?;
            if pretty {
                println!("{} Hz (supported: {})", p["hz"], p["supported"]);
                None
            } else {
                Some(p)
            }
        }
        Cmd::Poll { hz: Some(hz), temp } => {
            Some(c.put(&format!("/v1/polling{}", q(temp)), json!({ "hz": hz }))?)
        }
        Cmd::Light {
            zone,
            brightness,
            effect,
            temp,
        } => match zone.as_deref() {
            None => {
                let l = c.get("/v1/lighting")?;
                if pretty {
                    for z in l["zones"].as_array().into_iter().flatten() {
                        println!(
                            "{:<8} {:<10} {}%  ({})",
                            z["id"].as_str().unwrap_or(""),
                            z["effect"].as_str().unwrap_or(""),
                            z["brightness"],
                            z["label"].as_str().unwrap_or("")
                        );
                    }
                    if l["autoOff"] == true {
                        println!("(lights are auto-off right now)");
                    }
                    None
                } else {
                    Some(l)
                }
            }
            Some("off") if brightness.is_none() && effect.is_none() => {
                Some(c.post("/v1/lighting/off", None)?)
            }
            Some("on") if brightness.is_none() && effect.is_none() => {
                Some(c.post("/v1/lighting/on", None)?)
            }
            Some(zone) => Some(c.put(
                &format!("/v1/lighting/{zone}{}", q(temp)),
                json!({ "brightness": brightness, "effect": effect }),
            )?),
        },
        Cmd::Token(TokenCmd::Show) => {
            println!("{}", c.token());
            None
        }
        Cmd::Token(TokenCmd::Rotate) => {
            let r = c.post("/v1/token/rotate", None)?;
            println!("{}", r["token"].as_str().unwrap_or(""));
            None
        }
        Cmd::Api {
            port: None,
            lan: None,
        } => {
            let s = c.get("/v1/settings")?;
            Some(s["api"].clone())
        }
        Cmd::Api { port, lan } => {
            let mut api = c.get("/v1/settings")?["api"].clone();
            if let Some(p) = port {
                api["port"] = json!(p);
            }
            if let Some(l) = lan {
                api["lan"]["enabled"] = json!(matches!(l.as_str(), "on" | "true" | "yes"));
            }
            Some(c.put("/v1/settings/api", api)?)
        }
        Cmd::Reload => Some(c.post("/v1/config/reload", None)?),
        Cmd::Logs { lines } => {
            let l = c.get(&format!("/v1/logs?tail={lines}"))?;
            for line in l["lines"].as_array().into_iter().flatten() {
                println!("{}", line.as_str().unwrap_or(""));
            }
            None
        }
        Cmd::Events { filters } => {
            let f: Vec<&str> = filters.iter().map(String::as_str).collect();
            c.events(&f, |ev| {
                println!("{ev}");
                true
            })?;
            None
        }
        Cmd::Shutdown => Some(c.post("/v1/engine/shutdown", None)?),
        Cmd::Raw { method, path, body } => {
            let body = body
                .map(|b| {
                    serde_json::from_str(&b)
                        .map_err(|e| ClientError::Other(format!("body is not JSON: {e}")))
                })
                .transpose()?;
            Some(c.request(&method, &path, body)?)
        }
    })
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let raw = cli.json;
    match run(cli) {
        Ok(Some(v)) => {
            if raw
                || !(v.is_object()
                    && v.get("ok") == Some(&json!(true))
                    && v.as_object().is_some_and(|o| o.len() == 1))
            {
                println!("{}", serde_json::to_string_pretty(&v).unwrap_or_default());
            }
            ExitCode::SUCCESS
        }
        Ok(None) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{}: {e}", radem_brand::SLUG);
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Cli;
    use clap::Parser;

    #[test]
    fn parses_common_commands() {
        for args in [
            "radem status",
            "radem dpi 1600 1200 --temp",
            "radem stage up",
            "radem poll 500",
            "radem light logo --brightness 50 --effect breathing",
            "radem profile use work",
            "radem api --port 30000 --lan off",
            "radem raw PUT /v1/dpi {\"x\":800}",
            "radem events dpi.* profile.*",
        ] {
            Cli::try_parse_from(args.split(' ')).unwrap_or_else(|e| panic!("{args}: {e}"));
        }
    }
}
