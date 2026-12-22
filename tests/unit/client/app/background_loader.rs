//! Unit tests of `src/client/app/src/background_loader.rs`; compiled into that module as its `tests` child.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::*;

/// Asks again and again until `count` loads have arrived.
fn wait_for<Loaded: Send + 'static>(loader: &mut BackgroundLoader<u32, Loaded>, count: usize) -> Vec<(u32, Loaded)> {
    let started = Instant::now();
    let mut arrived = Vec::new();
    while arrived.len() < count {
        assert!(started.elapsed() < Duration::from_secs(10), "{} of {count} arrived", arrived.len());
        arrived.extend(loader.take_finished());
        std::thread::sleep(Duration::from_millis(1));
    }
    arrived
}

/// The keys whose loading has begun, in that order.
type StartedLoads = Arc<Mutex<Vec<u32>>>;

/// A loader that loads nothing until the returned sender lets it, once per message.
fn gated_loader() -> (BackgroundLoader<u32, u32>, Sender<()>, StartedLoads) {
    let (gate, opened) = channel();
    let started_loads = Arc::new(Mutex::new(Vec::new()));
    let log = started_loads.clone();
    let loader = BackgroundLoader::start("test loader", move |key: u32| {
        log.lock().unwrap().push(key);
        // A closed gate lets everything through.
        let _ = opened.recv();
        key * 10
    });
    (loader.unwrap(), gate, started_loads)
}

#[test]
fn everything_asked_for_arrives_in_order_and_from_another_thread() {
    let mut loader = BackgroundLoader::start("test loader", |key: u32| (key * 10, std::thread::current().id())).unwrap();
    assert!([3, 1, 2].into_iter().all(|key| loader.request(key)));
    let arrived = wait_for(&mut loader, 3);
    assert_eq!(arrived.iter().map(|(key, (value, _))| (*key, *value)).collect::<Vec<_>>(), [(3, 30), (1, 10), (2, 20)]);
    assert!(arrived.iter().all(|(_, (_, thread))| *thread != std::thread::current().id()));
}

#[test]
fn asking_does_not_wait_and_a_key_on_its_way_is_not_loaded_twice() {
    let (mut loader, gate, started_loads) = gated_loader();
    assert!(loader.request(1) && loader.request(1) && loader.request(2) && loader.request(1));
    assert!(loader.take_finished().is_empty());
    drop(gate);
    assert_eq!(wait_for(&mut loader, 2), [(1, 10), (2, 20)]);
    assert_eq!(*started_loads.lock().unwrap(), [1, 2]);
    // Handed out: it may be asked for again.
    assert!(loader.request(1));
    assert_eq!(wait_for(&mut loader, 1), [(1, 10)]);
}

#[test]
fn a_dropped_loader_finishes_only_what_it_is_loading() {
    let (mut loader, gate, started_loads) = gated_loader();
    assert!((1..=5).all(|key| loader.request(key)));
    while started_loads.lock().unwrap().is_empty() {
        std::thread::sleep(Duration::from_millis(1));
    }
    let opener = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(50));
        drop(gate);
    });
    drop(loader);
    opener.join().unwrap();
    assert_eq!(*started_loads.lock().unwrap(), [1]);
}

#[test]
fn a_loader_whose_thread_panicked_says_so() {
    let mut loader: BackgroundLoader<u32, u32> = BackgroundLoader::start("test loader", |_| panic!("on purpose")).unwrap();
    assert!(loader.request(1));
    let started = Instant::now();
    while loader.request(1) {
        assert!(started.elapsed() < Duration::from_secs(10));
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(loader.take_finished().is_empty());
}
