//! Where the pet can be: pure geometry over a list of monitors.
//!
//! Everything is in physical pixels of the virtual screen (the primary monitor
//! starts at (0, 0); others may have negative coordinates). Nothing here knows
//! about gpui or Win32, so every rule is tested with plain lists of rectangles.

use crate::{CELL_H, CELL_W, FlightRange, Rect};
use serde::{Deserialize, Serialize};
use std::time::Duration;

/// Share of the pet's body that must be on some monitor for its position to be
/// valid; with less, the pet counts as lost.
pub const MIN_VISIBLE: f32 = 0.25;
/// Gap between the pet window and the corner in the default place, physical px.
const DEFAULT_MARGIN: (i32, i32) = (24, 8);
/// Slack for rounding when comparing positions, px.
const EPS: f32 = 0.05;
/// Largest side of an overlay window (Direct3D 11 texture limit).
pub const MAX_OVERLAY: i32 = 16384;

/// A box with sub-pixel coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Extent {
    pub l: f32,
    pub t: f32,
    pub r: f32,
    pub b: f32,
}

impl Extent {
    pub fn new(l: f32, t: f32, r: f32, b: f32) -> Self {
        Self { l, t, r, b }
    }

    pub fn moved(self, dx: f32, dy: f32) -> Self {
        Self::new(self.l + dx, self.t + dy, self.r + dx, self.b + dy)
    }

    pub fn center(self) -> (f32, f32) {
        ((self.l + self.r) / 2., (self.t + self.b) / 2.)
    }

    fn area(self) -> f32 {
        (self.r - self.l).max(0.) * (self.b - self.t).max(0.)
    }

    fn overlap(self, o: Self) -> Self {
        Self::new(
            self.l.max(o.l),
            self.t.max(o.t),
            self.r.min(o.r),
            self.b.min(o.b),
        )
    }

    fn holds(self, (x, y): (f32, f32)) -> bool {
        x >= self.l && x < self.r && y >= self.t && y < self.b
    }

    /// Squared distance from a point to the box (0 inside).
    fn distance2(self, (x, y): (f32, f32)) -> f32 {
        let dx = (self.l - x).max(x - self.r).max(0.);
        let dy = (self.t - y).max(y - self.b).max(0.);
        dx * dx + dy * dy
    }

    /// The same box with x and y swapped.
    fn swapped(self) -> Self {
        Self::new(self.t, self.l, self.b, self.r)
    }

    /// Mirrored on x.
    fn mirrored(self) -> Self {
        Self::new(-self.r, self.t, -self.l, self.b)
    }
}

