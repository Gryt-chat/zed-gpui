// Added by Gryt-chat in 2026: wheel glide and rubber-band ends for div and list.
use std::time::Duration;

use scheduler::Instant;

use crate::{Global, Pixels, Point, ScrollEvent, ScrollSource, Size};

/// Set this global to make wheel notches glide and let scroll areas pull past their ends and spring back.
#[derive(Clone, Copy, Debug, Default)]
pub struct ScrollGlide;

impl Global for ScrollGlide {}

// UIScrollView's `.fast` deceleration, 0.99 per ms: a notch coasts exactly its own distance.
const WHEEL_TAU: f32 = 0.0995;
// UIScrollView's rubber band: b = (1 - 1 / (x * c / d + 1)) * d.
const RUBBER: f32 = 0.55;
const BOUNCE_OMEGA: f32 = std::f32::consts::TAU / 0.4;
const QUIET: Duration = Duration::from_millis(80);
const MAX_PULL: f32 = 0.5;
// A wheel glide keeps sending deltas, so past an end it gives less the further out it is.
// A trackpad keeps the native rubber band.
const PRECISE_GIVE: f32 = 0.15;
const PRECISE_PULL: f32 = 0.2;
const MAX_STEP: f32 = 0.05;

/// What kind of scroll input a delta came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Input {
    Notch,
    Finger,
    Glide,
}

impl Input {
    pub fn of(event: &ScrollEvent) -> Self {
        match (event.source, event.delta.precise()) {
            (ScrollSource::WheelGlide, _) => Input::Glide,
            (_, true) => Input::Finger,
            (_, false) => Input::Notch,
        }
    }
}

/// One axis of a scroll area's motion, in scroll distance: 0 at the start, `max` at the end.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Motion(Option<Active>);

#[derive(Clone, Copy, Debug)]
struct Active {
    pos: f32,
    target: f32,
    vel: f32,
    bounce_to: Option<f32>,
    last_input: Instant,
    last_step: Instant,
    written: f32,
}

pub(crate) fn rubber_band(over: f32, viewport: f32) -> f32 {
    if viewport <= 0. {
        return 0.;
    }
    (1. - 1. / (over.abs() * RUBBER / viewport + 1.)) * viewport * over.signum()
}

impl Motion {
    pub fn is_active(&self) -> bool {
        self.0.is_some()
    }

    pub fn written(&self) -> Option<f32> {
        self.0.map(|a| a.written)
    }

    pub fn cancel(&mut self) {
        self.0 = None;
    }

    pub fn shift(&mut self, by: f32) {
        if let Some(a) = self.0.as_mut() {
            a.pos += by;
            a.target += by;
            a.written += by;
            if let Some(b) = a.bounce_to.as_mut() {
                *b += by;
            }
        }
    }

    pub fn input(&mut self, delta: f32, kind: Input, current: f32, max: f32, viewport: f32, now: Instant) {
        if delta == 0. || max <= 0. {
            return;
        }
        let a = self.0.get_or_insert(Active {
            pos: current,
            target: current,
            vel: 0.,
            bounce_to: None,
            last_input: now,
            last_step: now,
            written: current,
        });
        if a.bounce_to.take().is_some() {
            a.target = a.pos;
            a.vel = 0.;
        }
        let (lo, hi) = (-MAX_PULL * viewport, max + MAX_PULL * viewport);
        if kind == Input::Finger {
            a.pos = (a.pos + delta).clamp(lo, hi);
            a.target = a.pos;
        } else if kind == Input::Glide {
            let next = a.pos + delta;
            let edge = next.clamp(0., max);
            let (was, past) = (a.pos - a.pos.clamp(0., max), next - edge);
            let pull = PRECISE_PULL * viewport;
            let give = PRECISE_GIVE * (1. - was.abs() / pull).max(0.).powi(2);
            let past = if past.abs() > was.abs() { was + (past - was) * give } else { past };
            a.pos = (edge + past).clamp(-pull, max + pull);
            a.target = a.pos;
        } else {
            a.target = (a.target + delta).clamp(lo, hi);
        }
        a.last_input = now;
    }

