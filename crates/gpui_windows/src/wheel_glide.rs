use std::time::{Duration, Instant};

use gpui::{Modifiers, Pixels, Point};

const PX_PER_LINE: f32 = 100.0 / 3.0;
const FRICTION: f32 = 8.0;
const STOP_BELOW: f32 = 15.0;
const BOOST_AT: f32 = 3000.0;
const MAX_BOOST: f32 = 2.0;
// A stalled frame must not turn the whole glide into one jump.
const MAX_STEP: Duration = Duration::from_millis(50);

/// Wheel notches add speed, and friction slows the scroll back down every frame.
#[derive(Default)]
pub(crate) struct WheelGlide {
    velocity: f32,
    last: Option<Instant>,
    pub position: Point<Pixels>,
    pub modifiers: Modifiers,
}

impl WheelGlide {
    pub fn push(&mut self, lines: f32, now: Instant) {
        if self.velocity * lines < 0.0 {
            self.velocity = 0.0;
        }
        let boost = 1.0 + (self.velocity.abs() / BOOST_AT).min(MAX_BOOST);
        self.velocity += lines * PX_PER_LINE * FRICTION * boost;
        self.last.get_or_insert(now);
    }

    pub fn step(&mut self, now: Instant) -> Option<f32> {
        let last = self.last?;
        let dt = now.saturating_duration_since(last).min(MAX_STEP).as_secs_f32();
        self.last = Some(now);
        let keep = (-FRICTION * dt).exp();
        let distance = self.velocity / FRICTION * (1.0 - keep);
        self.velocity *= keep;
        if self.velocity.abs() < STOP_BELOW {
            self.velocity = 0.0;
            self.last = None;
        }
        Some(distance)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn glide(glide: &mut WheelGlide, from: Instant) -> f32 {
        let mut total = 0.0;
        let mut at = from;
        while let Some(d) = glide.step(at) {
            total += d;
            at += Duration::from_millis(8);
        }
        total
    }

    #[test]
    fn one_notch_travels_about_a_hundred_pixels() {
        let now = Instant::now();
        let mut g = WheelGlide::default();
        g.push(3.0, now);
        let total = glide(&mut g, now);
        assert!((95.0..=100.0).contains(&total), "{total}");
    }

    #[test]
    fn notches_in_a_row_add_up_and_go_further() {
        let now = Instant::now();
        let mut one = WheelGlide::default();
        one.push(3.0, now);
        let mut five = WheelGlide::default();
        for _ in 0..5 {
            five.push(3.0, now);
        }
        assert!(glide(&mut five, now) > 4.5 * glide(&mut one, now));
    }

    #[test]
    fn spinning_hard_goes_further_than_the_notches_alone() {
        let now = Instant::now();
        let mut hard = WheelGlide::default();
        for _ in 0..20 {
            hard.push(3.0, now);
        }
        assert!(glide(&mut hard, now) > 40.0 * 100.0);
    }

    #[test]
    fn turning_the_wheel_back_stops_the_glide_first() {
        let now = Instant::now();
        let mut g = WheelGlide::default();
        for _ in 0..5 {
            g.push(3.0, now);
        }
        g.push(-3.0, now);
        assert!(glide(&mut g, now) < 0.0);
    }

    #[test]
    fn nothing_moves_without_a_notch() {
        assert_eq!(WheelGlide::default().step(Instant::now()), None);
    }
}