impl From<Rect> for Extent {
    fn from(r: Rect) -> Self {
        Self::new(
            r.x as f32,
            r.y as f32,
            (r.x + r.w) as f32,
            (r.y + r.h) as f32,
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Monitor {
    pub full: Rect,
    /// Without the taskbar.
    pub work: Rect,
    /// Display scale: 1.0 is 100%.
    pub scale: f32,
    pub primary: bool,
}

/// What the geometry needs to know about the pet.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PetShape {
    /// Solid body in the first idle frame, cell pixels (left, top, right, bottom).
    pub body: (u32, u32, u32, u32),
    /// The pet size chosen in Options (1.0 is the native cell).
    pub size: f32,
}

impl PetShape {
    /// Pet window size on a monitor with display scale `scale`.
    pub fn window(&self, scale: f32) -> (i32, i32) {
        (
            (CELL_W as f32 * self.size * scale).round() as i32,
            (CELL_H as f32 * self.size * scale).round() as i32,
        )
    }

    /// The body inside a pet window of size `win`, relative to its corner.
    pub fn body_in(&self, win: (f32, f32)) -> (f32, f32, f32, f32) {
        let (sx, sy) = (win.0 / CELL_W as f32, win.1 / CELL_H as f32);
        let (l, t, r, b) = self.body;
        (l as f32 * sx, t as f32 * sy, r as f32 * sx, b as f32 * sy)
    }

    /// The body on the screen for a pet window at `r`.
    pub fn body_at(&self, r: Rect) -> Extent {
        let (l, t, rr, b) = self.body_in((r.w as f32, r.h as f32));
        Extent::new(l, t, rr, b).moved(r.x as f32, r.y as f32)
    }
}

/// The active monitors.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Layout(pub Vec<Monitor>);

impl Layout {
    /// Stand-in for a system that reports no monitor at all.
    pub fn fallback() -> Self {
        let full = Rect {
            x: 0,
            y: 0,
            w: 1280,
            h: 720,
        };
        Self(vec![Monitor {
            full,
            work: full,
            scale: 1.0,
            primary: true,
        }])
    }

    fn primary(&self) -> Option<&Monitor> {
        self.0.iter().find(|m| m.primary).or(self.0.first())
    }

    /// The monitor holding the point, or the nearest one.
    pub fn monitor_at(&self, p: (f32, f32)) -> Option<&Monitor> {
        self.0
            .iter()
            .find(|m| Extent::from(m.full).holds(p))
            .or(self.0.iter().min_by(|a, b| {
                Extent::from(a.full)
                    .distance2(p)
                    .total_cmp(&Extent::from(b.full).distance2(p))
            }))
    }

    /// Share (0..1) of `body` that is on some monitor, taskbar included.
    pub fn visible_share(&self, body: Extent) -> f32 {
        let seen: f32 = self
            .0
            .iter()
            .map(|m| Extent::from(m.full).overlap(body).area())
            .sum();
        seen / body.area().max(1.)
    }

    pub fn is_valid(&self, body: Extent) -> bool {
        self.visible_share(body) >= MIN_VISIBLE - 1e-4
    }

    /// The pet window with its corner at `(x, y)`, sized for the monitor it is on.
    pub fn pet_rect(&self, pet: &PetShape, [x, y]: [i32; 2]) -> Rect {
        let on = |scale: f32| {
            let (w, h) = pet.window(scale);
            Rect { x, y, w, h }
        };
        // Like Windows: the monitor holding most of the window decides.
        let best = self
            .0
            .iter()
            .map(|m| (m, Extent::from(m.full).overlap(on(m.scale).into()).area()))
            .filter(|(_, a)| *a > 0.)
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(m, _)| m)
            .or_else(|| self.monitor_at((x as f32, y as f32)));
        on(best.map_or(1.0, |m| m.scale))
    }

    /// Bottom right corner of the primary monitor, above the taskbar.
    pub fn default_place(&self, pet: &PetShape) -> Option<Rect> {
        let m = self.primary()?;
        let (w, h) = pet.window(m.scale);
        Some(Rect {
            x: m.work.x + m.work.w - w - DEFAULT_MARGIN.0,
            y: m.work.y + m.work.h - h - DEFAULT_MARGIN.1,
            w,
            h,
        })
    }

    /// Where a resting pet belongs: the saved position if it is valid, the
    /// default place otherwise. `None` while there is no monitor.
    pub fn resting_place(&self, saved: Option<[i32; 2]>, pet: &PetShape) -> Option<Rect> {
        saved
            .map(|p| self.pet_rect(pet, p))
            .filter(|r| self.is_valid(pet.body_at(*r)))
            .or_else(|| self.default_place(pet))
    }

    /// The closest place where the body is fully inside a work area.
    pub fn nearest_inside(&self, r: Rect, pet: &PetShape) -> Option<Rect> {
        let c = pet.body_at(r).center();
        self.0
            .iter()
            .map(|m| {
                let (w, h) = pet.window(m.scale);
                let (bl, bt, br, bb) = pet.body_in((w as f32, h as f32));
                let wa = Extent::from(m.work);
                // Same body centre, then clamped.
                let x = c.0 - (bl + br) / 2.;
                let y = c.1 - (bt + bb) / 2.;
                let cx = x.min(wa.r - br).max(wa.l - bl);
                let cy = y.min(wa.b - bb).max(wa.t - bt);
                let d = (cx - x).powi(2) + (cy - y).powi(2);
                let place = Rect {
                    x: cx.round() as i32,
                    y: cy.round() as i32,
                    w,
                    h,
                };
                (place, d)
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(r, _)| r)
    }

    /// Where the user left the pet: there if it can be seen, or the nearest
    /// fully visible place.
    pub fn user_place(&self, r: Rect, pet: &PetShape) -> Rect {
        if self.0.is_empty() || self.is_valid(pet.body_at(r)) {
            r
        } else {
            self.nearest_inside(r, pet).unwrap_or(r)
        }
    }

    /// The window of a pet that takes the size `(w, h)` while it is at `old`.
    /// The feet stay where they are, unless that hides some of a pet that was
    /// whole on the screen.
    pub fn resized(&self, old: Rect, (w, h): (i32, i32), pet: &PetShape) -> Rect {
        let new = Rect {
            x: old.x + (old.w - w) / 2,
            y: old.y + old.h - h,
            w,
            h,
        };
        let whole = |r: Rect| self.visible_share(pet.body_at(r)) > 0.999;
        if whole(old) && !whole(new) {
            return self.nearest_inside(new, pet).unwrap_or(new);
        }
        self.user_place(new, pet)
    }

    /// Where a flying pet may be, starting from `body`.
    pub fn travel(&self, range: FlightRange, body: Extent) -> Travel {
        let one = |l: &Layout| {
            let m = l.monitor_at(body.center()).copied();
            let m = m.unwrap_or(Layout::fallback().0[0]);
            (m.work, vec![Extent::from(m.work)])
        };
        let (overlay, rects) = match range {
            FlightRange::Monitor => one(self),
            FlightRange::All => match self.bounds() {
                Some(b) if b.w <= MAX_OVERLAY && b.h <= MAX_OVERLAY => (b, self.open_rects()),
                _ => one(self),
            },
        };
        let (dx, dy) = (-overlay.x as f32, -overlay.y as f32);
        Travel {
            overlay,
            area: Area {
                rects: rects.into_iter().map(|r| r.moved(dx, dy)).collect(),
            },
            monitors: self
                .0
                .iter()
                .map(|m| TravelMonitor {
                    full: Extent::from(m.full).moved(dx, dy),
                    work_w: m.work.w as f32,
                    scale: m.scale,
                })
                .collect(),
        }
    }

    /// Bounding box of every monitor.
    fn bounds(&self) -> Option<Rect> {
        let l = self.0.iter().map(|m| m.full.x).min()?;
        let t = self.0.iter().map(|m| m.full.y).min()?;
        let r = self.0.iter().map(|m| m.full.x + m.full.w).max()?;
        let b = self.0.iter().map(|m| m.full.y + m.full.h).max()?;
        Some(Rect {
            x: l,
            y: t,
            w: r - l,
            h: b - t,
        })
    }

    /// Work areas, plus the parts of the taskbars that lie between two
    /// touching monitors (those do not block the way).
    fn open_rects(&self) -> Vec<Extent> {
        let mut out: Vec<Extent> = self.0.iter().map(|m| m.work.into()).collect();
        for m in &self.0 {
            let (full, work) = (Extent::from(m.full), Extent::from(m.work));
            for n in &self.0 {
                let other = Extent::from(n.full);
                let x = (work.l.max(other.l), work.r.min(other.r));
                let y = (work.t.max(other.t), work.b.min(other.b));
                let strips = [
                    (other.t == full.b).then(|| Extent::new(x.0, work.b, x.1, full.b)),
                    (other.b == full.t).then(|| Extent::new(x.0, full.t, x.1, work.t)),
                    (other.l == full.r).then(|| Extent::new(work.r, y.0, full.r, y.1)),
                    (other.r == full.l).then(|| Extent::new(full.l, y.0, work.l, y.1)),
                ];
                out.extend(strips.into_iter().flatten().filter(|s| s.area() > 0.));
            }
        }
        out
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
struct TravelMonitor {
    full: Extent,
    work_w: f32,
    scale: f32,
}

/// Where a flying pet may be, relative to the corner of `overlay`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Travel {
    /// Screen rectangle the overlay window must cover.
    pub overlay: Rect,
    pub area: Area,
    monitors: Vec<TravelMonitor>,
}

impl Travel {
    /// The monitor under a point, if any.
    fn monitor_at(&self, p: (f32, f32)) -> Option<&TravelMonitor> {
        self.monitors.iter().find(|m| m.full.holds(p))
    }

    /// Display scales of the monitors.
    pub fn scales(&self) -> impl Iterator<Item = f32> + '_ {
        self.monitors.iter().map(|m| m.scale)
    }

    /// Display scale of the monitor under the point.
    pub fn scale_at(&self, p: (f32, f32)) -> Option<f32> {
        self.monitor_at(p).map(|m| m.scale)
    }

    /// Width of the work area of the monitor under the point.
    pub fn work_width_at(&self, p: (f32, f32)) -> Option<f32> {
        self.monitor_at(p).map(|m| m.work_w)
    }

    /// Moves `body`, just resized around its centre, to the closest place
    /// where it fits, keeping its centre on the same monitor if possible.
    pub fn fit(&self, body: Extent) -> Extent {
        let on = self.monitor_at(body.center()).map(|m| m.full);
        self.area
            .nearest(body, |c| on.is_none_or(|m| m.holds(c)))
            .or_else(|| self.area.nearest(body, |_| true))
            .unwrap_or(body)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    X,
    Y,
}

/// A hit against something solid: where, in the area's coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Contact {
    pub at: (f32, f32),
}

/// A union of rectangles. Everything outside it is solid.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Area {
    pub rects: Vec<Extent>,
}

/// The widest part of `lo..hi` left uncovered by `spans`, if any.
fn uncovered(spans: &mut [(f32, f32)], lo: f32, hi: f32) -> Option<(f32, f32)> {
    spans.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    let mut at = lo;
    let mut worst: Option<(f32, f32)> = None;
    let mut gap = |a: f32, b: f32| {
        if b > a && worst.is_none_or(|(x, y)| b - a > y - x) {
            worst = Some((a, b));
        }
    };
    for &(a, b) in spans.iter() {
        if a >= hi {
            break;
        }
        gap(at, a.min(hi));
        at = at.max(b);
    }
    gap(at, hi);
    worst
}

impl Area {
    /// Whether `body` is completely inside the union.
    pub fn contains(&self, body: Extent) -> bool {
        let (end, lo, hi) = (body.r - EPS, body.t + EPS, body.b - EPS);
        let mut x = body.l + EPS;
        let mut spans = Vec::with_capacity(self.rects.len());
        while x < end {
            spans.clear();
            let mut next = end;
            for r in self.rects.iter().filter(|r| r.l <= x && r.r > x) {
                spans.push((r.t, r.b));
                next = next.min(r.r);
            }
            if uncovered(&mut spans, lo, hi).is_some() {
                return false;
            }
            x = next;
        }
        true
    }