    /// Advances to `now` and returns `(shown, settled)`: what to draw, and the in-range offset to store.
    pub fn step(&mut self, max: f32, viewport: f32, now: Instant) -> Option<(f32, f32)> {
        let max = max.max(0.);
        let a = self.0.as_mut()?;
        let dt = now.saturating_duration_since(a.last_step).as_secs_f32().min(MAX_STEP);
        a.last_step = now;

        let mut done = false;
        if let Some(b) = a.bounce_to {
            let (x, v, w) = (a.pos - b, a.vel, BOUNCE_OMEGA);
            let e = (-w * dt).exp();
            let c = v + w * x;
            let (nx, nv) = ((x + c * dt) * e, (v - w * c * dt) * e);
            a.pos = b + nx;
            a.vel = nv;
            if nx.abs() < 0.25 && nv.abs() < 4. {
                a.pos = b;
                done = true;
            }
        } else {
            let k = 1. - (-dt / WHEEL_TAU).exp();
            let gap = a.target - a.pos;
            a.pos += gap * k;
            a.vel = (a.target - a.pos) / WHEEL_TAU;
            let quiet = now.saturating_duration_since(a.last_input) >= QUIET;
            let outside = a.pos < 0. || a.pos > max;
            if quiet && outside {
                a.bounce_to = Some(a.pos.clamp(0., max));
                a.target = a.pos.clamp(0., max);
            } else if (a.target - a.pos).abs() < 0.25 && !outside && a.target >= 0. && a.target <= max {
                a.pos = a.target;
                done = true;
            }
        }

        let settled = a.pos.clamp(0., max);
        let shown = settled + rubber_band(a.pos - settled, viewport);
        a.written = settled;
        if done {
            self.0 = None;
        }
        Some((shown, settled))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(m: &mut Motion, start: Instant, ms: u64, max: f32) -> (Instant, f32, f32) {
        let mut now = start;
        let mut last = (0., 0.);
        for _ in 0..ms / 8 {
            now += Duration::from_millis(8);
            if let Some(v) = m.step(max, 600., now) {
                last = v;
            }
        }
        (now, last.0, last.1)
    }

    #[test]
    fn a_wheel_notch_glides_to_exactly_its_distance() {
        let t0 = Instant::now();
        let mut m = Motion::default();
        m.input(60., Input::Notch, 100., 1000., 600., t0);
        let (_, shown, settled) = run(&mut m, t0, 16, 1000.);
        assert!(shown > 100. && shown < 160., "still gliding at 16 ms: {shown}");
        let (_, shown, settled2) = run(&mut m, t0 + Duration::from_millis(16), 2000, 1000.);
        assert_eq!((shown, settled2), (160., 160.));
        assert!(settled <= 160.);
        assert!(!m.is_active());
    }

    #[test]
    fn notches_in_a_row_add_up() {
        let t0 = Instant::now();
        let mut m = Motion::default();
        m.input(60., Input::Notch, 0., 1000., 600., t0);
        m.step(1000., 600., t0 + Duration::from_millis(30));
        m.input(60., Input::Notch, 0., 1000., 600., t0 + Duration::from_millis(30));
        let (_, shown, _) = run(&mut m, t0 + Duration::from_millis(30), 2000, 1000.);
        assert_eq!(shown, 120.);
    }

    #[test]
    fn pulling_past_the_end_gives_a_little_and_springs_back() {
        let t0 = Instant::now();
        let mut m = Motion::default();
        m.input(60., Input::Notch, 1000., 1000., 600., t0);
        let mut deepest: f32 = 0.;
        let mut now = t0;
        for _ in 0..200 {
            now += Duration::from_millis(8);
            if let Some((shown, settled)) = m.step(1000., 600., now) {
                assert_eq!(settled, 1000.);
                deepest = deepest.max(shown - 1000.);
            }
        }
        assert!(deepest > 5. && deepest < rubber_band(60., 600.) + 0.01, "overshoot {deepest}");
        assert!(!m.is_active());
    }

    #[test]
    fn the_harder_you_pull_the_less_it_gives() {
        let a = rubber_band(100., 600.);
        let b = rubber_band(200., 600.) - a;
        assert!(b < a);
        assert!(rubber_band(1e9, 600.) <= 600.);
        assert_eq!(rubber_band(-100., 600.), -a);
    }

    #[test]
    fn a_trackpad_follows_the_finger_without_lag() {
        let t0 = Instant::now();
        let mut m = Motion::default();
        m.input(25., Input::Finger, 200., 1000., 600., t0);
        assert_eq!(m.step(1000., 600., t0), Some((225., 225.)));
        assert!(!m.is_active());
    }

    #[test]
    fn a_long_glide_into_an_end_barely_gets_past_it() {
        let t0 = Instant::now();
        let mut m = Motion::default();
        for i in 0..60 {
            m.input(40., Input::Glide, 1000., 1000., 600., t0 + Duration::from_millis(i * 8));
        }
        let (shown, _) = m.step(1000., 600., t0 + Duration::from_millis(480)).unwrap();
        assert!(shown - 1000. < 50., "overshoot {}", shown - 1000.);
        let mut nudge = Motion::default();
        nudge.input(40., Input::Glide, 1000., 1000., 600., t0);
        let (shown, _) = nudge.step(1000., 600., t0).unwrap();
        assert!(shown - 1000. > 3., "a nudge still stretches: {}", shown - 1000.);
    }

    #[test]
    fn nothing_moves_when_everything_fits() {
        let mut m = Motion::default();
        m.input(60., Input::Notch, 0., 0., 600., Instant::now());
        assert!(!m.is_active());
    }
}

/// Both axes of a div's scroll motion, and the limits its last layout found.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ScrollMotion {
    pub x: Motion,
    pub y: Motion,
    pub max: Point<Pixels>,
    pub viewport: Size<Pixels>,
    pub laid_out: bool,
}

impl ScrollMotion {
    pub fn is_active(&self) -> bool {
        self.x.is_active() || self.y.is_active()
    }
}
