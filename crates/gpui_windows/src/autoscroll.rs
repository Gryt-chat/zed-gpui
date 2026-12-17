// Added by Gryt-chat in 2026: middle-click autoscroll, the way Chrome and Edge do it on Windows.
use std::time::{Duration, Instant};

use gpui::{MouseButton, Pixels, Point, point};

const DEAD_ZONE: f32 = 15.0;
const HOLD: Duration = Duration::from_millis(300);
const EXPONENT: f32 = 2.2;
const SCALE: f32 = 0.008;
const MAX_SPEED: f32 = 20_000.0;
const MAX_STEP: Duration = Duration::from_millis(50);

/// Pixels per second for a pointer `offset` pixels from the anchor along one axis.
pub(crate) fn speed(offset: f32) -> f32 {
    (SCALE * offset.abs().powf(EXPONENT)).min(MAX_SPEED) * offset.signum()
}

struct Active {
    anchor: Point<Pixels>,
    pointer: Point<Pixels>,
    pressed_at: Instant,
    held: bool,
    moved: bool,
    last: Instant,
}

/// Scrolls toward the pointer while the middle button is held, or after a quick middle click.
#[derive(Default)]
pub(crate) struct Autoscroll {
    active: Option<Active>,
    swallow_up: Option<MouseButton>,
}

impl Autoscroll {
    pub fn is_active(&self) -> bool {
        self.active.is_some()
    }

    pub fn anchor(&self) -> Option<Point<Pixels>> {
        self.active.as_ref().map(|a| a.anchor)
    }

    pub fn start(&mut self, at: Point<Pixels>, now: Instant) {
        self.active = Some(Active {
            anchor: at,
            pointer: at,
            pressed_at: now,
            held: true,
            moved: false,
            last: now,
        });
    }

    pub fn stop(&mut self) -> bool {
        self.active.take().is_some()
    }

    pub fn pointer_moved(&mut self, to: Point<Pixels>) {
        if let Some(a) = self.active.as_mut() {
            a.pointer = to;
            let (dx, dy) = offset(a);
            if dx.hypot(dy) > DEAD_ZONE {
                a.moved = true;
            }
        }
    }

    /// A press while active ends it. Returns true when the press, and its release, should go nowhere else.
    pub fn press(&mut self, button: MouseButton) -> bool {
        if self.stop() {
            self.swallow_up = Some(button);
            return true;
        }
        false
    }

    /// Returns true when the release should go nowhere else.
    pub fn release(&mut self, button: MouseButton, now: Instant) -> bool {
        if self.swallow_up == Some(button) {
            self.swallow_up = None;
            return true;
        }
        if button == MouseButton::Middle
            && let Some(a) = self.active.as_mut()
            && a.held
        {
            a.held = false;
            if a.moved || now.saturating_duration_since(a.pressed_at) >= HOLD {
                self.active = None;
            }
        }
        false
    }

    /// The scroll delta for this frame, in GPUI's sign: positive moves the content down.
    pub fn step(&mut self, now: Instant) -> Option<Point<f32>> {
        let a = self.active.as_mut()?;
        let dt = now
            .saturating_duration_since(a.last)
            .min(MAX_STEP)
            .as_secs_f32();
        a.last = now;
        let (dx, dy) = offset(a);
        if dx.hypot(dy) <= DEAD_ZONE {
            return Some(point(0.0, 0.0));
        }
        Some(point(-speed(dx) * dt, -speed(dy) * dt))
    }
}

