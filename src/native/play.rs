//! One short-lived game at a time. The actor stays in the normal desktop
//! loop, so care, travel, focus mode and hiding always win.
use super::desktop_icons::{self, Toy};
use super::*;
use std::sync::mpsc::{self, Receiver, TryRecvError};
mod art;

type Point = (i32, i32);

pub(super) struct Frame {
    pub pose: Pose,
    pub message: &'static str,
    pub bob: i32,
}

struct Pending {
    actor: u64,
    result: Receiver<Option<Toy>>,
    until: Instant,
    manual: bool,
}
pub(super) struct Director {
    next: Instant,
    seed: u64,
    pending: Option<Pending>,
    game: Option<Game>,
    // Never enqueue another Shell request while Explorer is unresponsive.
    worker: Option<std::thread::JoinHandle<()>>,
}
impl Director {
    pub fn new(now: Instant) -> Self {
        Self {
            next: now + Duration::from_secs(22),
            seed: storage::now() as u64,
            pending: None,
            game: None,
            worker: None,
        }
    }
    fn roll(&mut self) -> u64 {
        self.seed = self
            .seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.seed >> 16
    }
    pub fn actor(&self) -> Option<u64> {
        self.game.as_ref().map(|g| g.actor)
    }
    pub fn active(&self) -> bool {
        self.game.is_some()
    }
    pub fn engaged(&self, id: u64) -> bool {
        self.actor() == Some(id) || self.pending.as_ref().is_some_and(|p| p.actor == id)
    }
    pub fn frame(&self, id: u64) -> Option<&Frame> {
        self.game
            .as_ref()
            .filter(|g| g.actor == id)
            .map(|g| &g.frame)
    }
    pub fn cancel(&mut self, now: Instant) {
        self.game = None;
        self.pending = None;
        self.next = now + Duration::from_secs(45 + self.roll() % 61);
    }
    fn ask_shell(
        &mut self,
        id: u64,
        bounds: RECT,
        now: Instant,
        manual: bool,
    ) -> Result<(), String> {
        if self.worker.as_ref().is_some_and(|h| !h.is_finished()) {
            return Err("桌面还在准备图标，稍后再玩吧。".into());
        }
        let (tx, result) = mpsc::channel();
        let seed = self.roll();
        self.worker = Some(
            std::thread::Builder::new()
                .name("desktop-icon".into())
                .spawn(move || {
                    let _ = tx.send(desktop_icons::request(bounds, seed, manual));
                })
                .map_err(|e| e.to_string())?,
        );
        self.pending = Some(Pending {
            actor: id,
            result,
            until: now
                + Duration::from_secs(
                    if manual && std::env::var_os("POKELIFE_DESKTOP").is_some() {
                        20
                    } else {
                        3
                    },
                ),
            manual,
        });
        Ok(())
    }
}

fn limits(a: &Animal, range: i32) -> RECT {
    let area = work_area(a.foot).work;
    let (mut left, top) = constrain((area.left, area.top), area);
    let (mut right, bottom) = constrain((area.right, area.bottom), area);
    if range > 0 {
        left = left.max(a.home - range);
        right = right.min(a.home + range);
    }
    RECT {
        left,
        right,
        top,
        bottom,
    }
}

impl App {
    fn can_play(&self, id: u64) -> bool {
        let s = &self.session.settings;
        self.smoke.is_none()
            && !s.focus
            && !s.paused
            && !s.hidden
            && !self.moving
            && self.effect.is_none()
            && self.drag.is_none()
            && self.gesture.as_ref().is_none_or(|g| g.id != id)
            && self
                .animals
                .get(&id)
                .is_some_and(|a| a.visible && !a.away && a.journey_started.is_none())
            && self.session.world.pet(id).is_ok_and(|p| {
                matches!(p.activity, Activity::Idle | Activity::Walk)
                    && p.stats.energy >= 35.
                    && p.stats.health >= 40.
                    && p.stats.satiety >= 32.
                    && !self.session.world.away(id)
            })
    }

