use serde::Deserialize;
use std::{collections::BTreeMap, fs, io, path::Path};

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct Species {
    pub name: String,
    pub source: String,
    pub sprite: String,
    pub activity: u8,
    pub sociability: u8,
    pub appetite: u8,
    pub evolution: Option<Evolution>,
    #[serde(default)]
    pub rare: bool,
    /// National Pokédex number. Species without one are listed after numbered ones.
    #[serde(default)]
    pub dex: Option<u16>,
    /// Evolution items: item key -> target species. Using the item evolves immediately.
    #[serde(default)]
    pub stones: BTreeMap<String, String>,
    /// `false` keeps legendary or event-only species out of the adoption list.
    #[serde(default = "yes")]
    pub adoptable: bool,
}

fn yes() -> bool {
    true
}

/// Upper bound on built-in plus pack species; enough for the whole first generation and more.
const MAX_SPECIES: usize = 200;

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct Evolution {
    pub into: String,
    pub experience: u32,
    pub bond: u8,
    #[serde(default)]
    pub journeys: u32,
    pub route: Option<crate::travel::Route>,
    pub encounter: Option<String>,
    pub hours: Option<[u8; 2]>,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct Item {
    pub name: String,
    pub meal: Option<u8>,
    pub travel: bool,
    #[serde(default)]
    pub growth: u32,
    pub stone: Option<Evolution>,
    pub sell: u32,
    pub buy: Option<u32>,
    pub rarity: String,
    #[serde(default)]
    pub wildlife_bias: u8,
    #[serde(default)]
    pub duration_bonus: u8,
    #[serde(default)]
    pub souvenir: bool,
    #[serde(default)]
    pub icon: String,
    #[serde(default)]
    pub note: String,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Recipe {
    pub ingredients: BTreeMap<String, u32>,
    pub hint: String,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Rates {
    pub satiety: f64,
    pub sleep: f64,
    pub idle_energy: f64,
    pub walk_energy: f64,
    pub cleanliness: f64,
    pub mood: f64,
    pub health: f64,
    pub bowel: f64,
    pub social: f64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Pack {
    version: u32,
    species: BTreeMap<String, Species>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Content {
    pub species: BTreeMap<String, Species>,
    pub items: BTreeMap<String, Item>,
    pub rates: Rates,
    pub recipes: BTreeMap<String, Recipe>,
    pub journal: BTreeMap<String, String>,
    pub furniture: BTreeMap<String, String>,
    /// Seconds east of UTC, set by the session. Tests keep UTC for stable text.
    #[serde(skip)]
    pub utc_offset: i64,
    #[serde(skip)]
    pub hd: BTreeMap<String, std::path::PathBuf>,
}

impl Default for Content {
    fn default() -> Self {
        let mut data = Self::core();
        data.add_companions();
        data
    }
}

impl Content {
    fn core() -> Self {
        serde_json::from_str(include_str!("../data/content.json")).expect("valid built-in content")
    }

    fn add_companions(&mut self) {
        let entries: BTreeMap<String, Species> =
            serde_json::from_str(include_str!("../data/companions.json"))
                .expect("valid companion data");
        for (id, species) in entries {
            self.species.entry(id).or_insert(species);
        }
    }
    pub fn with_packs(root: &Path) -> (Self, Vec<String>) {
        let (mut content, warnings) = Self::load_packs(root);
        content.add_companions();
        (content, warnings)
    }

    /// The optional local bake is separate from the player's packs and save data.
    pub fn load_hd(&mut self, root: &Path) -> Vec<String> {
        #[derive(Deserialize)]
        struct Entry {
            species: Species,
        }
        let mut warnings = Vec::new();
        let Ok(entries) = fs::read_dir(root) else {
            return warnings;
        };
        for entry in entries.filter_map(Result::ok) {
            let path = entry.path();
            let info = path.join("asset.json");
            if !info.is_file() {
                continue;
            }
            let id = entry.file_name().to_string_lossy().into_owned();
            let load = || -> io::Result<Species> {
                if fs::metadata(&info)?.len() > 16384 {
                    return Err(io::Error::other("清单过大"));
                }
                let Entry { species } = serde_json::from_slice(&fs::read(&info)?)?;
                if id != species.sprite
                    || !matches!(species.dex, Some(1..=151))
                    || species.name.is_empty()
                    || species
                        .activity
                        .max(species.sociability)
                        .max(species.appetite)
                        > 100
                    || (!self.species.contains_key(&id) && self.species.len() >= MAX_SPECIES)
                {
                    return Err(io::Error::other("物种信息无效或容量不足"));
                }
                crate::sprite::AnimationSet::check(&path).or_else(|model_error| {
                    if path.join("pixel").is_dir() {
                        crate::sprite::AnimationSet::check(&path.join("pixel"))
                    } else {
                        Err(model_error)
                    }
                })?;
                Ok(species)
            };
            match load() {
                Ok(species) => {
                    self.species.insert(id.clone(), species);
                    self.hd.insert(id, path);
                }
                Err(err) => warnings.push(format!("{id} 高清素材未载入：{err}")),
            }
        }
        for id in self.hd.keys() {
            if let Err(problem) = self.evolution_problem(id) {
                self.species.get_mut(id).unwrap().evolution = None;
                warnings.push(format!("{id} 进化条件未启用：{problem}"));
            }
        }
        warnings
    }

    fn load_packs(root: &Path) -> (Self, Vec<String>) {
        let mut content = Self::core();
        let mut warnings = Vec::new();
        let paths = match fs::read_dir(root) {
            Ok(entries) => entries
                .filter_map(Result::ok)
                .map(|e| e.path())
                .collect::<Vec<_>>(),
            Err(e) if e.kind() == io::ErrorKind::NotFound => return (content, warnings),
            Err(e) => return (content, vec![format!("{}: {e}", root.display())]),
        };
        let mut paths = paths;
        paths.sort();
        // Phase 1: each manifest is accepted or rejected as a whole on its own fields and art.
        let mut added = Vec::new();
        for path in paths
            .into_iter()
            .filter(|p| p.extension().is_some_and(|e| e == "json"))
        {
            let result = (|| -> Result<Vec<String>, Box<dyn std::error::Error>> {
                if fs::metadata(&path)?.len() > 128 * 1024 {
                    return Err("资源包清单超过 128 KiB".into());
                }
                let pack: Pack = serde_json::from_slice(&fs::read(&path)?)?;
                if pack.version != 1 {
                    return Err(format!("不支持资源包版本 {}", pack.version).into());
                }
                if pack.species.is_empty()
                    || content.species.len() + pack.species.len() > MAX_SPECIES
                {
                    return Err("物种数量超出范围".into());
                }
                for (id, species) in &pack.species {
                    let valid_id = |s: &str| {
                        !s.is_empty()
                            && s.len() <= 32
                            && s.bytes()
                                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
                    };
                    if !valid_id(id)
                        || !valid_id(&species.sprite)
                        || content.species.contains_key(id)
                        || species.name.trim().is_empty()
                        || species.name.chars().count() > 32
                        || species.source.trim().is_empty()
                        || species.activity > 100
                        || species.sociability > 100
                        || species.appetite > 100
                        || species.dex.is_some_and(|n| n == 0 || n > 1025)
                        || species.stones.len() > 8
                    {
                        return Err(format!("物种 {id} 有无效字段或重复 ID").into());
                    }
                    crate::sprite::AnimationSet::check(&root.join(&species.sprite))?;
                }
                let ids = pack.species.keys().cloned().collect();
                content.species.extend(pack.species);
                Ok(ids)
            })();
            match result {
                Ok(ids) => added.extend(ids),
                Err(e) => warnings.push(format!("{}: {e}", path.display())),
            }
        }
        // Phase 2: evolutions may point into other packs, so they are checked after loading
        // everything. A missing or invalid target only drops that rule, not the species.
        for id in added {
            if let Err(reason) = content.evolution_problem(&id) {
                content.species.get_mut(&id).unwrap().evolution = None;
                warnings.push(format!("物种 {id} 的进化条件未启用：{reason}"));
            }
            let stones = std::mem::take(&mut content.species.get_mut(&id).unwrap().stones);
            let mut kept = BTreeMap::new();
            for (item, into) in stones {
                if !content.items.contains_key(&item)
                    || !content.species.contains_key(&into)
                    || into == id
                {
                    warnings.push(format!(
                        "物种 {id} 的进化道具 {item} → {into} 未启用：物品或目标物种不可用"
                    ));
                } else {
                    kept.insert(item, into);
                }
            }
            content.species.get_mut(&id).unwrap().stones = kept;
        }
        (content, warnings)
    }

    fn evolution_problem(&self, id: &str) -> Result<(), String> {
        let mut seen = vec![id];
        let mut next = self.species[id].evolution.as_ref();
        while let Some(rule) = next {
            let bad_time = rule.hours.is_some_and(|[a, b]| a > 23 || b > 23 || a == b);
            let bad_event = rule.encounter.as_ref().is_some_and(|key| {
                !crate::travel::Route::all().any(|r| {
                    let d = r.data();
                    d.sunny.iter().chain(&d.rain).any(|e| &e.note == key)
                })
            });
            if bad_time
                || bad_event
                || rule.experience == 0
                || rule.bond > 100
                || seen.contains(&rule.into.as_str())
            {
                return Err("条件无效或含循环".into());
            }
            seen.push(&rule.into);
            let target = self
                .species
                .get(&rule.into)
                .ok_or_else(|| format!("找不到进化物种 {}", rule.into))?;
            next = target.evolution.as_ref();
        }
        Ok(())
    }

    /// Species in Pokédex order: national number first, then originals by ID.
    pub fn dex_order(&self) -> Vec<(&String, &Species)> {
        let mut list: Vec<_> = self.species.iter().collect();
        list.sort_by_key(|(id, s)| (s.dex.unwrap_or(u16::MAX), (*id).clone()));
        list
    }

    /// Whether some species can evolve into `id` (by growth, stone or evolution item).
    pub fn is_evolved_form(&self, id: &str) -> bool {
        self.species.values().any(|s| {
            s.evolution.as_ref().is_some_and(|e| e.into == id) || s.stones.values().any(|t| t == id)
        }) || self
            .items
            .values()
            .any(|i| i.stone.as_ref().is_some_and(|e| e.into == id))
    }

    /// Target species when `species` uses evolution item `item`.
    pub fn stone_target(&self, species: &str, item: &str) -> Option<&str> {
        self.species
            .get(species)?
            .stones
            .get(item)
            .map(String::as_str)
    }

    /// Items the player can put on the house shelf, in display order.
    pub fn souvenirs(&self) -> impl Iterator<Item = (&String, &Item)> {
        self.items.iter().filter(|(_, item)| item.souvenir)
    }

    pub fn loot_label(&self, key: &str, count: u32) -> String {
        let Some(item) = self.items.get(key) else {
            return format!("{key} ×{count}");
        };
        let mut uses = Vec::new();
        if item.meal.is_some() {
            uses.push("喂食");
        }
        if item.travel {
            uses.push("装包");
        }
        if self
            .recipes
            .values()
            .any(|r| r.ingredients.contains_key(key))
        {
            uses.push("制作");
        }
        if item.souvenir {
            uses.push("展示");
        }
        if item.sell > 0 {
            uses.push("出售");
        }
        if item.stone.is_some()
            || item.growth > 0
            || self.species.values().any(|s| s.stones.contains_key(key))
        {
            uses.push("成长");
        }
        format!(
            "{} ×{count} · {} · {}",
            item.name,
            item.rarity,
            uses.join("、")
        )
    }

    pub fn entry(&self, key: &str, name: &str, place: &str, at: i64) -> String {
        let template = self
            .journal
            .get(key)
            .map(String::as_str)
            .unwrap_or("{name} 在{place}留下了一段回忆。");
        // Template values are inserted as literals rather than evaluated again.
        template
            .split_inclusive('}')
            .fold(String::new(), |mut output, part| {
                if let Some((prefix, field)) = part.rsplit_once('{') {
                    match field {
                        "name}" => {
                            output.push_str(prefix);
                            output.push_str(name);
                        }
                        "time}" => {
                            output.push_str(prefix);
                            output.push_str(&crate::clock::time(at, self.utc_offset));
                        }
                        "place}" => {
                            output.push_str(prefix);
                            output.push_str(place);
                        }
                        _ => output.push_str(part),
                    }
                } else {
                    output.push_str(part);
                }
                output
            })
    }
}
