use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::OnceLock;

use log::error;
use regex::Regex;
use serde::Deserialize;
use strum_macros::Display;

use crate::character::normalize_character;
use crate::scanner::GenshinArtifactScanResult;

#[derive(Debug, Hash, Clone, PartialEq, Eq, Display)]
pub enum ArtifactStatName {
    HealingBonus,
    CriticalDamage,
    Critical,
    Atk,
    AtkPercentage,
    ElementalMastery,
    Recharge,
    HpPercentage,
    Hp,
    DefPercentage,
    Def,
    ElectroBonus,
    PyroBonus,
    HydroBonus,
    CryoBonus,
    AnemoBonus,
    GeoBonus,
    PhysicalBonus,
    DendroBonus,
}

#[derive(Debug, Hash, Clone, PartialEq, Eq, Display)]
pub enum ArtifactSlot {
    Flower,
    Feather,
    Sand,
    Goblet,
    Head,
}

/// 套装名改为 String 包装，不再用枚举。
/// 新增套装只需修改 artifact_names.json，无需编译。
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ArtifactSetName(pub String);

impl std::fmt::Display for ArtifactSetName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

#[derive(Debug, Clone)]
pub struct ArtifactStat {
    pub name: ArtifactStatName,
    pub value: f64,
}

#[derive(Debug, Hash, Clone, PartialEq, Eq)]
pub struct GenshinArtifact {
    pub set_name: ArtifactSetName,
    pub slot: ArtifactSlot,
    pub star: i32,
    pub lock: bool,
    pub level: i32,
    pub main_stat: ArtifactStat,
    pub sub_stat_1: Option<ArtifactStat>,
    pub sub_stat_2: Option<ArtifactStat>,
    pub sub_stat_3: Option<ArtifactStat>,
    pub sub_stat_4: Option<ArtifactStat>,
    pub equip: Option<String>,
}

impl Hash for ArtifactStat {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.name.hash(state);
        let v = (self.value * 1000.0) as i32;
        v.hash(state);
    }
}

impl PartialEq for ArtifactStat {
    fn eq(&self, other: &Self) -> bool {
        if self.name != other.name {
            return false;
        }

        let v1 = (self.value * 1000.0) as i32;
        let v2 = (other.value * 1000.0) as i32;

        v1 == v2
    }
}

impl Eq for ArtifactStat {}

impl ArtifactStatName {
    #[rustfmt::skip]
    pub fn from_zh_cn(name: &str, is_percentage: bool) -> Option<ArtifactStatName> {
        match name {
            "治疗加成" => Some(ArtifactStatName::HealingBonus),
            "暴击伤害" => Some(ArtifactStatName::CriticalDamage),
            "暴击率" => Some(ArtifactStatName::Critical),
            "攻击力" => if is_percentage { Some(ArtifactStatName::AtkPercentage) } else { Some(ArtifactStatName::Atk) },
            "元素精通" => Some(ArtifactStatName::ElementalMastery),
            "元素充能效率" => Some(ArtifactStatName::Recharge),
            "生命值" => if is_percentage { Some(ArtifactStatName::HpPercentage) } else { Some(ArtifactStatName::Hp) },
            "防御力" => if is_percentage { Some(ArtifactStatName::DefPercentage) } else { Some(ArtifactStatName::Def) },
            "雷元素伤害加成" => Some(ArtifactStatName::ElectroBonus),
            "火元素伤害加成" => Some(ArtifactStatName::PyroBonus),
            "水元素伤害加成" => Some(ArtifactStatName::HydroBonus),
            "冰元素伤害加成" => Some(ArtifactStatName::CryoBonus),
            "风元素伤害加成" => Some(ArtifactStatName::AnemoBonus),
            "岩元素伤害加成" => Some(ArtifactStatName::GeoBonus),
            "草元素伤害加成" => Some(ArtifactStatName::DendroBonus),
            "物理伤害加成" => Some(ArtifactStatName::PhysicalBonus),
            _ => None,
        }
    }
}

