use crate::network::{self, Adapter, Route};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    env,
    io::Read,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const MAX_OUTPUT: u64 = 4 * 1024 * 1024;

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Evidence {
    Components,
    Adapters,
    Routes,
    Policies,
    Resolvers,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Component {
    pub id: String,
    pub name: String,
    pub service: String,
    pub status: String,
    pub mode: Option<String>,
    pub networks: Vec<String>,
    pub peer_summary: Option<String>,
    pub interfaces: Vec<u32>,
    pub sources: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub split_tunnel: Option<SplitTunnel>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fallback_domains: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dns_groups: Option<Vec<DnsGroup>>,
    #[serde(skip_serializing_if = "std::ops::Not::not", default)]
    pub adapter_address_match: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SplitTunnel {
    pub mode: SplitTunnelMode,
    pub entries: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SplitTunnelMode {
    Include,
    Exclude,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct DnsGroup {
    pub domains: Vec<String>,
    pub servers: Vec<String>,
    pub enabled: bool,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DnsPolicy {
    pub namespace: String,
    pub servers: Vec<String>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DnsAdapter {
    pub interface_index: u32,
    pub servers: Vec<String>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DnsConfig {
    policies: Vec<DnsPolicy>,
    resolvers: Vec<DnsAdapter>,
    issues: Vec<String>,
    unavailable: Vec<Evidence>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub time: u64,
    pub components: Vec<Component>,
    pub adapters: Vec<Adapter>,
    pub routes: Vec<Route>,
    pub policies: Vec<DnsPolicy>,
    pub resolvers: Vec<DnsAdapter>,
    pub issues: Vec<String>,
    pub unavailable: Vec<Evidence>,
}

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn run(executable: &Path, arguments: &[&str]) -> Result<String, String> {
    let mut child = Command::new(executable)
        .args(arguments)
        .creation_flags(0x08000000)
        .current_dir(executable.parent().ok_or("Invalid collector path")?)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Could not start collector ({:?})", e.kind()))?;
    let stdout = child.stdout.take().ok_or("Missing collector output")?;
    let (sender, receiver) = std::sync::mpsc::sync_channel(1);
    thread::spawn(move || {
        let mut bytes = Vec::new();
        let result = stdout.take(MAX_OUTPUT + 1).read_to_end(&mut bytes);
        let _ = sender.send(result.map(|_| bytes));
    });

    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(Some(status)) => return Err(format!("Collector exited with {status}")),
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(25)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("Collector did not finish".into());
            }
        }
    }
    let bytes = receiver
        .recv_timeout(deadline.saturating_duration_since(Instant::now()))
        .map_err(|_| "Collector output did not close")?
        .map_err(|_| "Could not read collector output")?;
    if bytes.len() as u64 > MAX_OUTPUT {
        return Err("Collector output exceeded the limit".into());
    }
    String::from_utf8(bytes).map_err(|_| "Collector output was not UTF-8".into())
}

fn dns() -> Result<DnsConfig, String> {
    let root = PathBuf::from(env::var_os("SystemRoot").ok_or("Windows root is unavailable")?);
    let script = r#"
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
$ErrorActionPreference = 'Stop'
$issues = @()
$unavailable = @()
$policies = @()
$resolvers = @()
try {
  $policies = @(Get-DnsClientNrptPolicy -Effective | ForEach-Object {
    $servers = @($_.NameServers -split '[,;\s]+' | Where-Object { $_ })
    foreach ($name in $_.Namespace) {
      if ($name) { @{ namespace = [string]$name; servers = $servers } }
    }
  })
} catch {
  $issues += 'Effective Windows DNS policy is unavailable.'
  $unavailable += 'policies'
}
try {
  $resolvers = @(Get-DnsClientServerAddress | Where-Object { $_.ServerAddresses.Count -gt 0 } | ForEach-Object {
    @{ interfaceIndex = [uint32]$_.InterfaceIndex; servers = @($_.ServerAddresses) }
  })
} catch {
  $issues += 'Windows adapter DNS servers are unavailable.'
  $unavailable += 'resolvers'
}
ConvertTo-Json -InputObject @{ policies = $policies; resolvers = $resolvers; issues = $issues; unavailable = $unavailable } -Depth 5 -Compress
"#;
    let raw = run(
        &root.join(r"System32\WindowsPowerShell\v1.0\powershell.exe"),
        &[
            "-NoLogo",
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            script,
        ],
    )?;
    serde_json::from_str(&raw).map_err(|_| "Windows DNS configuration output was unreadable".into())
}

fn exe(relative: &str) -> Option<PathBuf> {
    ["ProgramW6432", "ProgramFiles", "ProgramFiles(x86)"]
        .iter()
        .filter_map(env::var_os)
        .map(|base| PathBuf::from(base).join(relative))
        .find(|path| path.is_absolute() && path.is_file())
}

fn netbird_status(
    component: &mut Component,
    path: &Path,
    adapters: &[Adapter],
) -> Result<(), String> {
    let raw = run(path, &["status", "--json"])?;
    let data: Value = serde_json::from_str(&raw).map_err(|_| "Status JSON could not be read")?;
    component.sources.push("NetBird CLI status".into());
    component.status = match data["daemonStatus"].as_str() {
        Some("Connected") => "Connected",
        Some("Idle") => "Disconnected",
        Some("Connecting") => "Connecting",
        Some("NeedsLogin" | "LoginFailed" | "SessionExpired") => "Sign-in required",
        _ => "Unknown",
    }
    .into();
    if component.status == "Connected" {
        if let Some(index) = netbird_interface(&data, adapters) {
            component.interfaces = vec![index];
            component.adapter_address_match = true;
            component
                .sources
                .retain(|source| !source.starts_with("Adapter name or description"));
            component
                .sources
                .push("NetBird address matches a unique Windows adapter".into());
        }
    }
    component.networks = data["networks"]
        .as_array()
        .into_iter()
        .flatten()
        .chain(
            data["peers"]["details"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|peer| peer["networks"].as_array())
                .flatten(),
        )
        .filter_map(Value::as_str)
        .filter(|network| network.parse::<ipnet::IpNet>().is_ok())
        .map(str::to_owned)
        .collect();
    component.networks.sort_unstable();
    component.networks.dedup();
    component.dns_groups = netbird_dns(&data);
    if let (Some(connected), Some(total)) = (
        data["peers"]["connected"].as_u64(),
        data["peers"]["total"].as_u64(),
    ) {
        component.peer_summary = Some(format!("{connected} of {total} peers connected"));
    }
    Ok(())
}

fn netbird_interface(status: &Value, adapters: &[Adapter]) -> Option<u32> {
    let parse_ip = |value: &str| value.split('/').next()?.parse::<std::net::IpAddr>().ok();
    let declared: Vec<_> = ["netbirdIp", "netbirdIpv6"]
        .into_iter()
        .filter_map(|field| parse_ip(status[field].as_str()?))
        .filter(|ip| !ip.is_loopback() && !ip.is_unspecified())
        .collect();
    let mut matches = adapters.iter().filter(|adapter| {
        adapter.up
            && adapter.addresses.as_ref().is_some_and(|addresses| {
                addresses
                    .iter()
                    .filter_map(|address| parse_ip(address))
                    .any(|ip| declared.contains(&ip))
            })
    });
    let first = matches.next()?;
    matches.next().is_none().then_some(first.index)
}

fn netbird_dns(data: &Value) -> Option<Vec<DnsGroup>> {
    let groups = data["dnsServers"].as_array()?;
    Some(
        groups
            .iter()
            .filter_map(|value| {
                let mut group: DnsGroup = serde_json::from_value(value.clone()).ok()?;
                group
                    .domains
                    .retain(|domain| domain == "." || valid_domain(domain));
                group.servers.retain(|server| {
                    server.parse::<std::net::SocketAddr>().is_ok()
                        || server.parse::<std::net::IpAddr>().is_ok()
                });
                (!group.servers.is_empty()).then_some(group)
            })
            .collect(),
    )
}

fn valid_domain(value: &str) -> bool {
    let value = value.strip_prefix("*.").unwrap_or(value);
    let value = value.strip_suffix('.').unwrap_or(value);
    !value.is_empty()
        && value.len() <= 253
        && value.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && label
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
        })
}

fn warp_policies(settings: &str) -> (Option<SplitTunnel>, Option<Vec<String>>) {
    enum Section {
        Split,
        Fallback,
    }
    let mut split = None;
    let mut fallback = None;
    let mut section = None;
    for raw in settings.lines() {
        let line = raw.trim();
        let heading = line
            .strip_prefix('(')
            .and_then(|line| line.split_once(')'))
            .map_or(line, |(_, value)| value.trim_start());
        let mode = [
            ("Include mode, with hosts/ips:", SplitTunnelMode::Include),
            ("Exclude mode, with hosts/ips:", SplitTunnelMode::Exclude),
        ]
        .into_iter()
        .find_map(|(label, mode)| heading.starts_with(label).then_some(mode));
        if let Some(mode) = mode {
            split = Some(SplitTunnel {
                mode,
                entries: Vec::new(),
            });
            section = Some(Section::Split);
        } else if heading.starts_with("Fallback domains:") {
            fallback = Some(Vec::new());
            section = Some(Section::Fallback);
        } else if line.is_empty() || line == "..." {
            continue;
        } else if raw.starts_with(char::is_whitespace) && !line.starts_with('(') {
            let entry = line.split_once(" (").map_or(line, |(value, _)| value);
            match section {
                Some(Section::Split)
                    if valid_domain(entry)
                        || entry.parse::<ipnet::IpNet>().is_ok()
                        || entry.parse::<std::net::IpAddr>().is_ok() =>
                {
                    if let Some(policy) = &mut split {
                        policy.entries.push(entry.to_owned());
                    }
                }
                Some(Section::Fallback) if valid_domain(entry) => {
                    if let Some(domains) = &mut fallback {
                        domains.push(entry.to_owned());
                    }
                }
                _ => section = None,
            }
        } else {
            section = None;
        }
    }
    (split, fallback)
}

fn warp_mode(settings: &str) -> Option<&'static str> {
    settings.lines().find_map(|line| {
        let (_, value) = line.split_once("Mode:")?;
        match value.split_whitespace().next()? {
            "Warp" | "WarpWithDnsOverHttps" | "WarpWithDnsOverTls" => Some("Traffic and DNS"),
            "DnsOverHttps" | "DnsOverTls" => Some("DNS only"),
            "TunnelOnly" => Some("Traffic only"),
            "WarpProxy" => Some("Local proxy"),
            "PostureOnly" => Some("Posture only"),
            _ => None,
        }
    })
}

fn warp_status(component: &mut Component, path: &Path, issues: &mut Vec<String>) {
    match run(path, &["status"]) {
        Ok(status) => {
            let state = status
                .lines()
                .find_map(|line| line.trim().strip_prefix("Status update:"))
                .map(str::trim);
            component.status = match state {
                Some("Connected") => "Connected",
                Some("Disconnected") => "Disconnected",
                Some("Connecting") => "Connecting",
                _ => "Unknown",
            }
            .into();
            component.sources.push("WARP CLI status".into());
        }
        Err(e) => issues.push(format!("WARP client status: {e}")),
    }
    match run(path, &["settings"]) {
        Ok(settings) => {
            component.mode = warp_mode(&settings).map(str::to_owned);
            (component.split_tunnel, component.fallback_domains) = warp_policies(&settings);
            if component.mode.is_some()
                || component.split_tunnel.is_some()
                || component.fallback_domains.is_some()
            {
                component.sources.push("WARP CLI settings".into());
            }
        }
        Err(e) => issues.push(format!("WARP settings: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interprets_consumer_and_managed_warp_modes() {
        assert_eq!(warp_mode("(user set)\tMode: Warp"), Some("Traffic and DNS"));
        assert_eq!(
            warp_mode("(network policy)  Mode: DnsOverHttps"),
            Some("DNS only")
        );
        assert_eq!(
            warp_mode("Mode: WarpProxy on port 40000"),
            Some("Local proxy")
        );
        assert_eq!(warp_mode("Mode: FutureMode"), None);
    }

    #[test]
    fn reads_only_known_warp_sections_and_keeps_ipv6() {
        let (split, fallback) = warp_policies(
            "(network policy) Exclude mode, with hosts/ips:\n  192.0.2.0/24 (office)\n  2001:db8::/48\n  *.lab.example\n\n(network policy) Fallback domains:\n  intranet\n(network policy) Organization: private-name\n  hidden",
        );
        assert_eq!(
            split,
            Some(SplitTunnel {
                mode: SplitTunnelMode::Exclude,
                entries: vec![
                    "192.0.2.0/24".into(),
                    "2001:db8::/48".into(),
                    "*.lab.example".into()
                ],
            })
        );
        assert_eq!(fallback, Some(vec!["intranet".into()]));
        let (split, fallback) = warp_policies(
            "(network policy) Include mode, with hosts/ips:\n(network policy) Mode: Warp",
        );
        assert_eq!(split.unwrap().mode, SplitTunnelMode::Include);
        assert!(fallback.is_none());
        assert_eq!(warp_policies("Mode: DnsOverHttps"), (None, None));
        let (_, fallback) = warp_policies(
            "Fallback domains:\n  internal.example\n  Organization name: should-not-be-collected",
        );
        assert_eq!(fallback, Some(vec!["internal.example".into()]));
    }

    #[test]
    fn netbird_dns_uses_only_domain_and_endpoint_fields() {
        let data = serde_json::json!({ "dnsServers": [{
            "domains": [".", "home.example"],
            "servers": ["[2001:db8::53]:53", "192.0.2.53:53"],
            "enabled": true,
            "error": "sensitive value"
        }]});
        let groups = netbird_dns(&data).unwrap();
        assert_eq!(groups[0].servers, ["[2001:db8::53]:53", "192.0.2.53:53"]);
        assert_eq!(groups[0].domains, [".", "home.example"]);
        assert!(!serde_json::to_string(&groups)
            .unwrap()
            .contains("sensitive value"));
    }

    #[test]
    fn netbird_address_match_requires_one_active_adapter() {
        let mut adapter = Adapter {
            index: 17,
            name: "Renamed VPN".into(),
            description: String::new(),
            kind: "Tunnel".into(),
            up: true,
            hardware: false,
            media_state: crate::network::MediaState::Connected,
            addresses: Some(vec!["100.64.0.48/16".into()]),
        };
        let status = serde_json::json!({"netbirdIp":"100.64.0.48/32"});
        assert_eq!(
            netbird_interface(&status, std::slice::from_ref(&adapter)),
            Some(17)
        );
        let mut duplicate = adapter.clone();
        duplicate.index = 19;
        assert_eq!(
            netbird_interface(&status, &[adapter.clone(), duplicate]),
            None
        );
        adapter.up = false;
        assert_eq!(netbird_interface(&status, &[adapter]), None);
    }
}

fn vendor(
    id: &str,
    name: &str,
    services: &[&str],
    relative_path: &str,
    adapters: &[Adapter],
    issues: &mut Vec<String>,
) -> Option<Component> {
    let mut service_state = None;
    for service in services {
        match network::service_state(service) {
            Ok(Some(state)) => {
                service_state = Some(state);
                break;
            }
            Ok(None) => {}
            Err(error) => {
                issues.push(format!("{name}: {error}"));
                break;
            }
        }
    }
    let interfaces: Vec<_> = adapters
        .iter()
        .filter(|a| {
            let alias = a.name.to_ascii_lowercase();
            let description = a.description.to_ascii_lowercase();
            match id {
                "netbird" => {
                    alias.contains("netbird") || description.contains("netbird") || alias == "wt0"
                }
                "warp" => {
                    alias.contains("cloudflare warp")
                        || alias == "cloudflarewarp"
                        || description.contains("cloudflare warp")
                }
                _ => false,
            }
        })
        .map(|a| a.index)
        .collect();
    let path = exe(relative_path);
    if path.is_none() && service_state.is_none() && interfaces.is_empty() {
        return None;
    }

    let mut component = Component {
        id: id.into(),
        name: name.into(),
        service: service_state.unwrap_or("Unknown").into(),
        status: "Unknown".into(),
        mode: None,
        networks: Vec::new(),
        peer_summary: None,
        interfaces,
        sources: Vec::new(),
        split_tunnel: None,
        fallback_domains: None,
        dns_groups: None,
        adapter_address_match: false,
    };
    if service_state.is_some() {
        component
            .sources
            .push("Windows Service Control Manager".into());
    }
    if path.is_some() {
        component
            .sources
            .push("Vendor executable in Program Files".into());
    }
    if !component.interfaces.is_empty() {
        component
            .sources
            .push("Adapter name or description match (inferred association)".into());
    }
    if let Some(path) = path.filter(|_| service_state != Some("Stopped")) {
        if id == "netbird" {
            if let Err(e) = netbird_status(&mut component, &path, adapters) {
                issues.push(format!("NetBird client status: {e}"));
            }
        } else {
            warp_status(&mut component, &path, issues);
        }
    }
    Some(component)
}

pub fn snapshot() -> Snapshot {
    let dns_worker = thread::spawn(dns);
    let mut issues = Vec::new();
    let mut unavailable = Vec::new();
    let mut adapters = network::adapters().unwrap_or_else(|error| {
        issues.push(error);
        unavailable.push(Evidence::Adapters);
        Vec::new()
    });
    if !adapters.is_empty() {
        match network::unicast_addresses() {
            Ok(mut addresses) => {
                for adapter in &mut adapters {
                    adapter.addresses = Some(addresses.remove(&adapter.index).unwrap_or_default());
                }
            }
            Err(error) => {
                issues.push(error);
            }
        }
    }
    let mut routes = network::routes().unwrap_or_else(|error| {
        issues.push(error);
        unavailable.push(Evidence::Routes);
        Vec::new()
    });
    routes.sort_by(|a, b| {
        (&a.interface_index, &a.prefix, &a.next_hop, &a.route_metric).cmp(&(
            &b.interface_index,
            &b.prefix,
            &b.next_hop,
            &b.route_metric,
        ))
    });
    let before_vendor = issues.len();
    let netbird = vendor(
        "netbird",
        "NetBird",
        &["NetBird"],
        r"NetBird\netbird.exe",
        &adapters,
        &mut issues,
    );
    let warp = vendor(
        "warp",
        "Cloudflare WARP",
        &["CloudflareWARP", "warp-svc"],
        r"Cloudflare\Cloudflare WARP\warp-cli.exe",
        &adapters,
        &mut issues,
    );
    if issues.len() != before_vendor {
        unavailable.push(Evidence::Components);
    }
    let config = match dns_worker.join() {
        Ok(Ok(config)) => config,
        Ok(Err(error)) => {
            issues.push(format!("DNS configuration: {error}"));
            unavailable.extend([Evidence::Policies, Evidence::Resolvers]);
            DnsConfig::default()
        }
        Err(_) => {
            issues.push("DNS collector did not finish".into());
            unavailable.extend([Evidence::Policies, Evidence::Resolvers]);
            DnsConfig::default()
        }
    };
    issues.extend(config.issues);
    unavailable.extend(config.unavailable);
    Snapshot {
        time: now(),
        components: [netbird, warp].into_iter().flatten().collect(),
        adapters,
        routes,
        policies: config.policies,
        resolvers: config.resolvers,
        issues,
        unavailable,
    }
}