    pub(super) fn request_game(
        &mut self,
        id: u64,
        command: usize,
        now: Instant,
    ) -> Result<(), String> {
        if !self.can_play(id) {
            return Err("等伙伴醒着、吃饱、回到桌面再玩吧。".into());
        }
        self.shortcuts = None;
        self.play.cancel(now);
        self.session.notice.clear();
        self.edges = explore::visible_edges();
        self.start_game(id, command, now, true)
    }

    fn start_game(
        &mut self,
        id: u64,
        command: usize,
        now: Instant,
        manual: bool,
    ) -> Result<(), String> {
        let a = &self.animals[&id];
        let bounds = limits(a, self.session.settings.range);
        if bounds.right - bounds.left < 100 || bounds.bottom - bounds.top < 120 {
            return Err("活动范围太窄，试试切到整屏。".into());
        }
        if command == ICON_GAME {
            let area = work_area(a.foot).work;
            let icons = RECT {
                left: (bounds.left - 48).max(area.left),
                right: (bounds.right + 48).min(area.right),
                top: area.top,
                bottom: area.bottom,
            };
            return self.play.ask_shell(id, icons, now, manual);
        }
        let pet = self.session.world.pet(id)?;
        let roll = self.play.roll();
        let mut climb = Climb::choose(
            bounds,
            &self.edges,
            roll,
            command == ROPE_GAME,
            pet.courage(),
            pet.sensitivity(),
        )
        .ok_or("请把一个普通窗口还原，顶部留出桌宠站立的空间，再试一下。")?;
        climb.style = self.climb_style(id, now);
        if climb.style == Style::Fly {
            climb.shy = false;
        }
        self.begin_game(id, bounds, ActivityPlan::Climb(climb), now)
    }

    fn begin_game(
        &mut self,
        id: u64,
        bounds: RECT,
        plan: ActivityPlan,
        now: Instant,
    ) -> Result<(), String> {
        let a = self.animals.get_mut(&id).ok_or("伙伴还没准备好。")?;
        let layer = Layer::new(a.foot).map_err(|e| e.to_string())?;
        unsafe {
            let style = GetWindowLongPtrW(layer.hwnd, GWL_EXSTYLE);
            SetWindowLongPtrW(layer.hwnd, GWL_EXSTYLE, style | WS_EX_TRANSPARENT as isize);
        }
        layer
            .set_topmost(self.session.settings.topmost)
            .map_err(|e| e.to_string())?;
        a.explorer.interrupt(now);
        self.play.game = Some(Game {
            actor: id,
            plan,
            bounds,
            last: now,
            started: now,
            elapsed: 0.,
            approaching: true,
            layer,
            frame: Frame {
                pose: Pose::Walk,
                message: "去看看",
                bob: 0,
            },
        });
        Ok(())
    }

    fn choose_game(&mut self, now: Instant) {
        self.play.next = now + Duration::from_secs(18 + self.play.roll() % 23);
        let w = &self.session.world;
        if !self.session.settings.desktop_play || self.smoke.is_some() {
            return;
        }
        let candidates: Vec<_> = w
            .pets
            .iter()
            .filter(|p| {
                p.bag.is_none()
                    && self.can_play(p.id)
                    && !self.hovering(p.id)
                    && self.animals[&p.id].explorer.can_greet()
                    && p.stats.energy > 48.
                    && p.stats.satiety > 40.
            })
            .map(|p| (p.id, p.curiosity(), p.active))
            .collect();
        if candidates.is_empty() || unsafe { GetAsyncKeyState(i32::from(VK_LBUTTON)) } < 0 {
            return;
        }
        let (id, curious, active) = candidates[self.play.roll() as usize % candidates.len()];
        if self.play.roll() % 100 >= 30 + (u64::from(curious) + u64::from(active)) / 3 {
            return;
        }
        let choice = match self.play.roll() % 4 {
            0 => LADDER_GAME,
            1 => ROPE_GAME,
            _ => ICON_GAME,
        };
        if self.start_game(id, choice, now, false).is_err() && choice != ICON_GAME {
            let _ = self.start_game(id, ICON_GAME, now, false);
        }
    }

