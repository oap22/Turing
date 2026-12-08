//! The user's devices, from Tailscale (ADR 0013 decision 4: a server on every host).
//!
//! - `parse`: `tailscale status --json` into a list of `Device`s. Pure; tested on a
//!   scrubbed fixture.
//! - `discover`: run the `tailscale` CLI and parse what it prints. Blocking; call it
//!   from a background task.
//! - `configured`: hosts listed in `TURING_HOSTS` (comma-separated names). They cover
//!   machines with no Tailscale CLI here, and machines that are not on the tailnet.
//! - `devices`: the CLI's list plus the configured hosts it does not already name.

use anyhow::{Context as _, bail};
use serde::Deserialize;
use std::collections::HashMap;
use std::process::Command;

/// The port `turingd` listens on (docs/design/CLIENT-API.md §1).
pub const TURINGD_PORT: u16 = 7878;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    /// The machine's own host name, as Tailscale reports it.
    pub host: String,
    /// MagicDNS name without the trailing dot (`cthulhu-wsl.tailXXXX.ts.net`). Empty
    /// when MagicDNS is off; for a configured host, the name as written.
    pub dns: String,
    /// Tailnet addresses, IPv4 first as Tailscale lists them.
    pub ips: Vec<String>,
    /// `linux`, `macOS`, `windows`, ...; empty for a configured host.
    pub os: String,
    /// Tailscale's view. A configured host is assumed online; the probe decides.
    pub online: bool,
    /// This machine.
    pub is_self: bool,
}

impl Device {
    /// The short machine name: the first label of the MagicDNS name, else the host name.
    /// The host registry is keyed by it.
    pub fn name(&self) -> &str {
        match self.dns.split('.').next() {
            Some(first) if !first.is_empty() => first,
            _ => &self.host,
        }
    }

    /// Where this device's `turingd` would listen. Uses the full MagicDNS name, which
    /// resolves without a search domain and passes turingd's `*.ts.net` Host guard.
    pub fn base_url(&self) -> String {
        let at = if self.dns.is_empty() { &self.host } else { &self.dns };
        format!("http://{at}:{TURINGD_PORT}")
    }
}

/// Parse `tailscale status --json`. This machine comes first, then the peers by name.
pub fn parse(bytes: &[u8]) -> anyhow::Result<Vec<Device>> {
    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct Status {
        #[serde(default)]
        backend_state: String,
        #[serde(rename = "Self")]
        me: Option<Node>,
        #[serde(default)]
        peer: Option<HashMap<String, Node>>,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct Node {
        #[serde(default)]
        host_name: String,
        #[serde(rename = "DNSName", default)]
        dns_name: String,
        #[serde(rename = "TailscaleIPs", default)]
        tailscale_ips: Option<Vec<String>>,
        #[serde(rename = "OS", default)]
        os: String,
        #[serde(default)]
        online: bool,
    }
    fn device(n: Node, is_self: bool) -> Device {
        Device {
            host: n.host_name,
            dns: n.dns_name.trim_end_matches('.').to_string(),
            ips: n.tailscale_ips.unwrap_or_default(),
            os: n.os,
            online: n.online,
            is_self,
        }
    }

    let s: Status = serde_json::from_slice(bytes).context("tailscale status --json: not the expected JSON")?;
    if !s.backend_state.is_empty() && s.backend_state != "Running" {
        bail!("Tailscale is not running here (state {})", s.backend_state);
    }
    let mut out: Vec<Device> = s.me.into_iter().map(|n| device(n, true)).collect();
    let mut peers: Vec<Device> = s.peer.unwrap_or_default().into_values().map(|n| device(n, false)).collect();
    peers.sort_by(|a, b| a.name().cmp(b.name()));
    out.extend(peers);
    Ok(out)
}

/// Where to look for the CLI: `TURING_TAILSCALE`, then `PATH`, then the usual install
/// paths. A macOS app started from the Finder has no `/usr/local/bin` on its `PATH`.
pub fn cli_candidates() -> Vec<String> {
    let mut c: Vec<String> = std::env::var("TURING_TAILSCALE").into_iter().filter(|p| !p.is_empty()).collect();
    c.push("tailscale".into());
    if cfg!(target_os = "macos") {
        c.extend(["/usr/local/bin/tailscale", "/opt/homebrew/bin/tailscale", "/Applications/Tailscale.app/Contents/MacOS/Tailscale"].map(String::from));
    } else if cfg!(windows) {
        c.push(r"C:\Program Files\Tailscale\tailscale.exe".into());
    } else {
        c.extend(["/usr/bin/tailscale", "/usr/local/bin/tailscale"].map(String::from));
    }
    c
}

/// Run `tailscale status --json` with the first candidate that exists. Blocking.
pub fn discover() -> anyhow::Result<Vec<Device>> {
    discover_with(&cli_candidates())
}

pub fn discover_with(candidates: &[String]) -> anyhow::Result<Vec<Device>> {
    for cli in candidates {
        let out = match Command::new(cli).args(["status", "--json"]).output() {
            Ok(out) => out,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e).with_context(|| format!("running {cli}")),
        };
        if !out.status.success() {
            bail!("{cli} status --json failed ({}): {}", out.status, String::from_utf8_lossy(&out.stderr).trim());
        }
        return parse(&out.stdout);
    }
    bail!("tailscale CLI not found (tried {}). Set TURING_TAILSCALE to its path, or list hosts in TURING_HOSTS", candidates.join(", "))
}

