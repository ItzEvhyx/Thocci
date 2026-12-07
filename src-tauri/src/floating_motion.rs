//! Logical-point placement and analytic critically damped motion, independent of AppKit.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}
impl Bounds {
    pub fn clamp(self, p: Point, size: Point) -> Point {
        Point {
            x: p.x.clamp(
                self.x + 8.0,
                (self.x + self.width - size.x - 8.0).max(self.x + 8.0),
            ),
            y: p.y.clamp(
                self.y + 8.0,
                (self.y + self.height - size.y - 8.0).max(self.y + 8.0),
            ),
        }
    }
}
/// Anchor the point grabbed in the CSS viewport to the native AppKit cursor.
/// CSS grab ratios start at top-left; AppKit window/cursor points start at bottom-left.
/// No browser screen coordinates, user-agent detection, or pixel-scale guesses.
pub fn dragged_position(cursor: Point, size: Point, grab: Point) -> Point {
    Point {
        x: cursor.x - size.x * grab.x,
        y: cursor.y - size.y * (1.0 - grab.y),
    }
}

/// Preserve proportions at every user-selected size and fit small work areas.
pub fn keyboard_size(percent: u16, area: Bounds, positioning: bool) -> Point {
    let toolbar = if positioning { 34.0 } else { 0.0 };
    let requested = f64::from(percent.clamp(50, 200)) / 100.0;
    let scale = requested
        .min(((area.width - 16.0) / 380.0).max(0.01))
        .min(((area.height - 16.0 - toolbar) / 174.0).max(0.01));
    Point {
        x: 380.0 * scale,
        y: 174.0 * scale + toolbar,
    }
}

/// Fixed placement follows its own display, regardless of where the cursor goes.
/// If that display disappears, choose the nearest surviving usable rectangle.
pub fn nearest_area(areas: &[Bounds], anchor: Point) -> Option<Bounds> {
    areas.iter().copied().min_by(|a, b| {
        fn distance(a: Bounds, p: Point) -> f64 {
            let x = p.x.clamp(a.x, a.x + a.width);
            let y = p.y.clamp(a.y, a.y + a.height);
            (p.x - x).hypot(p.y - y)
        }
        distance(*a, anchor).total_cmp(&distance(*b, anchor))
    })
}

