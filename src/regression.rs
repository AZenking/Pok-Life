use crate::game::Food;
use crate::{
    content::Content,
    game::{Activity, Care, World, SAVE_VERSION},
    session::{Session, DITTO, EEVEE},
    sprite::{AnimationSet, Pose},
    storage::Store,
};
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant},
};

const START: i64 = 1_800_000_000;

pub(crate) struct Temp(pub PathBuf);
impl Temp {
    pub fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        loop {
            let path = std::env::temp_dir().join(format!(
                "pokelife-test-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => panic!("{e}"),
            }
        }
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn legacy_world(w: &World) -> serde_json::Value {
    use serde_json::json;
    let mut old = json!(w);
    old["schema_version"] = json!(9);
    old["trip"] = json!(w.trips.first());
    old.as_object_mut().unwrap().remove("trips");
    old["next_trip"] = json!(w.pets.iter().map(|p| p.next_trip).max().unwrap_or(0));
    let bag = w
        .pets
        .iter()
        .find_map(|p| p.bag.as_ref().map(|b| (p.id, b)));
    old["packed"] = json!(bag.map(|(_, b)| &b.food));
    old["portions"] = json!(bag.map_or(1, |(_, b)| b.portions));
    old["ready_at"] = json!(bag.map_or(0, |(_, b)| b.ready_at));
    old["invited"] = json!(bag.and_then(|(id, b)| b.invited.then_some(id)));
    for p in old["pets"].as_array_mut().unwrap() {
        p.as_object_mut().unwrap().remove("bag");
        p.as_object_mut().unwrap().remove("next_trip");
    }
    old
}

fn family() -> (Content, World, u64) {
    let content = Content::default();
    let mut world = World::new(START);
    let id = world.adopt("露露", "sprout", &content).unwrap();
    (content, world, id)
}

#[test]
fn waking_allows_care_without_granting_energy_or_preventing_later_sleep() {
    let (content, mut world, id) = family();
    world.pets[0].stats.energy = 12.;
    world.care(id, Care::Sleep, &content).unwrap();
    assert!(world.care(id, Care::Pet, &content).is_err());
    world.wake(id).unwrap();
    assert!(!world.pets[0].memory.in_bed);
    assert_eq!(world.pets[0].stats.energy, 12.);
    assert!(world.wake(id).is_err());
    world.advance(START + 5, &content, false, false, 30, None);
    world.care(id, Care::Pet, &content).unwrap();
    world.advance(START + 90, &content, false, false, 30, None);
    assert_ne!(world.pets[0].activity, Activity::Sleep);
    world.advance(START + 150, &content, false, false, 30, None);
    assert_eq!(world.pets[0].activity, Activity::Sleep);
}

#[test]
fn feeding_commits_once_and_rejection_keeps_inventory() {
    let (content, mut world, pet) = family();
    assert!(world.adopt("", "sprout", &content).is_err());
    world
        .arrival(pet, Care::Feed(Food::Berry), &content)
        .unwrap();
    assert_eq!(world.quantity("berry"), 3, "placing food is cancellable");
    world.care(pet, Care::Feed(Food::Berry), &content).unwrap();
    assert!(world.care(pet, Care::Feed(Food::Berry), &content).is_err());
    assert_eq!(world.quantity("berry"), 2);
    assert!(world.pet(pet).unwrap().stats.satiety > 90.0);
}

#[test]
fn sleep_clearing_and_house_actions_share_life_rules() {
    let (content, mut world, pet) = family();
    world.pets[0].stats.energy = 25.0;
    world.pets[0].stats.bowel = 75.0;
    world.advance(START + 4, &content, false, false, 30, None);
    assert_eq!(world.pets[0].activity, Activity::Sleep);
    let waste = world.mess[0];
    assert!(world.clear_mess(waste) && !world.clear_mess(waste));
    assert_eq!(world.environmental_cleanliness, 100);
    assert_eq!(world.pets[0].activity.pose(), Pose::Sleep);
    assert_eq!(Activity::Sleep.label(), "睡觉");
    assert!(world.care(pet, Care::Bath, &content).is_err());
    world.advance(START + 70 * 60, &content, false, true, 30, None);
    assert_eq!(world.pets[0].activity, Activity::Wake);
    world.pets[0].stats.satiety = 40.0;
    world.care(pet, Care::Feed(Food::Kibble), &content).unwrap();
    world.care(pet, Care::Toy, &content).unwrap();
    world.care(pet, Care::Sleep, &content).unwrap();
    assert_eq!(world.pets[0].activity, Activity::Sleep);
}

#[test]
fn long_absence_caps_needs_and_cannot_run_twice_or_roll_back() {
    let (content, world, _) = family();
    let mut long = world.clone();
    let mut limited = world.clone();
    let mut stepped = world.clone();
    long.advance(START + 30 * 86400, &content, false, true, 30, None);
    limited.advance(START + 8 * 3600, &content, false, true, 30, None);
    assert_eq!(long.pets[0].stats.satiety, limited.pets[0].stats.satiety);
    let before = long.pets[0].stats.satiety;
    assert!(!long.advance(long.cursor, &content, false, true, 30, None));
    assert!(!long.advance(START, &content, false, true, 30, None));
    assert_eq!(long.pets[0].stats.satiety, before);
    for hour in 1..=8 {
        stepped.advance(START + 3600 * hour, &content, false, true, 30, Some(1));
    }
    assert!((limited.pets[0].stats.satiety - stepped.pets[0].stats.satiety).abs() < 0.001);
}

#[test]
fn staging_and_saved_travel_settle_once_across_restarts() {
    let (_content, world, pet) = family();
    let temp = Temp::new();
    let store = Store::open(&temp.0).unwrap();
    store.save(&world).unwrap();
    let mut session = Session::open(store).unwrap();
    assert!(session.notice.is_empty());
    session.setting(|s| s.weather = true).unwrap();
    session.change(|w, c| w.pack_meal(pet, "berry", c)).unwrap();
    assert_eq!(session.world.quantity("berry"), 2);
    session.change(|w, _| w.unpack(pet)).unwrap();
    assert_eq!(session.world.quantity("berry"), 3);
    session.change(|w, c| w.pack_meal(pet, "berry", c)).unwrap();
    for now in START + 1..START + 90 {
        session.advance(now, false, 30, None).unwrap();
        if !session.world.trips.is_empty() {
            break;
        }
    }
    let due = session.world.trips.first().unwrap().returns;
    let drawn: u32 = session
        .world
        .trips
        .first()
        .unwrap()
        .haul
        .as_ref()
        .unwrap()
        .iter()
        .map(|f| f.count)
        .sum();
    assert!(session.world.away(pet));
    assert_eq!(session.world.quantity("berry"), 2);
    assert!(session.world.pets[0].bag.is_none());
    drop(session);
    let mut replay = Session::open(Store::open(&temp.0).unwrap()).unwrap();
    assert!(replay.world.away(pet));
    replay.advance(due - 4, true, 30, None).unwrap();
    assert!(replay.world.trips.first().unwrap().observed);
    assert!(replay.world.diary.iter().any(|e| e
        .postcard
        .as_deref()
        .is_some_and(|c| c.contains("途中来信\n"))));
    replay.advance(due + 3000, true, 30, None).unwrap();
    drop(replay);
    let mut again = Session::open(Store::open(&temp.0).unwrap()).unwrap();
    again.advance(due + 3000, true, 30, None).unwrap();
    assert!(!again.world.away(pet));
    let reward = again.world.diary.iter().find(|e| e.kind == "trip").unwrap();
    assert!(reward.postcard.as_ref().unwrap().contains("分钟"));
    let total: u32 = again.world.inventory.values().sum();
    assert_eq!(
        total,
        2 + drawn,
        "one packed berry deducted, saved random haul credited once"
    );
    assert_eq!(
        again
            .world
            .diary
            .iter()
            .filter(|e| e.kind == "trip" && e.postcard.is_some())
            .count(),
        1
    );
}

#[test]
fn two_pets_evolve_and_return_without_losing_identity() {
    let (content, mut world, a) = family();
    let b = world.adopt("小芽", "sprout", &content).unwrap();
    assert_ne!(a, b);
    assert_eq!(world.quantity("berry"), 3);
    world.pets[0].bond = 12;
    world.pets[0].experience = 23;
    world.care(a, Care::Pet, &content).unwrap();
    assert_eq!(world.pet(a).unwrap().species, "bloom");
    assert_eq!(world.pet(a).unwrap().name, "露露");
    let first_seen = world.dex["bloom"].first_seen;
    let mut trips = 0;
    for window in 0..4 {
        world.pack_meal(a, "berry", &content).unwrap();
        let start = world.cursor;
        for now in start + 1..start + 350 {
            world.advance(now, &content, false, false, 30, None);
            if !world.trips.is_empty() {
                break;
            }
        }
        let trip = world.trips[0].clone();
        world.advance(trip.returns, &content, false, true, 30, None);
        if trip.party.len() == 2 {
            assert_eq!(
                world
                    .diary
                    .iter()
                    .filter(|e| e.at == trip.returns && e.postcard.is_some())
                    .count(),
                2
            );
            assert!(world.relationships[&format!("{a}:{b}")] >= 4);
            trips += 1;
            break;
        }
        for pet in &mut world.pets {
            pet.stats.energy = 100.0;
        }
        world.cursor += 1801;
        assert!(window < 3, "fixed seeds should produce a shared trip");
    }
    assert_eq!(trips, 1);
    assert_eq!(world.dex["bloom"].first_seen, first_seen);
    assert_eq!(world.diary.iter().filter(|e| e.kind == "evolve").count(), 1);
}

#[test]
fn saves_recover_valid_backup_and_keep_bad_or_future_files() {
    let (content, mut world, _) = family();
    let temp = Temp::new();
    let store = Store::open(&temp.0).unwrap();
    assert!(matches!(Store::open(&temp.0), Err(e) if e.kind() == io::ErrorKind::WouldBlock));
    store.save(&world).unwrap();
    world.adopt("小芽", "sprout", &content).unwrap();
    store.save(&world).unwrap();
    let main = temp.0.join("save.json");
    fs::write(&main, b"{").unwrap();
    let (restored, from_backup) = store.load().unwrap();
    assert!(from_backup);
    assert_eq!(restored.pets.len(), 1);
    let future = br#"{"schema_version":999}"#;
    fs::write(&main, future).unwrap();
    assert!(matches!(store.load(), Err(e) if e.kind() == io::ErrorKind::Unsupported));
    assert!(store.save(&world).is_err());
    assert_eq!(fs::read(&main).unwrap(), future);
    let backup = temp.0.join("save.backup.json");
    fs::write(&main, b"{").unwrap();
    fs::write(&backup, b"[bad]").unwrap();
    assert!(store.load().is_err());
    assert_eq!(fs::read(&main).unwrap(), b"{");
    assert_eq!(fs::read(&backup).unwrap(), b"[bad]");
}

#[test]
fn legacy_snapshot_exports_and_imports_without_overwriting_an_existing_backup() {
    let (_, world, pet) = family();
    let temp = Temp::new();
    let old = temp.0.join("old.json");
    let mut encoded = legacy_world(&world);
    encoded["schema_version"] = serde_json::json!(1);
    encoded.as_object_mut().unwrap().remove("relationships");
    encoded.as_object_mut().unwrap().remove("display_case");
    fs::write(&old, serde_json::to_vec(&encoded).unwrap()).unwrap();
    let store = Store::open(&temp.0.join("target")).unwrap();
    let restored = store.restore(&old).unwrap();
    assert_eq!(restored.schema_version, SAVE_VERSION);
    assert_eq!(restored.pet(pet).unwrap().name, "露露");
    let export = temp.0.join("export.json");
    store.export(&export, &restored).unwrap();
    assert!(store.export(&export, &restored).is_err());
    assert_eq!(
        store.restore(&export).unwrap().diary[0].text,
        world.diary[0].text
    );
}

#[test]
fn invalid_mod_leaves_base_assets_and_optional_actions_fall_back() {
    let temp = Temp::new();
    fs::write(temp.0.join("bad.json"), br#"{"version":9,"species":{}}"#).unwrap();
    let dir = temp.0.join("test_sprites");
    fs::create_dir(&dir).unwrap();
    let mut clip = b"PLF2".to_vec();
    for n in [1u32, 1, 1, 1, 210, 0, 1] {
        clip.extend(n.to_le_bytes());
    }
    clip.extend([55, 70, 86, 255]);
    for action in ["idle", "walk", "sleep", "eat"] {
        fs::write(dir.join(format!("{action}.plf")), &clip).unwrap();
    }
    fs::write(temp.0.join("good.json"), br#"{"version":1,"species":{"little":{"name":"Little","sprite":"test_sprites","source":"Local fixture","activity":30,"sociability":50,"appetite":45}}}"#).unwrap();
    let (content, warnings) = Content::with_packs(&temp.0);
    assert!(content.species.contains_key("eevee") && content.species.contains_key("little"));
    assert_eq!(warnings.len(), 1);
    assert!(warnings[0].contains("bad.json"));
    let base = AnimationSet::load(&dir).unwrap();
    assert_eq!(base.frame(Pose::Wake, 6, 0).draw(2, false).len(), 16);
    let original = AnimationSet::original(false);
    assert_eq!(
        original.frame(Pose::Idle, 0, 0).draw(4, false).len(),
        11 * 11 * 4 * 16
    );
}

pub(crate) fn write_animation_fixture(dir: &Path, bloom: bool) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let images = AnimationSet::original(bloom);
    for pose in [Pose::Idle, Pose::Walk, Pose::Sleep, Pose::Eat] {
        let mut clip = b"PLF2".to_vec();
        let (count, directions) = images.count(pose);
        let first = images.frame(pose, 0, 0);
        for value in [
            first.width as u32,
            first.height as u32,
            count as u32,
            directions as u32,
        ] {
            clip.extend(value.to_le_bytes());
        }
        for direction in 0..directions {
            for index in 0..count {
                let frame = images.frame(pose, direction, index);
                let x = frame.anchor.0 + i32::from(bloom);
                for value in [frame.millis, x as u32, frame.anchor.1 as u32] {
                    clip.extend(value.to_le_bytes());
                }
                clip.extend(&frame.pixels);
            }
        }
        fs::write(dir.join(format!("{}.plf", pose.file())), clip)?;
    }
    Ok(())
}

pub(crate) fn install_ditto_fixture(data: &Path) -> io::Result<()> {
    let packs = data.join("packs");
    write_animation_fixture(&packs.join(DITTO), false)?;
    fs::write(
        packs.join("ditto.json"),
        include_bytes!("../docs/examples/ditto.json"),
    )
}

#[test]
fn ditto_resource_pack_uses_the_existing_adoption_and_save_flow() -> io::Result<()> {
    let temp = Temp::new();
    install_ditto_fixture(&temp.0)?;
    let store = Store::open(&temp.0)?;
    let mut session = Session::open(store)?;
    for ready in [true, false] {
        assert_eq!(
            session.adoptable_species(ready),
            ["bulbasaur", "charmander", "squirtle", "@first"]
        );
    }
    let eevee = session
        .change(|world, content| world.adopt("毛毛", EEVEE, content))
        .unwrap();
    assert!(session.adoptable_species(true).iter().any(|id| id == DITTO));
    assert_eq!(session.world.quantity("berry"), 3);
    drop(session);

    let mut session = Session::open(Store::open(&temp.0)?)?;
    let ditto = session
        .change(|world, content| world.adopt("小百", DITTO, content))
        .unwrap();
    assert_ne!(eevee, ditto);
    assert_eq!(session.world.quantity("berry"), 3);
    session
        .change(|world, content| world.care(ditto, Care::Feed(Food::Berry), content))
        .unwrap();
    let satiety = session.world.pet(ditto).unwrap().stats.satiety;
    let eat = temp.0.join("packs/ditto/eat.plf");
    let uninstalled = temp.0.join("eat.plf");
    drop(session);

    fs::rename(&eat, &uninstalled)?;
    let fallback = Session::open(Store::open(&temp.0)?)?;
    assert!(fallback
        .asset_notices
        .iter()
        .any(|notice| notice.contains("eat.plf")));
    assert!(!fallback
        .adoptable_species(true)
        .iter()
        .any(|id| id == DITTO));
    assert_eq!(fallback.world.pet(ditto).unwrap().species, DITTO);
    assert_eq!(fallback.world.pet(ditto).unwrap().stats.satiety, satiety);
    assert_eq!(fallback.world.pet(eevee).unwrap().name, "毛毛");
    assert_eq!(fallback.world.quantity("berry"), 2);
    drop(fallback);

    fs::rename(uninstalled, eat)?;
    let restored = Session::open(Store::open(&temp.0)?)?;
    assert!(restored.asset_notices.is_empty());
    assert_eq!(restored.world.pet(ditto).unwrap().name, "小百");
    assert_eq!(restored.world.pet(ditto).unwrap().stats.satiety, satiety);
    assert!(restored.world.dex[DITTO].adopted);
    Ok(())
}

#[test]
fn imitation_timers_are_independent_and_temporary() -> io::Result<()> {
    let temp = Temp::new();
    install_ditto_fixture(&temp.0)?;
    let mut session = Session::open(Store::open(&temp.0)?)?;
    let original = session.change(|w, c| w.adopt("露芽", "sprout", c)).unwrap();
    let first = session.change(|w, c| w.adopt("小百", DITTO, c)).unwrap();
    let second = session.change(|w, c| w.adopt("小变", DITTO, c)).unwrap();
    let now = Instant::now();
    assert!(session.imitate_eevee(original, true, now).is_err());
    assert!(session.imitate_eevee(first, false, now).is_err());
    session.imitate_eevee(first, true, now).unwrap();
    session
        .imitate_eevee(second, true, now + Duration::from_secs(2))
        .unwrap();
    session
        .imitate_eevee(first, true, now + Duration::from_secs(15))
        .unwrap();
    assert!(session.is_imitating(first, now + Duration::from_secs(29)));
    assert!(session.expire_imitations(now + Duration::from_secs(30)));
    assert!(!session.is_imitating(first, now + Duration::from_secs(30)));
    assert!(session.is_imitating(second, now + Duration::from_secs(30)));
    session
        .imitate_eevee(first, true, now + Duration::from_secs(30))
        .unwrap();
    session.restore_form(second);
    assert!(session.is_imitating(first, now + Duration::from_secs(31)));
    assert!(!session.is_imitating(second, now + Duration::from_secs(31)));

    session
        .change(|w, c| w.care(first, Care::Feed(Food::Berry), c))
        .unwrap();
    let satiety = session.world.pet(first).unwrap().stats.satiety;
    drop(session);
    let restored = Session::open(Store::open(&temp.0)?)?;
    assert!(!restored.is_imitating(first, now + Duration::from_secs(31)));
    assert_eq!(restored.world.pet(first).unwrap().species, DITTO);
    assert_eq!(restored.world.pet(first).unwrap().stats.satiety, satiety);
    assert_eq!(restored.world.quantity("berry"), 2);
    assert!(restored.world.dex[DITTO].adopted && !restored.world.dex.contains_key(EEVEE));
    Ok(())
}

#[test]
fn leaving_for_a_trip_clears_imitation_before_it_expires() -> io::Result<()> {
    let temp = Temp::new();
    install_ditto_fixture(&temp.0)?;
    let store = Store::open(&temp.0)?;
    store.save(&World::new(START))?;
    let mut session = Session::open(store)?;
    let resident = session.change(|w, c| w.adopt("露芽", "sprout", c)).unwrap();
    let ditto = session
        .change(|w, c| {
            let id = w.adopt("旅行者", DITTO, c)?;
            w.pets.iter_mut().find(|p| p.id == id).unwrap().active = 100;
            Ok(id)
        })
        .unwrap();
    let now = Instant::now();
    session.imitate_eevee(ditto, true, now).unwrap();
    session
        .change(|w, c| w.pack_meal(ditto, "berry", c))
        .unwrap();
    session.change(|w, _| w.invite(ditto)).unwrap();
    session.advance(
        session
            .world
            .pet(ditto)
            .unwrap()
            .bag
            .as_ref()
            .unwrap()
            .ready_at,
        false,
        5,
        Some(resident),
    )?;
    assert!(session.world.away(ditto));
    assert!(!session.is_imitating(ditto, now + Duration::from_secs(1)));
    assert!(session
        .imitate_eevee(ditto, true, now + Duration::from_secs(1))
        .is_err());

    let returns = session.world.trips.first().unwrap().returns;
    session.advance(returns, false, 5, None)?;
    assert!(!session.world.away(ditto));
    assert!(!session.is_imitating(ditto, now + Duration::from_secs(6)));
    assert_eq!(session.world.pet(ditto).unwrap().species, DITTO);
    assert!(session.world.pet(ditto).unwrap().journeys == 1);
    Ok(())
}

#[test]
fn player_content_uses_event_time_and_the_selected_pet() {
    use crate::game::clamp_stat;
    assert_eq!([-1, 50, 101].map(clamp_stat), [0, 50, 100]);
    let (content, world, id) = family();
    let pet = world.pet(id).unwrap();
    assert!(pet.stats.status_lines().contains("清洁 76    心情 74"));
    for name in ["毛毛", "小百"] {
        let note = content.entry("adopt", name, "桌面", 3660);
        assert_eq!(note, format!("{name} 在 01:01 第一次踏上桌面。"));
        let card = content.entry("postcard_sunny", name, "南边草地", 3660);
        assert!(card.starts_with("草地来信 · 晴天\n"));
        assert!(card.contains("南边草地") && card.ends_with(name));
        let creek = content.entry("postcard_creek", name, "林间浅溪", 3660);
        assert!(creek.starts_with("浅溪来信 · 水底的光\n") && !creek.contains("\\n"));
    }
    let mut local = Content::default();
    local.utc_offset = 8 * 3600;
    assert_eq!(
        local.entry("adopt", "毛毛", "桌面", 3660),
        "毛毛 在 09:01 第一次踏上桌面。"
    );
}

#[test]
fn diary_groups_by_local_day_and_souvenirs_trigger_memories() {
    let (mut content, mut world, id) = family();
    content.utc_offset = 8 * 3600;
    // 15:30 and 16:30 UTC fall on the same UTC day but on two local days in UTC+8.
    let base = 20_000 * 86_400;
    for at in [base + 15 * 3600 + 1800, base + 16 * 3600 + 1800] {
        world.cursor = at;
        world.pets[0].stats.satiety = 10.0;
        world.care(id, Care::Feed(Food::Kibble), &content).unwrap();
    }
    assert_eq!(world.diary.iter().filter(|e| e.kind == "feed").count(), 2);
    assert!(world.cycle_display(Some(id), &content).is_err());
    *world.inventory.entry("pebble".into()).or_default() += 1;
    *world.inventory.entry("river_glass".into()).or_default() += 1;
    let first = world.cycle_display(Some(id), &content).unwrap();
    let second = world.cycle_display(Some(id), &content).unwrap();
    assert_ne!(first, second);
    assert_ne!(world.cycle_display(Some(id), &content).unwrap(), second);
    let memories = world
        .diary
        .iter()
        .filter(|e| e.kind == "memory")
        .collect::<Vec<_>>();
    assert_eq!(memories.len(), 1, "same-day memories merge");
    assert_eq!(memories[0].count, 3);
    for _ in 0..450 {
        world.cursor += 60;
        world.diary.push(crate::game::Entry {
            pet: id,
            at: world.cursor,
            kind: "trip".into(),
            place: String::new(),
            text: String::new(),
            count: 1,
            important: true,
            postcard: None,
            receipt: None,
        });
    }
    world.cycle_display(Some(id), &content).unwrap();
    world.cursor += 86_400;
    world.cycle_display(Some(id), &content).unwrap();
    assert!(world.diary.iter().filter(|e| e.kind == "trip").count() <= 400);
    assert!(
        world.diary.iter().any(|e| e.kind == "adopt"),
        "milestones stay"
    );
}

#[test]
fn eevee_care_and_next_day_visit_survive_reopening() -> io::Result<()> {
    let temp = Temp::new();
    let content = Content::default();
    let mut world = World::new(START);
    let id = world.adopt("毛毛", EEVEE, &content).unwrap();
    world.care(id, Care::Pet, &content).unwrap();
    world.care(id, Care::Feed(Food::Berry), &content).unwrap();
    world.care(id, Care::Bath, &content).unwrap();
    world.pets[0].stats.bowel = 75.0;
    world.advance(START + 1, &content, false, false, 1800, None);
    assert!(world.clear_mess(world.mess[0]));
    assert!(world.mess.is_empty());
    Store::open(&temp.0)?.save(&world)?;
    let mut replay = Session::open(Store::open(&temp.0)?)?;
    replay.advance(START + 86400, true, 1800, None)?;
    assert_eq!(replay.world.pet(id).unwrap().name, "毛毛");
    assert_eq!(replay.world.quantity("berry"), 2);
    for action in ["adopt", "pet", "feed", "bath"] {
        assert!(replay
            .world
            .diary
            .iter()
            .any(|e| e.pet == id && e.kind == action));
    }
    let satiety = replay.world.pet(id).unwrap().stats.satiety;
    assert!(satiety < world.pet(id).unwrap().stats.satiety);
    drop(replay);
    let mut again = Session::open(Store::open(&temp.0)?)?;
    again.advance(START + 86400, true, 1800, None)?;
    assert_eq!(again.world.pet(id).unwrap().stats.satiety, satiety);
    Ok(())
}

#[test]
fn creek_journey_catches_up_offline_and_rewards_once() {
    use crate::game::Route;
    let (content, mut world, pet) = family();
    // This fixture represents a v4 trip with a destination and duration already committed.
    world.pack_meal(pet, "berry", &content).unwrap();
    for tick in START + 1..START + 90 {
        world.advance(tick, &content, false, false, 30, None);
        if !world.trips.is_empty() {
            break;
        }
    }
    let active = world.trips.first_mut().unwrap();
    active.destination = Route::Creek;
    active.haul = None; // v4 predates the random loot table.
    active.drawn = None;
    active.returns = active.departed + 40;
    let trip = active.clone();
    assert_eq!(trip.notes_written, 1);
    let temp = Temp::new();
    let store = Store::open(&temp.0).unwrap();
    store.save(&world).unwrap();
    let (mut replay, _) = store.load().unwrap();
    replay.advance(trip.returns + 20, &content, false, true, 30, None);
    replay.advance(trip.returns + 21, &content, false, true, 30, None);
    let notes: Vec<_> = replay
        .diary
        .iter()
        .filter(|e| e.pet == pet && (e.place == "旅途中" || e.place == Route::Creek.name()))
        .collect();
    assert_eq!(
        notes.iter().map(|e| e.kind.as_str()).collect::<Vec<_>>(),
        [
            "trip_depart",
            Route::Creek.encounter(trip.seed, trip.rainy).note.as_str(),
            "creek_home",
            "trip"
        ]
    );
    assert!(notes.windows(2).all(|pair| pair[0].at < pair[1].at));
    assert!(notes[3].postcard.as_ref().unwrap().contains("林间浅溪"));
    assert_eq!(replay.quantity("river_glass"), 1);
    let receipt = notes[3].receipt.as_deref().unwrap();
    for part in ["林间浅溪", "玻璃石 ×1", "树果 ×1", "出售", "喂食"] {
        assert!(receipt.contains(part));
    }
    assert_eq!(replay.discoveries["river_glass"].place, "林间浅溪");
    assert_eq!(replay.quantity("berry"), 3);

    let mut old = legacy_world(&world);
    old["schema_version"] = 2.into();
    old.as_object_mut().unwrap().remove("planned_route");
    let active = old["trip"].as_object_mut().unwrap();
    active.insert("destination".into(), "meadow".into());
    active.remove("notes_written");
    old["diary"]
        .as_array_mut()
        .unwrap()
        .retain(|e| e["kind"] != "trip_depart");
    fs::write(temp.0.join("save.json"), serde_json::to_vec(&old).unwrap()).unwrap();
    let (mut migrated, from_backup) = store.load().unwrap();
    assert!(!from_backup);
    assert_eq!(migrated.schema_version, SAVE_VERSION);
    migrated.advance(trip.returns, &content, false, true, 30, None);
    assert_eq!(migrated.quantity("pebble") + migrated.quantity("seed"), 1);
    assert_eq!(
        migrated
            .diary
            .iter()
            .filter(|e| e.kind == "trip_depart")
            .count(),
        1
    );
}

#[test]
fn desktop_props_have_distinct_shapes_and_visible_bites() {
    use crate::sprite::props::{pixels, Prop};
    let visible = |data: &[u8]| data.chunks_exact(4).filter(|p| p[3] != 0).count();
    for prop in [Prop::Berry, Prop::Bowl] {
        let full = pixels(prop, 0);
        let first = pixels(prop, 1);
        let second = pixels(prop, 2);
        assert!(visible(&full) > visible(&first) && visible(&first) > visible(&second));
        assert_ne!(full, pixels(Prop::Dropping, 0));
    }
    assert_ne!(pixels(Prop::Berry, 0), pixels(Prop::Bowl, 0));
}

#[test]
fn foraging_restores_travel_supplies_once_across_restarts() {
    let (content, mut world, id) = family();
    for _ in 0..3 {
        world.pets[0].stats.satiety = 20.0;
        world.care(id, Care::Feed(Food::Berry), &content).unwrap();
    }
    assert!(world.pack_meal(id, "berry", &content).is_err());
    world.forage(id, &content).unwrap();
    world.pack_meal(id, "berry", &content).unwrap();
    assert_eq!(world.pets[0].bag.as_ref().unwrap().food, "berry");
    world.unpack(id).unwrap();
    world.pets[0].stats.satiety = 20.0;
    world.care(id, Care::Feed(Food::Berry), &content).unwrap();
    let temp = Temp::new();
    let store = Store::open(&temp.0).unwrap();
    store.save(&world).unwrap();
    let (mut replay, _) = store.load().unwrap();
    replay.forage(id, &content).unwrap();
    assert_eq!(replay.quantity("berry"), 0);
    replay.advance(world.cursor + 86400, &content, false, true, 30, None);
    replay.forage(id, &content).unwrap();
    assert_eq!(replay.quantity("berry"), 1);
}

#[test]
fn forest_trips_vary_and_growth_opens_other_regions() {
    use crate::travel::Route;
    let (content, base, id) = family();
    let mut outcomes = std::collections::BTreeSet::new();
    let mut random_times = std::collections::BTreeSet::new();
    for seed in 0..160 {
        let mut w = base.clone();
        w.cursor += seed;
        w.pack_meal(id, "berry", &content).unwrap();
        let start = w.cursor;
        for t in start + 1..start + 90 {
            w.advance(t, &content, false, false, 30, None);
            if !w.trips.is_empty() {
                break;
            }
        }
        let trip = w.trips.pop().unwrap();
        outcomes.insert(trip.destination);
        random_times.insert(trip.returns - trip.departed);
        assert_eq!(trip.destination.data().region, "常磐森林");
    }
    assert_eq!(outcomes.len(), 3);
    assert!(random_times.len() > 4);
    let mut grown = base.pets[0].clone();
    grown.experience = 100;
    grown.bond = 70;
    grown.journeys = 8;
    for r in Route::all() {
        assert!(r.accessible(&grown));
        let d = r.data();
        for e in d.sunny.iter().chain(&d.rain) {
            assert!(content.journal.contains_key(&e.note) && content.items.contains_key(&e.reward));
        }
    }
}

#[test]
fn empty_bag_cooking_invitation_and_old_prepared_save() {
    let (c, mut w, first) = family();
    let other = w.adopt("小芽", "sprout", &c).unwrap();
    w.inventory.clear();
    assert!(w.cook("berry_rice", &c).is_err());
    w.cook("bento", &c).unwrap();
    w.pack_meal(other, "bento", &c).unwrap();
    w.invite(other).unwrap();
    let due = w.pet(other).unwrap().bag.as_ref().unwrap().ready_at;
    assert!(due > w.cursor && w.pet(other).unwrap().bag.as_ref().unwrap().invited);
    let dir = Temp::new();
    let store = Store::open(&dir.0).unwrap();
    store.save(&w).unwrap();
    let (mut w, _) = store.load().unwrap();
    w.advance(due, &c, false, false, 30, None);
    let trip = w.trips.first().unwrap();
    assert!(trip.invited_by_player && !trip.party.contains(&first) && trip.party.contains(&other));
    assert_eq!(trip.supply, "bento");
    assert_eq!(w.quantity("bento"), 0);
    let returns = trip.returns;
    w.advance(returns, &c, false, true, 30, None);
    w.inventory.entry("berry".into()).or_insert(1);
    let old_inventory = w.inventory.clone();
    w.advance(returns + 1, &c, false, true, 30, None);
    assert_eq!(old_inventory, w.inventory);
    w.pack_meal(first, "berry", &c).unwrap();
    let mut old = legacy_world(&w);
    old["schema_version"] = 4.into();
    old["planned_route"] = "ruins".into();
    old["choose_route_on_departure"] = false.into();
    for pet in old["pets"].as_array_mut().unwrap() {
        pet.as_object_mut().unwrap().remove("journeys");
    }
    fs::write(dir.0.join("save.json"), serde_json::to_vec(&old).unwrap()).unwrap();
    let (mut migrated, backup) = store.load().unwrap();
    assert!(!backup);
    assert_eq!(migrated.pet(other).unwrap().journeys, 1);
    assert_eq!(migrated.pets[0].bag.as_ref().unwrap().food, "berry");
    migrated.unpack(first).unwrap();
    assert_eq!(migrated.quantity("berry"), old_inventory["berry"]);
}

#[test]
fn travel_gifts_can_be_moved_and_put_away_after_reopening() {
    use crate::game::{Route, WallGift};
    let (_, mut world, _) = family();
    assert!(world.hang_gift(0, Some(WallGift::ShellChime)).is_err());
    world.visited.extend([Route::Meadow, Route::Coast]);
    world.hang_gift(0, Some(WallGift::PressedFlowers)).unwrap();
    world.hang_gift(1, Some(WallGift::ShellChime)).unwrap();
    let dir = Temp::new();
    let store = Store::open(&dir.0).unwrap();
    store.save(&world).unwrap();
    let (mut again, _) = store.load().unwrap();
    assert_eq!(again.wall, world.wall);
    again.hang_gift(0, Some(WallGift::ShellChime)).unwrap();
    assert_eq!(again.wall, [Some(WallGift::ShellChime), None]);
    again.hang_gift(0, None).unwrap();
    assert_eq!(again.wall, [None, None]);
    again.hang_gift(1, Some(WallGift::PressedFlowers)).unwrap();
}

#[test]
fn meals_change_travel_odds_and_can_be_eaten_after_cooking() {
    let (c, base, id) = family();
    let mut wildlife = [0, 0];
    for seed in 0..256 {
        for (index, dish) in ["bento", "berry_rice"].into_iter().enumerate() {
            let mut w = base.clone();
            w.cursor += seed;
            w.inventory.insert("seed".into(), 1);
            w.cook(dish, &c).unwrap();
            w.pack_meal(id, dish, &c).unwrap();
            w.invite(id).unwrap();
            w.advance(
                w.pet(id).unwrap().bag.as_ref().unwrap().ready_at,
                &c,
                false,
                false,
                30,
                None,
            );
            let t = w.trips.first().unwrap();
            wildlife[index] +=
                u32::from(t.destination.encounter(t.seed, t.rainy).species.is_some());
        }
    }
    assert!(wildlife[1] > wildlife[0], "{wildlife:?}");
    let mut w = base;
    w.inventory.insert("seed".into(), 1);
    w.display_case = Some("seed".into());
    assert!(w.cook("berry_rice", &c).is_err());
    w.display_case = None;
    w.cook("berry_rice", &c).unwrap();
    assert_eq!((w.quantity("seed"), w.quantity("berry")), (0, 2));
    w.pets[0].stats.satiety = 10.0;
    w.care(id, Care::Feed(Food::Rice), &c).unwrap();
    assert_eq!(
        (w.quantity("berry_rice"), w.pets[0].stats.satiety),
        (0, 44.0)
    );
    for food in [Food::Bento, Food::Rice] {
        let first = crate::sprite::props::pixels(food.into(), 0);
        assert_ne!(first, crate::sprite::props::pixels(food.into(), 2));
    }
}

#[test]
fn keepsakes_finance_the_next_meal_and_collections_survive_consumption() {
    use crate::game::Trade;
    let (c, mut w, id) = family();
    w.inventory.insert("shell".into(), 3);
    w.protect("shell", &c).unwrap();
    w.set_display(Some("shell"), Some(id), &c).unwrap();
    assert_eq!(w.available("shell"), 2);
    w.trade(Trade::Sell, "shell", 2, &c).unwrap();
    assert_eq!(w.coins, 16);
    assert!(w.trade(Trade::Sell, "shell", 1, &c).is_err());
    w.protect("shell", &c).unwrap();
    assert_eq!(w.available("shell"), 0);
    w.set_display(None, None, &c).unwrap();
    assert_eq!(w.available("shell"), 1);
    assert!(w.trade(Trade::Buy, "berry", 5, &c).is_err());
    w.trade(Trade::Buy, "berry", 1, &c).unwrap();
    w.trade(Trade::Buy, "seed", 2, &c).unwrap();
    assert_eq!(w.discoveries["seed"].place, "食材摊");
    w.protect("seed", &c).unwrap();
    w.cook("berry_rice", &c).unwrap();
    assert!(w.cook("berry_rice", &c).is_err());
    assert!(w.grow_with(id, "seed", &c).is_err());
    w.protect("seed", &c).unwrap();
    let before = w.pet(id).unwrap().experience;
    w.grow_with(id, "seed", &c).unwrap();
    assert_eq!(
        w.pet(id).unwrap().experience,
        before + c.items["seed"].growth
    );
    w.cook("bento", &c).unwrap();
    assert!(w.trade(Trade::Sell, "bento", 1, &c).is_err());
    let dir = Temp::new();
    let store = Store::open(&dir.0).unwrap();
    store.save(&w).unwrap();
    let (w, _) = store.load().unwrap();
    assert_eq!(
        (w.quantity("seed"), w.quantity("berry_rice"), w.coins),
        (0, 1, 2)
    );
    assert_eq!(w.discoveries["seed"].at, Some(START));
}

#[test]
fn stones_require_the_right_partner_stats_and_installed_form() {
    let (mut c, mut base, other) = family();
    let id = base.adopt("小伊", "eevee", &c).unwrap();
    for (key, form) in [
        ("water_stone", "vaporeon"),
        ("fire_stone", "flareon"),
        ("thunder_stone", "jolteon"),
    ] {
        let mut w = base.clone();
        w.inventory.insert(key.into(), 1);
        assert!(w.grow_with(other, key, &c).is_err());
        assert!(w.grow_with(id, key, &c).is_err());
        let pet = w.pets.iter_mut().find(|p| p.id == id).unwrap();
        pet.bond = 12;
        pet.experience = 24;
        assert!(w.grow_with(id, key, &c).is_err());
        assert_eq!(w.quantity(key), 1);
        c.species.insert(form.into(), c.species["eevee"].clone());
        w.grow_with(id, key, &c).unwrap();
        assert_eq!(w.pet(id).unwrap().species, form);
        assert!(w.dex[form].evolved && w.quantity(key) == 0);
        assert_eq!(
            w.diary
                .iter()
                .filter(|e| e.pet == id && e.kind == "evolve")
                .count(),
            1
        );
    }
}

#[test]
fn failed_save_rolls_back_cooking_packing_and_sale() -> io::Result<()> {
    let tmp = Temp::new();
    let mut session = Session::open(Store::open(&tmp.0)?)?;
    session.change(|w, c| w.adopt("豆豆", "sprout", c)).unwrap();
    let old = fs::read(tmp.0.join("save.json"))?;
    let backup = tmp.0.join("save.backup.json");
    if backup.is_file() {
        fs::remove_file(&backup)?;
    }
    fs::create_dir(&backup)?;
    assert!(session
        .change(|w, c| {
            w.cook("bento", c)?;
            w.pack_meal(w.pets[0].id, "bento", c)
        })
        .is_err());
    assert!(session
        .change(|w, c| w.trade(crate::game::Trade::Sell, "berry", 1, c))
        .is_err());
    assert_eq!(session.world.quantity("berry"), 3);
    assert!(
        session.world.pets[0].bag.is_none()
            && session.world.coins == 0
            && session.world.quantity("bento") == 0
    );
    assert_eq!(old, fs::read(tmp.0.join("save.json"))?);
    Ok(())
}

#[test]
fn zero_berry_trip_returns_seed_for_all_five_uses_in_either_departure_mode() {
    use crate::game::Trade;
    let (c, base, id) = family();
    for invited in [false, true] {
        let mut verified = false;
        for offset in 0..160 {
            let mut w = base.clone();
            w.cursor += offset;
            w.inventory.clear();
            w.cook("bento", &c).unwrap();
            w.pack_meal(id, "bento", &c).unwrap();
            if invited {
                w.invite(id).unwrap();
            }
            let start = w.cursor;
            for t in start + 1..start + 90 {
                w.advance(t, &c, false, false, 30, None);
                if !w.trips.is_empty() {
                    break;
                }
            }
            let active = w.trips.first().unwrap();
            assert_eq!(active.invited_by_player, invited);
            let at = active.returns;
            let original = w.clone();
            w.advance(at + 86400, &c, false, true, 30, None);
            if w.quantity("seed") != 1 || w.quantity("berry") != 1 {
                continue;
            }
            let mut online = original;
            for t in online.cursor + 1..=at {
                online.advance(t, &c, false, false, 30, None);
            }
            assert_eq!(online.inventory, w.inventory);
            let receipt = |w: &World| {
                w.diary
                    .iter()
                    .find(|e| e.kind == "trip")
                    .unwrap()
                    .receipt
                    .clone()
            };
            assert_eq!(receipt(&w), receipt(&online));
            let mut cook = online.clone();
            cook.cook("berry_rice", &c).unwrap();
            let mut eat = online.clone();
            eat.pets[0].stats.satiety = 30.;
            eat.care(id, Care::Feed(Food::Berry), &c).unwrap();
            assert_eq!(eat.quantity("berry"), 0);
            let mut sell = online.clone();
            sell.trade(Trade::Sell, "seed", 1, &c).unwrap();
            assert_eq!(sell.coins, c.items["seed"].sell);
            online.protect("seed", &c).unwrap();
            assert!(online.grow_with(id, "seed", &c).is_err());
            online.protect("seed", &c).unwrap();
            online.grow_with(id, "seed", &c).unwrap();
            assert_eq!(online.quantity("seed"), 0);
            assert!(online.discoveries["seed"].at.is_some());
            let quantities = w.inventory.clone();
            w.advance(at + 86401, &c, false, true, 30, None);
            assert_eq!(quantities, w.inventory);
            verified = true;
            break;
        }
        assert!(verified, "no seed found in travel mode invited={invited}");
    }
}

#[test]
fn house_care_shared_play_and_reconciliation_persist() {
    use crate::game::Together;
    let (c, mut w, a) = family();
    let b = w.adopt("沫沫", "sprout", &c).unwrap();
    w.care(a, Care::Plant, &c).unwrap();
    assert!(w.care(b, Care::Plant, &c).is_err());
    w.care(b, Care::Drink, &c).unwrap();
    assert!(w.care(b, Care::Drink, &c).is_err());
    w.cursor += 10;
    w.together(a, b, Together::Play, &c).unwrap();
    assert_eq!(w.pets[0].until, w.pets[1].until);
    assert_eq!(w.pets[1].memory.partner, Some(a));
    assert!(w.together(b, a, Together::Gift, &c).is_err());
    assert_eq!(w.quantity("berry"), 3);
    w.cursor += 70;
    w.together(b, a, Together::Gift, &c).unwrap();
    assert_eq!(w.quantity("berry"), 2);
    w.cursor += 70;
    w.together(a, b, Together::Quarrel, &c).unwrap();
    let temp = Temp::new();
    let store = Store::open(&temp.0).unwrap();
    store.save(&w).unwrap();
    let (mut replay, _) = store.load().unwrap();
    assert!(replay.together(b, a, Together::Rest, &c).is_err());
    replay.together(b, a, Together::MakeUp, &c).unwrap();
    assert!(replay.quarrels.is_empty());
    for kind in ["pair_play", "present", "quarrel", "make_up"] {
        assert_eq!(replay.diary.iter().filter(|e| e.kind == kind).count(), 2);
    }
    assert_eq!(replay.pet(a).unwrap().memory.trust, 1);
}

#[test]
fn autonomous_care_has_boundaries_and_food_preferences_survive_reloading() {
    let (c, mut w, id) = family();
    let p = &mut w.pets[0];
    p.stats.cleanliness = 12.;
    p.stats.health = 80.;
    p.stats.satiety = 60.;
    p.stats.mood = 80.;
    let mut groomed = false;
    for t in START + 2..START + 200 {
        let mut trial = w.clone();
        trial.advance(t, &c, false, false, 30, None);
        if trial.pets[0].activity == Activity::Groom {
            assert!(trial.pets[0].stats.cleanliness > 12.);
            trial.advance(t + 7, &c, false, false, 30, None);
            assert_ne!(trial.pets[0].activity, Activity::Groom);
            groomed = true;
            break;
        }
    }
    assert!(groomed);
    w.pets[0].stats.health = 30.;
    assert!(w.care(id, Care::Feed(Food::Berry), &c).is_err());
    assert_eq!(w.quantity("berry"), 3);
    for _ in 0..5 {
        w.pets[0].stats.satiety = 28.;
        w.care(id, Care::Feed(Food::Kibble), &c).unwrap();
    }
    let tmp = Temp::new();
    let store = Store::open(&tmp.0).unwrap();
    store.save(&w).unwrap();
    let (loaded, _) = store.load().unwrap();
    assert_eq!(loaded.pet(id).unwrap().favorite_food(), "kibble");
    assert_eq!(loaded.pet(id).unwrap().memory.trust, 1);
}

#[test]
fn evolution_checks_local_hour_place_and_event_together() {
    use crate::game::Route;
    let (mut c, mut w, id) = family();
    let rule = c
        .species
        .get_mut("sprout")
        .unwrap()
        .evolution
        .as_mut()
        .unwrap();
    rule.hours = Some([20, 6]);
    rule.route = Some(Route::Creek);
    rule.encounter = Some("creek_pool".into());
    rule.journeys = 1;
    let p = &mut w.pets[0];
    p.bond = 20;
    p.experience = 50;
    p.journeys = 1;
    p.memory.visits.insert(Route::Creek, 1);
    let midnight = START / 86400 * 86400;
    assert!(rule.check(p, midnight, 0).is_err());
    p.memory.encounters.insert("creek_pool".into());
    assert!(rule.check(p, midnight, 0).is_ok());
    assert!(rule.check(p, midnight, 8 * 3600).is_err());
    w.cursor = midnight + 19 * 3600 + 3599;
    w.advance(w.cursor + 1, &c, false, false, 30, None);
    assert_eq!(w.pet(id).unwrap().species, "bloom");
    assert!(w.dex["bloom"].evolved);
}

#[test]
fn preferred_toy_and_soap_change_care_and_home_has_a_cooldown() {
    let (c, mut w, id) = family();
    w.pets[0].stats.cleanliness = 20.;
    w.pets[0].stats.mood = 20.;
    let mut other = w.clone();
    w.care(id, Care::HerbalBath, &c).unwrap();
    other.care(id, Care::Bath, &c).unwrap();
    assert!(w.pets[0].stats.cleanliness < other.pets[0].stats.cleanliness);
    assert!(w.pets[0].stats.mood > other.pets[0].stats.mood);
    w.care(id, Care::Bell, &c).unwrap();
    other.care(id, Care::Toy, &c).unwrap();
    assert!(w.pets[0].stats.energy > other.pets[0].stats.energy);
    let tmp = Temp::new();
    let store = Store::open(&tmp.0).unwrap();
    store.save(&w).unwrap();
    assert!(store.load().unwrap().0.pets[0].likes_bell());
    assert!(!other.pets[0].likes_bell());
    w.care(id, Care::Home, &c).unwrap();
    w.pets[0].stats.health = 32.;
    w.advance(START + 46, &c, false, false, 30, None);
    assert_ne!(w.pets[0].activity, Activity::Home);
}

#[test]
fn starters_are_exclusive_and_each_can_grow() {
    use crate::game::eggs::*;
    let c = Content::default();
    for key in STARTERS {
        let mut w = World::new(START);
        assert!(w.start_with("伙伴", "eevee", &c).is_err());
        let id = w.start_with("伙伴", key, &c).unwrap();
        assert_eq!(w.pet(id).unwrap().species, key);
        assert!(w.start_with("伙伴", MYSTERY, &c).is_err());
        assert_eq!(w.quantity("berry"), 3);
        w.pets[0].experience = 100;
        w.pets[0].bond = 100;
        w.care(id, Care::Pet, &c).unwrap();
        assert_eq!(
            w.pets[0].species,
            c.species[key].evolution.as_ref().unwrap().into
        );
    }
}

#[test]
fn travel_egg_is_shared_and_hatches_once_after_offline_time() -> io::Result<()> {
    use crate::game::eggs::*;
    let (c, mut w, id) = family();
    let second = w.adopt("二宝", "sprout", &c).unwrap();
    w.egg_misses = GUARANTEE - 1;
    w.pack_meal(id, "berry", &c).unwrap();
    w.invite(id).unwrap();
    w.advance(START + 60, &c, false, false, 30, None);
    let trip = w.trips.first_mut().unwrap();
    trip.party = vec![id, second];
    let (due, trip_id) = (trip.returns, trip.id);
    let mut offline = w.clone();
    w.advance(due, &c, false, false, 30, None);
    assert_eq!(w.eggs.len(), 1);
    assert_eq!(w.egg_misses, 0);
    assert_eq!(
        w.diary
            .iter()
            .filter(|e| e.receipt.as_ref().is_some_and(|r| r.contains("旅行蛋")))
            .count(),
        2
    );
    let species = w.eggs[0].species.clone();
    assert!(w.hatch(trip_id, "未到时间", &c).is_err());
    offline.advance(due + INCUBATION, &c, false, true, 30, None);
    assert_eq!(offline.eggs[0].species, species);
    let tmp = Temp::new();
    let store = Store::open(&tmp.0)?;
    store.save(&w)?;
    let (mut w, _) = store.load()?;
    w.advance(due + INCUBATION, &c, false, true, 30, None);
    assert!(w.hatch(trip_id, " ", &c).is_err());
    assert_eq!(w.eggs.len(), 1);
    let hatchling = w.hatch(trip_id, "小雨", &c).unwrap();
    assert_eq!(w.pet(hatchling).unwrap().species, species);
    assert_eq!(w.closest_friend(hatchling), Some(("露露", 5)));
    assert!(w.hatch(trip_id, "再来一次", &c).is_err());
    store.save(&w)?;
    let (w, _) = store.load()?;
    assert!(w.eggs.is_empty());
    assert_eq!(w.pets.len(), 3);
    Ok(())
}

#[test]
fn older_saves_keep_pets_and_failed_hatching_keeps_the_egg() -> io::Result<()> {
    use crate::game::eggs::*;
    let (c, mut w, id) = family();
    let tmp = Temp::new();
    let mut old = legacy_world(&w);
    old["schema_version"] = serde_json::json!(7);
    for key in ["eggs", "egg_misses"] {
        old.as_object_mut().unwrap().remove(key);
    }
    fs::write(tmp.0.join("save.json"), serde_json::to_vec(&old)?)?;
    let store = Store::open(&tmp.0)?;
    let (upgraded, _) = store.load()?;
    assert_eq!(upgraded.pets[0].id, id);
    assert!(upgraded.eggs.is_empty());
    assert_eq!(upgraded.egg_misses, 0);
    w.pack_meal(id, "berry", &c).unwrap();
    w.invite(id).unwrap();
    w.egg_misses = GUARANTEE - 1;
    w.advance(START + 60, &c, false, false, 30, None);
    let trip = w.trips.first().unwrap();
    let (at, key) = (trip.returns + INCUBATION, trip.id);
    w.advance(at, &c, false, true, 30, None);
    store.save(&w)?;
    let mut bad = w.clone();
    bad.eggs.push(w.eggs[0].clone());
    assert!(store.save(&bad).is_err());
    let mut session = Session::open(store)?;
    let path = tmp.0.join("save.backup.json");
    fs::remove_file(&path)?;
    fs::create_dir(&path)?;
    assert!(session.change(|w, c| w.hatch(key, "小雪", c)).is_err());
    assert_eq!(session.world.eggs.len(), 1);
    assert_eq!(session.world.pets.len(), 1);
    assert_eq!(session.store.load()?.0.eggs[0].trip, key);
    Ok(())
}

#[test]
fn pixel_pack_works_without_models_even_with_a_saved_model_preference() -> io::Result<()> {
    let temp = Temp::new();
    let dir = temp.0.join("bulbasaur");
    let pixel = dir.join("pixel");
    write_animation_fixture(&pixel, false)?;
    fs::write(
        dir.join("asset.json"),
        r#"{"species":{"dex":1,"name":"测试","source":"local","sprite":"bulbasaur","activity":42,"sociability":50,"appetite":50}}"#,
    )?;
    let mut content = Content::default();
    assert!(content.load_hd(&temp.0).is_empty());
    let root = &content.hd["bulbasaur"];
    for prefer_pixel in [true, false] {
        assert!(AnimationSet::load_hd(root, prefer_pixel)?.pixel_art());
    }
    assert_eq!(
        AnimationSet::portrait(root)?.pixels,
        AnimationSet::portrait(&pixel)?.pixels
    );
    write_animation_fixture(&dir, true)?;
    assert!(!AnimationSet::load_hd(root, false)?.pixel_art());
    assert!(AnimationSet::load_hd(root, true)?.pixel_art());
    fs::write(pixel.join("walk.plf"), b"broken")?;
    assert!(!AnimationSet::load_hd(root, true)?.pixel_art());
    Ok(())
}

#[test]
fn hd_library_prefers_local_frames_and_keeps_fallbacks_on_corruption() -> io::Result<()> {
    let temp = Temp::new();
    let dir = temp.0.join("bulbasaur");
    write_animation_fixture(&dir, false)?;
    fs::write(
        dir.join("asset.json"),
        r#"{"species":{"dex":1,"name":"测试","source":"local","sprite":"bulbasaur","activity":42,"sociability":50,"appetite":50}}"#,
    )?;
    let mut content = Content::default();
    assert!(content.load_hd(&temp.0).is_empty());
    assert_eq!(content.species["bulbasaur"].name, "测试");
    assert_eq!(content.hd["bulbasaur"], dir);
    let images = AnimationSet::load(&dir)?;
    assert!(!images.has(Pose::Run));
    assert_eq!(
        images.frame(Pose::Run, 0, 0).pixels,
        images.frame(Pose::Walk, 0, 0).pixels
    );
    assert_eq!(
        images.frame(Pose::Groom, 0, 0).pixels,
        images.frame(Pose::Eat, 0, 0).pixels
    );
    fs::write(dir.join("walk.plf"), b"broken")?;
    let mut content = Content::default();
    assert_eq!(content.load_hd(&temp.0).len(), 1);
    assert!(!content.hd.contains_key("bulbasaur"));
    assert_eq!(content.species["bulbasaur"].name, "妙蛙种子");
    Ok(())
}

#[test]
fn hd_frames_keep_foot_anchor_and_alpha_during_bathing() {
    let animation = AnimationSet::original(false);
    let frame = animation.frame(Pose::Idle, 0, 0);
    for zoom in 2..=4 {
        let hd = frame.resize_hd(zoom * 100);
        assert_eq!(hd.anchor, (5 * zoom, 10 * zoom));
        let bath = crate::sprite::bath::render(&hd, 9, true, zoom);
        let origin = crate::sprite::bath::window_origin((0, 0), zoom, true);
        assert_eq!(
            (origin.0 + bath.anchor.0, origin.1 + bath.anchor.1),
            hd.anchor
        );
        assert!(bath
            .pixels
            .chunks_exact(4)
            .all(|p| p[..3].iter().all(|&c| c <= p[3])));
    }
}

#[test]
#[ignore = "requires a complete local HD library"]
fn all_hd_assets_load_through_the_runtime_decoder() -> io::Result<()> {
    let mut content = Content::default();
    let errors = content.load_hd(Path::new("private_assets/hd"));
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(content.hd.len(), 151);
    for (key, dir) in &content.hd {
        let images = AnimationSet::load(dir)?;
        let portrait = AnimationSet::portrait(dir)?;
        assert!(portrait.width.max(portrait.height) >= 90, "{key}");
        {
            let steps = AnimationSet::load(&dir.join("pixel"))?;
            assert!(steps.pixel_art() && !images.pixel_art());
            for action in Pose::ALL {
                assert!(steps.has(action));
                let (n, dirs) = steps.count(action);
                for i in 0..n {
                    for d in 0..dirs {
                        let (x, y, r, b) = steps.frame(action, d, i).visible_bounds;
                        assert!(r > x && b > y, "{key} {action:?} {i}");
                    }
                }
            }
            for action in [Pose::Walk, Pose::Run, Pose::Hop, Pose::Idle] {
                assert_eq!(steps.count(action).1, 8, "{key}");
            }
        }
        if matches!(key.as_str(), "squirtle" | "wartortle") {
            let frame = images.frame(Pose::Idle, 0, 0).resize_hd(60);
            let (_, top, _, bottom) = frame.visible_bounds;
            assert!((64..=75).contains(&(bottom - top)));
            for pose in [Pose::Walk, Pose::Run, Pose::Hop] {
                assert_eq!(images.count(pose).1, 8);
                assert_ne!(
                    images.frame(pose, 0, 0).pixels,
                    images.frame(pose, 4, 0).pixels
                );
            }
        }
        for pose in Pose::ALL {
            assert!(images.has(pose), "{key} {pose:?}");
            let (n, d) = images.count(pose);
            if matches!(pose, Pose::Walk | Pose::Idle | Pose::Hop | Pose::Run) {
                assert!(matches!(d, 2 | 8), "{key} {pose:?}");
            } else {
                assert_eq!(d, 1);
            }
            if matches!(pose, Pose::Walk | Pose::Run) {
                assert!(images.frame(pose, 0, 0).millis <= 35, "{key} {pose:?}");
            }
            if d == 2 {
                assert_eq!(
                    images.frame(pose, 2, 0).pixels,
                    images.frame(pose, 3, 0).pixels
                );
                assert_eq!(
                    images.frame(pose, 0, 0).pixels,
                    images.frame(pose, 6, 0).pixels
                );
            }
            assert!(n >= 8);
            let first = images.frame(pose, 0, 0);
            assert!(
                (1..n).any(|i| images.frame(pose, 0, i).pixels != first.pixels),
                "{key} {pose:?}"
            );
        }
    }
    Ok(())
}

#[test]
fn habits_learn_at_intervals_and_survive_reload() -> io::Result<()> {
    let (c, mut w, id) = family();
    let dir = Temp::new();
    let store = Store::open(&dir.0)?;
    for i in 0..3 {
        w.cursor = START + i * 65;
        w.remember_stop(id, 7, &c);
        w.remember_stop(id, 3, &c);
        w.care(id, Care::Pet, &c).unwrap();
    }
    w.visit_owner(id, &c);
    w.visit_owner(id, &c);
    store.save(&w)?;
    let p = store.load()?.0;
    assert_eq!(p.pet(id).unwrap().favorite_zone(), Some(7));
    assert_eq!(p.pet(id).unwrap().memory.corners[3], 0);
    assert!(p.pet(id).unwrap().habits().contains("等你"));
    assert!(p.diary.iter().any(|e| e.kind == "cozy_spot"));
    assert_eq!(
        p.diary
            .iter()
            .find(|e| e.kind == "visit_owner")
            .unwrap()
            .count,
        1
    );
    Ok(())
}

#[test]
fn autonomous_invites_obey_sleep_cooldowns_and_quarrels() {
    use crate::game::Together;
    let (c, mut w, a) = family();
    let b = w.adopt("团团", "sprout", &c).unwrap();
    for p in &mut w.pets {
        p.social = 100;
        p.stats.social = 100.;
        p.stats.energy = 90.;
    }
    for _ in 0..64 {
        if w.wants_company(a, b).is_some() {
            break;
        }
        w.cursor += 45;
    }
    assert!(matches!(w.wants_company(a, b), Some(Together::Play)));
    w.pets[1].activity = Activity::Sleep;
    assert!(w.wants_company(a, b).is_none());
    w.pets[1].activity = Activity::Idle;
    w.pets[1].stats.energy = 50.;
    assert!(matches!(w.wants_company(a, b), Some(Together::Rest)));
    w.quarrels.insert(format!("{a}:{b}"));
    assert!(w.wants_company(a, b).is_none());
    w.quarrels.clear();
    w.together(a, b, Together::Rest, &c).unwrap();
    w.pets.iter_mut().for_each(|p| p.activity = Activity::Idle);
    w.cursor += 181;
    assert!(w.wants_company(a, b).is_none());
}

#[test]
fn portions_are_reserved_refundable_and_extend_an_outing() -> io::Result<()> {
    let (c, mut w, id) = family();
    w.protect("berry", &c).unwrap();
    assert!(w.pack_portions(id, "berry", 3, &c).is_err());
    w.pack_portions(id, "berry", 2, &c).unwrap();
    assert_eq!(w.available("berry"), 0);
    assert!(w.pack_portions(id, "berry", 3, &c).is_err());
    assert_eq!(w.pets[0].bag.as_ref().unwrap().portions, 2);
    w.pack_meal(id, "berry", &c).unwrap();
    assert_eq!(w.quantity("berry"), 2);
    w.unpack(id).unwrap();
    w.protect("berry", &c).unwrap();
    assert_eq!(w.quantity("berry"), 3);
    let dir = Temp::new();
    let store = Store::open(&dir.0)?;
    let mut previous = 0;
    for portions in 1..=3 {
        let mut x = w.clone();
        x.pack_portions(id, "berry", portions, &c).unwrap();
        x.invite(id).unwrap();
        store.save(&x)?;
        let (mut x, _) = store.load()?;
        x.advance(
            x.pet(id).unwrap().bag.as_ref().unwrap().ready_at,
            &c,
            false,
            false,
            1800,
            None,
        );
        let t = x.trips.first().unwrap();
        assert_eq!(t.meals, portions);
        assert_eq!(x.quantity("berry"), 3 - u32::from(portions));
        assert!(t.returns - t.departed > previous);
        previous = t.returns - t.departed;
        assert!(x.pets[0].bag.is_none());
    }
    Ok(())
}

#[test]
fn shared_finds_vary_and_are_preserved_once_after_selling_and_reload() -> io::Result<()> {
    use std::collections::BTreeSet;
    let (c, mut base, id) = family();
    let other = base.adopt("毛毛", "sprout", &c).unwrap();
    let mut grades = BTreeSet::new();
    let mut counts = BTreeSet::new();
    let mut empty = 0;
    let mut checked_store = false;
    for offset in 0..400 {
        let mut w = base.clone();
        w.cursor += offset;
        w.pack_portions(id, "berry", 3, &c).unwrap();
        for t in w.pet(id).unwrap().bag.as_ref().unwrap().ready_at
            ..w.pet(id).unwrap().bag.as_ref().unwrap().ready_at + 45
        {
            w.advance(t, &c, false, false, 30, None);
            if !w.trips.is_empty() {
                break;
            }
        }
        let t = w.trips[0].clone();
        let haul = t.haul.clone().unwrap();
        let mut offline = w.clone();
        w.advance(t.returns, &c, false, false, 30, None);
        offline.advance(t.returns + 3600, &c, false, true, 30, None);
        assert_eq!(w.inventory, offline.inventory);
        assert_eq!(w.specimens.len(), haul.len());
        assert_eq!(
            w.inventory.values().sum::<u32>(),
            haul.iter().map(|f| f.count).sum::<u32>()
        );
        let notes = w
            .diary
            .iter()
            .filter(|e| e.kind == "trip")
            .collect::<Vec<_>>();
        assert_eq!(notes.len(), t.party.len());
        assert!(notes
            .iter()
            .all(|e| e.receipt.as_deref().unwrap().contains("树果 ×3")));
        if haul.is_empty() {
            empty += 1;
            if w.eggs.is_empty() {
                assert!(notes[0].receipt.as_ref().unwrap().contains("两手空空"));
            }
            continue;
        }
        let f = &haul[0];
        grades.insert(f.grade);
        counts.insert(f.count);
        assert_eq!(w.specimens[&f.key].total, f.count);
        if checked_store || t.party.len() != 2 || c.items[&f.key].sell == 0 {
            continue;
        }
        for (a, b) in [(id, other), (other, id)] {
            let e = notes.iter().find(|e| e.pet == a).unwrap();
            assert!(e
                .receipt
                .as_ref()
                .unwrap()
                .contains(&w.pet(b).unwrap().name));
        }
        let dir = Temp::new();
        let store = Store::open(&dir.0)?;
        w.trade(crate::game::Trade::Sell, &f.key, f.count, &c)
            .unwrap();
        store.save(&w)?;
        let (mut saved, _) = store.load()?;
        saved.advance(t.returns + 7200, &c, false, true, 30, None);
        assert_eq!(saved.quantity(&f.key), 0);
        assert_eq!(saved.specimens[&f.key].total, f.count);
        assert_eq!(saved.specimens[&f.key].best, f.grade);
        checked_store = true;
    }
    assert!(checked_store && empty > 0 && empty < 400);
    assert_eq!(grades.len(), 3);
    assert_eq!(counts.len(), 4);
    Ok(())
}

#[test]
fn v8_in_flight_keeps_its_promised_reward() -> io::Result<()> {
    let (c, mut w, id) = family();
    w.pack_meal(id, "berry", &c).unwrap();
    w.invite(id).unwrap();
    w.advance(
        w.pet(id).unwrap().bag.as_ref().unwrap().ready_at,
        &c,
        false,
        false,
        30,
        None,
    );
    let trip = w.trips.first().unwrap();
    let due = trip.returns;
    let key = trip.drawn.as_ref().unwrap().reward.clone();
    let mut json = legacy_world(&w);
    json["schema_version"] = 8.into();
    for k in ["portions", "specimens"] {
        json.as_object_mut().unwrap().remove(k);
    }
    for k in ["meals", "haul"] {
        json["trip"].as_object_mut().unwrap().remove(k);
    }
    let dir = Temp::new();
    let store = Store::open(&dir.0)?;
    fs::write(dir.0.join("save.json"), serde_json::to_vec(&json)?)?;
    let (mut w, _) = store.load()?;
    assert_eq!(w.trips.first().unwrap().returns, due);
    w.advance(due + 30, &c, false, true, 30, None);
    assert_eq!(w.inventory.values().sum::<u32>(), 4);
    assert!(w.quantity(&key) > 0);
    Ok(())
}

#[test]
fn v9_traveler_and_second_pet_can_take_separate_trips_across_restarts() -> io::Result<()> {
    let (c, mut w, a) = family();
    let b = w.adopt("二宝", "sprout", &c).unwrap();
    w.pack_portions(a, "berry", 2, &c).unwrap();
    w.invite(a).unwrap();
    w.advance(START + 10, &c, false, false, 1800, Some(b));
    let original = w.journey(a).unwrap().clone();
    let dir = Temp::new();
    fs::write(
        dir.0.join("save.json"),
        serde_json::to_vec(&legacy_world(&w))?,
    )?;
    let store = Store::open(&dir.0)?;
    let (mut w, recovered) = store.load()?;
    assert!(!recovered && w.away(a) && !w.away(b));
    assert!(w.pack_meal(a, "berry", &c).is_err());
    w.pack_meal(b, "berry", &c).unwrap();
    w.invite(b).unwrap();
    store.save(&w)?;
    let (mut w, _) = store.load()?;
    w.advance(START + 20, &c, false, false, 120, None);
    assert_eq!(w.trips.len(), 2);
    assert_eq!(w.journey(b).unwrap().party, vec![b]);
    assert_eq!(
        serde_json::json!(w.journey(a).unwrap()),
        serde_json::json!(original)
    );
    let early = w.journey(b).unwrap().returns;
    let late = original.returns;
    assert!(early < late);
    let mut invalid = w.clone();
    invalid.trips[1].party = invalid.trips[0].party.clone();
    assert!(store.save(&invalid).is_err());
    store.save(&w)?;
    let (mut offline, _) = store.load()?;
    offline.advance(late + 60, &c, false, true, 1800, None);
    w.advance(early, &c, false, true, 1800, None);
    assert!(w.away(a) && !w.away(b));
    assert_eq!(w.pet(b).unwrap().next_trip, early + 1800);
    assert!(w.pet(a).unwrap().next_trip < early);
    w.advance(late, &c, false, true, 1800, None);
    assert_eq!(w.inventory, offline.inventory);
    assert_eq!(w.egg_misses, offline.egg_misses);
    assert_eq!(serde_json::json!(w.eggs), serde_json::json!(offline.eggs));
    assert_eq!(
        serde_json::json!(w.specimens),
        serde_json::json!(offline.specimens)
    );
    store.save(&offline)?;
    let (mut done, _) = store.load()?;
    done.advance(late + 120, &c, false, true, 1800, None);
    assert!(done.trips.is_empty());
    assert_eq!(done.inventory, w.inventory);
    assert_eq!(
        done.diary
            .iter()
            .filter(|e| e.kind == "trip")
            .map(|e| e.pet)
            .collect::<Vec<_>>(),
        [b, a]
    );
    Ok(())
}

#[test]
fn bags_reserve_only_their_own_food_and_keep_independent_deadlines() -> io::Result<()> {
    let (c, mut w, a) = family();
    let b = w.adopt("二宝", "sprout", &c).unwrap();
    w.pack_portions(a, "berry", 2, &c).unwrap();
    w.pack_meal(b, "berry", &c).unwrap();
    let a_ready = w.pet(a).unwrap().bag.as_ref().unwrap().ready_at;
    assert_eq!(w.reserved("berry"), 3);
    assert!(w.pack_portions(b, "berry", 2, &c).is_err());
    w.unpack(b).unwrap();
    assert_eq!(w.available("berry"), 1);
    assert_eq!(w.pet(a).unwrap().bag.as_ref().unwrap().ready_at, a_ready);
    w.pack_meal(b, "berry", &c).unwrap();
    w.invite(b).unwrap();
    let dir = Temp::new();
    let store = Store::open(&dir.0)?;
    store.save(&w)?;
    let (mut w, _) = store.load()?;
    w.advance(START + 30, &c, false, false, 1800, Some(a));
    assert!(w.away(b) && !w.away(a));
    assert_eq!(w.reserved("berry"), 2);
    for t in START + 31..START + 90 {
        w.advance(t, &c, false, false, 1800, None);
        if w.away(a) {
            break;
        }
    }
    assert_eq!(w.trips.len(), 2);
    assert!(!w.journey(a).unwrap().invited_by_player);
    assert!(w.journey(b).unwrap().invited_by_player);
    assert_eq!(w.quantity("berry"), 0);
    Ok(())
}

#[test]
fn autonomous_partners_share_one_meal_and_never_join_twice() {
    let (c, mut base, a) = family();
    let b = base.adopt("二宝", "sprout", &c).unwrap();
    let mut paired = false;
    let mut separate = false;
    for offset in 0..200 {
        let mut w = base.clone();
        w.cursor += offset;
        w.pack_meal(a, "berry", &c).unwrap();
        w.pack_meal(b, "berry", &c).unwrap();
        w.advance(w.cursor + 30, &c, false, false, 1800, None);
        for t in w.cursor + 1..w.cursor + 61 {
            if w.away(a) && w.away(b) {
                break;
            }
            w.advance(t, &c, false, false, 1800, None);
        }
        assert!(w.away(a) && w.away(b));
        assert_eq!(w.trips.iter().map(|t| t.party.len()).sum::<usize>(), 2);
        assert_eq!(w.quantity("berry") as usize + w.trips.len(), 3);
        assert_eq!(w.reserved("berry"), 0);
        paired |= w.trips.len() == 1;
        separate |= w.trips.len() == 2;
    }
    assert!(paired && separate);
}

#[test]
fn v9_bag_keeps_its_invited_owner_and_only_returnees_rest() -> io::Result<()> {
    let (c, mut w, a) = family();
    let b = w.adopt("二宝", "sprout", &c).unwrap();
    w.pack_meal(a, "berry", &c).unwrap();
    w.invite(a).unwrap();
    w.advance(START + 10, &c, false, false, 60, Some(b));
    let back = w.journey(a).unwrap().returns;
    w.advance(back, &c, false, true, 60, Some(b));
    w.pack_portions(b, "berry", 2, &c).unwrap();
    w.invite(b).unwrap();
    let due = w.pet(b).unwrap().bag.as_ref().unwrap().ready_at;
    let tmp = Temp::new();
    fs::write(
        tmp.0.join("save.json"),
        serde_json::to_vec(&legacy_world(&w))?,
    )?;
    let store = Store::open(&tmp.0)?;
    let (mut restored, _) = store.load()?;
    assert_eq!(restored.pet(a).unwrap().next_trip, back + 1800);
    assert!(restored.pet(a).unwrap().bag.is_none());
    restored.advance(due, &c, false, false, 60, None);
    let trip = restored.journey(b).unwrap();
    assert!(trip.invited_by_player);
    assert_eq!(trip.meals, 2);
    assert!(!restored.away(a));
    Ok(())
}