    /// Moves `body` by `dist` along one axis until something solid stops it.
    /// Returns how far it got and what it hit. Walks every edge on the way, so
    /// a long step cannot jump over a narrow gap.
    pub fn slide(&self, body: Extent, axis: Axis, dist: f32) -> (f32, Option<Contact>) {
        if dist == 0. {
            return (0., None);
        }
        // Turn it into a move towards +x.
        let map = |r: Extent| {
            let r = if axis == Axis::Y { r.swapped() } else { r };
            if dist < 0. { r.mirrored() } else { r }
        };
        let b = map(body);
        let (start, target) = (b.r, b.r + dist.abs());
        let (lo, hi) = (b.t + EPS, b.b - EPS);
        let mut pos = start;
        let mut spans = Vec::with_capacity(self.rects.len());
        while pos < target {
            spans.clear();
            let mut next = f32::MAX;
            for r in self.rects.iter().map(|r| map(*r)) {
                if r.l <= pos + EPS && r.r > pos + EPS {
                    spans.push((r.t, r.b));
                    next = next.min(r.r);
                }
            }
            if let Some((a, z)) = uncovered(&mut spans, lo, hi) {
                let (along, across) = (pos * dist.signum(), (a + z) / 2.);
                let at = match axis {
                    Axis::X => (along, across),
                    Axis::Y => (across, along),
                };
                return ((pos - start) * dist.signum(), Some(Contact { at }));
            }
            pos = next;
        }
        (dist, None)
    }

