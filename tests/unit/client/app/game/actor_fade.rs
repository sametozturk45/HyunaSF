//! Unit tests of `src/client/app/src/game/actor_fade.rs`; compiled into that module as its `tests` child.

use super::*;

/// The opacity after each of `count` steps of `step_seconds`.
fn opacities(mut fade: ActorFade, step_seconds: f32, count: usize) -> Vec<f32> {
    std::iter::repeat_with(|| {
        fade.advance(step_seconds);
        fade.opacity()
    })
    .take(count)
    .collect()
}

#[test]
fn an_actor_grows_solid_evenly_in_half_a_second() {
    assert_eq!(ActorFade::appearing().opacity(), 0.0);
    assert_eq!(opacities(ActorFade::appearing(), 0.125, 5), [0.25, 0.5, 0.75, 1.0, 1.0]);
}

#[test]
fn a_solid_actor_is_no_longer_appearing() {
    let mut fade = ActorFade::appearing();
    fade.advance(10.0);
    assert_eq!(fade, ActorFade::Solid);
    assert!(!fade.is_gone());
}

#[test]
fn an_actor_that_leaves_is_gone_after_two_thirds_of_a_second() {
    assert_eq!(opacities(ActorFade::leaving(), 0.25, 4), [0.625, 0.25, 0.0, 0.0]);
    let mut fade = ActorFade::leaving();
    fade.advance(0.66);
    assert!(!fade.is_gone());
    fade.advance(0.01);
    assert!(fade.is_gone());
}
