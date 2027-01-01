//! Notices when the way to a server leads through a VPN.

use std::net::Ipv4Addr;

use crate::{i18n::tr, sys};

/// The network connection that traffic to an address takes.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Connection {
    /// Name that the system shows, for example "Ethernet" or "CloudflareWARP".
    pub name: String,
    pub description: String,
    /// The system itself calls it a tunnel.
    pub tunnel: bool,
}

/// Words in the names of connections, and what players call the program.
const KNOWN: [(&str, &str); 13] = [
    ("cloudflare", "Cloudflare WARP"),
    ("nord", "NordVPN"),
    ("proton", "Proton VPN"),
    ("expressvpn", "ExpressVPN"),
    ("surfshark", "Surfshark"),
    ("mullvad", "Mullvad VPN"),
    ("cyberghost", "CyberGhost VPN"),
    ("windscribe", "Windscribe"),
    ("private internet access", "Private Internet Access"),
    ("tailscale", "Tailscale"),
    ("zerotier", "ZeroTier"),
    ("openvpn", "OpenVPN"),
    ("wireguard", "WireGuard"),
];

/// Words of connections that are a VPN although the system calls them ordinary.
const TELLING: [&str; 4] = ["vpn", "tap-windows", "wintun", "wireguard"];

/// Name of the VPN on the way to `address`, if there is one. A VPN that is open but does not
/// carry this traffic does not count.
pub fn on_the_way_to(address: Ipv4Addr) -> Option<String> {
    sys::connection_to(address).and_then(|connection| vpn_name(&connection))
}

fn vpn_name(connection: &Connection) -> Option<String> {
    let words = format!("{} {}", connection.name, connection.description).to_lowercase();
    let known = KNOWN.iter().find(|(word, _)| words.contains(word));
    if let Some((_, name)) = known {
        return Some((*name).into());
    }
    let is_vpn = connection.tunnel || TELLING.iter().any(|word| words.contains(word));
    is_vpn.then(|| match connection.name.trim() {
        "" => tr("A VPN").into(),
        name => tr!("The VPN \"{name}\"", name = name),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(name: &str, description: &str, tunnel: bool) -> Option<String> {
        vpn_name(&Connection {
            name: name.into(),
            description: description.into(),
            tunnel,
        })
    }

    #[test]
    fn names_a_vpn_as_players_know_it() {
        assert_eq!(
            name("CloudflareWARP", "Cloudflare WARP Interface Tunnel", true).as_deref(),
            Some("Cloudflare WARP")
        );
        assert_eq!(
            name("NordLynx", "NordLynx Tunnel", true).as_deref(),
            Some("NordVPN")
        );
        assert_eq!(
            name("Ethernet 3", "TAP-Windows Adapter V9", false).as_deref(),
            Some("The VPN \"Ethernet 3\"")
        );
        assert_eq!(name("tun0", "", true).as_deref(), Some("The VPN \"tun0\""));
    }

    #[test]
    fn ordinary_connections_are_no_vpn() {
        for (connection, description) in [
            ("Ethernet", "Realtek PCIe GbE Family Controller"),
            ("Wi-Fi", "Intel(R) Wi-Fi 6 AX201 160MHz"),
            ("vEthernet (External)", "Hyper-V Virtual Ethernet Adapter"),
            // Dialling in over DSL looks similar to Windows.
            ("Broadband Connection", "Broadband Connection"),
        ] {
            assert_eq!(name(connection, description, false), None, "{connection}");
        }
    }

    #[test]
    fn looking_works_on_any_machine() {
        let _ = on_the_way_to(Ipv4Addr::LOCALHOST);
    }
}
