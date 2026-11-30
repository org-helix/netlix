//! Topology data model: devices, interfaces, links. Pure data, no UI.

use crate::i18n::tr;
use crate::tf;
use serde::{Deserialize, Serialize};
use std::net::Ipv4Addr;

pub type DeviceId = u32;

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum DeviceKind {
    Pc,
    Server,
    Switch,
    Router,
    Cloud,
}

impl DeviceKind {
    pub const ALL: [DeviceKind; 5] = [
        DeviceKind::Pc,
        DeviceKind::Server,
        DeviceKind::Switch,
        DeviceKind::Router,
        DeviceKind::Cloud,
    ];

    /// Kind name in the current language; also the prefix of auto-generated
    /// names ("PC1", "Routeur2"…).
    pub fn label(self) -> &'static str {
        match self {
            DeviceKind::Pc => "PC",
            DeviceKind::Server => tr("Serveur", "Server"),
            DeviceKind::Switch => "Switch",
            DeviceKind::Router => tr("Routeur", "Router"),
            DeviceKind::Cloud => "Internet",
        }
    }

    /// "un routeur" / "a router", for sentences.
    pub fn with_article(self) -> &'static str {
        match self {
            DeviceKind::Pc => tr("un PC", "a PC"),
            DeviceKind::Server => tr("un serveur", "a server"),
            DeviceKind::Switch => tr("un switch", "a switch"),
            DeviceKind::Router => tr("un routeur", "a router"),
            DeviceKind::Cloud => tr("un nuage Internet", "an Internet cloud"),
        }
    }

    /// End hosts: one NIC, a default gateway, never forward packets.
    pub fn is_host(self) -> bool {
        matches!(self, DeviceKind::Pc | DeviceKind::Server)
    }

    /// Layer-3 forwarders: several routed interfaces and a static route table.
    pub fn is_router(self) -> bool {
        matches!(self, DeviceKind::Router | DeviceKind::Cloud)
    }

    /// Layer-2 only: ports carry no IP address.
    pub fn is_switch(self) -> bool {
        matches!(self, DeviceKind::Switch)
    }

    fn default_interfaces(self) -> Vec<Interface> {
        let names: Vec<String> = match self {
            DeviceKind::Pc | DeviceKind::Server => vec!["eth0".into()],
            DeviceKind::Switch => (1..=8).map(|i| format!("Fa0/{i}")).collect(),
            DeviceKind::Router => (0..4).map(|i| format!("Gi0/{i}")).collect(),
            DeviceKind::Cloud => (0..4).map(|i| format!("wan{i}")).collect(),
        };
        names.into_iter().map(Interface::new).collect()
    }
}

/// An IPv4 address with its prefix length (10.0.0.1/24).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct IpConfig {
    pub addr: Ipv4Addr,
    pub prefix: u8,
}

impl IpConfig {
    pub fn new(addr: Ipv4Addr, prefix: u8) -> Self {
        Self {
            addr,
            prefix: prefix.min(32),
        }
    }

    pub fn network(&self) -> Ipv4Addr {
        network(self.addr, self.prefix)
    }

