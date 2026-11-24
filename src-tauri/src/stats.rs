//! Modelo de stats do TBH, conforme datamine da wiki (taskbarhero.wiki/mechanics):
//!
//! final = (base + Σ Flat) × (1 + Σ Additive) × Π (1 + cada Multiplicative)
//!
//! Valores "raw" vêm do jogo em inteiros. Flat é dividido pela escala do stat.
//! Additive e Multiplicative são sempre raw / 1000.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::OnceLock;

/// Lista de stats conhecidos. A posição é o índice global usado no app.
/// (nome, escala do flat, valor base raw antes de qualquer modificador)
pub const STATS: &[(&str, f64, f64)] = &[
    ("AttackDamage", 1.0, 0.0),
    ("AttackSpeed", 100.0, 0.0),
    ("CriticalChance", 1000.0, 0.0),
    ("CriticalDamage", 1000.0, 0.0),
    ("MaxHp", 1.0, 0.0),
    ("Armor", 1.0, 0.0),
    ("MovementSpeed", 100.0, 0.0),
    ("AreaOfEffect", 1000.0, 1000.0),
    ("BaseAttackCountReduction", 1000.0, 0.0),
    ("CooldownReduction", 1000.0, 0.0),
    ("SkillRangeExpansion", 100.0, 0.0),
    ("FireResistance", 1.0, 0.0),
    ("ColdResistance", 1.0, 0.0),
    ("LightningResistance", 1.0, 0.0),
    ("ChaosResistance", 1.0, 0.0),
    ("DodgeChance", 1000.0, 0.0),
    ("BlockChance", 1000.0, 0.0), // a tabela da wiki diz 100, mas a passiva raw 30 aparece como +3%
    ("MaxDodgeChance", 1.0, 0.0),
    ("MaxBlockChance", 1.0, 0.0),
    ("Multistrike", 1.0, 0.0),
    ("HpLeech", 10.0, 0.0),
    ("ProjectileCount", 1.0, 0.0),
    ("HpRegenPerSec", 100.0, 0.0),
    ("PhysicalDamagePercent", 1000.0, 0.0),
    ("FireDamagePercent", 1000.0, 0.0),
    ("ColdDamagePercent", 1000.0, 0.0),
    ("LightningDamagePercent", 1000.0, 0.0),
    ("ChaosDamagePercent", 1000.0, 0.0),
    ("MaxFireResistance", 1.0, 0.0),
    ("MaxColdResistance", 1.0, 0.0),
    ("MaxLightningResistance", 1.0, 0.0),
    ("MaxChaosResistance", 1.0, 0.0),
    ("AddHpPerHit", 1.0, 0.0),
    // Redução de dano: raw em décimos de % (passiva 20/nível × 10 níveis = 20%)
    ("DamageReduction", 10.0, 0.0),
    ("PhysicalDamageReduction", 10.0, 0.0),
    ("FireDamageReduction", 10.0, 0.0),
    ("ColdDamageReduction", 10.0, 0.0),
    ("LightningDamageReduction", 10.0, 0.0),
    ("ChaosDamageReduction", 10.0, 0.0),
    ("DamageAbsorption", 1.0, 0.0),
    ("DamageAddition", 1.0, 0.0),
    ("IncreaseExpAmount", 1000.0, 1000.0),
    ("AdditionalExp", 1.0, 0.0),
    ("CastSpeed", 100.0, 0.0),
    ("SkillHealIncrease", 1000.0, 0.0),
    ("SkillDurationIncrease", 1000.0, 0.0),
    ("AllElementalResistance", 1.0, 0.0),
    ("IncreaseProjectileDamage", 1000.0, 0.0),
    ("IncreaseMeleeDamage", 1000.0, 0.0),
    ("IncreaseAreaOfEffectDamage", 1000.0, 0.0),
    ("IncreaseSummonDamage", 1000.0, 0.0),
    ("IncreaseProjectileSpeed", 1000.0, 0.0),
    ("AddHpPerKill", 1.0, 0.0),
    ("AddAllSkillLevel", 1.0, 0.0),
    ("ElementalBlockChance", 1000.0, 0.0),
    ("ElementalDodgeChance", 1000.0, 0.0),
    ("MaxElementalBlockChance", 1.0, 0.0),
    ("MaxElementalDodgeChance", 1.0, 0.0),
    ("IncreaseGoldAmount", 1000.0, 1000.0),
    ("AdditionalGold", 1.0, 0.0),
];

