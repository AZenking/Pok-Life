use super::{constrain, Duration, Instant, RECT};
use crate::sprite::Pose;
use windows_sys::Win32::{
    Foundation::{BOOL, HWND, LPARAM},
    Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS},
    System::{
        StationsAndDesktops::{EnumDesktopWindows, GetThreadDesktop},
        Threading::GetCurrentThreadId,
    },
    UI::WindowsAndMessaging::*,
};

type Point = (i32, i32);

#[derive(Clone, Copy)]
pub(super) struct Ledge {
    pub(super) window: usize,
    pub(super) origin: i32,
    pub(super) left: i32,
    pub(super) right: i32,
    pub(super) y: i32,
    pub(super) bottom: i32,
}

#[derive(Default)]
struct Scene {
    covers: Vec<RECT>,
    ledges: Vec<Ledge>,
}

unsafe extern "system" fn collect(window: HWND, data: LPARAM) -> BOOL {
    let scene = &mut *(data as *mut Scene);
    if IsWindowVisible(window) == 0 || IsIconic(window) != 0 || window == GetShellWindow() {
        return 1;
    }
    let ex = GetWindowLongW(window, GWL_EXSTYLE) as u32;
    let mut class = [0; 64];
    let len = GetClassNameW(window, class.as_mut_ptr(), class.len() as i32);
    let name = String::from_utf16_lossy(&class[..len as usize]);
    if matches!(name.as_str(), "PokeLifePet" | "WorkerW" | "Progman") || ex & WS_EX_TRANSPARENT != 0
    {
        return 1;
    }
    let mut cloaked = 0u32;
    DwmGetWindowAttribute(
        window,
        DWMWA_CLOAKED as u32,
        (&mut cloaked as *mut u32).cast(),
        4,
    );
    if cloaked != 0 {
        return 1;
    }
    let mut rect: RECT = std::mem::zeroed();
    let size = std::mem::size_of::<RECT>() as u32;
    if DwmGetWindowAttribute(
        window,
        DWMWA_EXTENDED_FRAME_BOUNDS as u32,
        (&mut rect as *mut RECT).cast(),
        size,
    ) < 0
        && GetWindowRect(window, &mut rect) == 0
    {
        return 1;
    }
    let usable =
        ex & WS_EX_TOOLWINDOW == 0 && name != super::CONTROL_CLASS && !name.contains("TrayWnd");
    scene.add(if usable { window as usize } else { 0 }, rect);
    1
}

impl Scene {
    fn add(&mut self, window: usize, rect: RECT) {
        if window != 0 && rect.bottom - rect.top >= 60 && rect.right - rect.left >= 110 {
            // EnumDesktopWindows returns topmost first. Remove spans covered by higher windows.
            let mut spans = vec![(rect.left, rect.right)];
            for cover in &self.covers {
                if cover.top <= rect.top && cover.bottom > rect.top {
                    spans = spans
                        .into_iter()
                        .flat_map(|(l, r)| [(l, r.min(cover.left)), (l.max(cover.right), r)])
                        .filter(|(l, r)| r - l >= 60)
                        .collect();
                }
            }
            for (left, right) in spans {
                self.ledges.push(Ledge {
                    window,
                    origin: rect.left,
                    left: left + 24,
                    right: right - 24,
                    y: rect.top,
                    bottom: rect.bottom,
                });
            }
        }
        self.covers.push(rect);
    }
}

pub(super) fn mac_windows() -> Option<Vec<(usize, RECT)>> {
    let path = std::path::PathBuf::from(std::env::var_os("POKELIFE_DESKTOP")?).join("windows");
    let data = std::fs::read_to_string(path).ok()?;
    Some(
        data.lines()
            .filter_map(|line| {
                let mut cols = line.split_whitespace();
                let id = cols.next()?.parse().ok()?;
                let mut next = || {
                    cols.next()?
                        .parse::<i32>()
                        .ok()
                        .filter(|x| (-100000..=100000).contains(x))
                };
                let rect = RECT {
                    left: next()?,
                    top: next()?,
                    right: next()?,
                    bottom: next()?,
                };
                (rect.left < rect.right && rect.top < rect.bottom).then_some((id, rect))
            })
            .collect(),
    )
}

