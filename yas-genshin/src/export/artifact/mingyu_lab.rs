use serde::ser::{Serialize, SerializeMap, Serializer};

use crate::artifact::{
    ArtifactSetName, ArtifactSlot, ArtifactStat, ArtifactStatName, GenshinArtifact,
};

struct MingyuLabArtifact<'a> {
    artifact: &'a GenshinArtifact,
}

impl<'a> Serialize for MingyuLabArtifact<'a> {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let extract_stat_name = |maybe_stat: &Option<ArtifactStat>| match maybe_stat {
            None => "flatATK",
            Some(stat) => stat.name.to_mingyu_lab(),
        };

        let extract_stat_value = |maybe_stat: &Option<ArtifactStat>| match maybe_stat {
            None => 0.0,
            Some(stat) => match stat.name {
                ArtifactStatName::Atk
                | ArtifactStatName::ElementalMastery
                | ArtifactStatName::Hp
                | ArtifactStatName::Def => stat.value,
                _ => stat.value * 100.0,
            },
        };

        let artifact = &self.artifact;
        let mut root = serializer.serialize_map(Some(13))?;
        root.serialize_entry("asKey", artifact.set_name.to_mingyu_lab())?;
        root.serialize_entry("rarity", &artifact.star)?;
        root.serialize_entry("slot", artifact.slot.to_mingyu_lab())?;
        root.serialize_entry("level", &artifact.level)?;
        root.serialize_entry("mainStat", artifact.main_stat.name.to_mingyu_lab())?;
        root.serialize_entry("subStat1Type", &extract_stat_name(&artifact.sub_stat_1))?;
        root.serialize_entry("subStat1Value", &extract_stat_value(&artifact.sub_stat_1))?;
        root.serialize_entry("subStat2Type", &extract_stat_name(&artifact.sub_stat_2))?;
        root.serialize_entry("subStat2Value", &extract_stat_value(&artifact.sub_stat_2))?;
        root.serialize_entry("subStat3Type", &extract_stat_name(&artifact.sub_stat_3))?;
        root.serialize_entry("subStat3Value", &extract_stat_value(&artifact.sub_stat_3))?;
        root.serialize_entry("subStat4Type", &extract_stat_name(&artifact.sub_stat_4))?;
        root.serialize_entry("subStat4Value", &extract_stat_value(&artifact.sub_stat_4))?;
        root.end()
    }
}

impl ArtifactStatName {
    pub fn to_mingyu_lab(&self) -> &'static str {
        match self {
            ArtifactStatName::HealingBonus => "healing",
            ArtifactStatName::CriticalDamage => "critDamage",
            ArtifactStatName::Critical => "critRate",
            ArtifactStatName::Atk => "flatATK",
            ArtifactStatName::AtkPercentage => "percentATK",
            ArtifactStatName::ElementalMastery => "elementalMastery",
            ArtifactStatName::Recharge => "energyRecharge",
            ArtifactStatName::HpPercentage => "percentHP",
            ArtifactStatName::Hp => "flatHP",
            ArtifactStatName::DefPercentage => "percentDEF",
            ArtifactStatName::Def => "flatDEF",
            ArtifactStatName::ElectroBonus => "electroDamage",
            ArtifactStatName::PyroBonus => "pyroDamage",
            ArtifactStatName::HydroBonus => "hydroDamage",
            ArtifactStatName::CryoBonus => "cryoDamage",
            ArtifactStatName::AnemoBonus => "anemoDamage",
            ArtifactStatName::GeoBonus => "geoDamage",
            ArtifactStatName::PhysicalBonus => "physicalDamage",
            ArtifactStatName::DendroBonus => "dendroDamage",
        }
    }
}

impl ArtifactSlot {
    pub fn to_mingyu_lab(&self) -> &'static str {
        match self {
            ArtifactSlot::Flower => "flower",
            ArtifactSlot::Feather => "plume",
            ArtifactSlot::Sand => "eon",
            ArtifactSlot::Goblet => "goblet",
            ArtifactSlot::Head => "circlet",
        }
    }
}

impl ArtifactSetName {
    pub fn to_mingyu_lab(&self) -> &str {
        &self.0
    }
}

pub struct MingyuLabFormat<'a> {
    artifacts: Vec<MingyuLabArtifact<'a>>,
}

impl<'a> MingyuLabFormat<'a> {
    pub fn new(results: &'a [GenshinArtifact]) -> MingyuLabFormat {
        let artifacts: Vec<MingyuLabArtifact<'a>> = results
            .iter()
            .filter(|artifact| {
                artifact.set_name.0 != "Adventurer"
                    && artifact.set_name.0 != "LuckyDog"
                    && artifact.set_name.0 != "TravelingDoctor"
            })
            .map(|artifact| MingyuLabArtifact { artifact })
            .collect();
        MingyuLabFormat { artifacts }
    }
}

impl Serialize for MingyuLabFormat<'_> {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        self.artifacts.serialize(serializer)
    }
}
