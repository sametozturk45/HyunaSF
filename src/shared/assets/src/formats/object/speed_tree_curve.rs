//! The `BezierSpline` curves of a SpeedTree `.spt` file: every tunable quantity of a branch level (length, radius,
//! start angle, gravity ...) is stored as one text of this form
//!
//! ```text
//! BezierSpline <minimum> <maximum> <variance>
//! {
//!     <control point count>
//!     <x> <y> <tangent x> <tangent y> <handle length>      (one line per control point, x rising from 0 to 1)
//! }
//! ```
//!
//! The curve between two control points is a cubic Bezier whose inner points lie `handle length` along the tangent
//! after the first and before the second point. The *profile* is the curve's y at a given x (0 ..= 1); the value of
//! the quantity is `minimum + (maximum - minimum) * profile(x)`, to which the generator adds a random offset of up
//! to `variance`. The original (closed) SpeedTreeRT library evaluates these the same way as far as its output shows
//! (`speed_tree_geometry` explains how that was measured).

use crate::formats::format_error::FormatError;

const FILE_KIND: &str = "spt";
/// The word every curve text starts with.
pub const CURVE_KEYWORD: &str = "BezierSpline";
/// How many halvings find the Bezier parameter of an x (2^-24 is below `f32` resolution).
const BISECTION_STEPS: usize = 24;

/// One control point of a profile curve.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CurveControlPoint {
    pub position: [f32; 2],
    /// Unit direction of the curve through the point.
    pub tangent: [f32; 2],
    /// Distance of the neighbouring Bezier handles from the point.
    pub handle_length: f32,
}

/// A quantity that changes along a branch (or with the position on the parent branch).
#[derive(Debug, Clone, PartialEq)]
pub struct ProfileCurve {
    pub minimum: f32,
    pub maximum: f32,
    pub variance: f32,
    /// Sorted by x; empty curves count as the constant profile 1.
    pub control_points: Vec<CurveControlPoint>,
}

impl ProfileCurve {
    /// A curve whose value is `value` everywhere.
    pub fn constant(value: f32) -> Self {
        Self { minimum: value, maximum: value, variance: 0.0, control_points: Vec::new() }
    }

    pub fn parse(text: &str) -> Result<Self, FormatError> {
        let malformed = || FormatError::new(format!("{FILE_KIND}: bozuk {CURVE_KEYWORD} eğrisi"));
        let rest = text.trim_start().strip_prefix(CURVE_KEYWORD).ok_or_else(malformed)?;
        let mut numbers = rest.split(|character: char| character.is_whitespace() || character == '{' || character == '}').filter(|word| !word.is_empty()).map(|word| word.parse::<f32>().map_err(|_| malformed()));
        let mut next = || numbers.next().unwrap_or_else(|| Err(malformed()));
        let (minimum, maximum, variance) = (next()?, next()?, next()?);
        let count = next()?;
        if !(0.0..=4096.0).contains(&count) {
            return Err(malformed());
        }
        let mut control_points = Vec::with_capacity(count as usize);
        for _ in 0..count as usize {
            control_points.push(CurveControlPoint { position: [next()?, next()?], tangent: [next()?, next()?], handle_length: next()? });
        }
        if [minimum, maximum, variance].iter().chain(control_points.iter().flat_map(|point| point.position.iter())).any(|value| !value.is_finite()) {
            return Err(malformed());
        }
        control_points.sort_by(|left, right| left.position[0].total_cmp(&right.position[0]));
        Ok(Self { minimum, maximum, variance, control_points })
    }

    /// The curve's y at `x`; x outside the control points takes the nearest end's y.
    pub fn profile(&self, x: f32) -> f32 {
        let (Some(first), Some(last)) = (self.control_points.first(), self.control_points.last()) else {
            return 1.0;
        };
        if x <= first.position[0] || !x.is_finite() {
            return first.position[1];
        }
        if x >= last.position[0] {
            return last.position[1];
        }
        let segment = self.control_points.windows(2).find(|pair| x <= pair[1].position[0]).expect("x lies between the first and the last control point");
        let (start, end) = (segment[0], segment[1]);
        let control = |axis: usize| [start.position[axis], start.position[axis] + start.tangent[axis] * start.handle_length, end.position[axis] - end.tangent[axis] * end.handle_length, end.position[axis]];
        let (horizontal, vertical) = (control(0), control(1));
        // x(parameter) rises between the end points for every curve the editor writes; bisection finds the
        // parameter and stays well defined even for a curve that folds back.
        let (mut low, mut high) = (0.0f32, 1.0f32);
        for _ in 0..BISECTION_STEPS {
            let middle = (low + high) * 0.5;
            if cubic_bezier(horizontal, middle) < x {
                low = middle;
            } else {
                high = middle;
            }
        }
        cubic_bezier(vertical, (low + high) * 0.5)
    }

    /// The quantity at `x` without the random part: `minimum + (maximum - minimum) * profile(x)`.
    pub fn value(&self, x: f32) -> f32 {
        self.minimum + (self.maximum - self.minimum) * self.profile(x)
    }
}

fn cubic_bezier(control: [f32; 4], parameter: f32) -> f32 {
    let inverse = 1.0 - parameter;
    inverse * inverse * inverse * control[0] + 3.0 * inverse * inverse * parameter * control[1] + 3.0 * inverse * parameter * parameter * control[2] + parameter * parameter * parameter * control[3]
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/shared/assets/formats/object/speed_tree_curve.rs"]
mod tests;