pub(super) fn visible_edges() -> Vec<Ledge> {
    let mut scene = Scene::default();
    if let Some(windows) = mac_windows() {
        for (id, rect) in windows {
            scene.add(id, rect);
        }
        return scene.ledges;
    }
    unsafe {
        EnumDesktopWindows(
            GetThreadDesktop(GetCurrentThreadId()),
            Some(collect),
            (&mut scene as *mut Scene) as LPARAM,
        );
    }
    scene.ledges
}

#[derive(Clone, Copy)]
enum Destination {
    Desktop(Point),
    Window { window: usize, offset: i32 },
}

#[derive(Clone, Copy)]
enum Phase {
    Rest(Instant),
    Stroll(Point),
    Run(Point),
    Approach(Instant),
    ToEdge(Point),
    Climb(Point),
    Takeoff(Destination),
    Jump {
        from: Point,
        to: Destination,
        start: Instant,
    },
    Watch {
        window: usize,
        offset: i32,
        until: Instant,
        stroll_to: i32,
    },
    Fall,
}

#[derive(Clone, Copy)]
pub(super) struct Outing<'a> {
    pub area: RECT,
    pub home: i32,
    pub range: i32,
    pub curiosity: u8,
    pub walking: bool,
    pub edges: &'a [Ledge],
    pub owner: Option<Point>,
    pub sociability: u8,
    pub vigor: u8,
}

pub(super) struct Explorer {
    phase: Phase,
    seed: u64,
    next_visit: Instant,
    updated: Instant,
    remainder: (f64, f64),
    speed: f64,
    facing: (f64, f64),
    tracking: bool,
    pub(super) favorite: Option<usize>,
    noticed: Option<(usize, Instant)>,
}

pub(super) fn towards(from: Point, to: Point, speed: f64) -> Point {
    let (dx, dy) = (f64::from(to.0 - from.0), f64::from(to.1 - from.1));
    let step = (speed / dx.hypot(dy).max(1.0)).min(1.0);
    (
        from.0 + (dx * step).round() as i32,
        from.1 + (dy * step).round() as i32,
    )
}

// Normalize within the current monitor, including monitors with negative origins.
pub(super) fn zone(foot: Point, area: RECT) -> usize {
    let band =
        |p: i32, min: i32, max: i32| ((p - min) * 3 / (max - min).max(1)).clamp(0, 2) as usize;
    band(foot.0, area.left, area.right) + 3 * band(foot.1, area.top, area.bottom)
}

pub(super) fn moving_window(old: &[Ledge], new: &[Ledge]) -> Option<usize> {
    new.iter()
        .find(|edge| {
            old.iter().any(|prev| {
                prev.window == edge.window
                    && ((prev.origin - edge.origin).abs() >= 18 || (prev.y - edge.y).abs() >= 18)
            })
        })
        .map(|e| e.window)
}

impl Explorer {
    pub(super) fn notice_window(&mut self, window: usize, now: Instant) {
        self.noticed = Some((window, now + Duration::from_secs(18)));
    }

    pub(super) fn new(id: u64, now: Instant) -> Self {
        Self {
            phase: Phase::Rest(now + Duration::from_millis(800 + id % 7 * 420)),
            seed: id,
            updated: now,
            remainder: (0., 0.),
            speed: 0.,
            facing: (0., 0.),
            tracking: false,
            favorite: None,
            noticed: None,
            next_visit: now + Duration::from_secs(12),
        }
    }