#[derive(Default)]
pub struct Placement {
    left: bool,
    above: bool,
}
impl Placement {
    // AppKit uses bottom-left origins and logical points across all displays.
    pub fn target(&mut self, cursor: Point, area: Bounds, size: Point) -> Point {
        let gap = 26.0;
        let right_room = area.x + area.width - cursor.x;
        let below_room = cursor.y - area.y;
        if right_room < size.x + gap + 8.0 {
            self.left = true;
        } else if right_room > size.x + gap + 32.0 {
            self.left = false;
        }
        if below_room < size.y + gap + 8.0 {
            self.above = true;
        } else if below_room > size.y + gap + 32.0 {
            self.above = false;
        }
        area.clamp(
            Point {
                x: if self.left {
                    cursor.x - size.x - gap
                } else {
                    cursor.x + gap
                },
                y: if self.above {
                    cursor.y + gap
                } else {
                    cursor.y - size.y - gap
                },
            },
            size,
        )
    }
}
#[derive(Default)]
pub struct Motion {
    pub position: Point,
    velocity: Point,
    initialized: bool,
}
impl Motion {
    pub fn step(&mut self, target: Point, seconds: f64, reduce: bool) -> Point {
        if !self.initialized || reduce || seconds > 0.5 {
            self.position = target;
            self.velocity = Point::default();
            self.initialized = true;
            return target;
        }
        let dt = seconds.clamp(0.0, 0.05);
        let omega = 32.0; // ~150 ms settling; analytic, stable at every refresh rate.
        let decay = (-omega * dt).exp();
        fn axis(p: &mut f64, v: &mut f64, target: f64, dt: f64, omega: f64, decay: f64) {
            let delta = *p - target;
            let j = *v + omega * delta;
            *p = target + (delta + j * dt) * decay;
            *v = (*v - omega * j * dt) * decay;
        }
        axis(
            &mut self.position.x,
            &mut self.velocity.x,
            target.x,
            dt,
            omega,
            decay,
        );
        axis(
            &mut self.position.y,
            &mut self.velocity.y,
            target.y,
            dt,
            omega,
            decay,
        );
        self.position
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn placement_flips_and_has_hysteresis() {
        let a = Bounds {
            x: -1000.0,
            y: -200.0,
            width: 1000.0,
            height: 800.0,
        };
        let size = Point { x: 380.0, y: 170.0 };
        let mut p = Placement::default();
        let q = p.target(
            Point {
                x: -30.0,
                y: -180.0,
            },
            a,
            size,
        );
        assert!(q.x < -30.0 && q.y > -180.0);
        p.target(Point { x: -420.0, y: 20.0 }, a, size);
        assert!(p.left);
        p.target(Point { x: -450.0, y: 40.0 }, a, size);
        assert!(!p.left);
    }
    #[test]
    fn spring_is_frame_rate_independent_and_does_not_overshoot() {
        let mut ends = vec![];
        for hz in [30, 60, 120] {
            let mut m = Motion::default();
            m.step(Point::default(), 0.0, false);
            for _ in 0..hz {
                let p = m.step(Point { x: 100.0, y: -50.0 }, 1.0 / hz as f64, false);
                assert!((0.0..=100.0).contains(&p.x));
            }
            ends.push(m.position.x);
        }
        assert!((ends[0] - ends[2]).abs() < 0.001);
    }
    #[test]
    fn reduced_motion_and_wake_snap_to_safe_target() {
        let mut m = Motion::default();
        m.step(Point::default(), 0.0, false);
        let p = Point { x: 500.0, y: 40.0 };
        assert_eq!(m.step(p, 0.01, true), p);
        assert_eq!(m.step(Point::default(), 3.0, false), Point::default());
    }
}

#[cfg(test)]
mod layout_tests {
    use super::*;
    #[test]
    fn resizing_preserves_proportions_and_fits_both_normal_and_positioning_modes() {
        let big = Bounds {
            x: 0.0,
            y: 0.0,
            width: 2000.0,
            height: 1200.0,
        };
        for percent in [50, 100, 150, 200] {
            let normal = keyboard_size(percent, big, false);
            let edit = keyboard_size(percent, big, true);
            assert!((normal.x / normal.y - 380.0 / 174.0).abs() < 1e-9);
            assert_eq!(edit.x, normal.x);
            assert_eq!(edit.y - normal.y, 34.0);
        }
        let small = Bounds {
            width: 280.0,
            height: 160.0,
            ..big
        };
        let fitted = keyboard_size(200, small, true);
        assert!(fitted.x <= 264.0 && fitted.y <= 144.0);
        assert!((fitted.x / (fitted.y - 34.0) - 380.0 / 174.0).abs() < 1e-9);
    }
    #[test]
    fn fixed_position_uses_its_own_display_and_recovers_when_disconnected() {
        let left = Bounds {
            x: -1600.0,
            y: 0.0,
            width: 1600.0,
            height: 900.0,
        };
        let right = Bounds { x: 0.0, ..left };
        let fixed = Point {
            x: -1000.0,
            y: 300.0,
        };
        assert_eq!(nearest_area(&[left, right], fixed), Some(left));
        // Moving the cursor cannot alter this selection: it is based on fixed coordinates.
        let remaining = nearest_area(&[right], fixed).unwrap();
        let clamped = remaining.clamp(fixed, keyboard_size(150, remaining, false));
        assert!(clamped.x >= 8.0 && clamped.y >= 8.0);
        assert_eq!(nearest_area(&[], fixed), None);
    }
}

#[cfg(test)]
mod drag_tests {
    use super::*;
    #[test]
    fn native_cursor_drag_moves_in_all_four_directions_without_screen_y() {
        let size = Point { x: 380.0, y: 208.0 };
        let grab = Point { x: 0.25, y: 0.1 };
        let cursor = Point {
            x: -1000.0,
            y: 400.0,
        };
        let origin = dragged_position(cursor, size, grab);
        for (dx, dy) in [(40.0, 0.0), (-40.0, 0.0), (0.0, 25.0), (0.0, -25.0)] {
            let moved = dragged_position(
                Point {
                    x: cursor.x + dx,
                    y: cursor.y + dy,
                },
                size,
                grab,
            );
            assert!((moved.x - origin.x - dx).abs() < 1e-9);
            assert!((moved.y - origin.y - dy).abs() < 1e-9);
        }
        let down = dragged_position(Point { y: 375.0, ..cursor }, size, grab);
        assert!(
            down.y < origin.y,
            "downward AppKit cursor movement must move the window down"
        );
    }
    #[test]
    fn normalized_grab_stays_anchored_across_keyboard_sizes_and_display_origins() {
        let grab = Point { x: 0.8, y: 0.25 };
        for size in [Point { x: 190.0, y: 121.0 }, Point { x: 760.0, y: 382.0 }] {
            for cursor in [
                Point {
                    x: -1800.0,
                    y: -500.0,
                },
                Point {
                    x: 2000.0,
                    y: 800.0,
                },
            ] {
                let p = dragged_position(cursor, size, grab);
                assert!((p.x + size.x * grab.x - cursor.x).abs() < 1e-9);
                assert!((p.y + size.y * (1.0 - grab.y) - cursor.y).abs() < 1e-9);
            }
        }
    }
}