/// Mapa numérico do enum StatType usado em `EnchantData` do save.
pub fn stat_type_name(id: i64) -> Option<&'static str> {
    Some(match id {
        1 => "AttackDamage",
        2 => "AttackSpeed",
        3 => "CriticalChance",
        4 => "CriticalDamage",
        5 => "MaxHp",
        6 => "Armor",
        7 => "MovementSpeed",
        8 => "AreaOfEffect",
        9 => "BaseAttackCountReduction",
        10 => "CooldownReduction",
        11 => "SkillRangeExpansion",
        12 => "FireResistance",
        13 => "ColdResistance",
        14 => "LightningResistance",
        15 => "ChaosResistance",
        16 => "DodgeChance",
        17 => "BlockChance",
        18 => "MaxDodgeChance",
        19 => "MaxBlockChance",
        20 => "Multistrike",
        21 => "HpLeech",
        22 => "ProjectileCount",
        23 => "HpRegenPerSec",
        24 => "PhysicalDamagePercent",
        25 => "FireDamagePercent",
        26 => "ColdDamagePercent",
        27 => "LightningDamagePercent",
        28 => "ChaosDamagePercent",
        29 => "MaxFireResistance",
        30 => "MaxColdResistance",
        31 => "MaxLightningResistance",
        32 => "MaxChaosResistance",
        33 => "AddHpPerHit",
        34 => "DamageReduction",
        35 => "PhysicalDamageReduction",
        36 => "FireDamageReduction",
        37 => "ColdDamageReduction",
        38 => "LightningDamageReduction",
        39 => "ChaosDamageReduction",
        40 => "DamageAbsorption",
        41 => "DamageAddition",
        47 => "IncreaseExpAmount",
        48 => "AdditionalExp",
        49 => "CastSpeed",
        50 => "SkillHealIncrease",
        51 => "SkillDurationIncrease",
        52 => "AllElementalResistance",
        53 => "IncreaseProjectileDamage",
        54 => "IncreaseMeleeDamage",
        55 => "IncreaseAreaOfEffectDamage",
        56 => "IncreaseSummonDamage",
        57 => "IncreaseProjectileSpeed",
        58 => "AddHpPerKill",
        59 => "AddAllSkillLevel",
        60 => "ElementalBlockChance",
        61 => "ElementalDodgeChance",
        62 => "MaxElementalBlockChance",
        63 => "MaxElementalDodgeChance",
        _ => return None,
    })
}

fn index_map() -> &'static HashMap<&'static str, usize> {
    static MAP: OnceLock<HashMap<&'static str, usize>> = OnceLock::new();
    MAP.get_or_init(|| STATS.iter().enumerate().map(|(i, s)| (s.0, i)).collect())
}

pub fn stat_index(name: &str) -> Option<usize> {
    index_map().get(name).copied()
}


pub const AD: usize = 0;
pub const AS: usize = 1;
pub const CC: usize = 2;
pub const CD: usize = 3;
pub const HP: usize = 4;
pub const ARMOR: usize = 5;