impl ArtifactStat {
    // e.g "生命值+4,123", "暴击率+10%"
    pub fn from_zh_cn_raw(s: &str) -> Option<ArtifactStat> {
        let temp: Vec<&str> = s.split('+').collect();
        if temp.len() != 2 {
            return None;
        }

        let is_percentage = temp[1].contains('%');
        let stat_name = match ArtifactStatName::from_zh_cn(temp[0], is_percentage) {
            Some(v) => v,
            None => return None,
        };

        let re = Regex::new("[%,]").unwrap();
        let mut value = match re.replace_all(temp[1], "").parse::<f64>() {
            Ok(v) => v,
            Err(_) => {
                error!("stat `{}` parse error", s);
                return None;
            },
        };
        if is_percentage {
            value /= 100.0;
        }

        Some(ArtifactStat {
            name: stat_name,
            value,
        })
    }
}

// --- JSON 动态加载 圣遗物名 → (套装, 部位) ---

#[derive(Deserialize)]
struct ArtifactNameEntry {
    set: String,
    slot: String,
}

static ARTIFACT_NAME_MAP: OnceLock<HashMap<String, (ArtifactSetName, ArtifactSlot)>> = OnceLock::new();

fn load_artifact_names() -> HashMap<String, (ArtifactSetName, ArtifactSlot)> {
    // 优先读取 exe 同目录下的 artifact_names.json，读不到用编译时内置的默认数据
    let json_str = std::fs::read_to_string("artifact_names.json")
        .unwrap_or_else(|_| include_str!("artifact_names.json").to_string());

    let entries: HashMap<String, ArtifactNameEntry> = serde_json::from_str(&json_str)
        .expect("Failed to parse artifact_names.json");

    entries
        .into_iter()
        .map(|(name, entry)| {
            let set = ArtifactSetName(entry.set);
            let slot = match entry.slot.as_str() {
                "Flower" => ArtifactSlot::Flower,
                "Feather" => ArtifactSlot::Feather,
                "Sand" => ArtifactSlot::Sand,
                "Goblet" => ArtifactSlot::Goblet,
                "Head" => ArtifactSlot::Head,
                other => panic!("Unknown slot '{}' in artifact_names.json", other),
            };
            (name, (set, slot))
        })
        .collect()
}

/// 根据 OCR 识别出的圣遗物个体名查套装和部位。
/// 运行时优先读外部 artifact_names.json，没有则用内置默认数据。
pub fn lookup_artifact_name(s: &str) -> Option<(ArtifactSetName, ArtifactSlot)> {
    let s = s.chars().filter(|c| !c.is_whitespace()).collect::<String>();
    let map = ARTIFACT_NAME_MAP.get_or_init(load_artifact_names);
    map.get(&s).cloned()
}

impl TryFrom<&GenshinArtifactScanResult> for GenshinArtifact {
    type Error = ();

    fn try_from(value: &GenshinArtifactScanResult) -> Result<Self, Self::Error> {
        let (set_name, slot) = lookup_artifact_name(&value.name).ok_or(())?;
        let star = value.star;
        let lock = value.lock;

        let main_stat = ArtifactStat::from_zh_cn_raw(
            (value.main_stat_name.clone() + "+" + value.main_stat_value.as_str()).as_str(),
        )
        .ok_or(())?;

        let sub1 = ArtifactStat::from_zh_cn_raw(&value.sub_stat[0]);
        let sub2 = ArtifactStat::from_zh_cn_raw(&value.sub_stat[1]);
        let sub3 = ArtifactStat::from_zh_cn_raw(&value.sub_stat[2]);
        let sub4 = ArtifactStat::from_zh_cn_raw(&value.sub_stat[3]);

        // 处理装备者字符串：去掉尾部的 "已装备"，再按外部/内置角色名表归一化
        // 角色名与 OCR 别名均可在 exe 同目录的 character_names.json 中增量配置
        let equip = value
            .equip
            .strip_suffix("已装备")
            .and_then(|stripped| normalize_character(stripped));

        Ok(GenshinArtifact {
            set_name,
            slot,
            star,
            lock,
            level: value.level,
            main_stat,
            sub_stat_1: sub1,
            sub_stat_2: sub2,
            sub_stat_3: sub3,
            sub_stat_4: sub4,
            equip,
        })
    }
}
