//! Command line. With no command the engine runs; the others are for the installer.
use std::path::PathBuf;

#[derive(Debug, PartialEq)]
pub enum Command {
    /// Run the engine (the normal case).
    Run,
    /// (Elevated, from the installer) register the logon task and start the engine through it.
    Install,
    /// (Elevated, from the uninstaller) stop the engine, remove the task and firewall rule.
    Uninstall,
    /// Ask a running engine to exit.
    Quit,
}

#[derive(Debug, PartialEq)]
pub struct Args {
    pub command: Command,
    pub data_dir: Option<PathBuf>,
}

pub fn parse(args: &[String]) -> Result<Args, String> {
    let mut out = Args {
        command: Command::Run,
        data_dir: None,
    };
    let mut it = args.iter().skip(1);
    while let Some(a) = it.next() {
        match a.as_str() {
            "--data-dir" => {
                let p = it.next().ok_or("--data-dir needs a folder")?;
                out.data_dir = Some(PathBuf::from(p));
            }
            "--install" | "--uninstall" | "--quit" => {
                if out.command != Command::Run {
                    return Err("only one of --install, --uninstall, --quit".into());
                }
                out.command = match a.as_str() {
                    "--install" => Command::Install,
                    "--uninstall" => Command::Uninstall,
                    _ => Command::Quit,
                };
            }
            other => return Err(format!("unknown argument {other}")),
        }
    }
    Ok(out)
}

/// The raw HTTP request that asks the engine on `port` to shut down.
pub fn shutdown_request(port: u16, token: &str) -> String {
    format!(
        "POST /v1/engine/shutdown HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {token}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a(v: &[&str]) -> Vec<String> {
        std::iter::once("radem-engine.exe")
            .chain(v.iter().copied())
            .map(String::from)
            .collect()
    }

    #[test]
    fn no_arguments_runs_the_engine() {
        assert_eq!(
            parse(&a(&[])).unwrap(),
            Args {
                command: Command::Run,
                data_dir: None
            }
        );
    }

    #[test]
    fn commands_and_data_dir() {
        assert_eq!(parse(&a(&["--install"])).unwrap().command, Command::Install);
        assert_eq!(
            parse(&a(&["--uninstall"])).unwrap().command,
            Command::Uninstall
        );
        let q = parse(&a(&["--data-dir", r"D:\t", "--quit"])).unwrap();
        assert_eq!(q.command, Command::Quit);
        assert_eq!(q.data_dir, Some(PathBuf::from(r"D:\t")));
    }

    #[test]
    fn bad_arguments_are_errors() {
        assert!(parse(&a(&["--data-dir"])).is_err());
        assert!(parse(&a(&["--install", "--quit"])).is_err());
        assert!(parse(&a(&["--frobnicate"])).is_err());
    }

    #[test]
    fn shutdown_request_is_authenticated_http() {
        let r = shutdown_request(29821, "abc");
        assert!(r.starts_with("POST /v1/engine/shutdown HTTP/1.1\r\n"));
        assert!(r.contains("\r\nHost: 127.0.0.1:29821\r\n"));
        assert!(r.contains("\r\nAuthorization: Bearer abc\r\n"));
        assert!(r.ends_with("\r\n\r\n"));
    }
}
