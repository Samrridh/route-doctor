use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    net::{IpAddr, Ipv4Addr, Ipv6Addr},
    ptr, slice,
};
use windows_sys::Win32::{
    Foundation::{GetLastError, ERROR_NOT_FOUND, ERROR_SERVICE_DOES_NOT_EXIST},
    NetworkManagement::{
        IpHelper::*,
        Ndis::{
            IfOperStatusUp, MediaConnectStateConnected as MEDIA_CONNECTED,
            MediaConnectStateDisconnected as MEDIA_DISCONNECTED,
        },
    },
    Networking::WinSock::*,
    System::Services::*,
};

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Adapter {
    pub index: u32,
    pub name: String,
    pub description: String,
    pub kind: String,
    pub up: bool,
    pub hardware: bool,
    pub media_state: MediaState,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub addresses: Option<Vec<String>>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MediaState {
    Connected,
    Disconnected,
    Unknown,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Route {
    pub interface_index: u32,
    pub prefix: String,
    pub next_hop: Option<String>,
    pub route_metric: Option<u32>,
    pub interface_metric: Option<u32>,
}

impl Route {
    pub fn metric(&self) -> Option<u64> {
        Some(u64::from(self.route_metric?) + u64::from(self.interface_metric?))
    }
}

struct MibBuffer<T>(*mut T);

impl<T> Drop for MibBuffer<T> {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // The allocation belongs to the IP Helper API.
            unsafe { FreeMibTable(self.0.cast()) };
        }
    }
}

fn wide(buffer: &[u16]) -> String {
    let end = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..end])
}

pub fn adapters() -> Result<Vec<Adapter>, String> {
    let mut table = MibBuffer::<MIB_IF_TABLE2>(ptr::null_mut());
    let code = unsafe { GetIfTable2(&mut table.0) };
    if code != 0 || table.0.is_null() {
        return Err(format!("GetIfTable2 returned {code}"));
    }
    // IP Helper returns an inline array with NumEntries initialized rows.
    let rows = unsafe {
        slice::from_raw_parts(
            ptr::addr_of!((*table.0).Table).cast::<MIB_IF_ROW2>(),
            (*table.0).NumEntries as usize,
        )
    };
    let mut adapters: Vec<_> = rows
        .iter()
        .map(|row| Adapter {
            index: row.InterfaceIndex,
            name: wide(&row.Alias),
            description: wide(&row.Description),
            kind: match row.Type {
                6 => "Ethernet",
                23 => "PPP",
                24 => "Loopback",
                71 => "Wi-Fi",
                131 => "Tunnel",
                _ => "Network interface",
            }
            .into(),
            up: row.OperStatus == IfOperStatusUp,
            // HardwareInterface is the first bit in MIB_IF_ROW2.InterfaceAndOperStatusFlags.
            hardware: row.InterfaceAndOperStatusFlags._bitfield & 1 != 0,
            media_state: match row.MediaConnectState {
                MEDIA_CONNECTED => MediaState::Connected,
                MEDIA_DISCONNECTED => MediaState::Disconnected,
                _ => MediaState::Unknown,
            },
            addresses: None,
        })
        .collect();
    adapters.sort_by_key(|adapter| (!adapter.up, adapter.index));
    Ok(adapters)
}

fn address(socket: &SOCKADDR_INET) -> Option<IpAddr> {
    // The socket family identifies the initialized union field.
    unsafe {
        match socket.si_family {
            AF_INET => Some(Ipv4Addr::from(socket.Ipv4.sin_addr.S_un.S_addr.to_ne_bytes()).into()),
            AF_INET6 => Some(Ipv6Addr::from(socket.Ipv6.sin6_addr.u.Byte).into()),
            _ => None,
        }
    }
}

pub fn unicast_addresses() -> Result<HashMap<u32, Vec<String>>, String> {
    let mut table = MibBuffer::<MIB_UNICASTIPADDRESS_TABLE>(ptr::null_mut());
    let code = unsafe { GetUnicastIpAddressTable(AF_UNSPEC, &mut table.0) };
    let mut addresses: HashMap<u32, Vec<String>> = HashMap::new();
    if code == ERROR_NOT_FOUND {
        return Ok(addresses);
    }
    if code != 0 || table.0.is_null() {
        return Err(format!(
            "Windows adapter addresses unavailable (error {code})"
        ));
    }
    // Windows provides NumEntries initialized entries with the SDK row alignment.
    let rows = unsafe {
        slice::from_raw_parts(
            ptr::addr_of!((*table.0).Table).cast::<MIB_UNICASTIPADDRESS_ROW>(),
            (*table.0).NumEntries as usize,
        )
    };
    for row in rows {
        if let Some(ip) = address(&row.Address) {
            addresses
                .entry(row.InterfaceIndex)
                .or_default()
                .push(format!("{ip}/{}", row.OnLinkPrefixLength));
        }
    }
    for entries in addresses.values_mut() {
        entries.sort_unstable();
        entries.dedup();
    }
    Ok(addresses)
}