fn offset(a: &Active) -> (f32, f32) {
    let d = a.pointer - a.anchor;
    (d.x.as_f32(), d.y.as_f32())
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::px;

    fn at(x: f32, y: f32) -> Point<Pixels> {
        point(px(x), px(y))
    }

    fn started(now: Instant) -> Autoscroll {
        let mut a = Autoscroll::default();
        a.start(at(100.0, 100.0), now);
        a
    }

    fn travel(a: &mut Autoscroll, from: Instant, frame: Duration, total: Duration) -> Point<f32> {
        let mut sum = point(0.0, 0.0);
        let mut t = from;
        while t < from + total {
            t += frame;
            let d = a.step(t).unwrap();
            sum.x += d.x;
            sum.y += d.y;
        }
        sum
    }

    #[test]
    fn nothing_moves_inside_the_dead_zone() {
        let now = Instant::now();
        let mut a = started(now);
        a.pointer_moved(at(110.0, 110.0));
        assert_eq!(
            a.step(now + Duration::from_millis(16)),
            Some(point(0.0, 0.0))
        );
    }

    #[test]
    fn speed_grows_faster_than_distance() {
        assert!(speed(50.0) < 60.0);
        assert!(speed(100.0) > 150.0 && speed(100.0) < 250.0);
        assert!(speed(300.0) > 10.0 * speed(100.0) / 2.0);
        assert_eq!(speed(-200.0), -speed(200.0));
        assert_eq!(speed(100_000.0), MAX_SPEED);
    }

    #[test]
    fn pointer_below_the_anchor_scrolls_down_the_page() {
        let now = Instant::now();
        let mut a = started(now);
        a.pointer_moved(at(100.0, 300.0));
        let d = a.step(now + Duration::from_millis(16)).unwrap();
        assert!(d.y < 0.0);
        assert_eq!(d.x, 0.0);
    }

    #[test]
    fn distance_does_not_depend_on_the_frame_rate() {
        let now = Instant::now();
        let second = Duration::from_secs(1);
        let mut slow = started(now);
        slow.pointer_moved(at(250.0, 300.0));
        let mut fast = started(now);
        fast.pointer_moved(at(250.0, 300.0));
        let a = travel(&mut slow, now, Duration::from_millis(16), second);
        let b = travel(&mut fast, now, Duration::from_millis(4), second);
        assert!((a.y - b.y).abs() < 0.03 * b.y.abs(), "{a:?} {b:?}");
        assert!((a.x - b.x).abs() < 0.03 * b.x.abs(), "{a:?} {b:?}");
    }

    #[test]
    fn a_stalled_frame_is_capped() {
        let now = Instant::now();
        let mut a = started(now);
        a.pointer_moved(at(100.0, 300.0));
        let d = a.step(now + Duration::from_secs(2)).unwrap();
        assert!((d.y + speed(200.0) * 0.05).abs() < 0.01);
    }

    #[test]
    fn a_quick_click_stays_on_until_the_next_press() {
        let now = Instant::now();
        let mut a = started(now);
        assert!(!a.release(MouseButton::Middle, now + Duration::from_millis(100)));
        assert!(a.is_active());
        a.pointer_moved(at(100.0, 300.0));
        assert!(a.is_active());
        assert!(a.press(MouseButton::Left));
        assert!(!a.is_active());
        assert!(a.release(MouseButton::Left, now));
        assert!(!a.release(MouseButton::Left, now));
    }

    #[test]
    fn a_middle_press_ends_the_click_mode_and_its_release_goes_nowhere() {
        let now = Instant::now();
        let mut a = started(now);
        a.release(MouseButton::Middle, now);
        assert!(a.press(MouseButton::Middle));
        assert!(a.release(MouseButton::Middle, now));
        assert!(!a.is_active());
    }

    #[test]
    fn releasing_after_moving_past_the_dead_zone_ends_it() {
        let now = Instant::now();
        let mut a = started(now);
        a.pointer_moved(at(100.0, 130.0));
        a.pointer_moved(at(100.0, 100.0));
        a.release(MouseButton::Middle, now + Duration::from_millis(50));
        assert!(!a.is_active());
    }

    #[test]
    fn releasing_after_holding_still_ends_it() {
        let now = Instant::now();
        let mut a = started(now);
        a.release(MouseButton::Middle, now + Duration::from_millis(400));
        assert!(!a.is_active());
    }

    #[test]
    fn nothing_moves_when_inactive() {
        assert_eq!(Autoscroll::default().step(Instant::now()), None);
    }
}