    pub(super) fn advance_play(&mut self, now: Instant) -> io::Result<()> {
        if self.play.pending.is_some() && unsafe { GetAsyncKeyState(i32::from(VK_ESCAPE)) } < 0 {
            self.play.cancel(now);
            return Ok(());
        }
        if !self.play.active() && self.play.pending.is_none() && now >= self.play.next {
            self.choose_game(now);
        }
        if let Some(p) = self.play.pending.take() {
            if !self.can_play(p.actor) || !self.animals[&p.actor].explorer.can_greet() && !p.manual
            {
                self.play.cancel(now);
                return Ok(());
            }
            let toy = match p.result.try_recv() {
                Ok(value) => value,
                Err(TryRecvError::Empty) if now < p.until => {
                    self.play.pending = Some(p);
                    return Ok(());
                }
                _ => None,
            };
            if let Some(toy) = toy.filter(|t| desktop_icons::exposed(t.center)) {
                let bounds = limits(&self.animals[&p.actor], self.session.settings.range);
                if let Some(ball) = Ball::new(toy, bounds) {
                    if let Err(reason) =
                        self.begin_game(p.actor, bounds, ActivityPlan::Ball(ball), now)
                    {
                        self.session.notice = reason;
                    }
                }
            }
            if !self.play.active() {
                if p.manual {
                    self.session.notice = if std::env::var_os("POKELIFE_DESKTOP").is_some() {
                        "请允许 Finder 自动化，并露出几个桌面图标再试。"
                    } else {
                        "没有够得着的图标。露出几个桌面图标再试试。"
                    }
                    .into();
                    self.page(Page::Status)?;
                } else {
                    let _ = self.start_game(p.actor, LADDER_GAME, now, false);
                }
            }
        }
        let Some(mut game) = self.play.game.take() else {
            return Ok(());
        };
        let id = game.actor;
        if !self.can_play(id)
            || now.duration_since(game.started) > Duration::from_secs(38)
            || unsafe { GetAsyncKeyState(i32::from(VK_ESCAPE)) } < 0
        {
            self.play.cancel(now);
            return Ok(());
        }
        if self.hovering(id) {
            game.last = now;
            self.play.game = Some(game);
            return Ok(());
        }
        let animal = self.animals.get_mut(&id).unwrap();
        let r = limits(animal, self.session.settings.range);
        let old = game.bounds;
        // Wine reports small changes as the macOS Dock animates.
        if [
            r.left - old.left,
            r.top - old.top,
            r.right - old.right,
            r.bottom - old.bottom,
        ]
        .iter()
        .any(|n| n.abs() > 8)
        {
            self.play.cancel(now);
            return Ok(());
        }
        let step = match game
            .layer
            .set_topmost(self.session.settings.topmost)
            .and_then(|_| game.advance(animal, &self.edges, now))
        {
            Ok(step) => step,
            Err(reason) => {
                self.play.cancel(now);
                self.session.notice = format!("已收起桌面道具，暂时无法显示：{reason}");
                return Ok(());
            }
        };
        match step {
            Step::Continue => self.play.game = Some(game),
            Step::Stop => self.play.cancel(now),
            Step::Finish(event) => {
                self.session
                    .world
                    .finish_play(id, event, &self.session.content);
                self.play.cancel(now);
            }
        }
        Ok(())
    }
}

