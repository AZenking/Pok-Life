use crate::game::{valid_mess_limit, valid_pet_limit, World, SAVE_VERSION};
#[cfg(any(windows, test))]
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    fs::{self, File, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

const MAX_SAVE: u64 = 16 * 1024 * 1024;

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
#[cfg(any(windows, test))]
pub(crate) struct Settings {
    pub scale: i32,
    pub model_species: BTreeSet<String>,
    pub range: i32,
    pub topmost: bool,
    pub approach: bool,
    pub bubbles: bool,
    pub desktop_play: bool,
    pub herbal: bool,
    pub hide_fullscreen: bool,
    pub hidden: bool,
    pub focus: bool,
    pub silent: bool,
    pub weather: bool,
    pub paused: bool,
    pub hidden_apps: Vec<String>,
    pub visible_pets: usize,
    pub position: Option<(i32, i32)>,
    pub theme: String,
}

#[cfg(any(windows, test))]
impl Default for Settings {
    fn default() -> Self {
        Self {
            scale: 3,
            model_species: BTreeSet::new(),
            range: 0,
            topmost: true,
            approach: true,
            bubbles: true,
            desktop_play: true,
            herbal: false,
            hide_fullscreen: true,
            hidden: false,
            focus: false,
            silent: true,
            weather: false,
            paused: false,
            hidden_apps: Vec::new(),
            visible_pets: 2,
            position: None,
            theme: crate::theme::DEFAULT.into(),
        }
    }
}

#[cfg(any(windows, test))]
impl Settings {
    pub fn size_label(&self) -> &'static str {
        match self.scale {
            2 => "小",
            3 => "标准",
            _ => "大",
        }
    }

    pub fn range_label(&self) -> String {
        if self.range == 0 {
            "整屏".into()
        } else {
            format!("{} px", self.range)
        }
    }
}

pub(crate) fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

pub(crate) struct Store {
    pub root: PathBuf,
    _lock: File,
}

impl Store {
    pub fn open(root: &Path) -> io::Result<Self> {
        fs::create_dir_all(root)?;
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(root.join("writer.lock"))?;
        match file.try_lock() {
            Ok(()) => Ok(Self {
                root: root.to_owned(),
                _lock: file,
            }),
            Err(std::fs::TryLockError::WouldBlock) => Err(io::Error::new(
                io::ErrorKind::WouldBlock,
                "PokéLife is already running",
            )),
            Err(std::fs::TryLockError::Error(e)) => Err(e),
        }
    }

    pub fn load(&self) -> io::Result<(World, bool)> {
        match read_world(&self.root.join("save.json")) {
            Ok(world) => return Ok((world, false)),
            Err(e) if !recoverable(&e) => return Err(e),
            Err(primary) => match read_world(&self.root.join("save.backup.json")) {
                Ok(world) => {
                    // Keep the damaged original for diagnosis before making the backup live.
                    if primary.kind() != io::ErrorKind::NotFound {
                        let damaged = self.root.join(format!("save.damaged-{}.json", now()));
                        if !damaged.exists() {
                            fs::copy(self.root.join("save.json"), damaged)?;
                        }
                    }
                    atomic(&self.root.join("save.json"), &encode(&world)?)?;
                    Ok((world, true))
                }
                Err(e)
                    if e.kind() == io::ErrorKind::NotFound
                        && primary.kind() == io::ErrorKind::NotFound =>
                {
                    Ok((World::new(now()), false))
                }
                Err(e) if !recoverable(&e) => Err(e),
                Err(_) => Err(invalid(
                    "主档和备份都无法读取，文件已保留。可用 --restore 导入有效的备份。",
                )),
            },
        }
    }

    pub fn save(&self, world: &World) -> io::Result<()> {
        let bytes = encode(world)?;
        let path = self.root.join("save.json");
        match read_world(&path) {
            Ok(old) => atomic(&self.root.join("save.backup.json"), &encode(&old)?)?,
            Err(e) if recoverable(&e) => {}
            Err(e) => return Err(e),
        }
        atomic(&path, &bytes)
    }

    pub fn export(&self, to: &Path, world: &World) -> io::Result<()> {
        write_snapshot(to, &encode(world)?, false)
    }

    pub fn restore(&self, from: &Path) -> io::Result<World> {
        let world = read_world(from)?;
        self.save(&world)?;
        Ok(world)
    }

