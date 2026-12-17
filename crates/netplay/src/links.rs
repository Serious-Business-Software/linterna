//! Per-peer transport routing and group fan-out (rollback netcode rules 17, 28, 31).

use crate::{Dest, Group, LinkEvent, PeerId, Role, Transport};
use std::collections::{BTreeMap, BTreeSet};

/// How a peer's route attaches to a transport held by [`Links`].
pub enum LinkVia {
    /// Registers a new [`Transport`] and routes the peer through it.
    New(Box<dyn Transport>),
    /// Routes the peer through an already-registered transport index (e.g. a shared relay).
    Shared(usize),
}

/// Routes each member's datagrams to the transport chosen for its link (rule 28).
///
/// Every opened transport is held once and polled on every frame so datagrams arriving on any
/// opened link are accepted even if the two ends chose different sending transports.
#[derive(Default)]
pub struct Links {
    transports: Vec<Box<dyn Transport>>,
    route: BTreeMap<PeerId, (usize, Role)>,
}

impl Links {
    /// Creates an empty transport router.
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers or re-routes `peer` with `role` through `via`, returning the transport's index.
    pub fn add(&mut self, peer: PeerId, role: Role, via: LinkVia) -> usize {
        let idx = match via {
            LinkVia::New(transport) => {
                let idx = self.transports.len();
                self.transports.push(transport);
                idx
            }
            LinkVia::Shared(idx) => {
                assert!(
                    idx < self.transports.len(),
                    "invalid shared transport index {idx}"
                );
                idx
            }
        };
        self.route.insert(peer, (idx, role));
        idx
    }

    /// Updates a routed peer's role (e.g. a joiner becomes `Role::Player`, a dropped member `Role::Watcher`).
    pub fn set_role(&mut self, peer: PeerId, role: Role) {
        if let Some(entry) = self.route.get_mut(&peer) {
            entry.1 = role;
        }
    }

    /// Removes a peer's route (leaving any shared transport intact).
    pub fn remove(&mut self, peer: PeerId) {
        self.route.remove(&peer);
    }

    /// Sends one datagram to `to` over its routed transport.
    pub fn send(&mut self, to: PeerId, bytes: &[u8]) {
        if let Some(&(idx, _)) = self.route.get(&to)
            && let Some(t) = self.transports.get_mut(idx)
        {
            t.send(to, bytes);
        }
    }

    /// Sends one datagram to every member matching `group`.
    ///
    /// Each transport carrying at least one member of `group` gets a single `send_group` call;
    /// if it returns `false`, `Links` falls back to one `send` per matching member on that transport.
    pub fn send_group(&mut self, group: Group, bytes: &[u8]) {
        let mut by_transport: BTreeMap<usize, Vec<PeerId>> = BTreeMap::new();
        for (&peer, &(idx, role)) in &self.route {
            let matches = match group {
                Group::Members => true,
                Group::Players => role == Role::Player,
                Group::Spectators => role == Role::Watcher,
            };
            if matches {
                by_transport.entry(idx).or_default().push(peer);
            }
        }
        for (idx, peers) in by_transport {
            let Some(t) = self.transports.get_mut(idx) else {
                continue;
            };
            if !t.send_group(group, bytes) {
                for peer in peers {
                    t.send(peer, bytes);
                }
            }
        }
    }

    /// Dispatches a [`Dest`] from [`crate::Peer::drain`].
    pub fn send_dest(&mut self, dest: Dest, bytes: &[u8]) {
        match dest {
            Dest::Peer(to) => self.send(to, bytes),
            Dest::Group(group) => self.send_group(group, bytes),
        }
    }

    /// Polls every held transport for incoming datagrams (rule 28).
    pub fn poll(&mut self, now_ms: u64, out: &mut Vec<(PeerId, Vec<u8>)>) {
        for t in &mut self.transports {
            t.poll(now_ms, out);
        }
    }

    /// Collects link events from every held transport.
    pub fn take_link_events(&mut self) -> Vec<LinkEvent> {
        let mut events = Vec::new();
        for t in &mut self.transports {
            events.extend(t.take_link_events());
        }
        events
    }

    /// Distinct transport kinds currently held, in deterministic order (for status and records).
    pub fn kinds(&self) -> Vec<&'static str> {
        let set: BTreeSet<&'static str> = self.transports.iter().map(|t| t.kind()).collect();
        set.into_iter().collect()
    }
}