    pub fn contains(&self, ip: Ipv4Addr) -> bool {
        network(ip, self.prefix) == self.network()
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Interface {
    pub name: String,
    #[serde(default)]
    pub ip: Option<IpConfig>,
    /// A DHCP server on this interface (routers, Internet and servers).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dhcp: Option<DhcpPool>,
    /// Switch ports: access to one VLAN, or a trunk carrying several (802.1Q).
    #[serde(default, skip_serializing_if = "VlanMode::is_default")]
    pub vlan: VlanMode,
    /// Router ports: subinterfaces (`Gi0/0.10`), one per VLAN arriving tagged on a trunk.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub subifs: Vec<SubIf>,
}

impl Interface {
    pub fn new(name: String) -> Self {
        Self {
            name,
            ip: None,
            dhcp: None,
            vlan: VlanMode::default(),
            subifs: Vec::new(),
        }
    }
}

/// VLAN 1 is where every port starts, as on a real switch.
pub const DEFAULT_VLAN: u16 = 1;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub enum VlanMode {
    /// Untagged frames, all in one VLAN.
    Access(u16),
    /// Frames of several VLANs, tagged with 802.1Q, except the native VLAN which goes
    /// untagged. An empty `allowed` list carries every VLAN.
    Trunk {
        native: u16,
        #[serde(default)]
        allowed: Vec<u16>,
    },
}

impl Default for VlanMode {
    fn default() -> Self {
        VlanMode::Access(DEFAULT_VLAN)
    }
}

impl VlanMode {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// Whether frames of `vlan` may cross this port.
    pub fn carries(&self, vlan: u16) -> bool {
        match self {
            VlanMode::Access(v) => *v == vlan,
            VlanMode::Trunk { allowed, .. } => allowed.is_empty() || allowed.contains(&vlan),
        }
    }

    /// The 802.1Q tag a frame of `vlan` leaves this port with (none on access ports and for
    /// a trunk's native VLAN).
    pub fn tag(&self, vlan: u16) -> Option<u16> {
        match self {
            VlanMode::Access(_) => None,
            VlanMode::Trunk { native, .. } => (vlan != *native).then_some(vlan),
        }
    }
}

/// A router subinterface: its own address, for the frames of one VLAN.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct SubIf {
    pub vlan: u16,
    #[serde(default)]
    pub ip: Option<IpConfig>,
}

/// An interface as the IP layer sees it: a physical port (untagged), or one of its
/// subinterfaces (tagged with `vlan`).
#[derive(Clone, Debug, PartialEq)]
pub struct Logical {
    pub phys: usize,
    pub vlan: Option<u16>,
    pub ip: Option<IpConfig>,
}

fn default_lease() -> u32 {
    1440
}

/// What a DHCP server hands out: `count` addresses from `start`, with the mask of the
/// interface it serves, a default gateway and a lease time (shown, not counted down).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct DhcpPool {
    pub start: Ipv4Addr,
    pub count: u16,
    #[serde(default)]
    pub gateway: Option<Ipv4Addr>,
    #[serde(default = "default_lease")]
    pub lease_minutes: u32,
}

impl DhcpPool {
    /// A sensible pool for an interface: 100 addresses from .100 of its network, with the
    /// interface itself as gateway when it is a router.
    pub fn suggested(iface: IpConfig, router: bool) -> Self {
        let net = u32::from(iface.network());
        let size = if iface.prefix >= 32 {
            1
        } else {
            1u64 << (32 - iface.prefix)
        };
        let first = if size > 200 { net + 100 } else { net + 1 };
        let last = (net as u64 + size).saturating_sub(2) as u32;
        Self {
            start: Ipv4Addr::from(first),
            count: last.saturating_sub(first).saturating_add(1).min(100) as u16,
            gateway: router.then_some(iface.addr),
            lease_minutes: default_lease(),
        }
    }

    pub fn addresses(&self) -> impl Iterator<Item = Ipv4Addr> + '_ {
        let start = u32::from(self.start);
        (0..u32::from(self.count)).filter_map(move |i| start.checked_add(i).map(Ipv4Addr::from))
    }

    pub fn contains(&self, ip: Ipv4Addr) -> bool {
        let (s, x) = (u32::from(self.start), u32::from(ip));
        x >= s && x - s < u32::from(self.count)
    }

    pub fn last(&self) -> Ipv4Addr {
        Ipv4Addr::from(
            u32::from(self.start).saturating_add(u32::from(self.count).saturating_sub(1)),
        )
    }
}

/// Static route: packets for `dest/prefix` are sent to `next_hop`.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct Route {
    pub dest: Ipv4Addr,
    pub prefix: u8,
    pub next_hop: Ipv4Addr,
}