enum ActivityPlan {
    Ball(Ball),
    Climb(Climb),
}
enum Step {
    Continue,
    Stop,
    Finish(&'static str),
}
struct Game {
    actor: u64,
    plan: ActivityPlan,
    bounds: RECT,
    last: Instant,
    started: Instant,
    elapsed: f64,
    approaching: bool,
    layer: Layer,
    frame: Frame,
}

fn blend(a: Point, b: Point, t: f64) -> Point {
    let t = t.clamp(0., 1.);
    let t = t * t * (3. - 2. * t);
    (
        a.0 + ((b.0 - a.0) as f64 * t).round() as i32,
        a.1 + ((b.1 - a.1) as f64 * t).round() as i32,
    )
}
fn walk(a: &mut Animal, goal: Point, dt: f64, speed: f64) -> bool {
    a.direction = heading(goal.0 - a.foot.0, goal.1 - a.foot.1, a.direction);
    a.foot = explore::towards(a.foot, goal, (dt * speed).max(1.));
    a.foot == goal
}
impl Game {
    fn advance(
        &mut self,
        a: &mut Animal,
        edges: &[explore::Ledge],
        now: Instant,
    ) -> io::Result<Step> {
        let dt = now
            .saturating_duration_since(self.last)
            .as_secs_f64()
            .min(0.035);
        self.last = now;
        if self.approaching {
            let target = match &self.plan {
                ActivityPlan::Ball(ball) => ball.start,
                ActivityPlan::Climb(c) if c.supported(edges) => c.base,
                ActivityPlan::Climb(_) => return Ok(Step::Stop),
            };
            if !walk(a, target, dt, 155.) {
                return Ok(Step::Continue);
            }
            self.approaching = false;
            if let ActivityPlan::Ball(ball) = &self.plan {
                if !desktop_icons::exposed(ball.toy.center) {
                    return Ok(Step::Stop);
                }
            }
        }
        self.elapsed += dt;
        self.frame.bob = 0;
        match &mut self.plan {
            ActivityPlan::Ball(ball) => {
                ball.tick(a, &mut self.frame, &mut self.layer, self.elapsed, dt)
            }
            ActivityPlan::Climb(c) => c.tick(
                a,
                &mut self.frame,
                &mut self.layer,
                self.elapsed,
                edges,
                now,
            ),
        }
    }
}

struct Ball {
    cover: Option<Layer>,
    toy: Toy,
    start: Point,
    sign: i32,
    distance: i32,
}
impl Ball {
    fn new(toy: Toy, r: RECT) -> Option<Self> {
        if r.right - r.left < 100 || r.bottom - r.top < 120 {
            return None;
        }
        let sign = if toy.center.0 < (r.left + r.right) / 2 {
            1
        } else {
            -1
        };
        let start = (
            (toy.center.0 + sign * 54).clamp(r.left, r.right),
            (toy.center.1 + 48).clamp(r.top + 24, r.bottom),
        );
        let distance = if sign == 1 {
            r.right - start.0
        } else {
            start.0 - r.left
        }
        .min(205);
        (distance > 50).then_some(Self {
            cover: None,
            toy,
            start,
            sign,
            distance,
        })
    }

    // Successive arcs shorten by the coefficient of restitution. Horizontal
    // travel slows on each impact. The contact point stays on the same floor.
    fn bounce(&self, time: f64) -> (Point, f64) {
        let mut t = time;
        let mut span = 0.82;
        let mut x = 0.;
        let mut part = 0.62;
        let mut height = 0.;
        for i in 0..3 {
            let u = (t / span).clamp(0., 1.);
            if i == 2 {
                part = 1. - x;
            }
            x += part * u;
            height = 0.5 * 990. * span * span * u * (1. - u);
            if u < 1. {
                break;
            }
            t -= span;
            span *= 0.59;
            part *= 0.43;
        }
        let travel = x * f64::from(self.distance);
        (
            (
                self.start.0 + self.sign * (30 + travel.round() as i32),
                self.start.1 - 14 - height.round() as i32,
            ),
            travel * f64::from(self.sign) / 14.,
        )
    }

