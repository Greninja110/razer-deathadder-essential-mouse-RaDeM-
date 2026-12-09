//! Start-at-logon via Task Scheduler with "Run with highest privileges" (no UAC prompt
//! at boot). Registering requires an elevated caller.
use std::path::Path;

/// Task Scheduler path of the engine task for an app slug, e.g. `\radem\Engine`.
pub fn task_name(slug: &str) -> String {
    format!("\\{slug}\\Engine")
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

/// The task definition (Task Scheduler XML, UTF-16 when written to disk).
pub fn task_xml(exe: &Path, user: &str, description: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo><Description>{desc}</Description></RegistrationInfo>
  <Triggers><LogonTrigger><Enabled>true</Enabled><UserId>{user}</UserId></LogonTrigger></Triggers>
  <Principals>
    <Principal id="Author">
      <UserId>{user}</UserId>
      <LogonType>InteractiveToken</LogonType>
      <RunLevel>HighestAvailable</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>5</Priority>
    <AllowHardTerminate>true</AllowHardTerminate>
    <StartWhenAvailable>true</StartWhenAvailable>
  </Settings>
  <Actions Context="Author"><Exec><Command>"{exe}"</Command></Exec></Actions>
</Task>
"#,
        desc = xml_escape(description),
        user = xml_escape(user),
        exe = xml_escape(&exe.display().to_string()),
    )
}

#[cfg(windows)]
mod imp {
    use std::os::windows::process::CommandExt;
    use std::path::Path;
    use std::process::Command;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    fn schtasks(args: &[&str]) -> std::io::Result<std::process::Output> {
        Command::new("schtasks.exe")
            .args(args)
            .creation_flags(CREATE_NO_WINDOW)
            .output()
    }

    fn check(out: std::process::Output) -> std::io::Result<()> {
        if out.status.success() {
            Ok(())
        } else {
            Err(std::io::Error::other(
                String::from_utf8_lossy(&out.stderr).trim().to_string(),
            ))
        }
    }

    /// Creates/replaces the logon task. Needs elevation.
    pub fn register(task: &str, exe: &Path, description: &str) -> std::io::Result<()> {
        let user = std::env::var("USERNAME").unwrap_or_default();
        let domain = std::env::var("USERDOMAIN").unwrap_or_default();
        let who = if domain.is_empty() {
            user
        } else {
            format!("{domain}\\{user}")
        };
        let xml = super::task_xml(exe, &who, description);
        let path = std::env::temp_dir().join("radem-engine-task.xml");
        let mut bytes = vec![0xFF, 0xFE]; // UTF-16LE BOM
        for u in xml.encode_utf16() {
            bytes.extend_from_slice(&u.to_le_bytes());
        }
        std::fs::write(&path, bytes)?;
        let res = schtasks(&[
            "/Create",
            "/TN",
            task,
            "/XML",
            &path.display().to_string(),
            "/F",
        ])
        .and_then(check);
        let _ = std::fs::remove_file(&path);
        res
    }

    pub fn unregister(task: &str) -> std::io::Result<()> {
        check(schtasks(&["/Delete", "/TN", task, "/F"])?)
    }

    pub fn is_registered(task: &str) -> bool {
        schtasks(&["/Query", "/TN", task])
            .map(|o| o.status.success())
            .unwrap_or(false)
    }

    /// Starts the engine through its task (no UAC prompt, runs elevated).
    pub fn run_now(task: &str) -> std::io::Result<()> {
        check(schtasks(&["/Run", "/TN", task])?)
    }
}

#[cfg(windows)]
pub use imp::{is_registered, register, run_now, unregister};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn task_runs_elevated_at_logon_without_time_limit() {
        let xml = task_xml(
            Path::new(r"C:\Program Files\radem\radem-engine.exe"),
            r"PC\Sam & Co",
            "radem engine",
        );
        assert!(xml.contains("<RunLevel>HighestAvailable</RunLevel>"));
        assert!(xml.contains("<LogonTrigger>"));
        assert!(xml.contains("<ExecutionTimeLimit>PT0S</ExecutionTimeLimit>"));
        assert!(xml.contains(r#"<Command>"C:\Program Files\radem\radem-engine.exe"</Command>"#));
        assert!(
            xml.contains(r"<UserId>PC\Sam &amp; Co</UserId>"),
            "user names are XML-escaped"
        );
    }
}