pub fn dr_idx() -> usize {
    stat_index("DamageReduction").unwrap()
}
pub fn pdr_idx() -> usize {
    stat_index("PhysicalDamageReduction").unwrap()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ModKind {
    Flat,
    Additive,
    Multiplicative,
}

impl ModKind {
    pub fn parse(s: &str) -> ModKind {
        match s.to_ascii_uppercase().as_str() {
            "ADDITIVE" | "1" => ModKind::Additive,
            "MULTIPLICATIVE" | "2" => ModKind::Multiplicative,
            _ => ModKind::Flat,
        }
    }
    pub fn from_int(v: i64) -> ModKind {
        match v {
            1 => ModKind::Additive,
            2 => ModKind::Multiplicative,
            _ => ModKind::Flat,
        }
    }
    pub fn as_str(&self) -> &'static str {
        match self {
            ModKind::Flat => "FLAT",
            ModKind::Additive => "ADDITIVE",
            ModKind::Multiplicative => "MULTIPLICATIVE",
        }
    }
}

/// Um modificador individual (índice global do stat).
#[derive(Debug, Clone, Copy)]
pub struct Mod {
    pub stat: usize,
    pub kind: ModKind,
    pub raw: f64,
}

impl Mod {
    pub fn new(stat_name: &str, kind: ModKind, raw: f64) -> Option<Mod> {
        stat_index(stat_name).map(|stat| Mod { stat, kind, raw })
    }
}

/// Texto de exibição de um modificador, igual ao formato da wiki.
pub fn format_mod(stat: &str, kind: ModKind, raw: f64) -> String {
    match kind {
        ModKind::Additive | ModKind::Multiplicative => {
            let v = raw / 10.0;
            format!("{}{}%", if v >= 0.0 { "+" } else { "" }, trim_num(v, 1))
        }
        ModKind::Flat => {
            let scale = stat_index(stat).map(|i| STATS[i].1).unwrap_or(1.0);
            let v = raw / scale;
            let s = format_value(stat, v);
            if v >= 0.0 {
                format!("+{s}")
            } else {
                s
            }
        }
    }
}

/// Formata um valor final de stat (já escalado).
pub fn format_value(stat: &str, v: f64) -> String {
    match stat {
        "AttackSpeed" | "CastSpeed" => format!("{v:.2}"),
        "MovementSpeed" => format!("{}", (v * 100.0).round()),
        "CriticalChance" | "CooldownReduction" | "DodgeChance" | "BlockChance"
        | "ElementalDodgeChance" | "ElementalBlockChance" | "SkillRangeExpansion"
        | "BaseAttackCountReduction" | "SkillHealIncrease" | "SkillDurationIncrease"
        | "IncreaseMeleeDamage" | "IncreaseProjectileDamage" | "IncreaseAreaOfEffectDamage"
        | "IncreaseSummonDamage" | "IncreaseProjectileSpeed" => format!("{:.1}%", v * 100.0),
        "AreaOfEffect" | "IncreaseExpAmount" | "IncreaseGoldAmount" | "CriticalDamage"
        | "PhysicalDamagePercent" | "FireDamagePercent" | "ColdDamagePercent"
        | "LightningDamagePercent" | "ChaosDamagePercent" => format!("{}%", (v * 100.0).round()),
        "HpLeech" => format!("{}%", trim_num(v, 1)),
        "HpRegenPerSec" => trim_num(v, 1),
        s if s.contains("Resistance") || s.contains("Reduction") || s.starts_with("Max") && s != "MaxHp" => {
            format!("{}%", trim_num(v, 1))
        }
        _ => format!("{}", v.round()),
    }
}

fn trim_num(v: f64, decimals: usize) -> String {
    let s = format!("{v:.decimals$}");
    if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        s
    }
}

/// Acumulador compacto de modificadores para um subconjunto de stats.
/// `flat` e `add` são somas raw. `mult` é o produto de (1 + raw/1000).
#[derive(Debug, Clone, PartialEq)]
pub struct Acc {
    pub flat: Vec<f64>,
    pub add: Vec<f64>,
    pub mult: Vec<f64>,
}

impl Acc {
    pub fn zero(n: usize) -> Acc {
        Acc { flat: vec![0.0; n], add: vec![0.0; n], mult: vec![1.0; n] }
    }