    fn roll(&mut self, n: u64) -> u64 {
        self.seed = self
            .seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.seed >> 24) % n
    }

    pub(super) fn interrupt(&mut self, now: Instant) {
        self.updated = now;
        self.tracking = false;
        self.noticed = None;
        self.speed = 0.;
        self.remainder = (0., 0.);
        self.phase = Phase::Rest(now + Duration::from_secs(2));
    }

    pub(super) fn perch(&mut self, window: usize, offset: i32, now: Instant) {
        self.interrupt(now);
        self.phase = Phase::Watch {
            window,
            offset,
            until: now + Duration::from_secs(7),
            stroll_to: offset,
        };
    }

    pub(super) fn drop_pet(&mut self) {
        self.phase = Phase::Fall;
    }

    pub(super) fn animating(&self) -> bool {
        matches!(
            self.phase,
            Phase::Stroll(_)
                | Phase::Run(_)
                | Phase::Approach(_)
                | Phase::ToEdge(_)
                | Phase::Climb(_)
                | Phase::Takeoff(_)
                | Phase::Jump { .. }
                | Phase::Fall
        ) || self.tracking
            || matches!(self.phase,Phase::Watch{offset,stroll_to,..} if offset!=stroll_to)
    }

    pub(super) fn can_greet(&self) -> bool {
        matches!(self.phase, Phase::Rest(_) | Phase::Stroll(_))
    }

    pub(super) fn seeking(&self) -> bool {
        matches!(
            self.phase,
            Phase::Stroll(_)
                | Phase::Jump {
                    to: Destination::Window { .. },
                    ..
                }
        )
    }

    pub(super) fn arrived(&self) -> bool {
        matches!(self.phase, Phase::Rest(_) | Phase::Watch { .. })
    }

    pub(super) fn display(&self) -> (&'static str, Pose) {
        match self.phase {
            Phase::Rest(_) => ("停下来张望", Pose::Idle),
            Phase::Stroll(_) => ("探索桌面", Pose::Walk),
            Phase::Run(_) => ("小跑着探路", Pose::Walk),
            Phase::ToEdge(_) => ("走向屏幕边缘", Pose::Walk),
            Phase::Climb(_) => ("沿着屏幕攀爬", Pose::Walk),
            Phase::Approach(_) => ("过来看看你", Pose::Walk),
            Phase::Takeoff(_) => ("走向落脚点", Pose::Walk),
            Phase::Jump { .. } => ("跳跃中", Pose::Hop),
            Phase::Watch {
                offset, stroll_to, ..
            } if offset != stroll_to => ("沿着窗沿散步", Pose::Walk),
            Phase::Watch { .. } => ("坐在窗沿看风景", Pose::Idle),
            Phase::Fall => ("落回桌面", Pose::Idle),
        }
    }

    pub(super) fn running(&self) -> bool {
        matches!(self.phase, Phase::Run(_))
    }
    pub(super) fn following(&self) -> bool {
        matches!(self.phase, Phase::Approach(_))
    }

    pub(super) fn heading_vector(&self) -> Point {
        (
            (self.facing.0 * 100.).round() as i32,
            (self.facing.1 * 100.).round() as i32,
        )
    }

    // Integrate in pixels per second, carrying the fractional part across frames.
    fn stride(&mut self, foot: Point, target: Point, cruise: f64, dt: f64) -> Point {
        let (rx, ry) = self.remainder;
        let (x, y) = (
            (target.0 - foot.0) as f64 - rx,
            (target.1 - foot.1) as f64 - ry,
        );
        let distance = x.hypot(y);
        let accel = cruise * 5.;
        self.speed = (self.speed + accel * dt)
            .min(cruise)
            .min((2. * accel * distance).sqrt());
        if distance <= self.speed * dt || distance < 0.5 {
            self.remainder = (0., 0.);
            self.speed = 0.;
            return target;
        }
        let r = self.speed * dt / distance;
        let (dx, dy) = (rx + x * r, ry + y * r);
        self.remainder = (dx - dx.round(), dy - dy.round());
        (foot.0 + dx.round() as i32, foot.1 + dy.round() as i32)
    }

    pub(super) fn step(&mut self, now: Instant, foot: Point, outing: Outing<'_>) -> Point {
        // A drag, hover pause, asset load or resumed PC must not fast-forward the pet.
        let dt = now
            .saturating_duration_since(self.updated)
            .as_secs_f64()
            .clamp(0.001, 0.034);
        self.updated = now;
        if !self.animating() {
            self.speed = 0.;
            self.remainder = (0., 0.);
            self.facing = (0., 0.);
        }
        self.tracking = false;
        let next = self.advance(now, foot, outing, dt);
        let delta = ((next.0 - foot.0) as f64, (next.1 - foot.1) as f64);
        if delta != (0., 0.) {
            let k = if self.facing == (0., 0.) {
                1.
            } else {
                1. - (-dt * 12.).exp()
            };
            self.facing.0 += (delta.0 - self.facing.0) * k;
            self.facing.1 += (delta.1 - self.facing.1) * k;
        }
        next
    }

    fn advance(&mut self, now: Instant, foot: Point, outing: Outing<'_>, dt: f64) -> Point {
        let Outing {
            area,
            home,
            range,
            curiosity,
            walking,
            edges,
            owner,
            sociability,
            vigor,
        } = outing;
        let (mut left, top) = constrain((area.left, area.top), area);
        let (mut right, bottom) = constrain((area.right, area.bottom), area);
        if range > 0 {
            left = (home - range).clamp(left, right);
            right = (home + range).clamp(left, right);
        }
        let usable = |edge: &Ledge| {
            edge.y >= top && edge.y < bottom - 30 && edge.left.max(left) <= edge.right.min(right)
        };
        let point_on = |window, offset: i32| {
            edges.iter().find_map(|e| {
                let x = e.origin + offset;
                (e.window == window
                    && usable(e)
                    && (e.left.max(left)..=e.right.min(right)).contains(&x))
                .then_some((x, e.y))
            })
        };
        match self.phase {
            Phase::Rest(until) if now < until || !walking => foot,
            Phase::Rest(_) => {
                let roll = self.roll(100);
                if now >= self.next_visit
                    && roll < u64::from(sociability) / 3
                    && owner.is_some_and(|(x, y)| {
                        (left..=right).contains(&x) && (top..=bottom).contains(&y)
                    })
                {
                    self.phase = Phase::Approach(now + Duration::from_secs(6));
                    self.next_visit = now + Duration::from_secs(90);
                    return foot;
                }
                if let Some((window, expires)) = self.noticed.take() {
                    if now < expires && self.roll(100) < u64::from(curiosity) {
                        if let Some(edge) = edges.iter().find(|e| e.window == window && usable(e)) {
                            let x = (edge.left.max(left) + edge.right.min(right)) / 2;
                            self.phase = Phase::Takeoff(Destination::Window {
                                window,
                                offset: x - edge.origin,
                            });
                            return foot;
                        }
                    }
                }
                if let Some(index) = self.favorite {
                    if index != zone(foot, area) && self.roll(100) < 22 {
                        let preferred =
                            |n: usize, lo: i32, hi: i32| lo + ((n as i32 * 2 + 1) * (hi - lo)) / 6;
                        let x = preferred(index % 3, area.left, area.right).clamp(left, right);
                        let y = preferred(index / 3, area.top, area.bottom).clamp(top, bottom);
                        if zone((x, y), area) == index {
                            self.phase = Phase::Stroll((x, y));
                            return foot;
                        }
                    }
                }
                if vigor > 0 && roll >= 100 - u64::from(curiosity) / 4 {
                    let side = if foot.0 - left < right - foot.0 {
                        left
                    } else {
                        right
                    };
                    if side == constrain((area.left, top), area).0
                        || side == constrain((area.right, top), area).0
                    {
                        self.phase = Phase::ToEdge((side, foot.1));
                        return foot;
                    }
                }
                let edges: Vec<_> = edges.iter().filter(|e| usable(e)).collect();
                if !edges.is_empty() && self.roll(100) < 50 + u64::from(curiosity) / 2 {
                    let e = edges[self.roll(edges.len() as u64) as usize];
                    let l = left.max(e.left);
                    let r = right.min(e.right);
                    let x = l + self.roll((r - l + 1) as u64) as i32;
                    self.phase = Phase::Takeoff(Destination::Window {
                        window: e.window,
                        offset: x - e.origin,
                    });
                } else {
                    let x = left + self.roll((right - left + 1) as u64) as i32;
                    let y = top + self.roll((bottom - top + 1) as u64) as i32;
                    self.phase = if self.roll(100) < u64::from(vigor) / 2 {
                        Phase::Run((x, y))
                    } else {
                        Phase::Stroll((x, y))
                    };
                }
                foot
            }
            Phase::Approach(until) => {
                let Some((x, y)) = owner.filter(|&(x, y)| {
                    now < until && (left..=right).contains(&x) && (top..=bottom).contains(&y)
                }) else {
                    self.rest(now, curiosity);
                    return foot;
                };
                let gap = 88;
                if (foot.0 - x).abs() <= gap && (foot.1 - y).abs() <= gap {
                    self.rest(now, curiosity);
                    return foot;
                }
                self.stride(foot, (x, y), 112., dt)
            }
            Phase::ToEdge(goal) => {
                let target = (goal.0.clamp(left, right), goal.1.clamp(top, bottom));
                let pos = self.stride(foot, target, 115., dt);
                if pos == target {
                    let direction = if pos.1 - top > bottom - pos.1 { -1 } else { 1 };
                    self.phase =
                        Phase::Climb((pos.0, (pos.1 + direction * 240).clamp(top, bottom)));
                }
                pos
            }
            Phase::Climb(goal) => {
                let target = (goal.0.clamp(left, right), goal.1.clamp(top, bottom));
                let pos = self.stride(foot, target, 68., dt);
                if pos == target {
                    self.rest(now, curiosity);
                }
                pos
            }
            Phase::Stroll(goal) | Phase::Run(goal) => {
                let goal = (goal.0.clamp(left, right), goal.1.clamp(top, bottom));
                let pos = self.stride(foot, goal, if self.running() { 158. } else { 86. }, dt);
                if pos == goal {
                    self.rest(now, curiosity);
                }
                pos
            }
            Phase::Takeoff(to) => {
                let target = match to {
                    Destination::Window { window, offset } => point_on(window, offset),
                    Destination::Desktop(p) => {
                        Some((p.0.clamp(left, right), p.1.clamp(top, bottom)))
                    }
                };
                let Some(goal) = target else {
                    self.rest(now, curiosity);
                    return foot;
                };
                if (f64::from(goal.0 - foot.0)).hypot(f64::from(goal.1 - foot.1)) > 218. {
                    return self.stride(foot, goal, 119., dt);
                }
                self.speed = 0.;
                self.remainder = (0., 0.);
                self.phase = Phase::Jump {
                    from: foot,
                    to,
                    start: now,
                };
                foot
            }
            Phase::Jump { from, to, start } => {
                let goal = match to {
                    Destination::Window { window, offset } => point_on(window, offset),
                    Destination::Desktop(p) => {
                        Some((p.0.clamp(left, right), p.1.clamp(top, bottom)))
                    }
                };
                let Some(goal) = goal else {
                    self.phase = Phase::Fall;
                    return foot;
                };
                let t = (now.saturating_duration_since(start).as_secs_f64() / 1.15).min(1.0);
                // Even if the target window moves midair, approach it without teleporting.
                let limit = (310. * dt).max(1.);
                if t >= 1.0 {
                    let next = towards(foot, goal, limit);
                    if next != goal {
                        return next;
                    }
                    if let Destination::Window { window, offset } = to {
                        let e = edges
                            .iter()
                            .find(|e| e.window == window && goal.0 >= e.left && goal.0 <= e.right)
                            .unwrap();
                        let target = if goal.0 - e.left < e.right - goal.0 {
                            goal.0 + 84
                        } else {
                            goal.0 - 84
                        };
                        let until = now + Duration::from_secs(6 + self.roll(8));
                        self.phase = Phase::Watch {
                            window,
                            offset,
                            until,
                            stroll_to: target.clamp(e.left.max(left), e.right.min(right))
                                - e.origin,
                        };
                    } else {
                        self.rest(now, curiosity);
                    }
                    return goal;
                }
                let s = t * t * (3. - 2. * t);
                let x = f64::from(from.0) + f64::from(goal.0 - from.0) * s;
                let y = f64::from(from.1) + f64::from(goal.1 - from.1) * s - 156.0 * t * (1.0 - t);
                towards(
                    foot,
                    constrain((x.round() as i32, y.round() as i32), area),
                    limit,
                )
            }
            Phase::Watch {
                window,
                offset,
                until,
                stroll_to,
            } => {
                let Some(pos) = point_on(window, offset) else {
                    self.phase = Phase::Fall;
                    return foot;
                };
                if now >= until {
                    let other = edges.iter().find(|e| e.window != window && usable(e));
                    let to = match other.filter(|_| self.roll(2) == 0) {
                        Some(e) => Destination::Window {
                            window: e.window,
                            offset: pos.0.clamp(left.max(e.left), right.min(e.right)) - e.origin,
                        },
                        None => Destination::Desktop((
                            (pos.0 + if self.roll(2) == 0 { 90 } else { -90 }).clamp(left, right),
                            bottom,
                        )),
                    };
                    self.phase = Phase::Takeoff(to);
                    return foot;
                }
                if pos != foot {
                    let next = towards(foot, pos, (300. * dt).max(1.));
                    self.tracking = next != pos;
                    return next;
                }
                let next = offset + (stroll_to - offset).clamp(-1, 1);
                if let Some(p) = point_on(window, next) {
                    self.phase = Phase::Watch {
                        window,
                        offset: next,
                        until,
                        stroll_to,
                    };
                    p
                } else {
                    self.phase = Phase::Watch {
                        window,
                        offset,
                        until,
                        stroll_to: offset,
                    };
                    pos
                }
            }
            Phase::Fall => {
                self.speed = (self.speed + 770. * dt).min(295.);
                let y = (foot.1 + (self.speed * dt).round().max(1.) as i32).min(bottom);
                if y == bottom {
                    self.rest(now, curiosity);
                }
                (foot.0, y)
            }
        }
    }

    fn rest(&mut self, now: Instant, curiosity: u8) {
        self.phase = Phase::Rest(
            now + Duration::from_millis(1800 + self.roll(3800) + u64::from(100 - curiosity) * 35),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_moving_window_draws_attention_only_while_reachable() {
        let area = RECT {
            left: -1600,
            right: 0,
            top: 0,
            bottom: 900,
        };
        assert_eq!(zone((-1530, 30), area), 0);
        assert_eq!(zone((-800, 450), area), 4);
        let edge = Ledge {
            window: 17,
            origin: -700,
            left: -700,
            right: -300,
            y: 300,
            bottom: 630,
        };
        assert_eq!(moving_window(&[edge], &[edge]), None);
        let moved = moving_window(
            &[Ledge {
                origin: -830,
                ..edge
            }],
            &[edge],
        )
        .unwrap();
        let start = Instant::now();
        let mut ex = Explorer::new(1, start);
        ex.notice_window(moved, start);
        let outing = Outing {
            area,
            home: -1200,
            range: 0,
            curiosity: 100,
            walking: true,
            edges: &[edge],
            owner: None,
            sociability: 0,
            vigor: 0,
        };
        ex.step(start + Duration::from_secs(2), (-1200, 820), outing);
        assert!(matches!(
            ex.phase,
            Phase::Takeoff(Destination::Window { window: 17, .. })
        ));
        ex.interrupt(start);
        ex.notice_window(moved, start);
        ex.step(
            start + Duration::from_secs(3),
            (-1200, 820),
            Outing {
                range: 120,
                ..outing
            },
        );
        assert!(!matches!(
            ex.phase,
            Phase::Takeoff(Destination::Window { .. })
        ));
    }

    #[test]
    fn pets_choose_independent_two_dimensional_paths_without_windows() {
        let area = RECT {
            left: -1920,
            top: -120,
            right: 0,
            bottom: 960,
        };
        let start = Instant::now();
        let home = -930;
        let mut paths = Vec::new();
        for id in [1, 2] {
            let mut pet = Explorer::new(id, start);
            let mut pos = (home, 958);
            let mut path = Vec::new();
            for tick in 0..1100 {
                pos = pet.step(
                    start + Duration::from_millis(33 * tick),
                    pos,
                    Outing {
                        area,
                        home,
                        range: 300,
                        curiosity: 60,
                        walking: true,
                        edges: &[],
                        owner: None,
                        sociability: 0,
                        vigor: 0,
                    },
                );
                assert!((home - 300..=home + 300).contains(&pos.0));
                assert!((-30..=958).contains(&pos.1));
                path.push(pos);
            }
            assert!(path.iter().any(|p| p.1 < 650));
            assert!(path.iter().any(|p| (p.0 - home).abs() > 80));
            paths.push(path);
        }
        assert_ne!(paths[0], paths[1]);
    }

    #[test]
    fn approach_respects_distance_and_switch_and_edges_stay_in_bounds() {
        let start = Instant::now();
        let area = RECT {
            left: 0,
            top: 0,
            right: 900,
            bottom: 640,
        };
        let mut outing = Outing {
            area,
            home: 440,
            range: 0,
            curiosity: 80,
            walking: true,
            edges: &[],
            owner: Some((700, 360)),
            sociability: 95,
            vigor: 95,
        };
        let mut e = Explorer::new(8, start);
        e.phase = Phase::Approach(start + Duration::from_secs(6));
        let mut foot = (460, 360);
        for i in 1..70 {
            foot = e.step(start + Duration::from_millis(i * 33), foot, outing);
            if !e.following() {
                break;
            }
        }
        assert!((80..=88).contains(&(700 - foot.0)));
        e.phase = Phase::Approach(start + Duration::from_secs(6));
        outing.owner = None;
        assert_eq!(e.step(start, foot, outing), foot);
        assert!(!e.following());
        let mut climbed = false;
        let mut ran = false;
        for i in 0..12000 {
            foot = e.step(start + Duration::from_millis(i * 33), foot, outing);
            assert_eq!(constrain(foot, area), foot);
            if matches!(e.phase, Phase::Climb(_)) {
                climbed = true;
                assert!(matches!(foot.0, 45 | 855));
            }
            ran |= e.running();
        }
        assert!(climbed && ran);
    }

    #[test]
    fn vertical_travel_has_no_teleport_after_pause_or_moving_target() {
        let start = Instant::now();
        let mut explorer = Explorer::new(1, start);
        let mut foot = (450, 1040);
        explorer.phase = Phase::Takeoff(Destination::Window {
            window: 2,
            offset: 450,
        });
        let mut edge = Ledge {
            window: 2,
            origin: 0,
            left: 100,
            right: 800,
            y: 120,
            bottom: 700,
        };
        let mut moved = false;
        for tick in 1..900 {
            if matches!(explorer.phase, Phase::Jump { .. }) && !moved {
                edge.y = 570;
                moved = true;
            }
            let now = start + Duration::from_millis(17 * tick + if tick >= 421 { 800 } else { 0 });
            let next = explorer.step(
                now,
                foot,
                Outing {
                    area: RECT {
                        left: 0,
                        top: 0,
                        right: 900,
                        bottom: 1080,
                    },
                    home: 450,
                    range: 0,
                    curiosity: 50,
                    walking: true,
                    edges: &[edge],
                    owner: None,
                    sociability: 0,
                    vigor: 0,
                },
            );
            assert!((next.1 - foot.1).abs() <= 11);
            foot = next;
            if explorer.arrived() {
                break;
            }
        }
        assert!(moved && explorer.arrived());
        assert_eq!(foot, (450, 570));
    }

    #[test]
    fn a_second_window_can_be_reached_from_a_perch() {
        let area = RECT {
            left: 0,
            top: 0,
            right: 1200,
            bottom: 900,
        };
        let edges = [
            Ledge {
                window: 1,
                origin: 80,
                left: 110,
                right: 380,
                y: 200,
                bottom: 610,
            },
            Ledge {
                window: 2,
                origin: 620,
                left: 650,
                right: 900,
                y: 360,
                bottom: 660,
            },
        ];
        let start = Instant::now();
        let mut crossed = false;
        for id in 1..12 {
            let mut pet = Explorer::new(id, start);
            pet.phase = Phase::Watch {
                window: 1,
                offset: 60,
                stroll_to: 60,
                until: start,
            };
            let outing = Outing {
                area,
                home: 600,
                range: 0,
                curiosity: 70,
                walking: true,
                edges: &edges,
                owner: None,
                sociability: 0,
                vigor: 0,
            };
            let mut foot = pet.step(start, (140, 200), outing);
            for tick in 1..=390 {
                let next = pet.step(start + Duration::from_millis(17 * tick), foot, outing);
                assert!((next.0 - foot.0).abs() <= 6 && (next.1 - foot.1).abs() <= 6);
                foot = next;
                if matches!(pet.phase, Phase::Watch { .. } | Phase::Rest(_)) {
                    break;
                }
            }
            if matches!(pet.phase, Phase::Watch { window: 2, .. }) {
                assert_eq!(foot.1, 360);
                crossed = true;
                break;
            }
        }
        assert!(crossed);
    }
}
