use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

impl Point {
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite()
    }

    pub fn dot(self, other: Self) -> f64 {
        self.x * other.x + self.y * other.y
    }

    pub fn length(self) -> f64 {
        self.dot(self).sqrt()
    }

    pub fn distance(self, other: Self) -> f64 {
        (self - other).length()
    }

    pub fn normalized(self) -> Option<Self> {
        let length = self.length();
        (length > 1e-12).then(|| self * (1.0 / length))
    }

    /// Rotate 90 degrees counter-clockwise in a y-down coordinate system.
    pub fn perp(self) -> Self {
        Self {
            x: -self.y,
            y: self.x,
        }
    }
}

impl std::ops::Add for Point {
    type Output = Self;
    fn add(self, rhs: Self) -> Self::Output {
        Self {
            x: self.x + rhs.x,
            y: self.y + rhs.y,
        }
    }
}

impl std::ops::Sub for Point {
    type Output = Self;
    fn sub(self, rhs: Self) -> Self::Output {
        Self {
            x: self.x - rhs.x,
            y: self.y - rhs.y,
        }
    }
}

impl std::ops::Mul<f64> for Point {
    type Output = Self;
    fn mul(self, rhs: f64) -> Self::Output {
        Self {
            x: self.x * rhs,
            y: self.y * rhs,
        }
    }
}

impl std::ops::Neg for Point {
    type Output = Self;
    fn neg(self) -> Self::Output {
        Self {
            x: -self.x,
            y: -self.y,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Bounds2 {
    pub min: Point,
    pub max: Point,
}

impl Bounds2 {
    pub fn from_points(points: impl IntoIterator<Item = Point>) -> Option<Self> {
        let mut iter = points.into_iter().filter(|point| point.is_finite());
        let first = iter.next()?;
        let mut bounds = Self {
            min: first,
            max: first,
        };
        for point in iter {
            bounds.min.x = bounds.min.x.min(point.x);
            bounds.min.y = bounds.min.y.min(point.y);
            bounds.max.x = bounds.max.x.max(point.x);
            bounds.max.y = bounds.max.y.max(point.y);
        }
        Some(bounds)
    }

    pub fn width(self) -> f64 {
        self.max.x - self.min.x
    }

    pub fn height(self) -> f64 {
        self.max.y - self.min.y
    }

    pub fn center(self) -> Point {
        Point::new((self.min.x + self.max.x) * 0.5, (self.min.y + self.max.y) * 0.5)
    }

    pub fn expand(self, margin: f64) -> Self {
        Self {
            min: Point::new(self.min.x - margin, self.min.y - margin),
            max: Point::new(self.max.x + margin, self.max.y + margin),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Size2 {
    pub width: f64,
    pub height: f64,
}

pub const MIN_SCALE: f64 = 0.05;
pub const MAX_SCALE: f64 = 4.0;

/// Affine mapping from graph world space to graph-viewport pixels.
///
/// `screen = world * scale + offset`. Keeping world space independent of
/// window size makes manual pins meaningful across resizes and layouts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Viewport {
    pub scale: f64,
    pub offset: Point,
}

impl Default for Viewport {
    fn default() -> Self {
        Self::identity()
    }
}

impl Viewport {
    pub fn identity() -> Self {
        Self {
            scale: 1.0,
            offset: Point::default(),
        }
    }

    pub fn world_to_screen(self, world: Point) -> Point {
        world * self.scale + self.offset
    }

    pub fn screen_to_world(self, screen: Point) -> Point {
        (screen - self.offset) * (1.0 / self.scale)
    }

    pub fn pan(&mut self, delta: Point) {
        self.offset = self.offset + delta;
    }

    /// Zoom around a screen-space anchor. The world point under the anchor is
    /// unchanged even when the requested zoom is clamped.
    pub fn zoom_at(&mut self, anchor: Point, factor: f64) -> bool {
        if !factor.is_finite() || factor <= 0.0 {
            return false;
        }
        let new_scale = (self.scale * factor).clamp(MIN_SCALE, MAX_SCALE);
        if (new_scale - self.scale).abs() < 1e-12 {
            return false;
        }
        let anchored_world = self.screen_to_world(anchor);
        self.scale = new_scale;
        self.offset = anchor - anchored_world * new_scale;
        true
    }

    /// Fit world bounds into the graph viewport, leaving `padding` pixels on
    /// every side. An empty graph still gets a valid identity viewport centered
    /// on the origin.
    pub fn fit(bounds: Option<Bounds2>, view: Size2, padding: f64) -> Self {
        let center = Point::new(view.width.max(0.0) * 0.5, view.height.max(0.0) * 0.5);
        let Some(bounds) = bounds else {
            return Self {
                scale: 1.0,
                offset: center,
            };
        };
        let available_w = (view.width - padding * 2.0).max(1.0);
        let available_h = (view.height - padding * 2.0).max(1.0);
        let content_w = bounds.width().max(1.0);
        let content_h = bounds.height().max(1.0);
        let scale = (available_w / content_w)
            .min(available_h / content_h)
            .clamp(MIN_SCALE, MAX_SCALE);
        Self {
            scale,
            offset: center - bounds.center() * scale,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_close(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-9, "{a} != {b}");
    }

    #[test]
    fn transforms_are_inverse() {
        let viewport = Viewport {
            scale: 1.7,
            offset: Point::new(83.0, -41.0),
        };
        let world = Point::new(-12.5, 44.25);
        let screen = viewport.world_to_screen(world);
        let back = viewport.screen_to_world(screen);
        assert_close(back.x, world.x);
        assert_close(back.y, world.y);
    }

    #[test]
    fn zoom_keeps_anchor_world_point_fixed_even_when_clamped() {
        let mut viewport = Viewport {
            scale: 1.0,
            offset: Point::new(100.0, 50.0),
        };
        let anchor = Point::new(320.0, 240.0);
        let before = viewport.screen_to_world(anchor);
        assert!(viewport.zoom_at(anchor, 1.5));
        let after = viewport.screen_to_world(anchor);
        assert_close(before.x, after.x);
        assert_close(before.y, after.y);
        for _ in 0..100 {
            viewport.zoom_at(anchor, 10.0);
        }
        assert_close(viewport.scale, MAX_SCALE);
        let anchored_at_limit = viewport.screen_to_world(anchor);
        assert_close(before.x, anchored_at_limit.x);
        assert!(!viewport.zoom_at(anchor, 0.0));
    }

    #[test]
    fn fit_centers_content_and_honors_padding() {
        let bounds = Bounds2 {
            min: Point::new(-100.0, -50.0),
            max: Point::new(100.0, 50.0),
        };
        let view = Size2 {
            width: 600.0,
            height: 400.0,
        };
        let viewport = Viewport::fit(Some(bounds), view, 40.0);
        let screen_center = viewport.world_to_screen(bounds.center());
        assert_close(screen_center.x, 300.0);
        assert_close(screen_center.y, 200.0);
        // Width is the limiting dimension: 200 world units into 520 px.
        assert_close(viewport.scale, 2.6);
        let top_left = viewport.world_to_screen(bounds.min);
        assert!(top_left.x >= 40.0 - 1e-9);
        assert!(top_left.y >= 40.0 - 1e-9);
    }

    #[test]
    fn empty_fit_centers_origin() {
        let view = Size2 {
            width: 800.0,
            height: 600.0,
        };
        let viewport = Viewport::fit(None, view, 24.0);
        assert_eq!(viewport.scale, 1.0);
        let origin = viewport.world_to_screen(Point::default());
        assert_close(origin.x, 400.0);
        assert_close(origin.y, 300.0);
    }
}
