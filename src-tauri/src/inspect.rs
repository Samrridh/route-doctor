use crate::{
    collect,
    network::{self, Route},
};
use ipnet::IpNet;
use serde::{Deserialize, Serialize};
use std::{
    net::{IpAddr, SocketAddr, TcpStream, ToSocketAddrs},
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};
use url::{Host, Url};

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddressResult {
    pub address: String,
    pub family: u8,
    pub selected: Option<Route>,
    pub source: Option<String>,
    pub alternatives: Vec<Route>,
    pub decision: String,
    pub lookup_error: Option<String>,
    pub tcp: Option<String>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Inspection {
    pub time: u64,
    pub host: String,
    pub port: Option<u16>,
    pub dns_error: Option<String>,
    pub truncated: bool,
    pub addresses: Vec<AddressResult>,
}

fn parse_target(input: &str) -> Result<(String, Option<u16>), String> {
    let input = input.trim();
    if input.is_empty() || input.len() > 2048 {
        return Err("Enter a hostname, IP address, or HTTP(S) URL.".into());
    }
    if let Ok(ip) = input.parse::<IpAddr>() {
        return Ok((ip.to_string(), None));
    }
    let url = if input.contains("://") {
        Url::parse(input)
    } else {
        if input.contains(['/', '\\', '?', '#', '@']) {
            return Err("Use a hostname, IP address, or HTTP(S) URL.".into());
        }
        Url::parse(&format!("rd://{input}"))
    }
    .map_err(|_| "Invalid destination or port.")?;
    let port = match url.scheme() {
        "http" | "https" => url.port_or_known_default(),
        "rd" if !input.contains("://") => url.port(),
        _ => return Err("Only HTTP and HTTPS URLs are supported.".into()),
    };
    if !url.username().is_empty() || url.password().is_some() || port == Some(0) {
        return Err("Enter a destination without credentials and with a valid port.".into());
    }
    let host = match url.host().ok_or("Destination is missing.")? {
        Host::Domain(s) => Host::parse(s).map_err(|_| "Invalid hostname.")?.to_string(),
        Host::Ipv4(ip) => ip.to_string(),
        Host::Ipv6(ip) => ip.to_string(),
    };
    Ok((host, port))
}

fn resolve(host: &str, port: u16) -> Result<Vec<SocketAddr>, String> {
    if let Ok(ip) = host.parse::<IpAddr>() {
        return Ok(vec![SocketAddr::new(ip, port)]);
    }
    static RESOLVING: AtomicBool = AtomicBool::new(false);
    if RESOLVING.swap(true, Ordering::AcqRel) {
        return Err("Windows is still resolving a previous name. Try again shortly.".into());
    }
    let name = host.to_owned();
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    std::thread::spawn(move || {
        let result = (name.as_str(), port)
            .to_socket_addrs()
            .map(|iter| {
                let mut addrs = Vec::new();
                for addr in iter {
                    if !addrs.contains(&addr) {
                        addrs.push(addr);
                    }
                }
                addrs
            })
            .map_err(|_| "Windows could not resolve this hostname.".to_string());
        RESOLVING.store(false, Ordering::Release);
        let _ = tx.send(result);
    });
    rx.recv_timeout(Duration::from_secs(5))
        .map_err(|_| "Name lookup did not finish within five seconds.")?
}

fn same_route(a: &Route, b: &Route) -> bool {
    a.interface_index == b.interface_index && a.prefix == b.prefix && a.next_hop == b.next_hop
}

fn explain(selected: &Route, alternatives: &[Route]) -> String {
    let bits = |route: &Route| {
        route
            .prefix
            .parse::<IpNet>()
            .map(|prefix| prefix.prefix_len())
            .unwrap_or(0)
    };
    let different_iface = || {
        alternatives
            .iter()
            .filter(|r| r.interface_index != selected.interface_index)
    };
    if different_iface().any(|r| bits(r) > bits(selected)) {
        return "Windows selected this route. The available metrics and prefixes do not explain the selection by themselves.".into();
    }
    if different_iface().any(|r| bits(r) == bits(selected)) {
        let better_metric = different_iface()
            .filter(|r| bits(r) == bits(selected))
            .all(|r| matches!((selected.metric(), r.metric()), (Some(a), Some(b)) if a < b));
        return if better_metric {
            "Matching routes have equal prefix length. The selected route has the lowest combined route and interface metric.".into()
        } else {
            "Windows selected one of several equal-length routes. The available metrics do not establish why.".into()
        };
    }
    if different_iface().any(|r| bits(r) < bits(selected) && bits(r) > 0) {
        return "A more-specific prefix takes precedence over a broader matching route on another interface.".into();
    }
    "Windows selected this route for the destination.".into()
}

pub fn inspect(input: &str, run_tcp: bool) -> Result<Inspection, String> {
    let (host, port) = parse_target(input)?;
    if run_tcp && port.is_none() {
        return Err("Add a port or enter an HTTP(S) URL to test TCP.".into());
    }
    let resolution = resolve(&host, port.unwrap_or(0));
    let mut result = Inspection {
        time: collect::now(),
        host,
        port,
        dns_error: resolution.as_ref().err().cloned(),
        addresses: Vec::new(),
        truncated: false,
    };
    let addresses = match resolution {
        Ok(addresses) if addresses.is_empty() => {
            result.dns_error = Some("Windows returned no addresses.".into());
            return Ok(result);
        }
        Ok(addresses) => addresses,
        Err(_) => return Ok(result),
    };
    let routes = network::routes();
    let mut chosen = Vec::new();
    for ipv4 in [true, false] {
        chosen.extend(
            addresses
                .iter()
                .filter(|addr| addr.is_ipv4() == ipv4)
                .take(4)
                .copied(),
        );
    }
    result.truncated = chosen.len() < addresses.len();
    result.addresses = std::thread::scope(|scope| {
        let jobs: Vec<_> = chosen
            .into_iter()
            .map(|addr| {
                let routes = &routes;
                scope.spawn(move || {
                    let ip = addr.ip();
                    let scope = match addr {
                        SocketAddr::V6(v6) => v6.scope_id(),
                        _ => 0,
                    };
                    let best = network::best_route(ip, scope);
                    let mut alternatives: Vec<_> = routes
                        .as_ref()
                        .into_iter()
                        .flatten()
                        .filter(|route| {
                            route
                                .prefix
                                .parse::<IpNet>()
                                .is_ok_and(|prefix| prefix.contains(&ip))
                                && best
                                    .as_ref()
                                    .map_or(true, |(selected, _)| !same_route(selected, route))
                        })
                        .cloned()
                        .collect();
                    alternatives.sort_by_key(|r| {
                        (
                            std::cmp::Reverse(
                                r.prefix
                                    .parse::<IpNet>()
                                    .map(|net| net.prefix_len())
                                    .unwrap_or(0),
                            ),
                            r.metric().unwrap_or(u64::MAX),
                            r.interface_index,
                        )
                    });
                    let (selected, source, lookup_error, decision) = match best {
                        Ok((route, source)) => {
                            let decision = explain(&route, &alternatives);
                            (
                                Some(route),
                                source,
                                routes.as_ref().err().cloned(),
                                decision,
                            )
                        }
                        Err(error) => (
                            None,
                            None,
                            Some(error),
                            "No Windows route selection was available.".into(),
                        ),
                    };
                    let tcp = run_tcp.then(|| {
                        match TcpStream::connect_timeout(&addr, Duration::from_secs(3)) {
                            Ok(_) => "Connected".into(),
                            Err(e) => match e.kind() {
                                std::io::ErrorKind::ConnectionRefused => {
                                    "Connection refused".into()
                                }
                                std::io::ErrorKind::TimedOut => "Timed out".into(),
                                _ => format!("Connection failed ({:?})", e.kind()),
                            },
                        }
                    });
                    AddressResult {
                        address: ip.to_string(),
                        family: if ip.is_ipv4() { 4 } else { 6 },
                        selected,
                        source,
                        alternatives,
                        decision,
                        lookup_error,
                        tcp,
                    }
                })
            })
            .collect();
        jobs.into_iter()
            .map(|job| job.join().expect("address worker"))
            .collect()
    });
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn supports_literals_urls_and_one_port() {
        assert_eq!(
            parse_target("https://home.test/path?q=ignored").unwrap(),
            ("home.test".into(), Some(443))
        );
        assert_eq!(
            parse_target("[2001:db8::4]:22").unwrap(),
            ("2001:db8::4".into(), Some(22))
        );
        assert_eq!(
            parse_target("2001:db8::443").unwrap(),
            ("2001:db8::443".into(), None)
        );
        assert!(parse_target("https://alice:secret@host.test").is_err());
        assert!(parse_target("home.test:0").is_err());
        assert!(parse_target("home.test:65536").is_err());
    }

    #[test]
    fn inspects_and_connects_to_a_local_listener() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let result = inspect(&listener.local_addr().unwrap().to_string(), true).unwrap();
        let address = &result.addresses[0];
        assert_eq!(address.address, "127.0.0.1");
        assert_eq!(address.tcp.as_deref(), Some("Connected"));
        assert!(address.selected.is_some());
    }
}