    /// Free distance in front of `body` along an axis, at most `max`.
    pub fn gap(&self, body: Extent, axis: Axis, max: f32) -> f32 {
        self.slide(body, axis, max).0.abs()
    }

    /// The closest place where `body` fits and whose centre passes `ok`.
    pub fn nearest(&self, body: Extent, ok: impl Fn((f32, f32)) -> bool) -> Option<Extent> {
        // The closest free place always has each side either where it was or
        // against an edge.
        let mut xs = vec![0.];
        let mut ys = vec![0.];
        for r in &self.rects {
            xs.extend([r.l - body.l, r.r - body.r]);
            ys.extend([r.t - body.t, r.b - body.b]);
        }
        let mut best: Option<(f32, Extent)> = None;
        for &dx in &xs {
            for &dy in &ys {
                let d = dx * dx + dy * dy;
                if best.is_some_and(|(b, _)| d >= b) {
                    continue;
                }
                let moved = body.moved(dx, dy);
                if ok(moved.center()) && self.contains(moved) {
                    best = Some((d, moved));
                }
            }
        }
        best.map(|(_, b)| b)
    }

    /// Whether `body` stays inside all along a straight move to `(dx, dy)`.
    fn clear(&self, body: Extent, dx: f32, dy: f32) -> bool {
        let steps = (dx.hypot(dy) / 4.).ceil().max(1.) as usize;
        (0..=steps).all(|i| {
            let k = i as f32 / steps as f32;
            self.contains(body.moved(dx * k, dy * k))
        })
    }

    /// The way for `body` to move by `(dx, dy)` without leaving the area:
    /// the offsets to walk to in order, ending with `(dx, dy)`. Straight when
    /// nothing is in the way, or when there is no way round.
    pub fn route(&self, body: Extent, dx: f32, dy: f32) -> Vec<(f32, f32)> {
        // Windows sit on whole pixels, so both ends may be a hair inside
        // something solid: look for the way between the free places next to them.
        let near = |b: Extent| {
            self.nearest(b, |_| true)
                .filter(|n| (n.l - b.l).abs() <= 1. && (n.t - b.t).abs() <= 1.)
        };
        let (Some(a), Some(b)) = (near(body), near(body.moved(dx, dy))) else {
            return vec![(dx, dy)];
        };
        let shift = (a.l - body.l, a.t - body.t);
        let mut path: Vec<_> = self
            .route_between(a, b.l - a.l, b.t - a.t)
            .into_iter()
            .map(|p| (p.0 + shift.0, p.1 + shift.1))
            .collect();
        path.pop();
        path.push((dx, dy));
        path
    }

