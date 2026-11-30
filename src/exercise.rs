//! Exercises: a topology can carry instructions, goals netlix checks, and devices the
//! student may not change. Pure data and checks; the windows are in `exercise_ui.rs`.

use crate::i18n::{Lang, lang, tr};
use crate::model::{DeviceId, Topology, network};
use crate::sim::{self, NetState};
use crate::tf;
use serde::{Deserialize, Serialize};
use std::net::Ipv4Addr;

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Exercise {
    #[serde(default)]
    pub title_fr: String,
    #[serde(default)]
    pub title_en: String,
    #[serde(default)]
    pub instructions_fr: String,
    #[serde(default)]
    pub instructions_en: String,
    #[serde(default)]
    pub goals: Vec<Goal>,
    /// Devices the student cannot configure, delete or relink.
    #[serde(default)]
    pub locked: Vec<DeviceId>,
}

/// Something netlix can check on the topology.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub enum Goal {
    /// A ping from `from` to `to` succeeds.
    Reach { from: DeviceId, to: Ipv4Addr },
    /// A ping from `from` to `to` fails (isolation, a VLAN, a missing route on purpose).
    Isolated { from: DeviceId, to: Ipv4Addr },
    /// `device` has a route to `dest/prefix`: a static route, or a connected network.
    Route {
        device: DeviceId,
        dest: Ipv4Addr,
        prefix: u8,
    },
}

impl Exercise {
    /// The title in the interface language, or the other one when it is the only one.
    pub fn title(&self) -> &str {
        pick(&self.title_fr, &self.title_en)
    }

    pub fn instructions(&self) -> &str {
        pick(&self.instructions_fr, &self.instructions_en)
    }

    pub fn is_locked(&self, id: DeviceId) -> bool {
        self.locked.contains(&id)
    }
}

fn pick<'a>(fr: &'a str, en: &'a str) -> &'a str {
    let (first, second) = match lang() {
        Lang::Fr => (fr, en),
        Lang::En => (en, fr),
    };
    if first.trim().is_empty() {
        second
    } else {
        first
    }
}

impl Topology {
    /// Whether an exercise forbids changing this device.
    pub fn is_locked(&self, id: DeviceId) -> bool {
        self.exercise.as_ref().is_some_and(|e| e.is_locked(id))
    }
}

fn name(topo: &Topology, id: DeviceId) -> String {
    topo.device(id).map_or_else(
        || tr("(appareil supprimé)", "(deleted device)").into(),
        |d| d.name.clone(),
    )
}

/// "Serveur1 (10.0.2.10)" when a device has that address, else the address alone.
fn target(topo: &Topology, ip: Ipv4Addr) -> String {
    let state = NetState::default();
    match topo.devices.iter().find(|d| state.owns(d, ip)) {
        Some(d) => format!("{} ({ip})", d.name),
        None => ip.to_string(),
    }
}

impl Goal {
    /// The goal in a sentence, in the interface language.
    pub fn describe(&self, topo: &Topology) -> String {
        match *self {
            Goal::Reach { from, to } => {
                let (a, b) = (name(topo, from), target(topo, to));
                tf!("{a} peut pinger {b}", "{a} can ping {b}")
            }
            Goal::Isolated { from, to } => {
                let (a, b) = (name(topo, from), target(topo, to));
                tf!("{a} ne peut pas joindre {b}", "{a} cannot reach {b}")
            }
            Goal::Route {
                device,
                dest,
                prefix,
            } => {
                let a = name(topo, device);
                tf!(
                    "{a} a une route vers {dest}/{prefix}",
                    "{a} has a route to {dest}/{prefix}"
                )
            }
        }
    }

    /// Whether the topology meets the goal. Pings start from empty ARP caches, as on a
    /// network that was just switched on.
    pub fn achieved(&self, topo: &Topology) -> bool {
        match *self {
            Goal::Reach { from, to } => sim::ping(topo, &NetState::default(), from, to).success,
            Goal::Isolated { from, to } => {
                topo.device(from).is_some()
                    && !sim::ping(topo, &NetState::default(), from, to).success
            }
            Goal::Route {
                device,
                dest,
                prefix,
            } => topo.device(device).is_some_and(|d| {
                let net = network(dest, prefix);
                d.routes
                    .iter()
                    .any(|r| r.prefix == prefix && network(r.dest, prefix) == net)
                    || d.logical()
                        .iter()
                        .filter_map(|l| l.ip)
                        .any(|c| c.prefix == prefix && c.network() == net)
            }),
        }
    }

    /// Devices the goal names, to drop it when one is deleted.
    pub fn devices(&self) -> [DeviceId; 1] {
        match *self {
            Goal::Reach { from, .. } | Goal::Isolated { from, .. } => [from],
            Goal::Route { device, .. } => [device],
        }
    }
}

/// Checks every goal: `true` where it is met.
pub fn check(topo: &Topology) -> Vec<bool> {
    topo.exercise
        .as_ref()
        .map(|e| e.goals.iter().map(|g| g.achieved(topo)).collect())
        .unwrap_or_default()
}