    #[cfg(any(windows, test))]
    pub fn settings(&self) -> io::Result<Settings> {
        let path = self.root.join("settings.json");
        let mut settings: Settings = match fs::read(path) {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(invalid)?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Settings::default()),
            Err(e) => return Err(e),
        };
        settings.scale = settings.scale.clamp(2, 4);
        if settings.range != 0 {
            settings.range = settings.range.clamp(80, 1500);
        }
        settings.visible_pets = settings.visible_pets.min(valid_pet_limit());
        settings.position = settings
            .position
            .filter(|(x, y)| x.unsigned_abs() <= 1_000_000 && y.unsigned_abs() <= 1_000_000);
        Ok(settings)
    }

    #[cfg(any(windows, test))]
    pub fn save_settings(&self, settings: &Settings) -> io::Result<()> {
        atomic(
            &self.root.join("settings.json"),
            &serde_json::to_vec_pretty(settings).map_err(invalid)?,
        )
    }
}

fn recoverable(e: &io::Error) -> bool {
    matches!(
        e.kind(),
        io::ErrorKind::NotFound | io::ErrorKind::InvalidData
    )
}

fn invalid(reason: impl ToString) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, reason.to_string())
}

fn encode(world: &World) -> io::Result<Vec<u8>> {
    validate(world)?;
    let bytes = serde_json::to_vec_pretty(world).map_err(invalid)?;
    if bytes.len() as u64 > MAX_SAVE {
        return Err(invalid("存档超过 16 MiB"));
    }
    Ok(bytes)
}

fn read_world(path: &Path) -> io::Result<World> {
    if fs::metadata(path)?.len() > MAX_SAVE {
        return Err(invalid("存档超过 16 MiB"));
    }
    decode(&fs::read(path)?)
}

// Through v9 a household had exactly one bag and at most one active journey.
fn migrate_travel(value: &mut serde_json::Value, ver: u64) -> io::Result<()> {
    use serde_json::json;
    let trip = value["trip"].take();
    let food = value["packed"].take();
    let invited = value["invited"].take();
    let portions = if ver < 9 {
        json!(1)
    } else {
        value.get("portions").cloned().unwrap_or(json!(1))
    };
    let ready_at = value.get("ready_at").cloned().unwrap_or(json!(0));
    let cooldown = value["next_trip"]
        .as_i64()
        .ok_or_else(|| invalid("缺少旅行时间"))?;
    if !(0..=253_402_300_799).contains(&cooldown)
        || (!food.is_null() && !trip.is_null())
        || (food.is_null() && (!invited.is_null() || portions != 1))
    {
        return Err(invalid("旧存档的行囊或旅行时间不合法"));
    }
    value["trips"] = if trip.is_null() {
        json!([])
    } else {
        json!([trip])
    };
    let returned: BTreeSet<_> = value["diary"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|e| e["kind"] == "trip" && e["at"].as_i64() == Some(cooldown - 1800))
        .filter_map(|e| e["pet"].as_u64())
        .collect();
    let pets = value["pets"]
        .as_array_mut()
        .ok_or_else(|| invalid("缺少宠物资料"))?;
    for pet in pets.iter_mut() {
        if !pet.is_object() {
            return Err(invalid("旧存档的宠物资料不合法"));
        }
        pet["next_trip"] = json!(
            if pet["id"].as_u64().is_some_and(|id| returned.contains(&id)) {
                cooldown
            } else {
                0
            }
        );
        pet["bag"] = json!(null);
    }
    if !food.is_null() {
        let owner = pets
            .iter_mut()
            .find(|p| invited.is_null() || p["id"] == invited)
            .ok_or_else(|| invalid("旧行囊找不到对应的伙伴"))?;
        owner["bag"] = json!({"food": food, "portions": portions, "ready_at": ready_at, "invited": !invited.is_null()});
    }
    Ok(())
}