fn socket_address(addr: IpAddr, scope: u32) -> SOCKADDR_INET {
    match addr {
        IpAddr::V4(ip) => SOCKADDR_INET {
            Ipv4: SOCKADDR_IN {
                sin_family: AF_INET,
                sin_addr: IN_ADDR {
                    S_un: IN_ADDR_0 {
                        S_addr: u32::from_ne_bytes(ip.octets()),
                    },
                },
                ..Default::default()
            },
        },
        IpAddr::V6(ip) => SOCKADDR_INET {
            Ipv6: SOCKADDR_IN6 {
                sin6_family: AF_INET6,
                sin6_addr: IN6_ADDR {
                    u: IN6_ADDR_0 { Byte: ip.octets() },
                },
                Anonymous: SOCKADDR_IN6_0 {
                    sin6_scope_id: scope,
                },
                ..Default::default()
            },
        },
    }
}

fn as_route(
    row: &MIB_IPFORWARD_ROW2,
    metrics: &mut HashMap<(u32, u16), Option<u32>>,
) -> Option<Route> {
    let network = address(&row.DestinationPrefix.Prefix)?;
    let family = if network.is_ipv4() { AF_INET } else { AF_INET6 };
    let interface_metric = *metrics
        .entry((row.InterfaceIndex, family))
        .or_insert_with(|| {
            let mut iface = MIB_IPINTERFACE_ROW {
                Family: family,
                InterfaceLuid: row.InterfaceLuid,
                ..Default::default()
            };
            (unsafe { GetIpInterfaceEntry(&mut iface) } == 0).then_some(iface.Metric)
        });
    Some(Route {
        interface_index: row.InterfaceIndex,
        prefix: format!("{network}/{}", row.DestinationPrefix.PrefixLength),
        next_hop: address(&row.NextHop)
            .filter(|ip| !ip.is_unspecified())
            .map(|ip| ip.to_string()),
        route_metric: (row.Metric != u32::MAX).then_some(row.Metric),
        interface_metric,
    })
}

pub fn routes() -> Result<Vec<Route>, String> {
    let mut table = MibBuffer::<MIB_IPFORWARD_TABLE2>(ptr::null_mut());
    let code = unsafe { GetIpForwardTable2(AF_UNSPEC, &mut table.0) };
    if code != 0 || table.0.is_null() {
        return Err(format!("GetIpForwardTable2 returned {code}"));
    }
    let rows = unsafe {
        slice::from_raw_parts(
            ptr::addr_of!((*table.0).Table).cast::<MIB_IPFORWARD_ROW2>(),
            (*table.0).NumEntries as usize,
        )
    };
    let mut metrics = HashMap::new();
    Ok(rows
        .iter()
        .filter_map(|row| as_route(row, &mut metrics))
        .collect())
}

pub fn best_route(ip: IpAddr, scope: u32) -> Result<(Route, Option<String>), String> {
    let dest = socket_address(ip, scope);
    let mut row = MIB_IPFORWARD_ROW2::default();
    let mut source = SOCKADDR_INET::default();
    let code = unsafe {
        GetBestRoute2(
            ptr::null(),
            scope,
            ptr::null(),
            &dest,
            0,
            &mut row,
            &mut source,
        )
    };
    if code != 0 {
        return Err(format!("Windows could not select a route (error {code})"));
    }
    let selected = as_route(&row, &mut HashMap::new()).ok_or("Unsupported route address family")?;
    Ok((
        selected,
        address(&source)
            .filter(|ip| !ip.is_unspecified())
            .map(|ip| ip.to_string()),
    ))
}

struct ServiceHandle(SC_HANDLE);

impl Drop for ServiceHandle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { CloseServiceHandle(self.0) };
        }
    }
}

pub fn service_state(name: &str) -> Result<Option<&'static str>, String> {
    let manager =
        ServiceHandle(unsafe { OpenSCManagerW(ptr::null(), ptr::null(), SC_MANAGER_CONNECT) });
    if manager.0.is_null() {
        return Err(format!("Service manager unavailable (error {})", unsafe {
            GetLastError()
        }));
    }
    let name: Vec<u16> = name.encode_utf16().chain([0]).collect();
    let service =
        ServiceHandle(unsafe { OpenServiceW(manager.0, name.as_ptr(), SERVICE_QUERY_STATUS) });
    if service.0.is_null() {
        let code = unsafe { GetLastError() };
        return if code == ERROR_SERVICE_DOES_NOT_EXIST {
            Ok(None)
        } else {
            Err(format!("Service status unavailable (error {code})"))
        };
    }
    let mut status = SERVICE_STATUS::default();
    if unsafe { QueryServiceStatus(service.0, &mut status) } == 0 {
        return Err(format!("Service status unavailable (error {})", unsafe {
            GetLastError()
        }));
    }
    Ok(Some(match status.dwCurrentState {
        SERVICE_RUNNING => "Running",
        SERVICE_STOPPED => "Stopped",
        SERVICE_PAUSED => "Paused",
        _ => "Transitioning",
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_addresses_without_reversing_network_bytes() {
        for literal in ["192.168.2.3", "2001:db8::102:abcd"] {
            let ip: IpAddr = literal.parse().unwrap();
            assert_eq!(address(&socket_address(ip, 0)), Some(ip));
        }
    }

    #[test]
    fn windows_selects_the_loopback_route() {
        let ip: IpAddr = "127.0.0.1".parse().unwrap();
        let (route, source) = best_route(ip, 0).expect("Windows loopback lookup");
        let network: ipnet::IpNet = route.prefix.parse().unwrap();
        assert!(network.contains(&ip));
        assert_eq!(source.as_deref(), Some("127.0.0.1"));
        assert!(route.next_hop.is_none());
    }
}