    /// [`route`](Self::route) between two free places.
    fn route_between(&self, body: Extent, dx: f32, dy: f32) -> Vec<(f32, f32)> {
        let goal = (dx, dy);
        if self.clear(body, dx, dy) {
            return vec![goal];
        }
        // Shortest way over the positions where the body touches an edge.
        let mut xs = vec![0., dx];
        let mut ys = vec![0., dy];
        for r in &self.rects {
            xs.extend([r.l - body.l, r.r - body.r]);
            ys.extend([r.t - body.t, r.b - body.b]);
        }
        for v in [&mut xs, &mut ys] {
            v.sort_unstable_by(f32::total_cmp);
            v.dedup();
        }
        let (nx, ny) = (xs.len(), ys.len());
        let at = |n: usize| (xs[n % nx], ys[n / nx]);
        let find = |p: (f32, f32)| {
            let x = xs.iter().position(|v| *v == p.0).unwrap_or(0);
            let y = ys.iter().position(|v| *v == p.1).unwrap_or(0);
            y * nx + x
        };
        let (from, to) = (find((0., 0.)), find(goal));
        let free: Vec<bool> = (0..nx * ny)
            .map(|n| self.contains(body.moved(at(n).0, at(n).1)))
            .collect();
        let mut dist = vec![f32::MAX; nx * ny];
        let mut prev = vec![usize::MAX; nx * ny];
        let mut done = vec![false; nx * ny];
        dist[from] = 0.;
        while let Some(n) = (0..nx * ny)
            .filter(|n| !done[*n] && dist[*n] < f32::MAX)
            .min_by(|a, b| dist[*a].total_cmp(&dist[*b]))
        {
            done[n] = true;
            if n == to {
                break;
            }
            let (x, y) = (n % nx, n / nx);
            let near = [
                (x > 0).then(|| n - 1),
                (x + 1 < nx).then(|| n + 1),
                (y > 0).then(|| n - nx),
                (y + 1 < ny).then(|| n + nx),
            ];
            for m in near.into_iter().flatten().filter(|m| free[*m]) {
                let (a, b) = (at(n), at(m));
                let d = dist[n] + (b.0 - a.0).abs() + (b.1 - a.1).abs();
                let (axis, step) = if b.1 == a.1 {
                    (Axis::X, b.0 - a.0)
                } else {
                    (Axis::Y, b.1 - a.1)
                };
                let free_way = || self.slide(body.moved(a.0, a.1), axis, step).1.is_none();
                if d < dist[m] && free_way() {
                    dist[m] = d;
                    prev[m] = n;
                }
            }
        }
        if prev[to] == usize::MAX {
            return vec![goal];
        }
        let mut path = vec![at(to)];
        let mut n = to;
        while prev[n] != usize::MAX {
            n = prev[n];
            path.push(at(n));
        }
        path.reverse();
        // Cut the corners that a straight line can skip.
        let mut out = Vec::new();
        let mut i = 0;
        while i + 1 < path.len() {
            let a = path[i];
            let next = (i + 1..path.len())
                .rev()
                .find(|j| {
                    let b = path[*j];
                    self.clear(body.moved(a.0, a.1), b.0 - a.0, b.1 - a.1)
                })
                .unwrap_or(i + 1);
            out.push(path[next]);
            i = next;
        }
        out
    }
}

/// How often the monitors are read.
pub const POLL: Duration = Duration::from_millis(500);

/// Turns periodic readings into settled changes: plugging a monitor produces
/// several layouts in a row, and only the last one counts.
#[derive(Debug, Default)]
pub struct Settler {
    handled: Layout,
    last: Option<Layout>,
}

impl Settler {
    pub fn new(handled: Layout) -> Self {
        Self {
            handled,
            last: None,
        }
    }

    /// Feeds one reading. Returns the layout when it has changed and two
    /// readings in a row agree. No monitor at all is never a change.
    pub fn feed(&mut self, now: Layout) -> Option<Layout> {
        if now.0.is_empty() || now == self.handled {
            self.last = None;
            return None;
        }
        if self.last.as_ref() == Some(&now) {
            self.last = None;
            self.handled = now.clone();
            return Some(now);
        }
        self.last = Some(now);
        None
    }
}

/// Monitor layouts for tests.
#[cfg(any(test, feature = "testing"))]
pub mod testing {
    use super::*;

    pub fn rect(l: i32, t: i32, r: i32, b: i32) -> Rect {
        Rect {
            x: l,
            y: t,
            w: r - l,
            h: b - t,
        }
    }

    /// A monitor with a 48 px taskbar at the bottom.
    pub fn mon(l: i32, t: i32, r: i32, b: i32) -> Monitor {
        Monitor {
            full: rect(l, t, r, b),
            work: rect(l, t, r, b - 48),
            scale: 1.0,
            primary: (l, t) == (0, 0),
        }
    }

    /// The owner's computer: a landscape primary and a portrait monitor to its
    /// right that starts higher and ends lower.
    pub fn owner() -> Layout {
        Layout(vec![mon(0, 0, 1920, 1080), mon(1920, -615, 3000, 1305)])
    }

    pub fn one() -> Layout {
        Layout(vec![mon(0, 0, 1920, 1080)])
    }

    pub fn stacked() -> Layout {
        Layout(vec![mon(0, 0, 1920, 1080), mon(200, -1080, 1700, 0)])
    }

    /// Primary, one to its right, one below that one.
    pub fn l_shape() -> Layout {
        Layout(vec![
            mon(0, 0, 1920, 1080),
            mon(1920, 0, 3840, 1080),
            mon(1920, 1080, 3840, 2160),
        ])
    }

    pub fn gap(px: i32) -> Layout {
        Layout(vec![
            mon(0, 0, 1920, 1080),
            mon(1920 + px, 0, 3840 + px, 1080),
        ])
    }

    pub fn left_and_above() -> Layout {
        Layout(vec![
            mon(0, 0, 1920, 1080),
            mon(-1280, 200, 0, 1224),
            mon(0, -1440, 2560, 0),
        ])
    }

    pub fn corner() -> Layout {
        Layout(vec![mon(0, 0, 1920, 1080), mon(1920, 1080, 3840, 2160)])
    }