impl Route {
    pub fn matches(&self, ip: Ipv4Addr) -> bool {
        network(ip, self.prefix) == network(self.dest, self.prefix)
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Device {
    pub id: DeviceId,
    pub kind: DeviceKind,
    pub name: String,
    pub pos: [f32; 2],
    pub interfaces: Vec<Interface>,
    /// Default gateway (hosts only).
    #[serde(default)]
    pub gateway: Option<Ipv4Addr>,
    /// Static routes (routers and Internet only).
    #[serde(default)]
    pub routes: Vec<Route>,
    /// Hosts only: get the address, mask and gateway from a DHCP server instead of
    /// `interfaces[0].ip` and `gateway`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub dhcp_client: bool,
}

impl Device {
    /// Physical interfaces first (same indices), then every subinterface, port by port.
    pub fn logical(&self) -> Vec<Logical> {
        let phys = self.interfaces.iter().enumerate().map(|(i, x)| Logical {
            phys: i,
            vlan: None,
            ip: x.ip,
        });
        let subs = self.interfaces.iter().enumerate().flat_map(|(i, x)| {
            x.subifs.iter().map(move |s| Logical {
                phys: i,
                vlan: Some(s.vlan),
                ip: s.ip,
            })
        });
        phys.chain(subs).collect()
    }

    /// "Gi0/0" for a port, "Gi0/0.10" for a subinterface.
    pub fn logical_name(&self, index: usize) -> String {
        match self.logical().get(index) {
            Some(Logical {
                phys, vlan: None, ..
            }) => self.interfaces[*phys].name.clone(),
            Some(Logical {
                phys,
                vlan: Some(v),
                ..
            }) => format!("{}.{v}", self.interfaces[*phys].name),
            None => "?".into(),
        }
    }
}

/// One side of a link: a device and the index of one of its interfaces.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub struct Endpoint {
    pub device: DeviceId,
    pub iface: usize,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct Link {
    pub a: Endpoint,
    pub b: Endpoint,
}

impl Link {
    pub fn other(&self, ep: Endpoint) -> Option<Endpoint> {
        if self.a == ep {
            Some(self.b)
        } else if self.b == ep {
            Some(self.a)
        } else {
            None
        }
    }

    pub fn touches(&self, device: DeviceId) -> bool {
        self.a.device == device || self.b.device == device
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkError {
    SameDevice,
    NoFreePort(String),
    AlreadyLinked,
}

impl std::fmt::Display for LinkError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let text = match self {
            LinkError::SameDevice => tr(
                "Un appareil ne peut pas être relié à lui-même.",
                "A device can't be linked to itself.",
            )
            .to_owned(),
            LinkError::NoFreePort(name) => {
                tf!(
                    "{name} n'a plus de port libre.",
                    "{name} has no free port left."
                )
            }
            LinkError::AlreadyLinked => tr(
                "Ces appareils sont déjà reliés.",
                "These devices are already linked.",
            )
            .to_owned(),
        };
        f.write_str(&text)
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Topology {
    pub devices: Vec<Device>,
    pub links: Vec<Link>,
    #[serde(default)]
    next_id: DeviceId,
    /// Instructions, goals and locked devices, when the file is an exercise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exercise: Option<crate::exercise::Exercise>,
}

impl Topology {
    pub fn device(&self, id: DeviceId) -> Option<&Device> {
        self.devices.iter().find(|d| d.id == id)
    }

    pub fn device_mut(&mut self, id: DeviceId) -> Option<&mut Device> {
        self.devices.iter_mut().find(|d| d.id == id)
    }

    pub fn add_device(&mut self, kind: DeviceKind, pos: [f32; 2]) -> DeviceId {
        // Keep ids unique even for files written by hand without `next_id`.
        let max_id = self.devices.iter().map(|d| d.id + 1).max().unwrap_or(0);
        let id = self.next_id.max(max_id);
        self.next_id = id + 1;
        let name = self.unique_name(kind.label());
        self.devices.push(Device {
            id,
            kind,
            name,
            pos,
            interfaces: kind.default_interfaces(),
            gateway: None,
            routes: Vec::new(),
            dhcp_client: false,
        });
        id
    }

    fn unique_name(&self, prefix: &str) -> String {
        (1..)
            .map(|n| format!("{prefix}{n}"))
            .find(|n| !self.devices.iter().any(|d| &d.name == n))
            .expect("infinite iterator")
    }

    pub fn remove_device(&mut self, id: DeviceId) {
        self.devices.retain(|d| d.id != id);
        self.links.retain(|l| !l.touches(id));
        if let Some(ex) = &mut self.exercise {
            ex.locked.retain(|x| *x != id);
            ex.goals.retain(|g| !g.devices().contains(&id));
        }
    }

    pub fn link_at(&self, ep: Endpoint) -> Option<(usize, &Link)> {
        self.links
            .iter()
            .enumerate()
            .find(|(_, l)| l.a == ep || l.b == ep)
    }

    pub fn is_linked(&self, ep: Endpoint) -> bool {
        self.link_at(ep).is_some()
    }

    pub fn free_port(&self, device: DeviceId) -> Option<Endpoint> {
        let dev = self.device(device)?;
        (0..dev.interfaces.len())
            .map(|iface| Endpoint { device, iface })
            .find(|ep| !self.is_linked(*ep))
    }

    /// Link two devices on their first free ports.
    pub fn connect(&mut self, a: DeviceId, b: DeviceId) -> Result<usize, LinkError> {
        if a == b {
            return Err(LinkError::SameDevice);
        }
        if self.links.iter().any(|l| l.touches(a) && l.touches(b)) {
            return Err(LinkError::AlreadyLinked);
        }
        let name = |id| self.device(id).map(|d| d.name.clone()).unwrap_or_default();
        let ea = self
            .free_port(a)
            .ok_or_else(|| LinkError::NoFreePort(name(a)))?;
        let eb = self
            .free_port(b)
            .ok_or_else(|| LinkError::NoFreePort(name(b)))?;
        self.links.push(Link { a: ea, b: eb });
        Ok(self.links.len() - 1)
    }

    pub fn iface_name(&self, ep: Endpoint) -> &str {
        self.device(ep.device)
            .and_then(|d| d.interfaces.get(ep.iface))
            .map_or("?", |i| i.name.as_str())
    }
}

// ── IPv4 helpers ────────────────────────────────────────────────────────────

pub fn prefix_to_mask(prefix: u8) -> Ipv4Addr {
    let p = prefix.min(32) as u32;
    let bits = if p == 0 { 0 } else { u32::MAX << (32 - p) };
    Ipv4Addr::from(bits)
}

/// Dotted mask → prefix length; `None` if the mask is not contiguous.
pub fn mask_to_prefix(mask: Ipv4Addr) -> Option<u8> {
    let bits = u32::from(mask);
    let ones = bits.leading_ones();
    (bits.checked_shl(ones).unwrap_or(0) == 0).then_some(ones as u8)
}

/// Accepts "255.255.255.0", "/24" or "24".
pub fn parse_mask(s: &str) -> Option<u8> {
    let s = s.trim();
    let digits = s.strip_prefix('/').unwrap_or(s);
    if let Ok(p) = digits.parse::<u8>() {
        return (p <= 32).then_some(p);
    }
    mask_to_prefix(s.parse().ok()?)
}

pub fn network(ip: Ipv4Addr, prefix: u8) -> Ipv4Addr {
    Ipv4Addr::from(u32::from(ip) & u32::from(prefix_to_mask(prefix)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masks_round_trip() {
        for p in 0..=32u8 {
            assert_eq!(mask_to_prefix(prefix_to_mask(p)), Some(p));
        }
        assert_eq!(mask_to_prefix("255.0.255.0".parse().unwrap()), None);
        assert_eq!(parse_mask("255.255.255.0"), Some(24));
        assert_eq!(parse_mask("/16"), Some(16));
        assert_eq!(parse_mask("8"), Some(8));
        assert_eq!(parse_mask("33"), None);
        assert_eq!(parse_mask("abc"), None);
    }

    #[test]
    fn connect_uses_free_ports_and_rejects_duplicates() {
        let mut t = Topology::default();
        let pc = t.add_device(DeviceKind::Pc, [0.0, 0.0]);
        let sw = t.add_device(DeviceKind::Switch, [0.0, 0.0]);
        let pc2 = t.add_device(DeviceKind::Pc, [0.0, 0.0]);
        t.connect(pc, sw).unwrap();
        assert_eq!(t.connect(pc, sw), Err(LinkError::AlreadyLinked));
        assert!(matches!(t.connect(pc, pc2), Err(LinkError::NoFreePort(_))));
        t.connect(pc2, sw).unwrap();
        assert_eq!(t.links[1].b.iface, 1);
        assert_eq!(t.device(pc2).unwrap().name, "PC2");
        t.remove_device(sw);
        assert!(t.links.is_empty());
    }
}
