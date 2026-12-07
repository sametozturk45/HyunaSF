//! Keyframe tables of effect scripts: `List TimeEventXxx { time value ... }` (`GetTokenTimeEventFloat`,
//! `EffectLib/Type.cpp`) and the element path `List TimeEventPosition { time MOVING_TYPE_... x y z [cx cy cz] }`
//! (`CEffectElementBase::LoadScript`). Sampling follows `GetTimeEventBlendValue`: linear between keys, clamped to
//! the first / last key.

use crate::formats::token_text::{TokenGroup, parse_real};

/// One key of a float table.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TimeEvent {
    /// Seconds (or, for particle tables, the fraction 0..1 of the particle's life).
    pub time: f32,
    pub value: f32,
}

/// A float keyframe table.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TimeEventTable {
    pub events: Vec<TimeEvent>,
}

impl TimeEventTable {
    /// The pairs of `key`; `None` when the key is absent (an empty list is an empty table). A trailing odd value
    /// (the client would read past the list) is dropped.
    pub fn read(group: &TokenGroup, key: &str) -> Option<Self> {
        let tokens = group.tokens(key)?;
        Some(Self { events: tokens.as_chunks::<2>().0.iter().map(|[time, value]| TimeEvent { time: parse_real(time), value: parse_real(value) }).collect() })
    }

    /// A table with a single key, used where the client substitutes a default for a missing table.
    pub fn constant(value: f32) -> Self {
        Self { events: vec![TimeEvent { time: 0.0, value }] }
    }

    /// The value at `time`: linear between the keys around it, the first / last value outside them; `None` for an
    /// empty table.
    pub fn sample(&self, time: f32) -> Option<f32> {
        let first = self.events.first()?;
        if time <= first.time {
            return Some(first.value);
        }
        for pair in self.events.windows(2) {
            let (before, after) = (pair[0], pair[1]);
            if time < after.time {
                let span = after.time - before.time;
                let fraction = if span > 0.0 { (time - before.time) / span } else { 0.0 };
                return Some(before.value + (after.value - before.value) * fraction);
            }
        }
        self.events.last().map(|last| last.value)
    }
}

/// How an element moves between two path keys.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MovingType {
    Direct,
    /// Quadratic Bézier with this control point.
    BezierCurve {
        control_point: [f32; 3],
    },
}

/// One key of an element's path.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PositionKey {
    pub time: f32,
    pub position: [f32; 3],
    pub moving_type: MovingType,
}

/// `TimeEventPosition`: `None` when a key names an unknown moving type or the list ends inside a key (the client's
/// element load fails there).
pub fn read_position_keys(group: &TokenGroup) -> Option<Vec<PositionKey>> {
    let Some(tokens) = group.tokens("timeeventposition") else {
        return Some(Vec::new());
    };
    let mut keys = Vec::new();
    let mut index = 0;
    let mut next = || {
        let token = tokens.get(index)?;
        index += 1;
        Some(token.as_str())
    };
    loop {
        let Some(time) = next() else {
            return Some(keys);
        };
        let time = parse_real(time);
        let moving_word = next()?;
        let position = [parse_real(next()?), parse_real(next()?), parse_real(next()?)];
        let moving_type = match moving_word {
            "MOVING_TYPE_DIRECT" => MovingType::Direct,
            "MOVING_TYPE_BEZIER_CURVE" => MovingType::BezierCurve { control_point: [parse_real(next()?), parse_real(next()?), parse_real(next()?)] },
            _ => return None,
        };
        keys.push(PositionKey { time, position, moving_type });
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/shared/assets/formats/effect/time_event.rs"]
mod tests;
