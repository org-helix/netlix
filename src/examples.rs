//! Built-in examples, listed in File → Examples.

use crate::exercise::{Exercise, Goal};
use crate::model::{DeviceKind, IpConfig, Route, SubIf, Topology, VlanMode};

pub struct Example {
    pub name_fr: &'static str,
    pub name_en: &'static str,
    pub build: fn() -> Topology,
    /// Destination put in the ping bar, from the first device.
    pub ping_dst: &'static str,
}

pub const ALL: &[Example] = &[
    Example {
        name_fr: "Bureau : deux réseaux et Internet",
        name_en: "Office: two networks and the Internet",
        build: office,
        ping_dst: "8.8.8.8",
    },
    Example {
        name_fr: "Deux VLAN et un routeur sur trunk",
        name_en: "Two VLANs and a router on a trunk",
        build: vlans,
        ping_dst: "192.168.20.12",
    },
    Example {
        name_fr: "Exercice 1 : la passerelle manquante",
        name_en: "Exercise 1: the missing gateway",
        build: exercise_gateway,
        ping_dst: "10.0.2.10",
    },
    Example {
        name_fr: "Exercice 2 : la route manquante",
        name_en: "Exercise 2: the missing route",
        build: exercise_route,
        ping_dst: "10.0.3.10",
    },
    Example {
        name_fr: "Exercice 3 : la boucle de switchs",
        name_en: "Exercise 3: the switching loop",
        build: exercise_loop,
        ping_dst: "10.0.0.12",
    },
];

fn set_ip(t: &mut Topology, id: u32, iface: usize, addr: &str, prefix: u8) {
    t.device_mut(id).expect("exists").interfaces[iface].ip = Some(IpConfig::new(ip(addr), prefix));
}

/// PC1 has no default gateway: it reaches its own network, not the server's.
pub fn exercise_gateway() -> Topology {
    let mut t = Topology::default();
    let pc1 = t.add_device(DeviceKind::Pc, [80.0, 170.0]);
    let sw1 = t.add_device(DeviceKind::Switch, [260.0, 170.0]);
    let r1 = t.add_device(DeviceKind::Router, [460.0, 170.0]);
    let sw2 = t.add_device(DeviceKind::Switch, [660.0, 170.0]);
    let srv = t.add_device(DeviceKind::Server, [840.0, 170.0]);
    for (a, b) in [(pc1, sw1), (sw1, r1), (r1, sw2), (srv, sw2)] {
        t.connect(a, b).expect("free ports");
    }
    set_ip(&mut t, pc1, 0, "10.0.1.10", 24);
    set_ip(&mut t, r1, 0, "10.0.1.1", 24);
    set_ip(&mut t, r1, 1, "10.0.2.1", 24);
    set_ip(&mut t, srv, 0, "10.0.2.10", 24);
    t.device_mut(srv).expect("exists").gateway = Some(ip("10.0.2.1"));
    t.exercise = Some(Exercise {
        title_fr: "La passerelle manquante".into(),
        title_en: "The missing gateway".into(),
        instructions_fr: "PC1 n'arrive pas à joindre Serveur1, sur un autre réseau. Trouvez \
                          ce qui manque à PC1 et corrigez-le. Le routeur et le serveur sont \
                          déjà bien configurés."
            .into(),
        instructions_en: "PC1 cannot reach Server1, on another network. Find what PC1 is \
                          missing and fix it. The router and the server are already set up."
            .into(),
        goals: vec![Goal::Reach {
            from: pc1,
            to: ip("10.0.2.10"),
        }],
        locked: vec![sw1, r1, sw2, srv],
    });
    t
}