fn decode(bytes: &[u8]) -> io::Result<World> {
    let mut value: serde_json::Value = serde_json::from_slice(bytes).map_err(invalid)?;
    let ver = value
        .get("schema_version")
        .and_then(serde_json::Value::as_u64)
        .ok_or_else(|| invalid("存档缺少版本号"))?;
    if ver > u64::from(SAVE_VERSION) || ver == 0 {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            format!("不支持的存档版本 {ver}"),
        ));
    }
    if ver == 1 {
        let root = value
            .as_object_mut()
            .ok_or_else(|| invalid("无效的存档对象"))?;
        for (field, default) in [
            ("relationships", serde_json::json!({})),
            ("display_case", serde_json::Value::Null),
        ] {
            root.entry(field).or_insert(default);
        }
    }
    if ver < 10 {
        migrate_travel(&mut value, ver)?;
    }
    if ver < u64::from(SAVE_VERSION) {
        value["schema_version"] = serde_json::json!(SAVE_VERSION);
    }
    let mut world: World = serde_json::from_value(value).map_err(invalid)?;
    if ver < 9 {
        for trip in &mut world.trips {
            trip.haul = None;
            trip.meals = 1;
        }
    }
    if ver < 4 {
        use crate::travel::Route;
        for route in [Route::Meadow, Route::Creek] {
            if world
                .diary
                .iter()
                .any(|entry| entry.kind == "trip" && entry.place == route.name())
            {
                world.visited.insert(route);
            }
        }
    }
    if ver < 5 {
        for trip in &mut world.trips {
            trip.drawn = None;
        }
        for pet in &mut world.pets {
            pet.journeys = world
                .diary
                .iter()
                .filter(|e| e.pet == pet.id && e.kind == "trip")
                .count() as u32;
        }
    }
    if ver < 7 {
        for pet in &mut world.pets {
            for e in world.diary.iter().filter(|e| e.pet == pet.id) {
                if crate::travel::Route::all().any(|r| {
                    let d = r.data();
                    d.sunny
                        .iter()
                        .chain(&d.rain)
                        .any(|event| event.note == e.kind)
                }) && world.trips.iter().all(|t| e.at < t.departed)
                {
                    pet.memory.encounters.insert(e.kind.clone());
                }
                if e.kind == "trip" {
                    if let Some(route) = crate::travel::Route::all().find(|r| r.name() == e.place) {
                        let count = pet.memory.visits.entry(route).or_default();
                        *count = count.saturating_add(1);
                    }
                }
            }
        }
    }
    if ver < 6 {
        for key in world
            .inventory
            .keys()
            .chain(
                world
                    .pets
                    .iter()
                    .filter_map(|p| p.bag.as_ref().map(|b| &b.food)),
            )
            .chain(world.display_case.iter())
        {
            world
                .discoveries
                .entry(key.clone())
                .or_insert_with(|| crate::game::Discovery {
                    place: "旧背包记录".into(),
                    at: None,
                });
        }
    }
    validate(&world)?;
    Ok(world)
}

