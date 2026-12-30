//! Unit tests of `src/client/app/src/game/channel_status.rs`; compiled into that module as its `tests` child.

use std::io::Write;
use std::net::TcpListener;

use hyunasf_protocol::generated::headers::game_to_client;

use super::*;

/// Waits for all `count` answers.
fn answers_of(probe: &ChannelProbe, count: usize) -> Vec<(usize, ChannelState)> {
    let mut answers: Vec<_> = (0..count).map(|_| probe.reports.recv_timeout(ANSWER_TIMEOUT * 2).expect("an answer")).collect();
    answers.sort_by_key(|(index, _)| *index);
    answers
}

#[test]
fn a_channel_is_open_only_when_its_core_begins_to_talk() {
    let (talking, hanging_up) = (TcpListener::bind("127.0.0.1:0").unwrap(), TcpListener::bind("127.0.0.1:0").unwrap());
    let unused_port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let ports = vec![talking.local_addr().unwrap().port(), hanging_up.local_addr().unwrap().port(), unused_port];
    let cores = std::thread::spawn(move || {
        // The phase announcement a core greets with, and a port whose core is not there yet.
        talking.accept().unwrap().0.write_all(&[game_to_client::PHASE, 1]).unwrap();
        drop(hanging_up.accept().unwrap());
    });
    let probe = ChannelProbe::start("127.0.0.1", ports).unwrap();
    let answers = answers_of(&probe, 3);
    cores.join().unwrap();
    assert!(matches!(answers[0], (0, ChannelState::Open { .. })), "{answers:?}");
    assert_eq!(answers[1..], [(1, ChannelState::Closed), (2, ChannelState::Closed)]);
    assert_eq!(probe.poll(), None);
}