    fn tick(
        &mut self,
        a: &mut Animal,
        f: &mut Frame,
        layer: &mut Layer,
        t: f64,
        dt: f64,
    ) -> io::Result<Step> {
        // The mask belongs to this game. Dropping the game also restores the icon
        // on cancellation, timeout, shutdown, or a failed animation frame.
        if t >= 0.4 && self.cover.is_none() && desktop_icons::exposed(self.toy.center) {
            let size = self.toy.side + 4;
            let pos = (self.toy.center.0 - size / 2, self.toy.center.1 - size / 2);
            let mut mask = Layer::new(pos)?;
            unsafe {
                let style = GetWindowLongPtrW(mask.hwnd, GWL_EXSTYLE);
                SetWindowLongPtrW(mask.hwnd, GWL_EXSTYLE, style | WS_EX_TRANSPARENT as isize);
            }
            if std::env::var_os("POKELIFE_DESKTOP").is_some() {
                // Wine paints a different desktop. Leave a little return marker
                // over the Finder icon without reading the user's wallpaper.
                mask.draw_overlay((size, size), pos, |dc| unsafe {
                    let paint = paint::Paint::new(dc);
                    paint.round(paint::rect(0, 0, size, size), 8, 0x234338);
                    paint.round(paint::rect(2, 2, size - 4, size - 4), 6, 0xf6f1d9);
                    let k = (size / 16).max(1);
                    paint.icon(
                        icons::Icon::Star,
                        size / 2 - 5 * k,
                        size / 2 - 5 * k,
                        k,
                        0x234338,
                    );
                })?;
            } else {
                mask.wallpaper(pos, size)?;
            }
            unsafe {
                checked(
                    SetWindowPos(
                        mask.hwnd,
                        layer.hwnd,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                    ) != 0,
                )?;
            }
            self.cover = Some(mask);
        }
        let s = self.sign;
        let face = if s == 1 { 2 } else { 6 };
        let held = (self.start.0 - s * 27, self.start.1 - 24);
        let ground = (self.start.0 + s * 30, self.start.1 - 14);
        let end = (self.start.0 + s * self.distance, self.start.1);
        let pickup = (end.0 + s * 30, end.1 - 14);
        let mut squash = 1.;
        let mut angle = 0.;
        let mut round = 1.;
        let mut opacity = 1.;
        f.pose = Pose::Idle;
        a.direction = if t < 2.65 { 8 - face } else { face };
        let center = if t < 1.30 {
            f.message = if t < 0.4 { "咦？" } else { "借来玩一下" };
            if t > 0.4 {
                f.pose = Pose::Groom;
            }
            round = 0.;
            opacity = (t / 0.36).min(1.);
            let mut p = blend(self.toy.center, held, (t - 0.4) / 0.9);
            p.1 -= (12. * ((t - 0.4).max(0.) * std::f64::consts::PI / 0.9).sin()) as i32;
            p
        } else if t < 2.65 {
            f.message = "揉呀揉";
            f.pose = Pose::Groom;
            round = (t - 1.30) / 1.35;
            let wave = ((t - 1.3) * 18.62).sin();
            f.bob = (wave * 3.) as i32;
            squash = 1. + wave * 0.14;
            (held.0 + (wave * 4.) as i32, held.1 + f.bob * 2)
        } else if t < 3.28 {
            f.message = "准备！";
            let u = (t - 2.65) / 0.63;
            let mut pos = blend(held, ground, u);
            pos.1 -= (30. * (u * std::f64::consts::PI).sin()) as i32;
            pos
        } else if t < 5.38 {
            let age = t - 3.28;
            if age < 0.32 {
                f.message = "嘿！";
                f.pose = Pose::Hop;
                f.bob = -(13. * (age * std::f64::consts::PI / 0.32).sin()) as i32;
            } else {
                f.message = "别跑呀";
                if !walk(a, end, dt, 164.) {
                    f.pose = Pose::Walk;
                } else {
                    f.message = "追上啦";
                }
            }
            let (p, spin) = self.bounce(age);
            angle = spin;
            if p.1 >= ground.1 - 3 && age < 1.68 {
                squash = 0.85;
            }
            p
        } else if t < 6.1 {
            f.message = "接住了";
            f.pose = Pose::Groom;
            blend(pickup, (end.0 + s * 27, end.1 - 24), (t - 5.38) / 0.72)
        } else if t < 7.55 {
            f.message = "还给你";
            let u = (t - 6.10) / 1.45;
            if u > 0.15 {
                a.direction = 8 - face;
            }
            round = 1. - u;
            if self.cover.is_none() {
                opacity = ((1. - u) * 4.).min(1.);
            }
            let mut p = blend((end.0 + s * 27, end.1 - 24), self.toy.center, u);
            p.1 -= (44. * (u * std::f64::consts::PI).sin()) as i32;
            p
        } else {
            return Ok(Step::Finish("icon_game"));
        };
        let mut pixels = art::ball(&self.toy.pixels, round, angle, squash, opacity);
        if (0.32..0.9).contains(&t) || (2.42..2.91).contains(&t) || (6.99..7.5).contains(&t) {
            art::sparkle(&mut pixels, t);
        }
        layer.submit(48, 48, &pixels, Some((center.0 - 24, center.1 - 24)))?;
        if unsafe { IsWindowVisible(layer.hwnd) } == 0 {
            layer.show(true)?;
        }
        Ok(Step::Continue)
    }
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub(super) enum Style {
    Step,
    Coil,
    Fly,
}

impl Style {
    fn species(dex: Option<u16>) -> Self {
        // Locomotion, not elemental type. For example, Doduo runs and Magnemite floats.
        match dex {
            Some(
                6
                | 12
                | 15..=18
                | 21..=22
                | 41..=42
                | 49
                | 81..=83
                | 92..=94
                | 109..=110
                | 123
                | 137
                | 142
                | 144..=146
                | 149..=151,
            ) => Self::Fly,
            Some(
                10..=11
                | 13..=14
                | 23..=24
                | 50..=51
                | 69..=73
                | 86..=91
                | 95
                | 100..=101
                | 116..=121
                | 129..=132
                | 138
                | 140
                | 147..=148,
            ) => Self::Coil,
            _ => Self::Step,
        }
    }
}
impl App {
    pub(super) fn climb_style(&self, id: u64, now: Instant) -> Style {
        if self.session.is_imitating(id, now) {
            return Style::Step;
        }
        let key = &self.session.world.pet(id).unwrap().species;
        if key == DITTO {
            return Style::Coil;
        }
        Style::species(self.session.content.species.get(key).and_then(|s| s.dex))
    }
}

struct Climb {
    window: usize,
    bottom: i32,
    style: Style,
    offset: i32,
    top: Point,
    base: Point,
    landing: Point,
    rope: bool,
    shy: bool,
    jump: Option<(f64, Point)>,
}
impl Climb {
    fn choose(
        r: RECT,
        edges: &[explore::Ledge],
        roll: u64,
        rope: bool,
        courage: u8,
        sensitivity: u8,
    ) -> Option<Self> {
        let valid: Vec<_> = edges
            .iter()
            .filter(|e| {
                e.y >= r.top + 12
                    && e.bottom.min(r.bottom) - e.y >= 60
                    && e.bottom <= r.bottom + 32
                    && e.right.min(r.right) - e.left.max(r.left) >= 24
            })
            .collect();
        if valid.is_empty() {
            return None;
        }
        let e = valid[roll as usize % valid.len()];
        let x = (e.left.max(r.left) + e.right.min(r.right)) / 2;
        let height = e.bottom.min(r.bottom) - e.y;
        let fear = (50 + i32::from(sensitivity) / 2 - i32::from(courage) * 2 / 3).clamp(12, 84);
        Some(Self {
            window: e.window,
            bottom: e.bottom,
            style: Style::Step,
            offset: x - e.origin,
            top: (x, e.y),
            base: (x, e.y + height),
            landing: (
                (x + if x - r.left > r.right - x { -74 } else { 74 }).clamp(r.left, r.right),
                e.y + height,
            ),
            rope,
            shy: (roll / 101) % 100 < fear as u64,
            jump: None,
        })
    }

