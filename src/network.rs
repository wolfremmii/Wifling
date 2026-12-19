//! Finding the address at which a phone on the same Wi-Fi can reach this computer.

use std::cmp::Reverse;
use std::net::Ipv4Addr;

/// Adapters created by VPNs and virtual machines. A phone on the Wi-Fi cannot reach them.
const VIRTUAL_HINTS: [&str; 18] = [
    "vethernet",
    "virtual",
    "vmware",
    "vbox",
    "hyper-v",
    "wsl",
    "docker",
    "bridge",
    "tailscale",
    "zerotier",
    "wireguard",
    "openvpn",
    "vpn",
    "tun",
    "tap",
    "utun",
    "hamachi",
    "bluetooth",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub adapter: String,
    pub ip: Ipv4Addr,
}

/// Addresses of this computer, the most likely one first.
pub fn candidates() -> std::io::Result<Vec<Candidate>> {
    let found = if_addrs::get_if_addrs()?
        .into_iter()
        .filter_map(|interface| match interface.ip() {
            std::net::IpAddr::V4(ip) => Some(Candidate {
                adapter: interface.name,
                ip,
            }),
            std::net::IpAddr::V6(_) => None,
        })
        .collect();
    Ok(rank(found))
}

fn rank(mut found: Vec<Candidate>) -> Vec<Candidate> {
    found.retain(|c| !c.ip.is_loopback() && !c.ip.is_link_local() && !c.ip.is_unspecified());
    // The sort is stable, so equal addresses stay in the order the system reported them.
    found.sort_by_key(|c| Reverse(score(c)));
    found
}

fn score(candidate: &Candidate) -> i32 {
    let adapter = candidate.adapter.to_lowercase();
    let range = match candidate.ip.octets() {
        [192, 168, ..] => 30,
        [10, ..] => 20,
        [172, 16..=31, ..] => 10,
        _ => 0,
    };
    let is_virtual = VIRTUAL_HINTS.iter().any(|hint| adapter.contains(hint));
    range - if is_virtual { 100 } else { 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn candidate(adapter: &str, ip: [u8; 4]) -> Candidate {
        Candidate {
            adapter: adapter.to_owned(),
            ip: ip.into(),
        }
    }

    #[test]
    fn prefers_wifi_to_vpn_and_virtual_adapters() {
        let ranked = rank(vec![
            candidate("Loopback", [127, 0, 0, 1]),
            candidate("vEthernet (WSL)", [172, 28, 0, 1]),
            candidate("VirtualBox Host-Only", [192, 168, 56, 1]),
            candidate("WireGuard", [10, 8, 0, 2]),
            candidate("Wi-Fi", [192, 168, 1, 20]),
        ]);
        assert_eq!(ranked[0].adapter, "Wi-Fi");
        assert_eq!(ranked.len(), 4);
    }

    #[test]
    fn drops_addresses_without_a_network() {
        let ranked = rank(vec![
            candidate("Ethernet", [169, 254, 10, 1]),
            candidate("Loopback", [127, 0, 0, 1]),
        ]);
        assert!(ranked.is_empty());
    }

    #[test]
    fn works_with_non_latin_adapter_names() {
        let ranked = rank(vec![
            candidate("Сеть VPN", [10, 0, 0, 2]),
            candidate("Беспроводная сеть", [10, 0, 0, 5]),
        ]);
        assert_eq!(ranked[0].adapter, "Беспроводная сеть");
    }
}
