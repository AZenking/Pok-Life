use super::*;

#[test]
fn bounce_keeps_contact_and_loses_height() {
    let r = RECT {
        left: -1550,
        right: -50,
        top: 95,
        bottom: 960,
    };
    let toy = Toy {
        side: 32,
        center: (-86, 100),
        pixels: vec![255; 4096],
    };
    let ball = Ball::new(toy, r).unwrap();
    let floor = ball.start.1 - 14;
    let mut prev = ball.bounce(0.).0;
    for tick in 1..=180 {
        let p = ball.bounce(tick as f64 / 100.).0;
        assert!(p.0 <= prev.0 && p.0 >= r.left - 30 && p.1 <= floor && p.1 >= 16);
        assert!((p.1 - prev.1).abs() < 6);
        prev = p;
    }
    assert_eq!(prev, (ball.start.0 - ball.distance - 30, floor));
    assert!(ball.bounce(0.41).0 .1 < ball.bounce(1.06).0 .1);
    let original = art::ball(&ball.toy.pixels, 0., 0., 1., 1.);
    let rolled = art::ball(&ball.toy.pixels, 1., 1.5, 1., 1.);
    assert_ne!(original, rolled);
    let count = |bytes: &[u8]| bytes.chunks_exact(4).filter(|px| px[3] != 0).count();
    assert_eq!(count(&original), 1024);
    assert!((750..850).contains(&count(&rolled)));
}

#[test]
fn climbing_respects_space_and_personality() {
    let bounds = RECT {
        left: 50,
        top: 90,
        right: 950,
        bottom: 700,
    };
    let mut edge = explore::Ledge {
        window: 5,
        origin: 150,
        left: 200,
        right: 700,
        y: 28,
        bottom: 680,
    };
    assert!(Climb::choose(bounds, &[edge], 0, true, 50, 50).is_none());
    edge.y = 640;
    assert!(Climb::choose(bounds, &[edge], 0, true, 50, 50).is_none());
    edge.y = 250;
    let pick = |c, s| Climb::choose(bounds, &[edge], 4040, true, c, s).unwrap();
    assert!(pick(15, 90).shy);
    assert!(!pick(95, 10).shy);
    assert!(!pick(95, 10).supported(&[]));
    let tall = pick(95, 10);
    assert_eq!(tall.base.1, 680);
    assert!(!tall.supported(&[explore::Ledge {
        bottom: 500,
        ..edge
    }]));
}

// Run on the suite's private desktop. Use the program icon as a stand-in
// so this test never needs a real Explorer session or a user's files.
pub(in crate::native) fn exercise() -> io::Result<()> {
    let temp = crate::regression::Temp::new();
    let mut session = Session::open(Store::open(&temp.0)?)?;
    let id = session
        .world
        .adopt("果果", "squirtle", &session.content)
        .map_err(io::Error::other)?;
    session.settings.hide_fullscreen = false;
    session.settings.range = 0;
    let controller = control_window(TITLE, WS_OVERLAPPED, 1, 1)?;
    let mut app = App::start(controller, session, Some(Smoke::Static), &temp.0)?;
    let mut now = Instant::now();
    app.sync_animals(now)?;
    app.smoke = None;
    let bounds = limits(&app.animals[&id], 0);
    let x = (bounds.left + bounds.right) / 2;
    let y = bounds.top + 80;
    let edge = explore::Ledge {
        window: 127,
        origin: x - 120,
        left: x - 110,
        right: x + 110,
        y,
        bottom: y + 215,
    };
    app.edges = vec![edge];
    let source = crate::desktop::icon_pixels(app_icon(SM_CXICON, 96)?, 32)?;
    for (index, event) in [
        "icon_game",
        "ladder_game",
        "climb_scare",
        "climb_scare",
        "coil_game",
        "flight_game",
    ]
    .iter()
    .enumerate()
    {
        assert!(app.can_play(id));
        app.edges = vec![edge];
        let plan = if index == 0 {
            let toy = Toy {
                side: 32,
                center: (x - 162, y + 132),
                pixels: source.clone(),
            };
            let ball = Ball::new(toy, bounds).unwrap();
            app.animals.get_mut(&id).unwrap().foot = ball.start;
            ActivityPlan::Ball(ball)
        } else {
            let mut climb = Climb::choose(
                bounds,
                &app.edges,
                if index == 2 { 0 } else { 9999 },
                index == 2,
                70,
                30,
            )
            .unwrap();
            climb.style = Style::species(Some(match index {
                4 => 132,
                5 => 6,
                _ => 133,
            }));
            app.animals.get_mut(&id).unwrap().foot = climb.base;
            ActivityPlan::Climb(climb)
        };
        app.begin_game(id, bounds, plan, now)
            .map_err(io::Error::other)?;
        let game = app.play.game.as_mut().unwrap();
        game.approaching = false;
        let hwnd = game.layer.hwnd;
        let mut last = app.animals[&id].foot;
        for step in 0..260 {
            now += Duration::from_millis(33);
            if index == 3 && step == 80 {
                app.edges.clear();
            }
            app.advance_play(now)?;
            let pos = app.animals[&id].foot;
            assert!((pos.0 - last.0).abs() < 12 && (pos.1 - last.1).abs() <= 22);
            last = pos;
            if step == 15 {
                assert_eq!(unsafe { IsWindowVisible(hwnd) } != 0, index != 5);
                assert_ne!(
                    unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) } & WS_EX_TRANSPARENT as isize,
                    0
                );
            }
            if !app.play.active() {
                assert!(
                    step > 10,
                    "game {index} stopped after {step} ticks, {:?}",
                    app.session.notice
                );
                break;
            }
        }
        assert!(!app.play.active());
        assert_eq!(unsafe { IsWindow(hwnd) }, 0);
        assert!(
            app.session.world.diary.iter().any(|e| e.kind == *event),
            "game {index} expected {event}, at {last:?}, notice: {}",
            app.session.notice
        );
        if matches!(index, 1 | 4 | 5) {
            assert_eq!(last.1, y);
        }
        if matches!(index, 2 | 3) {
            assert!(last.1 > y + 90);
        }
    }
    let climb = Climb::choose(bounds, &[edge], 9999, false, 70, 30).unwrap();
    app.begin_game(id, bounds, ActivityPlan::Climb(climb), now)
        .map_err(io::Error::other)?;
    app.session.settings.paused = true;
    app.sync_animals(now)?;
    assert!(!app.play.active());
    app.session.settings.paused = false;
    assert!(app.session.settings.desktop_play);
    app.issue(FREE_PLAY).map_err(io::Error::other)?;
    assert!(!app.session.store.settings()?.desktop_play);
    app.play.next = now;
    app.advance_play(now)?;
    assert!(!app.play.engaged(id));
    Ok(())
}