    pub fn push(&mut self, local: usize, kind: ModKind, raw: f64) {
        match kind {
            ModKind::Flat => self.flat[local] += raw,
            ModKind::Additive => self.add[local] += raw,
            ModKind::Multiplicative => self.mult[local] *= 1.0 + raw / 1000.0,
        }
    }

    pub fn merge(&mut self, other: &Acc) {
        for i in 0..self.flat.len() {
            self.flat[i] += other.flat[i];
            self.add[i] += other.add[i];
            self.mult[i] *= other.mult[i];
        }
    }

    pub fn merged(&self, other: &Acc) -> Acc {
        let mut a = self.clone();
        a.merge(other);
        a
    }

    /// `self` é pelo menos tão bom quanto `other` em todos os componentes,
    /// e estritamente melhor em pelo menos um.
    pub fn dominates(&self, other: &Acc) -> bool {
        let mut strictly = false;
        for i in 0..self.flat.len() {
            for (a, b) in [
                (self.flat[i], other.flat[i]),
                (self.add[i], other.add[i]),
                (self.mult[i], other.mult[i]),
            ] {
                if a < b - 1e-9 {
                    return false;
                }
                if a > b + 1e-9 {
                    strictly = true;
                }
            }
        }
        strictly
    }
}

/// Conjunto de stats acompanhados num Acc. Mapeia índice global para local.
#[derive(Debug, Clone)]
pub struct StatSet {
    pub globals: Vec<usize>,
    local: Vec<Option<usize>>,
}

impl StatSet {
    pub fn new(mut globals: Vec<usize>) -> StatSet {
        globals.sort_unstable();
        globals.dedup();
        let mut local = vec![None; STATS.len()];
        for (l, g) in globals.iter().enumerate() {
            local[*g] = Some(l);
        }
        StatSet { globals, local }
    }

    pub fn all() -> StatSet {
        StatSet::new((0..STATS.len()).collect())
    }

    pub fn len(&self) -> usize {
        self.globals.len()
    }

    pub fn local(&self, global: usize) -> Option<usize> {
        self.local[global]
    }

    pub fn acc_from(&self, mods: &[Mod]) -> Acc {
        let mut acc = Acc::zero(self.len());
        for m in mods {
            if let Some(l) = self.local(m.stat) {
                acc.push(l, m.kind, m.raw);
            }
        }
        acc
    }

    /// Valor final de um stat (escalado) a partir de um Acc deste conjunto.
    pub fn value(&self, acc: &Acc, global: usize) -> f64 {
        let (_, scale, base_raw) = STATS[global];
        let (flat, add, mult) = match self.local(global) {
            Some(l) => (acc.flat[l], acc.add[l], acc.mult[l]),
            None => (0.0, 0.0, 1.0),
        };
        let a = (base_raw + flat) / scale;
        (a + a * add / 1000.0) * mult
    }
}

/// Resumo de combate de uma build.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub dps: f64,
    pub ehp: f64,
    pub attack_damage: f64,
    pub attack_speed: f64,
    pub crit_chance: f64,
    pub crit_damage: f64,
    pub max_hp: f64,
    pub armor: f64,
    pub armor_reduction: f64,
    pub damage_reduction: f64,
    pub physical_damage_reduction: f64,
    pub movement_speed: f64,
    pub cooldown_reduction: f64,
    pub exp_multiplier: f64,
    pub gold_multiplier: f64,
}

pub fn dps_of(set: &StatSet, acc: &Acc) -> f64 {
    let ad = set.value(acc, AD);
    let aps = set.value(acc, AS);
    let cc = set.value(acc, CC);
    let cd = set.value(acc, CD);
    ad * aps * (1.0 + cc * (cd - 1.0))
}

pub fn armor_reduction(armor: f64, stage_level: f64) -> f64 {
    let a = armor.max(0.0);
    if a <= 0.0 {
        return 0.0;
    }
    (a / (a + 14.0 * stage_level.max(1.0) + 12.0)).min(0.75)
}

