//! Windows Firewall rule for LAN access to the API: inbound TCP on the API port,
//! Private networks only. Needs elevation (the engine runs elevated after install).

/// Rule name shown in Windows Defender Firewall.
pub fn rule_name(app_name: &str) -> String {
    format!("{app_name} API (LAN)")
}

/// `netsh` arguments that add the rule.
pub fn add_args(rule: &str, port: u16, program: &str) -> Vec<String> {
    vec![
        "advfirewall".into(),
        "firewall".into(),
        "add".into(),
        "rule".into(),
        format!("name={rule}"),
        "dir=in".into(),
        "action=allow".into(),
        "protocol=TCP".into(),
        format!("localport={port}"),
        "profile=private".into(),
        format!("program={program}"),
        "enable=yes".into(),
    ]
}

/// `netsh` arguments that remove the rule.
pub fn delete_args(rule: &str) -> Vec<String> {
    vec![
        "advfirewall".into(),
        "firewall".into(),
        "delete".into(),
        "rule".into(),
        format!("name={rule}"),
    ]
}

#[cfg(windows)]
fn netsh(args: &[String]) -> std::io::Result<()> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let out = std::process::Command::new("netsh")
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .output()?;
    if out.status.success() {
        Ok(())
    } else {
        Err(std::io::Error::other(
            String::from_utf8_lossy(&out.stdout).trim().to_string(),
        ))
    }
}

/// Makes the rule match the LAN setting: removed when off, (re)created for `port` when on.
#[cfg(windows)]
pub fn sync(app_name: &str, lan: bool, port: u16) -> std::io::Result<()> {
    let rule = rule_name(app_name);
    let _ = netsh(&delete_args(&rule)); // "no rule" is fine
    if lan {
        let exe = std::env::current_exe()?;
        netsh(&add_args(&rule, port, &exe.to_string_lossy()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn rule_is_private_only_and_port_scoped() {
        let a = super::add_args("radem API (LAN)", 29821, r"C:\x\radem-engine.exe");
        assert!(a.contains(&"profile=private".to_string()));
        assert!(a.contains(&"localport=29821".to_string()));
        assert!(a.contains(&"name=radem API (LAN)".to_string()));
        assert!(a.contains(&r"program=C:\x\radem-engine.exe".to_string()));
    }
}