    pub fn layouts() -> Vec<Layout> {
        vec![
            one(),
            owner(),
            stacked(),
            l_shape(),
            gap(1),
            corner(),
            left_and_above(),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::testing::*;
    use super::*;

    /// Body 100 x 100 at (40, 20) of a 192 x 208 window.
    const PET: PetShape = PetShape {
        body: (40, 20, 140, 120),
        size: 1.0,
    };

    #[test]
    fn a_pet_that_changes_size_can_always_be_seen() {
        for layout in [one(), owner(), stacked(), left_and_above()] {
            for m in &layout.0 {
                let w = m.work;
                for (from, to) in [(0.3, 2.0), (2.0, 0.3), (0.7, 1.2)] {
                    let old = PetShape { size: from, ..PET };
                    let new = PetShape { size: to, ..PET };
                    let (ow, oh) = old.window(m.scale);
                    for x in [w.x, w.x + w.w / 2, w.x + w.w - ow] {
                        for y in [w.y, w.y + w.h / 2, w.y + w.h - oh] {
                            let at = Rect { x, y, w: ow, h: oh };
                            let r = layout.resized(at, new.window(m.scale), &new);
                            let seen = layout.visible_share(new.body_at(r));
                            assert!(seen > 0.999, "{at:?} to {to}: {r:?} {seen}");
                            assert_eq!((r.w, r.h), new.window(m.scale));
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn with_room_around_the_feet_do_not_move() {
        let big = PetShape { size: 1.5, ..PET };
        let at = rect(800, 500, 992, 708);
        let r = one().resized(at, big.window(1.0), &big);
        assert_eq!((r.x + r.w / 2, r.y + r.h), (896, 708));
        // Half hidden by the user on purpose: it stays so, but not more lost.
        let at = rect(-90, 500, 102, 708);
        let r = one().resized(at, big.window(1.0), &big);
        assert!(one().is_valid(big.body_at(r)));
        assert_eq!(r.y + r.h, 708);
    }

    /// Saved position that puts the body's corner at `(x, y)`.
    fn saved(x: i32, y: i32) -> [i32; 2] {
        [x - 40, y - 20]
    }

    fn body(x: f32, y: f32) -> Extent {
        Extent::new(x, y, x + 100., y + 100.)
    }

    /// Everything in screen coordinates: the area of "All monitors".
    fn all(l: &Layout) -> Area {
        Area {
            rects: l.open_rects(),
        }
    }

    #[test]
    fn saved_position_is_kept_while_a_quarter_of_the_body_shows() {
        let l = owner();
        let kept = |x, y| {
            let r = l.resting_place(Some(saved(x, y)), &PET).unwrap();
            [r.x, r.y] == saved(x, y)
        };
        assert!(kept(500, 500));
        // On the second monitor, also with negative coordinates.
        assert!(kept(2500, -600));
        // Hanging out of the left edge: 40%, 25% and 10% visible.
        assert!(kept(-60, 500));
        assert!(kept(-75, 500));
        assert!(!kept(-90, 500));
        // Half on each monitor, and over the taskbar.
        assert!(kept(1870, 500));
        assert!(kept(500, 1000));
        // Above the primary there is no monitor.
        assert!(!kept(500, -300));
        // The part on each monitor adds up: 15% + 10% of a body that is
        // mostly above the primary's top edge.
        let body = Extent::new(1905., -90., 2005., 10.);
        assert!((l.visible_share(body) - 0.865).abs() < 0.001);
    }

    #[test]
    fn default_place_is_the_bottom_right_corner_of_the_primary() {
        let expect = rect(1920 - 192 - 24, 1032 - 208 - 8, 1920 - 24, 1032 - 8);
        for l in [one(), owner(), stacked(), l_shape(), left_and_above()] {
            assert_eq!(l.default_place(&PET), Some(expect));
            assert_eq!(l.resting_place(None, &PET), Some(expect));
            assert_eq!(l.resting_place(Some([9000, 9000]), &PET), Some(expect));
        }
        assert_eq!(
            Layout::default().resting_place(Some([10, 10]), &PET),
            None,
            "no monitors: nothing to decide"
        );
        // Another primary: its corner.
        let mut l = owner();
        l.0[0].primary = false;
        l.0[1].primary = true;
        assert_eq!(l.default_place(&PET).unwrap().x, 3000 - 192 - 24);
    }

    #[test]
    fn unplugged_and_plugged_again_brings_the_pet_back() {
        let pos = Some(saved(2500, 900));
        let there = owner().resting_place(pos, &PET).unwrap();
        assert_eq!([there.x, there.y], saved(2500, 900));
        let away = one().resting_place(pos, &PET).unwrap();
        assert_eq!(Some(away), one().default_place(&PET));
        // `pos` is never overwritten, so the same rule returns it.
        assert_eq!(owner().resting_place(pos, &PET), Some(there));
        // Moved by the user meanwhile: it stays there.
        let new = Some(saved(300, 300));
        assert_eq!(
            one().resting_place(new, &PET),
            owner().resting_place(new, &PET)
        );
    }

    #[test]
    fn nearest_inside_is_the_smallest_move_for_every_size() {
        for size in [0.3, 1.0, 2.0] {
            let pet = PetShape { size, ..PET };
            for l in [one(), owner(), stacked(), l_shape(), gap(300)] {
                for (x, y) in [(-900, 400), (800, 3000), (2400, -5000), (5000, 900)] {
                    let (w, h) = pet.window(1.0);
                    let r = l.nearest_inside(Rect { x, y, w, h }, &pet).unwrap();
                    let b = pet.body_at(r);
                    let inside = l.0.iter().any(|m| {
                        let wa = Extent::from(m.work);
                        b.l >= wa.l - 1. && b.t >= wa.t - 1. && b.r <= wa.r + 1. && b.b <= wa.b + 1.
                    });
                    assert!(inside, "{size} {x},{y}: {b:?}");
                }
            }
        }
        // Dropped below the screen: straight up to the floor, same x.
        let r = one()
            .nearest_inside(rect(300, 2000, 492, 2208), &PET)
            .unwrap();
        assert_eq!((r.x, r.y), (300, 1032 - 120));
        // A dropped pet with 40% showing is left alone; 10% is not.
        let at = |x: i32| Rect {
            x: saved(x, 500)[0],
            y: saved(x, 500)[1],
            w: 192,
            h: 208,
        };
        assert_eq!(one().user_place(at(-60), &PET), at(-60));
        assert_eq!(one().user_place(at(-90), &PET), at(0));
    }

    #[test]
    fn size_follows_the_scale_of_the_monitor() {
        let mut l = owner();
        l.0[1].scale = 1.5;
        assert_eq!(l.pet_rect(&PET, [500, 500]).w, 192);
        assert_eq!(l.pet_rect(&PET, [2500, 500]).w, 288);
        assert_eq!(l.pet_rect(&PET, [2500, 500]).h, 312);
    }

    #[test]
    fn sides_are_open_only_where_there_is_a_monitor() {
        let a = all(&owner());
        // From the primary to the right: the whole side is open.
        for y in [0., 400., 932.] {
            assert_eq!(a.slide(body(1700., y), Axis::X, 500.), (500., None));
        }
        // From the portrait monitor to the left: only beside the primary.
        assert_eq!(a.slide(body(2000., 500.), Axis::X, -500.), (-500., None));
        for y in [-600., -101., 1100., 1157.] {
            let (d, hit) = a.slide(body(2000., y), Axis::X, -500.);
            assert_eq!(d, -80., "{y}");
            assert_eq!(hit.unwrap().at, (1920., y + 50.), "{y}");
        }
        // Half of the side over the opening, half over the wall: it bounces,
        // and the sparks fly from the wall part.
        let (d, hit) = a.slide(body(2000., -50.), Axis::X, -500.);
        assert_eq!(d, -80.);
        assert!((hit.unwrap().at.1 - -25.).abs() < 0.1, "{hit:?}");
        // Off the primary's floor to the lower floor of the neighbour.
        assert_eq!(a.slide(body(2000., 932.), Axis::Y, 900.).0, 225.);
        // Resting with part of the feet on the higher floor: held there.
        let on_step = body(1900., 932.);
        assert!(a.contains(on_step));
        assert!(a.slide(on_step, Axis::Y, 5.).1.is_some());
        // ...and free to slide sideways along the floor.
        assert_eq!(a.slide(on_step, Axis::X, 300.), (300., None));
        assert_eq!(a.slide(on_step, Axis::X, -300.), (-300., None));
    }

    #[test]
    fn stacked_monitors_and_taskbars() {
        let a = all(&stacked());
        // Up from the primary, only under the upper monitor.
        assert_eq!(a.slide(body(800., 100.), Axis::Y, -900.), (-900., None));
        assert_eq!(a.slide(body(50., 100.), Axis::Y, -900.).0, -100.);
        // Down through the taskbar of the upper monitor, to the lowest floor.
        assert_eq!(a.slide(body(800., -600.), Axis::Y, 5000.).0, 1532.);
        // An outer taskbar is a floor.
        assert_eq!(a.slide(body(800., 100.), Axis::Y, 5000.).0, 832.);
        // The part of the upper taskbar with no monitor below is a floor too.
        let wide = Layout(vec![mon(0, 0, 1000, 1080), mon(0, -1080, 1920, 0)]);
        let a = all(&wide);
        assert_eq!(a.slide(body(1300., -600.), Axis::Y, 5000.).0, 452.);
        assert_eq!(a.slide(body(400., -600.), Axis::Y, 5000.).0, 1532.);
    }

    #[test]
    fn l_shapes_gaps_corners_and_negative_coordinates() {
        let a = all(&l_shape());
        assert_eq!(a.slide(body(1000., 500.), Axis::X, 1500.), (1500., None));
        assert_eq!(a.slide(body(2500., 500.), Axis::Y, 1400.), (1400., None));
        // The inner corner is solid.
        assert_eq!(a.slide(body(2500., 1500.), Axis::X, -900.).0, -580.);
        // A 1 px gap stops even a huge step.
        for px in [1, 300] {
            let a = all(&gap(px));
            assert_eq!(a.slide(body(1000., 500.), Axis::X, 9000.).0, 820.);
        }
        // Touching only at a corner is not a way through.
        let a = all(&corner());
        assert_eq!(a.slide(body(1500., 932.), Axis::X, 900.).0, 320.);
        assert!(!a.contains(body(1870., 1030.)));
        // Left of and above the primary.
        let a = all(&left_and_above());
        assert_eq!(a.slide(body(300., 500.), Axis::X, -1500.).0, -1500.);
        assert_eq!(a.slide(body(300., 50.), Axis::X, -1500.).0, -300.);
        assert_eq!(a.slide(body(300., 500.), Axis::Y, -1800.).0, -1800.);
    }

    #[test]
    fn an_opening_smaller_than_the_pet_is_a_wall() {
        // They share 80 px of height; the body is 100.
        let l = Layout(vec![mon(0, 0, 1920, 1080), mon(1920, 952, 3840, 2032)]);
        let a = all(&l);
        for y in [800., 900., 932.] {
            assert_eq!(a.slide(body(1500., y), Axis::X, 900.).0, 320., "{y}");
        }
    }

    #[test]
    fn random_walks_never_leave_the_travel_area() {
        let mut rng = fastrand::Rng::with_seed(7);
        let mut rnd = |lo: f32, hi: f32| lo + rng.f32() * (hi - lo);
        for l in layouts() {
            let a = all(&l);
            let mut b = Extent::new(700.3, 300.7, 807.5, 442.3);
            for i in 0..4000 {
                let reach = if i % 50 == 0 { 5000. } else { 60. };
                let (dx, dy) = (rnd(-reach, reach), rnd(-reach, reach));
                b = b.moved(a.slide(b, Axis::X, dx).0, 0.);
                b = b.moved(0., a.slide(b, Axis::Y, dy).0);
                assert!(a.contains(b), "step {i}: {b:?} in {l:?}");
                assert!(l.visible_share(b) > 0.99);
            }
        }
    }

    /// Walks the route and checks that the body is inside at every point.
    fn check_route(a: &Area, from: Extent, dx: f32, dy: f32) -> usize {
        let path = a.route(from, dx, dy);
        assert_eq!(path.last(), Some(&(dx, dy)));
        let mut at = (0., 0.);
        for p in &path {
            assert!(
                a.clear(from.moved(at.0, at.1), p.0 - at.0, p.1 - at.1),
                "{at:?} to {p:?}"
            );
            at = *p;
        }
        path.len()
    }

    #[test]
    fn the_way_home_goes_through_the_openings() {
        let a = all(&owner());
        // Nothing in the way: a straight line.
        assert_eq!(check_route(&a, body(2500., 500.), -2000., 100.), 1);
        // From the floor of the portrait monitor to the primary's floor.
        assert_eq!(check_route(&a, body(2500., 1157.), -2000., -225.), 2);
        // The same with both ends rounded half a pixel into the floor.
        let path = a.route(body(2500., 1157.5), -2000., -225.);
        assert_eq!((path.len(), path[1]), (2, (-2000., -225.)));
        // From its top, down and through.
        assert_eq!(check_route(&a, body(2000., -600.), -1900., 700.), 2);
        // Two openings in an L.
        let a = all(&l_shape());
        assert!(check_route(&a, body(3500., 1900.), -3000., -1000.) >= 2);
        // Through a taskbar strip, thinner than the pet.
        let a = all(&stacked());
        assert!(check_route(&a, body(10., 900.), 290., -1500.) >= 2);
        // No way: straight, as a last resort.
        let a = all(&gap(300));
        assert_eq!(a.route(body(500., 500.), 2000., 0.), vec![(2000., 0.)]);
    }

    #[test]
    fn travel_uses_one_monitor_or_all_of_them() {
        let l = owner();
        let t = l.travel(FlightRange::Monitor, body(2500., 500.));
        assert_eq!(t.overlay, l.0[1].work);
        assert_eq!(t.area.rects, vec![Extent::new(0., 0., 1080., 1872.)]);
        let t = l.travel(FlightRange::All, body(2500., 500.));
        assert_eq!(t.overlay, rect(0, -615, 3000, 1305));
        // Coordinates are relative to the overlay's corner.
        assert_eq!(t.area.rects[0], Extent::new(0., 615., 1920., 1647.));
        assert_eq!(t.work_width_at((100., 700.)), Some(1920.));
        assert_eq!(t.work_width_at((100., 100.)), None);
        // One monitor: both choices are the same area.
        let (a, b) = (
            one().travel(FlightRange::All, body(0., 0.)),
            one().travel(FlightRange::Monitor, body(0., 0.)),
        );
        assert_eq!(a.area, b.area);
        // Too wide for one overlay: stay on this monitor.
        let wide = Layout(
            (0..5)
                .map(|i| mon(i * 3840, 0, (i + 1) * 3840, 2160))
                .collect(),
        );
        let t = wide.travel(FlightRange::All, body(4000., 500.));
        assert_eq!(t.overlay, wide.0[1].work);
    }

    #[test]
    fn changes_are_handled_once_settled() {
        let mut s = Settler::new(owner());
        assert_eq!(s.feed(owner()), None);
        // One change: two equal readings.
        assert_eq!(s.feed(one()), None);
        assert_eq!(s.feed(one()), Some(one()));
        assert_eq!(s.feed(one()), None);
        // Several in a row count as one.
        assert_eq!(s.feed(gap(1)), None);
        assert_eq!(s.feed(l_shape()), None);
        assert_eq!(s.feed(owner()), None);
        assert_eq!(s.feed(owner()), Some(owner()));
        // Back before settling: nothing happened.
        assert_eq!(s.feed(one()), None);
        assert_eq!(s.feed(owner()), None);
        assert_eq!(s.feed(one()), None);
        // No monitor at all: wait.
        assert_eq!(s.feed(Layout::default()), None);
        assert_eq!(s.feed(Layout::default()), None);
        assert_eq!(s.feed(one()), None);
        assert_eq!(s.feed(one()), Some(one()));
    }
}