/// R1 does not know where 10.0.3.0/24 is: the ping leaves PC1 and dies at R1.
pub fn exercise_route() -> Topology {
    let mut t = Topology::default();
    let pc1 = t.add_device(DeviceKind::Pc, [80.0, 170.0]);
    let r1 = t.add_device(DeviceKind::Router, [300.0, 170.0]);
    let r2 = t.add_device(DeviceKind::Router, [540.0, 170.0]);
    let srv = t.add_device(DeviceKind::Server, [780.0, 170.0]);
    for (a, b) in [(pc1, r1), (r1, r2), (r2, srv)] {
        t.connect(a, b).expect("free ports");
    }
    set_ip(&mut t, pc1, 0, "10.0.1.10", 24);
    set_ip(&mut t, r1, 0, "10.0.1.1", 24);
    set_ip(&mut t, r1, 1, "10.0.12.1", 30);
    set_ip(&mut t, r2, 0, "10.0.12.2", 30);
    set_ip(&mut t, r2, 1, "10.0.3.1", 24);
    set_ip(&mut t, srv, 0, "10.0.3.10", 24);
    t.device_mut(pc1).expect("exists").gateway = Some(ip("10.0.1.1"));
    t.device_mut(srv).expect("exists").gateway = Some(ip("10.0.3.1"));
    t.device_mut(r2).expect("exists").routes.push(Route {
        dest: ip("10.0.1.0"),
        prefix: 24,
        next_hop: ip("10.0.12.1"),
    });
    t.exercise = Some(Exercise {
        title_fr: "La route manquante".into(),
        title_en: "The missing route".into(),
        instructions_fr: "PC1 doit joindre Serveur1, deux routeurs plus loin. Routeur2 sait \
                          revenir vers PC1, mais Routeur1 ne sait pas où se trouve le réseau du \
                          serveur. Ajoutez la route statique qui manque sur Routeur1. Astuce : \
                          un traceroute montre où le paquet s'arrête."
            .into(),
        instructions_en: "PC1 must reach Server1, two routers away. Router2 knows the way back \
                          to PC1, but Router1 does not know where the server's network is. Add \
                          the missing static route on Router1. Tip: a traceroute shows where the \
                          packet stops."
            .into(),
        goals: vec![
            Goal::Route {
                device: r1,
                dest: ip("10.0.3.0"),
                prefix: 24,
            },
            Goal::Reach {
                from: pc1,
                to: ip("10.0.3.10"),
            },
        ],
        locked: vec![pc1, r2, srv],
    });
    t
}

/// Three switches in a triangle: every broadcast loops forever (no spanning tree).
pub fn exercise_loop() -> Topology {
    let mut t = Topology::default();
    let pc1 = t.add_device(DeviceKind::Pc, [60.0, 120.0]);
    let pc2 = t.add_device(DeviceKind::Pc, [860.0, 120.0]);
    let sw1 = t.add_device(DeviceKind::Switch, [280.0, 120.0]);
    let sw2 = t.add_device(DeviceKind::Switch, [640.0, 120.0]);
    let sw3 = t.add_device(DeviceKind::Switch, [460.0, 340.0]);
    for (a, b) in [(pc1, sw1), (pc2, sw2), (sw1, sw2), (sw2, sw3), (sw3, sw1)] {
        t.connect(a, b).expect("free ports");
    }
    set_ip(&mut t, pc1, 0, "10.0.0.11", 24);
    set_ip(&mut t, pc2, 0, "10.0.0.12", 24);
    t.exercise = Some(Exercise {
        title_fr: "La boucle de switchs".into(),
        title_en: "The switching loop".into(),
        instructions_fr: "PC1 et PC2 sont sur le même réseau, pourtant le ping échoue : les \
                          trames tournent sans fin entre les trois switchs (tempête de \
                          broadcast). Sans spanning tree, retirez ce qu'il faut pour casser la \
                          boucle tout en gardant PC1 et PC2 reliés."
            .into(),
        instructions_en: "PC1 and PC2 are on the same network, yet the ping fails: frames loop \
                          forever between the three switches (a broadcast storm). With no \
                          spanning tree, remove what it takes to break the loop while keeping \
                          PC1 and PC2 connected."
            .into(),
        goals: vec![Goal::Reach {
            from: pc1,
            to: ip("10.0.0.12"),
        }],
        locked: vec![pc1, pc2],
    });
    t
}
use std::net::Ipv4Addr;

fn ip(s: &str) -> Ipv4Addr {
    s.parse().expect("valid literal")
}

