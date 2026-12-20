//! OP-4: Pong plays online: two slots, and both paddles are people in an online match (contract rules 1, 2, 13).

use game::{Game, Netplay};
use pong::{Controller, Pong, PongConfig};

#[test]
fn pong_declares_two_online_players() {
    assert_eq!(Pong::NETPLAY, Netplay::players(2, 2));
    assert!(Pong::NETPLAY.is_on());
    assert!(!Pong::NETPLAY.allows_drop_in());
}

#[test]
fn the_online_config_makes_both_paddles_human_and_keeps_the_rest() {
    let config = PongConfig {
        p1: Controller::Bot,
        p2: Controller::Bot,
        win_score: 3,
        ..PongConfig::default()
    };
    let online = Pong::online_config(config.clone());
    assert_eq!(
        (online.p1, online.p2),
        (Controller::Human, Controller::Human)
    );
    assert_eq!(online.win_score, 3);
    assert_eq!(online.ball_speed, config.ball_speed);
}