fn validate(w: &World) -> io::Result<()> {
    let ids = w.pets.iter().map(|p| p.id).collect::<BTreeSet<_>>();
    let mess = w.mess.iter().copied().collect::<BTreeSet<_>>();
    let time = |t: i64| (0..=253_402_300_799).contains(&t);
    if w.schema_version != SAVE_VERSION
        || !time(w.cursor)
        || w.trips.len() > w.pets.len()
        || w.specimens
            .values()
            .any(|f| !time(f.first) || f.total == 0 || !(1..=3).contains(&f.best))
        || w.pets.len() + w.eggs.len() > valid_pet_limit()
        || w.eggs.len() > crate::game::eggs::CAPACITY
        || w.egg_misses >= crate::game::eggs::GUARANTEE
        || w.eggs.iter().enumerate().any(|(i, e)| {
            !time(e.found_at)
                || e.found_at > w.cursor
                || e.trip == 0
                || e.trip > w.serial
                || !ids.contains(&e.finder)
                || ids.contains(&e.trip)
                || w.trips.iter().any(|t| t.id == e.trip)
                || w.eggs[..i].iter().any(|other| other.trip == e.trip)
                || !crate::game::eggs::eligible(&e.species)
        })
        || w.mess.len() > valid_mess_limit()
        || ids.len() != w.pets.len()
        || mess.len() != w.mess.len()
        || !ids.is_disjoint(&mess)
        || w.serial > u64::MAX - u32::MAX as u64
        || w.environmental_cleanliness > 100
        || ids
            .iter()
            .chain(mess.iter())
            .any(|id| *id == 0 || *id > w.serial)
        || w.protected
            .iter()
            .any(|key| w.inventory.get(key).copied().unwrap_or(0) == 0)
        || w.discoveries
            .values()
            .any(|d| d.at.is_some_and(|at| !time(at)))
        || w.inventory.values().any(|n| *n > 1_000_000)
    {
        return Err(invalid("存档中的时间、编号或数量不合法"));
    }
    if w.pets.iter().any(|p| {
        let s = &p.stats;
        [
            s.satiety,
            s.energy,
            s.cleanliness,
            s.mood,
            s.health,
            s.bowel,
            s.social,
        ]
        .iter()
        .any(|n| !(0.0..=100.0).contains(n))
            || !(-100.0..=100.0).contains(&p.emotion)
            || [p.active, p.social, p.appetite, p.bond]
                .iter()
                .any(|n| *n > 100)
            || p.name.trim().is_empty()
            || p.name.chars().count() > 24
            || p.name.chars().any(char::is_control)
            || !time(p.until)
            || !time(p.last_pet)
            || p.memory.trust > 100
            || [
                p.memory.last_care,
                p.memory.last_drink,
                p.memory.last_sighting,
                p.memory.last_attention,
                p.memory.last_social,
                p.memory.next_routine,
            ]
            .into_iter()
            .any(|at| !time(at))
    }) {
        return Err(invalid("存档中的宠物资料不合法"));
    }
    if w.diary
        .iter()
        .any(|entry| !time(entry.at) || entry.count == 0 || !ids.contains(&entry.pet))
        || w.dex.values().any(|entry| !time(entry.first_seen))
    {
        return Err(invalid("存档中的日记或图鉴不合法"));
    }
    let mut trip_ids = BTreeSet::new();
    let mut away = BTreeSet::new();
    for t in &w.trips {
        let party = t.party.iter().copied().collect::<BTreeSet<_>>();
        if !trip_ids.insert(t.id)
            || ids.contains(&t.id)
            || mess.contains(&t.id)
            || !party.is_disjoint(&away)
            || t.id == 0
            || t.notes_written > 3
            || !(1..=crate::game::MAX_MEALS).contains(&t.meals)
            || t.haul.as_ref().is_some_and(|v| {
                v.len() > 2
                    || v.iter().any(|f| {
                        f.key.is_empty()
                            || !(1..=4).contains(&f.count)
                            || !(1..=3).contains(&f.grade)
                    })
            })
            || t.id > w.serial
            || party.is_empty()
            || party.len() > 2
            || party.len() < t.party.len()
            || !party.is_subset(&ids)
            || !time(t.departed)
            || !time(t.returns)
            || t.returns <= t.departed
        {
            return Err(invalid("无效的旅行记录"));
        }
        away.extend(party);
    }
    let mut reserved = std::collections::BTreeMap::new();
    for pet in &w.pets {
        if !time(pet.next_trip) {
            return Err(invalid("无效的休息时间"));
        }
        if let Some(bag) = &pet.bag {
            if away.contains(&pet.id)
                || !time(bag.ready_at)
                || bag.food.is_empty()
                || !(1..=crate::game::MAX_MEALS).contains(&bag.portions)
            {
                return Err(invalid("无效的个人行囊"));
            }
            let total = reserved
                .entry(&bag.food)
                .or_insert_with(|| w.inventory.get(&bag.food).copied().unwrap_or(0));
            *total += u32::from(bag.portions);
            if *total > 1_000_000 {
                return Err(invalid("撤回行囊后超过背包容量"));
            }
        }
    }
    Ok(())
}

fn atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    write_snapshot(path, bytes, true)
}

fn write_snapshot(path: &Path, bytes: &[u8], overwrite: bool) -> io::Result<()> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let name = path.file_name().ok_or_else(|| invalid("缺少文件名"))?;
    let (temp, mut output) = loop {
        let temp = parent.join(format!(
            ".{}.{}.{}.tmp",
            name.to_string_lossy(),
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        match OpenOptions::new().write(true).create_new(true).open(&temp) {
            Ok(output) => break (temp, output),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    };
    let result = (|| {
        output.write_all(bytes)?;
        output.sync_all()?;
        drop(output);
        install(&temp, path, overwrite)?;
        #[cfg(unix)]
        {
            let _ = File::open(parent).and_then(|dir| dir.sync_all());
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

#[cfg(not(windows))]
fn install(from: &Path, to: &Path, overwrite: bool) -> io::Result<()> {
    if overwrite {
        fs::rename(from, to)
    } else {
        fs::hard_link(from, to)?;
        let _ = fs::remove_file(from);
        Ok(())
    }
}

#[cfg(windows)]
fn install(from: &Path, to: &Path, overwrite: bool) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{
        MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
    };
    let wide = |p: &Path| {
        p.as_os_str()
            .encode_wide()
            .chain(Some(0))
            .collect::<Vec<_>>()
    };
    if unsafe {
        MoveFileExW(
            wide(from).as_ptr(),
            wide(to).as_ptr(),
            MOVEFILE_WRITE_THROUGH
                | if overwrite {
                    MOVEFILE_REPLACE_EXISTING
                } else {
                    0
                },
        )
    } == 0
    {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}