pub fn ehp_of(set: &StatSet, acc: &Acc, stage_level: f64) -> f64 {
    let hp = set.value(acc, HP);
    let ar = armor_reduction(set.value(acc, ARMOR), stage_level);
    let dr = (set.value(acc, dr_idx()) / 100.0).clamp(0.0, 1.0);
    let pdr = (set.value(acc, pdr_idx()) / 100.0).clamp(0.0, 1.0);
    let taken = (1.0 - ar) * (1.0 - dr) * (1.0 - pdr);
    if taken > 0.0 {
        hp / taken
    } else {
        hp
    }
}

pub fn summarize(mods: &[Mod], stage_level: f64) -> Summary {
    let set = StatSet::all();
    let acc = set.acc_from(mods);
    let v = |name: &str| set.value(&acc, stat_index(name).unwrap());
    Summary {
        dps: dps_of(&set, &acc),
        ehp: ehp_of(&set, &acc, stage_level),
        attack_damage: v("AttackDamage"),
        attack_speed: v("AttackSpeed"),
        crit_chance: v("CriticalChance"),
        crit_damage: v("CriticalDamage"),
        max_hp: v("MaxHp"),
        armor: v("Armor"),
        armor_reduction: armor_reduction(v("Armor"), stage_level),
        damage_reduction: v("DamageReduction"),
        physical_damage_reduction: v("PhysicalDamageReduction"),
        movement_speed: v("MovementSpeed"),
        cooldown_reduction: v("CooldownReduction"),
        exp_multiplier: v("IncreaseExpAmount"),
        gold_multiplier: v("IncreaseGoldAmount"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knight_base_dps_matches_wiki() {
        // Knight nível 1 sem equipamento: a wiki mostra DPS 1.82
        let mods: Vec<Mod> = [
            ("AttackDamage", 2.0),
            ("AttackSpeed", 90.0),
            ("CriticalChance", 25.0),
            ("CriticalDamage", 1400.0),
            ("MaxHp", 130.0),
            ("Armor", 45.0),
        ]
        .iter()
        .map(|(s, r)| Mod::new(s, ModKind::Flat, *r).unwrap())
        .collect();
        let s = summarize(&mods, 1.0);
        assert!((s.dps - 1.818).abs() < 0.01, "dps = {}", s.dps);
        assert!((s.attack_speed - 0.9).abs() < 1e-9);
        assert!((s.crit_chance - 0.025).abs() < 1e-9);
    }

    #[test]
    fn stacking_layers() {
        let set = StatSet::new(vec![AD]);
        let mods = [
            Mod { stat: AD, kind: ModKind::Flat, raw: 100.0 },
            Mod { stat: AD, kind: ModKind::Additive, raw: 500.0 },  // +50%
            Mod { stat: AD, kind: ModKind::Additive, raw: 500.0 },  // +50%
            Mod { stat: AD, kind: ModKind::Multiplicative, raw: 100.0 }, // ×1.1
            Mod { stat: AD, kind: ModKind::Multiplicative, raw: 100.0 }, // ×1.1
        ];
        let acc = set.acc_from(&mods);
        assert!((set.value(&acc, AD) - 100.0 * 2.0 * 1.21).abs() < 1e-9);
    }

    #[test]
    fn format_matches_wiki() {
        assert_eq!(format_mod("CriticalChance", ModKind::Flat, 26.0), "+2.6%");
        assert_eq!(format_mod("AttackDamage", ModKind::Additive, 1048.0), "+104.8%");
        assert_eq!(format_mod("CriticalDamage", ModKind::Flat, 866.0), "+87%");
        assert_eq!(format_mod("AttackSpeed", ModKind::Flat, 85.0), "+0.85");
        assert_eq!(format_mod("BlockChance", ModKind::Flat, 30.0), "+3.0%");
        assert_eq!(format_mod("DamageReduction", ModKind::Flat, 200.0), "+20%");
    }
}