/// Hosts from a comma-separated list (`TURING_HOSTS`), e.g. `rosie, gpu-box`.
pub fn parse_list(list: &str) -> Vec<Device> {
    list.split(',')
        .map(str::trim)
        .filter(|h| !h.is_empty())
        .map(|h| Device { host: h.into(), dns: h.into(), ips: vec![], os: String::new(), online: true, is_self: false })
        .collect()
}

pub fn configured() -> Vec<Device> {
    std::env::var("TURING_HOSTS").map(|l| parse_list(&l)).unwrap_or_default()
}

/// What discovery found: the devices, and why the CLI gave none, if it failed.
#[derive(Clone, Debug, Default)]
pub struct Found {
    pub devices: Vec<Device>,
    pub cli_error: Option<String>,
}

/// The tailnet's devices plus the configured hosts it does not already name. Blocking.
pub fn devices() -> Found {
    merge(discover(), configured())
}

pub fn merge(tailnet: anyhow::Result<Vec<Device>>, configured: Vec<Device>) -> Found {
    let (mut devices, cli_error) = match tailnet {
        Ok(d) => (d, None),
        Err(e) => (vec![], Some(format!("{e:#}"))),
    };
    for c in configured {
        if !devices.iter().any(|d| d.name() == c.name()) {
            devices.push(c);
        }
    }
    Found { devices, cli_error }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Recorded from `tailscale status --json` on the Mac, then scrubbed: fake tailnet
    /// name, addresses, keys, IDs and user. Host names, OS and online state are real.
    const STATUS: &[u8] = include_bytes!("../../fixtures/tailscale-status.json");

    #[test]
    fn parse_lists_self_first_then_peers_by_name() {
        let d = parse(STATUS).unwrap();
        let names: Vec<&str> = d.iter().map(|d| d.name()).collect();
        assert_eq!(names, ["nyarlathotep", "cthulhu", "cthulhu-wsl", "debian1", "jetson-1", "jetson-2", "jetson-3", "nyarlathotep-rex"]);
        assert!(d[0].is_self);
        assert_eq!(d.iter().filter(|d| d.is_self).count(), 1);
    }

    #[test]
    fn parse_keeps_dns_ips_os_and_online() {
        let d = parse(STATUS).unwrap();
        let wsl = d.iter().find(|d| d.host == "cthulhu-wsl").unwrap();
        assert_eq!(
            wsl,
            &Device {
                host: "cthulhu-wsl".into(),
                dns: "cthulhu-wsl.tail0example.ts.net".into(),
                ips: vec!["100.64.0.4".into(), "fd7a:115c:a1e0::4".into()],
                os: "linux".into(),
                online: true,
                is_self: false,
            }
        );
        assert_eq!(wsl.base_url(), "http://cthulhu-wsl.tail0example.ts.net:7878");

        let online: Vec<&str> = d.iter().filter(|d| d.online).map(|d| d.host.as_str()).collect();
        assert_eq!(online, ["nyarlathotep", "cthulhu", "cthulhu-wsl", "nyarlathotep-rex"]);
        let win = d.iter().find(|d| d.host == "cthulhu").unwrap();
        assert_eq!(win.os, "windows");
    }

    #[test]
    fn parse_refuses_a_stopped_tailscale() {
        let e = parse(br#"{"BackendState":"Stopped","Self":{"HostName":"me","Online":false},"Peer":null}"#).unwrap_err();
        assert!(format!("{e:#}").contains("not running"), "{e:#}");
    }

    #[test]
    fn parse_refuses_text_that_is_not_status_json() {
        assert!(parse(b"tailscale: command not found").is_err());
    }

    #[test]
    fn name_falls_back_to_host_without_magicdns() {
        let d = Device { host: "box".into(), dns: String::new(), ips: vec![], os: "linux".into(), online: true, is_self: false };
        assert_eq!(d.name(), "box");
        assert_eq!(d.base_url(), "http://box:7878");
    }

    #[test]
    fn missing_cli_says_so_and_names_the_fallbacks() {
        let e = discover_with(&["/nonexistent/turing-test/tailscale".into()]).unwrap_err();
        let msg = format!("{e:#}");
        assert!(msg.contains("tailscale CLI not found"), "{msg}");
        assert!(msg.contains("TURING_HOSTS"), "{msg}");
    }

    #[test]
    fn configured_list_trims_and_skips_blanks() {
        let d = parse_list(" rosie, ,gpu-box ");
        let names: Vec<&str> = d.iter().map(|d| d.name()).collect();
        assert_eq!(names, ["rosie", "gpu-box"]);
        assert_eq!(d[0].base_url(), "http://rosie:7878");
    }

    #[test]
    fn merge_adds_configured_hosts_the_tailnet_lacks() {
        let tailnet = parse(STATUS).unwrap();
        let f = merge(Ok(tailnet), parse_list("rosie,cthulhu-wsl"));
        assert_eq!(f.devices.len(), 9);
        assert_eq!(f.devices.last().unwrap().name(), "rosie");
        assert_eq!(f.cli_error, None);

        let f = merge(Err(anyhow::anyhow!("tailscale CLI not found")), parse_list("rosie"));
        assert_eq!(f.devices.len(), 1);
        assert_eq!(f.cli_error.as_deref(), Some("tailscale CLI not found"));
    }
}
