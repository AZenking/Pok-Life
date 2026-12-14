use super::*;

pub(crate) const MAX_MEALS: u8 = 3;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct Find {
    pub key: String,
    pub count: u32,
    pub grade: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Specimen {
    pub first: i64,
    pub total: u32,
    pub best: u8,
}

#[cfg(any(windows, test))]
pub(crate) fn quality(grade: u8) -> &'static str {
    match grade {
        3 => "珍品",
        2 => "优良",
        _ => "普通",
    }
}

// Each decision uses its own stream, including the egg roll in eggs.rs.
// A whole party shares one bag and one haul.
#[cfg(any(windows, test))]
pub(super) fn draw(seed: u64, meals: u8, paired: bool, item: &str) -> Vec<Find> {
    let extra = u64::from(meals - 1);
    let friend = u64::from(paired);
    if mix(seed ^ 0x67696674) % 100 >= 70 + extra * 7 + friend * 6 {
        return Vec::new();
    }
    let roll = mix(seed ^ 0x73746172) % 100;
    let grade = if roll < 5 + extra * 3 + friend * 3 {
        3
    } else if roll < 30 + extra * 5 + friend * 5 {
        2
    } else {
        1
    };
    let count = 1 + (mix(seed ^ 0x6e756d) % (2 + extra + friend).min(4)) as u32;
    let mut finds = vec![Find {
        key: item.into(),
        count,
        grade,
    }];
    if item != "berry" && mix(seed ^ 0x62657272) % 100 < 50 {
        finds.push(Find {
            key: "berry".into(),
            count: 1,
            grade: 1,
        });
    }
    finds
}

#[cfg(any(windows, test))]
pub(super) fn legacy(key: &str) -> Vec<Find> {
    let mut result = vec![Find {
        key: key.into(),
        count: 1,
        grade: 1,
    }];
    if key == "berry" {
        result[0].count = 2;
    } else {
        result.push(Find {
            key: "berry".into(),
            count: 1,
            grade: 1,
        });
    }
    result
}

#[cfg(any(windows, test))]
impl World {
    pub(super) fn collect(&mut self, finds: &[Find], trip: &Trip, c: &Content) -> Vec<String> {
        let mut lines = Vec::new();
        for f in finds {
            let first = !self.specimens.contains_key(&f.key);
            let entry = self.specimens.entry(f.key.clone()).or_insert(Specimen {
                first: trip.returns,
                total: 0,
                best: 0,
            });
            let improved = !first && f.grade > entry.best;
            entry.total = entry.total.saturating_add(f.count);
            entry.best = entry.best.max(f.grade);
            let room = 1_000_000u32.saturating_sub(self.quantity(&f.key) + self.reserved(&f.key));
            let count = f.count.min(room);
            self.receive(&f.key, count, trip.destination.name(), trip.returns);
            let mark = if first {
                " · 初次收藏"
            } else if improved {
                " · 最佳品质"
            } else {
                ""
            };
            let full = if count < f.count {
                " · 背包已满"
            } else {
                ""
            };
            lines.push(format!(
                "{} · {}{mark}{full}",
                quality(f.grade),
                c.loot_label(&f.key, count)
            ));
        }
        lines
    }

    pub(super) fn travel_story(
        &self,
        trip: &Trip,
        pet: &Pet,
        body: &str,
        minutes: i64,
        collected: &[String],
        egg: bool,
        c: &Content,
    ) -> (String, String) {
        let place = trip.destination.name();
        let partner = trip
            .party
            .iter()
            .find(|&&id| id != pet.id)
            .and_then(|&id| self.pet(id).ok());
        let company =
            partner.map_or_else(|| "独自出发".to_owned(), |p| format!("和{}同行", p.name));
        let title = format!("{company} · {place} · {minutes}分钟");
        let food = c
            .items
            .get(&trip.supply)
            .map_or(trip.supply.as_str(), |i| i.name.as_str());
        let encounter = c.entry(&trip.encounter().note, "我", place, trip.checkpoint(1));
        let endings = if partner.is_some() {
            [
                "回来的路上，我们轮流背行囊。",
                "我们约好，下次还要一起出来。",
                "我们坐在路边，把最后一口点心分成了两半。",
            ]
        } else if trip.rainy {
            [
                "雨停了，脚下的水洼映出了云。",
                "屋檐下的雨滴一颗一颗，数着数着就放晴了。",
                "我顶着一片大叶子，听了一路的雨。",
            ]
        } else if pet.curiosity() > 65 {
            [
                "沿着脚印多走了一小段，差点忘了时间。",
                "有只波波从头顶飞过，我跟着它的影子跑了一会儿。",
                "回家的路上，我还惦记着草丛里那阵沙沙声。",
            ]
        } else {
            [
                "找了片树荫，慢慢吃完了带来的点心。",
                "太阳暖洋洋的，我打了个盹才往家走。",
                "回到熟悉的小路上，脚步都轻了。",
            ]
        };
        let mood = endings[(mix(trip.seed ^ pet.id) % 3) as usize];
        let mut lines = vec![
            format!("{food} ×{} · {company}", trip.meals),
            encounter,
            mood.to_owned(),
            String::new(),
        ];
        if collected.is_empty() && !egg {
            lines.push("这次两手空空，倒是记住了回家的小路。".into());
        } else {
            lines.extend_from_slice(collected);
        }
        if egg {
            lines.push("旅行蛋 ×1 · 去小屋的孵蛋屋看看".into());
        }
        let summary = if egg {
            "带回了一枚旅行蛋！"
        } else if collected.is_empty() {
            "这次只带回了故事。"
        } else {
            "收获已记进探索收藏。"
        };
        (
            format!("{title}\n{body}\n{summary}"),
            format!(
                "{} · {place} · {minutes}分钟\n{}",
                trip.destination.data().region,
                lines.join("\n")
            ),
        )
    }
}