pub fn office() -> Topology {
    let mut t = Topology::default();
    let pc1 = t.add_device(DeviceKind::Pc, [80.0, 80.0]);
    let pc2 = t.add_device(DeviceKind::Pc, [80.0, 260.0]);
    let sw1 = t.add_device(DeviceKind::Switch, [260.0, 170.0]);
    let r1 = t.add_device(DeviceKind::Router, [460.0, 170.0]);
    let sw2 = t.add_device(DeviceKind::Switch, [660.0, 170.0]);
    let srv = t.add_device(DeviceKind::Server, [840.0, 170.0]);
    let net = t.add_device(DeviceKind::Cloud, [460.0, -40.0]);

    for (a, b) in [
        (pc1, sw1),
        (pc2, sw1),
        (sw1, r1),
        (r1, sw2),
        (srv, sw2),
        (r1, net),
    ] {
        t.connect(a, b).expect("example ports are free");
    }

    let mut set = |id, iface: usize, addr: &str, prefix| {
        t.device_mut(id).expect("exists").interfaces[iface].ip =
            Some(IpConfig::new(ip(addr), prefix));
    };
    set(pc1, 0, "10.0.1.10", 24);
    set(pc2, 0, "10.0.1.11", 24);
    set(srv, 0, "10.0.2.10", 24);
    set(r1, 0, "10.0.1.1", 24);
    set(r1, 1, "10.0.2.1", 24);
    set(r1, 2, "203.0.113.2", 30);
    set(net, 0, "203.0.113.1", 30);
    set(net, 1, "8.8.8.8", 32); // a public host living "in" the Internet

    for (id, gw) in [(pc1, "10.0.1.1"), (pc2, "10.0.1.1"), (srv, "10.0.2.1")] {
        t.device_mut(id).expect("exists").gateway = Some(ip(gw));
    }
    t.device_mut(r1).expect("exists").routes.push(Route {
        dest: ip("0.0.0.0"),
        prefix: 0,
        next_hop: ip("203.0.113.1"),
    });
    t.device_mut(net).expect("exists").routes.push(Route {
        dest: ip("10.0.0.0"),
        prefix: 8,
        next_hop: ip("203.0.113.2"),
    });
    t
}

/// PC1 and PC3 in VLAN 10, PC2 in VLAN 20, on one switch; the router routes between them
/// over a trunk with one subinterface per VLAN (router-on-a-stick).
pub fn vlans() -> Topology {
    let mut t = Topology::default();
    let pc1 = t.add_device(DeviceKind::Pc, [80.0, 60.0]);
    let pc2 = t.add_device(DeviceKind::Pc, [80.0, 220.0]);
    let pc3 = t.add_device(DeviceKind::Pc, [80.0, 380.0]);
    let sw = t.add_device(DeviceKind::Switch, [320.0, 220.0]);
    let r1 = t.add_device(DeviceKind::Router, [560.0, 220.0]);
    for pc in [pc1, pc2, pc3] {
        t.connect(pc, sw).expect("free ports");
    }
    t.connect(sw, r1).expect("free ports"); // SW Fa0/4 ↔ R1 Gi0/0

    let ports = &mut t.device_mut(sw).expect("exists").interfaces;
    ports[0].vlan = VlanMode::Access(10);
    ports[1].vlan = VlanMode::Access(20);
    ports[2].vlan = VlanMode::Access(10);
    ports[3].vlan = VlanMode::Trunk {
        native: 1,
        allowed: vec![10, 20],
    };
    t.device_mut(r1).expect("exists").interfaces[0].subifs = vec![
        SubIf {
            vlan: 10,
            ip: Some(IpConfig::new(ip("192.168.10.1"), 24)),
        },
        SubIf {
            vlan: 20,
            ip: Some(IpConfig::new(ip("192.168.20.1"), 24)),
        },
    ];
    for (pc, addr, gw) in [
        (pc1, "192.168.10.11", "192.168.10.1"),
        (pc2, "192.168.20.12", "192.168.20.1"),
        (pc3, "192.168.10.13", "192.168.10.1"),
    ] {
        let d = t.device_mut(pc).expect("exists");
        d.interfaces[0].ip = Some(IpConfig::new(ip(addr), 24));
        d.gateway = Some(ip(gw));
    }
    t
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::ping;

    #[test]
    fn example_pings_work() {
        let t = office();
        let pc1 = t.devices[0].id;
        for dst in ["10.0.1.11", "10.0.2.10", "203.0.113.1", "8.8.8.8"] {
            let r = ping(&t, &crate::sim::NetState::default(), pc1, ip(dst));
            assert!(r.success, "{dst}: {}", r.summary);
        }
    }
}

#[cfg(test)]
mod shipped {
    /// `examples/office.netlix` must stay identical to `office()`.
    /// Regenerate with `NETLIX_WRITE_EXAMPLE=1 cargo test shipped`.
    #[test]
    fn shipped_example_matches() {
        // Device names follow the language; the shipped file is the French default.
        crate::i18n::set_lang(crate::i18n::Lang::Fr);
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/examples/office.netlix");
        let text = crate::io::to_string(&super::office());
        if std::env::var_os("NETLIX_WRITE_EXAMPLE").is_some() {
            std::fs::write(path, &text).unwrap();
        }
        let shipped = std::fs::read_to_string(path).unwrap().replace("\r\n", "\n");
        assert_eq!(
            shipped, text,
            "run NETLIX_WRITE_EXAMPLE=1 cargo test shipped"
        );
    }
}
