//! OP-6b: the relay transport over real sockets: contract test 18 through the localhost development server, and two
//! Pong peers through it to the same confirmed hash (done items 1 and 2).

use game::replay::verify;
use netplay::conformance::transport::{TransportHarness, transport};
use netplay::lobby::{LobbyProvider, RoomConnection, RoomEvent, RoomTarget};
use netplay::online::{OnlineMatch, OnlineOptions, OnlinePhase};
use netplay::start::DelayPolicy;
use netplay::{InputScript, PeerId, Transport};
use netplay_native::{DevServer, UrlLobby};
use pong::{Pong, PongConfig};
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

const DEADLINE: Duration = Duration::from_secs(45);

fn server_url() -> String {
    format!(
        "ws://{}",
        DevServer::bind("127.0.0.1:0").unwrap().spawn().unwrap()
    )
}

fn joined(client: &mut RoomConnection) -> (PeerId, String) {
    let start = Instant::now();
    while start.elapsed() < DEADLINE {
        for event in client.poll() {
            match event {
                RoomEvent::Joined { me, code, .. } => return (me, code),
                RoomEvent::Closed(reason) => panic!("closed before joining: {reason}"),
                _ => {}
            }
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    panic!("no joined event within {DEADLINE:?}");
}

struct LocalhostHarness {
    lobby: UrlLobby,
    clients: BTreeMap<PeerId, RoomConnection>,
    started: Instant,
    code: String,
}

impl TransportHarness for LocalhostHarness {
    fn open(&mut self, peers: &[PeerId]) -> Vec<(PeerId, Box<dyn Transport>)> {
        let mut code = String::new();
        let mut out: Vec<(PeerId, Box<dyn Transport>)> = Vec::new();
        for (i, &want) in peers.iter().enumerate() {
            let target = if i == 0 {
                RoomTarget::Create
            } else {
                RoomTarget::Join(code.clone())
            };
            let mut client =
                RoomConnection::connect(&mut self.lobby, &target, "conformance", "m", (1, 4))
                    .unwrap();
            let (me, room) = joined(&mut client);
            assert_eq!(me, want);
            code = room;
            out.push((me, Box::new(client.transport())));
            self.clients.insert(me, client);
        }
        // Every member learns of the later ones before the suite sends.
        for client in self.clients.values_mut() {
            let _ = client.poll();
        }
        std::thread::sleep(Duration::from_millis(50));
        self.code = code;
        out
    }

    fn close(&mut self, peer: PeerId) {
        if let Some(client) = self.clients.get_mut(&peer) {
            client.close();
        }
    }

    fn advance_ms(&mut self, delta_ms: u64) {
        // Real sockets take real time; timing is never asserted, so sleep longer than asked.
        std::thread::sleep(Duration::from_millis(delta_ms * 5 / 2));
    }

    fn now_ms(&self) -> u64 {
        self.started.elapsed().as_millis() as u64
    }

    /// Another member of the same room addresses `to`: the server stamps the outsider's own id, never `claimed`.
    fn send_from_unauthorized(&mut self, to: PeerId, _claimed: PeerId, bytes: &[u8]) -> bool {
        let target = RoomTarget::Join(self.code.clone());
        let mut outsider =
            RoomConnection::connect(&mut self.lobby, &target, "conformance", "x", (1, 4)).unwrap();
        joined(&mut outsider);
        outsider.transport().send(to, bytes);
        self.clients.insert(PeerId(u16::MAX - 3), outsider);
        true
    }
}

#[test]
fn transport_conformance_over_the_localhost_relay() {
    let mut harness = LocalhostHarness {
        lobby: UrlLobby::new(&server_url()),
        clients: BTreeMap::new(),
        started: Instant::now(),
        code: String::new(),
    };
    transport(&mut harness);
}

#[test]
fn a_typed_code_is_checked_before_it_reaches_a_path() {
    let mut lobby = UrlLobby::new("ws://127.0.0.1:9/");
    assert_eq!(
        lobby.url_for(&RoomTarget::Join("k7m-q2x".into())).unwrap(),
        "ws://127.0.0.1:9/v1/rooms/K7MQ2X"
    );
    assert!(lobby.connect(&RoomTarget::Join("../admin".into())).is_err());
    assert!(lobby.connect(&RoomTarget::Join("K7MQ2X?x".into())).is_err());
}

fn options(name: &str, salt: u64) -> OnlineOptions {
    let mut s = salt;
    OnlineOptions {
        name: name.into(),
        config: serde_json::to_value(PongConfig::default()).unwrap(),
        seed: 9,
        delay: DelayPolicy::Auto,
        random: Box::new(move || {
            s = s
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            s
        }),
    }
}

#[test]
fn two_pong_peers_reach_the_same_confirmed_hash_through_the_localhost_relay() {
    let url = server_url();
    let script = InputScript::new(0x0F_0006);
    let started = Instant::now();
    let mut host = OnlineMatch::<Pong>::host(&mut UrlLobby::new(&url), options("Ada", 1)).unwrap();
    let mut members: Vec<OnlineMatch<Pong>> = Vec::new();
    let mut last = Instant::now();
    let target = 240;
    loop {
        assert!(
            started.elapsed() < DEADLINE,
            "no agreement within {DEADLINE:?}"
        );
        std::thread::sleep(Duration::from_millis(4));
        let now = Instant::now();
        let (now_ms, elapsed) = (started.elapsed().as_millis() as u64, now - last);
        last = now;
        if members.is_empty()
            && let OnlinePhase::Waiting { code } = host.phase()
        {
            let guest =
                OnlineMatch::<Pong>::join(&mut UrlLobby::new(&url), code, options("Grace", 2));
            members.push(guest.unwrap());
        }
        for (slot, m) in std::iter::once(&mut host)
            .chain(members.iter_mut())
            .enumerate()
        {
            let mut tick = m.ticks().map_or(0, |(t, _)| t);
            m.frame(now_ms, elapsed.as_nanos() as u64, &mut |_: &_| {
                tick += 1;
                vec![script.at(tick - 1, slot)]
            });
            if let OnlinePhase::Ended(why) = m.phase() {
                panic!("member {slot} ended: {why}");
            }
        }
        let done = |m: &OnlineMatch<Pong>| m.ticks().is_some_and(|(_, c)| c >= Some(target));
        if done(&host) && members.first().is_some_and(done) {
            break;
        }
    }
    let guest = &members[0];
    assert!(host.confirmed_hash(target).is_some());
    assert_eq!(host.confirmed_hash(target), guest.confirmed_hash(target));
    for m in [&host, guest] {
        assert_eq!(verify::<Pong>(&m.record().unwrap()).unwrap(), None);
    }
}