    fn supported(&self, edges: &[explore::Ledge]) -> bool {
        edges.iter().any(|e| {
            e.window == self.window
                && e.y == self.top.1
                && e.bottom == self.bottom
                && e.origin + self.offset == self.top.0
                && (e.left..=e.right).contains(&self.top.0)
        })
    }

    fn tick(
        &mut self,
        a: &mut Animal,
        f: &mut Frame,
        layer: &mut Layer,
        t: f64,
        edges: &[explore::Ledge],
        now: Instant,
    ) -> io::Result<Step> {
        let h = self.base.1 - self.top.1;
        let (setup, speed) = match self.style {
            Style::Step => (1.25, 65.),
            Style::Coil => (1.25, 78.),
            Style::Fly => (0.35, 155.),
        };
        let duration = (h as f64 / speed).clamp(0.85, 10.);
        if !self.supported(edges) && self.jump.is_none() {
            if t < setup {
                return Ok(Step::Stop);
            }
            self.jump = Some((t, a.foot));
            layer.show(false)?;
        }
        if let Some((start, from)) = self.jump {
            let fall = ((self.base.1 - from.1).max(0) as f64 / 330.)
                .sqrt()
                .max(0.86);
            let u = ((t - start) / fall).clamp(0., 1.);
            f.pose = Pose::Hop;
            f.message = "还是下面好";
            if u > 0.42 && unsafe { IsWindowVisible(layer.hwnd) } != 0 {
                layer.show(false)?;
            }
            a.direction = if u > 0.8 {
                0
            } else if self.landing.0 < from.0 {
                7
            } else {
                1
            };
            a.foot = (
                blend(from, self.landing, u).0,
                from.1 + ((self.base.1 - from.1) as f64 * u * u - 108. * u * (1. - u)) as i32,
            );
            if u >= 1. {
                a.foot = self.landing;
                a.explorer.interrupt(now);
                return Ok(Step::Finish("climb_scare"));
            }
            return Ok(Step::Continue);
        }
        let progress = ((t - setup) / duration).clamp(0., 1.);
        let u = if self.shy {
            progress.min(0.68)
        } else {
            progress
        };
        let sway = if self.rope {
            (8. * (t * 5.).sin() * (1. - u)) as i32
        } else {
            0
        };
        if t < setup {
            f.message = if self.style == Style::Fly {
                "准备起飞"
            } else if self.rope {
                "挂好绳钩"
            } else {
                "架好小梯子"
            };
            f.pose = Pose::Groom;
            a.direction = 4;
        } else if self.shy && progress >= 0.68 {
            f.message = "好高呀…";
            f.pose = Pose::Idle;
            a.direction = 0;
            a.foot.0 = self.base.0 + (3. * (t * 37.).sin()) as i32;
            if t > setup + 0.68 * duration + 0.95 {
                self.jump = Some((t, a.foot));
            }
        } else if progress < 1. {
            f.message = if self.rope {
                "拉紧啦"
            } else {
                "一步一步"
            };
            f.pose = Pose::Walk;
            a.direction = 4;
            a.foot = (
                self.base.0 + sway,
                self.base.1 - (u * h as f64).round() as i32,
            );
            f.bob = -(3. * (u * h as f64 * std::f64::consts::PI / 16.).sin().abs()) as i32;
            let arc = (u * std::f64::consts::PI).sin();
            match self.style {
                Style::Fly => {
                    f.message = "飞上去喽";
                    f.pose = Pose::Hop;
                    a.foot = blend(self.base, self.top, u);
                    a.foot.0 += ((self.landing.0 - self.base.0) as f64 * 0.75 * arc) as i32;
                    f.bob = (5. * (t * 14.).sin() * arc) as i32;
                }
                Style::Coil => {
                    f.message = "贴紧，往上挪";
                    let wave = u * h as f64 * std::f64::consts::TAU / 42.;
                    a.foot.0 += (6. * wave.sin() * arc) as i32;
                    f.bob = (6. * wave.sin() * arc) as i32;
                    f.pose = if wave.cos() > 0. {
                        Pose::Groom
                    } else {
                        Pose::Hop
                    };
                }
                Style::Step => {}
            }
        } else {
            a.foot = self.top;
            a.direction = 0;
            f.pose = Pose::Idle;
            f.message = if self.style == Style::Fly {
                "降落啦"
            } else {
                "爬上来啦"
            };
            if t > setup + duration + 1.05 {
                a.explorer.perch(self.window, self.offset, now);
                return Ok(Step::Finish(if self.style == Style::Fly {
                    "flight_game"
                } else if self.style == Style::Coil {
                    "coil_game"
                } else if self.rope {
                    "rope_game"
                } else {
                    "ladder_game"
                }));
            }
        }
        if self.style == Style::Fly {
            return Ok(Step::Continue);
        }
        let extend = (t / 1.1).clamp(0., 1.);
        let exposed = if progress == 1. && !self.shy {
            (1. - (t - setup - duration)).clamp(0., 1.)
        } else {
            extend
        };
        let shown = (exposed * h as f64) as i32;
        let pos = (self.top.0 - 28, self.top.1 - 12);
        layer.draw_overlay((56, h + 18), pos, |dc| unsafe {
            art::climbing(dc, h, shown, self.rope, (8. * (t * 5.).sin()) as i32)
        })?;
        if unsafe { IsWindowVisible(layer.hwnd) } == 0 {
            unsafe {
                checked(
                    SetWindowPos(
                        layer.hwnd,
                        a.layer.hwnd,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW | SWP_NOACTIVATE,
                    ) != 0,
                )?;
            }
        }
        Ok(Step::Continue)
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
pub(super) use tests::exercise;
