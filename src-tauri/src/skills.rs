//! Recomendação de pontos de habilidade (árvore de passivas e ativas).
//!
//! Cada nível do herói dá 1 ponto. A árvore tem 8 níveis, e o nível k só
//! destrava depois de gastar `groupReq` pontos (0, 10, 20, ... 70). Passivas
//! dão stats. Ativas custam pontos como as passivas, mas só valem se estiverem
//! numa das vagas de habilidade.
//!
//! Valor de uma ativa, conforme os dados do jogo (valor do nível / 10 = %):
//! - Dano: dano de ataque × multiplicador × acertos × bônus de elemento e de
//!   entrega, a cada N ataques básicos ou a cada recarga (reduzida por CDR).
//! - Buff: aumenta dano ou velocidade de ataque durante o tempo ativo
//!   (Param1 / 100 segundos a cada recarga, ou o tempo todo se contínuo).
//! - Sobrevivência: cura, escudo e ressurreição, convertidos em vida extra
//!   numa luta de 30 segundos.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

use crate::stats::{self, stat_index, Mod, ModKind, StatSet};

const FIGHT_SECS: f64 = 30.0;
/// Alvos médios atingidos por uma habilidade em área numa onda cheia (suposição)
pub const AOE_TARGETS: f64 = 3.0;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillDef {
    pub key: i64,
    pub name_en: String,
    pub name_pt: String,
    pub desc_en: String,
    pub desc_pt: String,
    pub activation: String,
    pub activation_value: f64,
    pub param1: f64,
    pub damage_type: String,
    pub delivery: String,
    pub levels: Vec<f64>,
}

#[derive(Debug, Clone)]
pub enum NodeKind {
    Passive { stat: String, kind: ModKind, value: f64, name_pt: String },
    Active(SkillDef),
}

#[derive(Debug, Clone)]
pub struct TreeNode {
    pub key: i64,
    pub group_req: i64,
    pub max_level: i64,
    pub kind: NodeKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Category {
    Dano,
    Buff,
    Sobrevivencia,
    Utilidade,
}

#[derive(Debug, Clone, Copy)]
enum Effect {
    Hit { mult: f64, hits: f64 },
    Dot { mult_per_sec: f64, secs: f64 },
    AttackBuff { ad: f64, aspd: f64, extra_attack: f64, crit_mult: f64, secs: Option<f64> },
    Survival { heal_pct: f64, heal_abs: f64, once: bool },
    None,
}

impl SkillDef {
    fn value_at(&self, level: i64) -> f64 {
        if level <= 0 || self.levels.is_empty() {
            return 0.0;
        }
        self.levels[((level - 1) as usize).min(self.levels.len() - 1)]
    }

    fn effect(&self, level: i64) -> Effect {
        let v = self.value_at(level);
        if v <= 0.0 {
            return Effect::None;
        }
        let d = self.desc_en.to_lowercase();
        let dur = (self.param1 > 0.0).then_some(self.param1 / 100.0);
        if d.contains("damage per second") || d.contains("damage per second to") || (d.contains("per second") && d.contains("damage")) {
            return Effect::Dot { mult_per_sec: v / 1000.0, secs: dur.unwrap_or(5.0) };
        }
        if d.contains("attacks deal {0}%") {
            return Effect::AttackBuff { ad: 0.0, aspd: 0.0, extra_attack: v / 1000.0, crit_mult: 0.0, secs: dur };
        }
        if d.contains("attack speed increases by 50% for {0} attacks") {
            // Quick Loader: +50% de velocidade por {0} ataques
            return Effect::AttackBuff { ad: 0.0, aspd: 0.5, extra_attack: 0.0, crit_mult: 0.0, secs: Some(-v) };
        }
        if d.contains("attack speed increases by {0}%") {
            return Effect::AttackBuff { ad: 0.0, aspd: v / 1000.0, extra_attack: 0.0, crit_mult: 0.0, secs: dur };
        }
        if d.contains("attack damage increases by 50%") {
            // Sacred Blade: +50% de dano e cura {0} por ataque
            return Effect::AttackBuff { ad: 0.5, aspd: 0.0, extra_attack: 0.0, crit_mult: 0.0, secs: dur };
        }
        if d.contains("attack damage") && d.contains("{0}%") && (d.contains("increase") || d.contains("increases")) {
            let secs = if self.activation == "CONTINUOUS" { None } else { dur };
            return Effect::AttackBuff { ad: v / 1000.0, aspd: 0.0, extra_attack: 0.0, crit_mult: 0.0, secs };
        }
        if d.contains("critical chance multiplier by {0}%") {
            return Effect::AttackBuff { ad: 0.0, aspd: 0.0, extra_attack: 0.0, crit_mult: v / 1000.0, secs: dur };
        }
        if d.contains("maximum hp") && d.contains("restore") {
            return Effect::Survival { heal_pct: v / 1000.0, heal_abs: 0.0, once: false };
        }
        if d.contains("blocks {0} damage") {
            return Effect::Survival { heal_pct: 0.0, heal_abs: v, once: false };
        }
        if d.contains("regenerate {0} hp per second") {
            return Effect::Survival { heal_pct: 0.0, heal_abs: v * dur.unwrap_or(5.0), once: false };
        }
        if d.contains("rise again") || d.contains("revive") {
            return Effect::Survival { heal_pct: v / 1000.0, heal_abs: 0.0, once: true };
        }
        if d.contains("{0}%") && d.contains("damage") {
            let hits = if (2.0..=10.0).contains(&self.param1) { self.param1 } else { 1.0 };
            return Effect::Hit { mult: v / 1000.0, hits };
        }
        Effect::None
    }

    pub fn category(&self) -> Category {
        match self.effect(self.levels.len().max(1) as i64) {
            Effect::Hit { .. } | Effect::Dot { .. } => Category::Dano,
            Effect::AttackBuff { .. } => Category::Buff,
            Effect::Survival { .. } => Category::Sobrevivencia,
            Effect::None => Category::Utilidade,
        }
    }
}

/// Stats finais relevantes para avaliar habilidades.
struct Combat {
    ad: f64,
    aspd: f64,
    cc: f64,
    cd: f64,
    cdr: f64,
    hp: f64,
    ehp: f64,
    stat_dps: f64,
    bonus: HashMap<&'static str, f64>,
}

fn combat(mods: &[Mod], stage_level: f64) -> Combat {
    let set = StatSet::all();
    let acc = set.acc_from(mods);
    let v = |n: &str| stat_index(n).map(|i| set.value(&acc, i)).unwrap_or(0.0);
    // Bônus de dano por elemento e por entrega são percentuais puros: somam o
    // raw de mods flat e aditivos (÷1000), sem base sobre a qual multiplicar.
    let pct = |name: &str| -> f64 {
        let Some(idx) = stat_index(name) else { return 0.0 };
        mods.iter().filter(|m| m.stat == idx && m.kind != ModKind::Multiplicative).map(|m| m.raw).sum::<f64>() / 1000.0
    };
    let mut bonus = HashMap::new();
    for (k, s) in [
        ("Physical", "PhysicalDamagePercent"),
        ("Fire", "FireDamagePercent"),
        ("Cold", "ColdDamagePercent"),
        ("Lightning", "LightningDamagePercent"),
        ("Chaos", "ChaosDamagePercent"),
        ("Melee", "IncreaseMeleeDamage"),
        ("Projectile", "IncreaseProjectileDamage"),
        ("AOE", "IncreaseAreaOfEffectDamage"),
        ("Summon", "IncreaseSummonDamage"),
    ] {
        bonus.insert(k, pct(s));
    }
    Combat {
        ad: v("AttackDamage"),
        aspd: v("AttackSpeed"),
        cc: v("CriticalChance"),
        cd: v("CriticalDamage"),
        cdr: v("CooldownReduction").clamp(0.0, 0.75),
        hp: v("MaxHp"),
        ehp: stats::ehp_of(&set, &acc, stage_level),
        stat_dps: stats::dps_of(&set, &acc),
        bonus,
    }
}

fn damage_bonus(c: &Combat, s: &SkillDef) -> f64 {
    let elem = c.bonus.get(s.damage_type.as_str()).copied().unwrap_or(0.0);
    let delivery: f64 = s
        .delivery
        .split(',')
        .map(|d| d.trim())
        .filter_map(|d| c.bonus.get(d).copied())
        .sum();
    (1.0 + elem) * (1.0 + delivery)
}

/// (DPS contra um alvo, DPS extra por alvo adicional das habilidades em área, EHP)
/// com um conjunto de ativas equipadas (nível > 0).
fn effective_full(c: &Combat, actives: &[(&SkillDef, i64)]) -> (f64, f64, f64) {
    let cf = |cc: f64| 1.0 + cc * (c.cd - 1.0);
    let interval_cd = |s: &SkillDef| (s.activation_value.max(0.5)) * (1.0 - c.cdr);
    let (mut ad_mult, mut as_mult, mut extra, mut crit_mult) = (1.0, 1.0, 0.0, 0.0);
    let mut heal = 0.0;
    for (s, lvl) in actives {
        match s.effect(*lvl) {
            Effect::AttackBuff { ad, aspd, extra_attack, crit_mult: cm, secs } => {
                let up = match secs {
                    None => 1.0,
                    Some(x) if x < 0.0 => ((-x) / (c.aspd * (1.0 + aspd)).max(0.1) / interval_cd(s)).min(1.0),
                    Some(x) => (x / interval_cd(s)).min(1.0),
                };
                ad_mult *= 1.0 + ad * up;
                as_mult *= 1.0 + aspd * up;
                extra += extra_attack * up;
                crit_mult += cm * up;
            }
            Effect::Survival { heal_pct, heal_abs, once } => {
                let casts = if once { 1.0 } else { (FIGHT_SECS / interval_cd(s)).max(1.0) };
                heal += casts * (heal_pct * c.hp + heal_abs);
            }
            _ => {}
        }
    }
    let cc = (c.cc * (1.0 + crit_mult)).max(0.0);
    let base = c.stat_dps / cf(c.cc).max(1e-9) * cf(cc) * ad_mult * as_mult * (1.0 + extra);
    let mut skill_dps = 0.0;
    let mut aoe_dps = 0.0;
    for (s, lvl) in actives {
        let hit_dmg = c.ad * ad_mult * cf(cc) * damage_bonus(c, s);
        let dps = match s.effect(*lvl) {
            Effect::Hit { mult, hits } => {
                let interval = if s.activation == "BASEATTACK_COUNT" {
                    s.activation_value.max(1.0) / (c.aspd * as_mult).max(0.01)
                } else {
                    interval_cd(s)
                };
                hit_dmg * mult * hits / interval.max(0.1)
            }
            Effect::Dot { mult_per_sec, secs } => hit_dmg * mult_per_sec * secs / interval_cd(s).max(secs).max(0.1),
            _ => 0.0,
        };
        skill_dps += dps;
        if s.delivery.to_ascii_uppercase().contains("AOE") {
            aoe_dps += dps;
        }
    }
    let ehp = if c.hp > 0.0 { c.ehp * (1.0 + heal / c.hp) } else { c.ehp };
    (base + skill_dps, aoe_dps, ehp)
}

#[cfg(test)]
fn effective(c: &Combat, actives: &[(&SkillDef, i64)]) -> (f64, f64) {
    let (d, aoe, e) = effective_full(c, actives);
    (d + aoe * (AOE_TARGETS - 1.0), e)
}

pub struct Planner<'a> {
    /// Mods fixos: base do herói, runas e itens (sem as passivas da árvore)
    pub fixed: &'a [Mod],
    pub nodes: &'a [TreeNode],
    pub slots: usize,
    pub dps_weight: f64,
    pub stage_level: f64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Evaluation {
    pub score: f64,
    /// DPS contra um alvo (ataques + habilidades + buffs)
    pub dps: f64,
    /// DPS extra por alvo adicional, vindo das habilidades em área
    pub aoe_dps: f64,
    pub ehp: f64,
    /// Ativas que entram nas vagas (melhor combinação)
    pub equipped: Vec<i64>,
}

impl Planner<'_> {
    fn mods_with(&self, levels: &HashMap<i64, i64>) -> Vec<Mod> {
        let mut mods = self.fixed.to_vec();
        for n in self.nodes {
            if let NodeKind::Passive { stat, kind, value, .. } = &n.kind {
                let l = levels.get(&n.key).copied().unwrap_or(0);
                if l > 0 {
                    if let Some(m) = Mod::new(stat, *kind, value * l as f64) {
                        mods.push(m);
                    }
                }
            }
        }
        mods
    }

    pub fn evaluate(&self, levels: &HashMap<i64, i64>) -> Evaluation {
        let c = combat(&self.mods_with(levels), self.stage_level);
        let actives: Vec<(&SkillDef, i64, i64)> = self
            .nodes
            .iter()
            .filter_map(|n| match &n.kind {
                NodeKind::Active(s) => {
                    let l = levels.get(&n.key).copied().unwrap_or(0);
                    (l > 0).then_some((s, l, n.key))
                }
                _ => None,
            })
            .collect();
        let score_of = |dps: f64, ehp: f64| dps.max(1e-9).powf(self.dps_weight) * ehp.max(1e-9).powf(1.0 - self.dps_weight);
        // Melhor subconjunto de ativas que cabe nas vagas
        let k = self.slots.min(actives.len());
        let mut best = {
            let (d, a, e) = effective_full(&c, &[]);
            Evaluation { score: score_of(d + a * (AOE_TARGETS - 1.0), e), dps: d, aoe_dps: a, ehp: e, equipped: vec![] }
        };
        let n = actives.len();
        for mask in 1u32..(1u32 << n) {
            if mask.count_ones() as usize > k {
                continue;
            }
            let chosen: Vec<(&SkillDef, i64)> =
                (0..n).filter(|i| mask & (1 << i) != 0).map(|i| (actives[i].0, actives[i].1)).collect();
            let (d, a, e) = effective_full(&c, &chosen);
            let s = score_of(d + a * (AOE_TARGETS - 1.0), e);
            if s > best.score {
                best = Evaluation {
                    score: s,
                    dps: d,
                    aoe_dps: a,
                    ehp: e,
                    equipped: (0..n).filter(|i| mask & (1 << i) != 0).map(|i| actives[i].2).collect(),
                };
            }
        }
        best
    }

    /// Distribui `budget` pontos. Testa cada combinação de ativas que cabe nas
    /// vagas e, para cada uma, distribui os pontos de forma gulosa só entre as
    /// passivas e essas ativas. Fica com a melhor. Assim não sobram pontos em
    /// ativas que ficariam fora das vagas.
    pub fn plan(&self, budget: i64) -> HashMap<i64, i64> {
        let actives: Vec<i64> = self
            .nodes
            .iter()
            .filter(|n| matches!(n.kind, NodeKind::Active(_)))
            .map(|n| n.key)
            .collect();
        let k = self.slots.min(actives.len());
        let mut best: Option<(f64, HashMap<i64, i64>)> = None;
        for mask in 0u32..(1u32 << actives.len()) {
            if mask.count_ones() as usize > k {
                continue;
            }
            let allowed: Vec<i64> =
                (0..actives.len()).filter(|i| mask & (1 << i) != 0).map(|i| actives[i]).collect();
            let levels = self.plan_with(budget, |key| !actives.contains(&key) || allowed.contains(&key));
            let score = self.evaluate(&levels).score;
            if best.as_ref().map(|(s, _)| score > *s + 1e-12).unwrap_or(true) {
                best = Some((score, levels));
            }
        }
        best.map(|b| b.1).unwrap_or_default()
    }

    fn plan_with(&self, budget: i64, allowed: impl Fn(i64) -> bool) -> HashMap<i64, i64> {
        let mut levels: HashMap<i64, i64> = HashMap::new();
        let mut spent = 0;
        let mut current = self.evaluate(&levels).score;
        while spent < budget {
            let mut best: Option<(i64, f64, i64)> = None; // (chave, ganho, nível da árvore)
            for n in self.nodes {
                let l = levels.get(&n.key).copied().unwrap_or(0);
                if n.group_req > spent || l >= n.max_level || !allowed(n.key) {
                    continue;
                }
                levels.insert(n.key, l + 1);
                let gain = self.evaluate(&levels).score - current;
                levels.insert(n.key, l);
                // Empate: prefere o nível mais alto da árvore (destrava mais coisa adiante)
                let better = match best {
                    None => true,
                    Some((_, g, req)) => gain > g + 1e-12 || ((gain - g).abs() <= 1e-12 && n.group_req > req),
                };
                if better {
                    best = Some((n.key, gain, n.group_req));
                }
            }
            let Some((key, _, _)) = best else { break };
            *levels.entry(key).or_insert(0) += 1;
            spent += 1;
            current = self.evaluate(&levels).score;
        }
        levels.retain(|_, l| *l > 0);
        levels
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn skill(desc: &str, activation: &str, act: f64, p1: f64, levels: &[f64]) -> SkillDef {
        SkillDef {
            key: 1,
            name_en: "s".into(),
            name_pt: "s".into(),
            desc_en: desc.into(),
            desc_pt: desc.into(),
            activation: activation.into(),
            activation_value: act,
            param1: p1,
            damage_type: "Physical".into(),
            delivery: "Melee".into(),
            levels: levels.to_vec(),
        }
    }

    fn base_mods() -> Vec<Mod> {
        [("AttackDamage", 100.0), ("AttackSpeed", 100.0), ("CriticalChance", 0.0), ("CriticalDamage", 1500.0), ("MaxHp", 1000.0), ("Armor", 100.0)]
            .iter()
            .map(|(s, r)| Mod::new(s, ModKind::Flat, *r).unwrap())
            .collect()
    }

    #[test]
    fn classifies_real_skill_texts() {
        let hit = skill("Thrust your sword deeply forward, dealing {0}% physical damage to enemies in range.", "BASEATTACK_COUNT", 6.0, 700.0, &[2500.0]);
        assert_eq!(hit.category(), Category::Dano);
        let buff = skill("A blessing active while equipped. Increases attack damage of self and nearby party members by {0}%.", "CONTINUOUS", 0.0, 1200.0, &[500.0]);
        assert_eq!(buff.category(), Category::Buff);
        let heal = skill("Restore one ally's HP by an amount equal to {0}% of their maximum HP.", "COOLDOWN", 8.0, 0.0, &[100.0]);
        assert_eq!(heal.category(), Category::Sobrevivencia);
        let trap = skill("Launch {0} traps that explode when struck by elemental damage.", "COOLDOWN", 5.0, 0.0, &[1000.0]);
        assert_eq!(trap.category(), Category::Utilidade);
    }

    #[test]
    fn hit_skill_adds_expected_dps() {
        // 250% de dano a cada 6 ataques com 1 ataque/s = +41,7% de DPS
        let s = skill("dealing {0}% physical damage", "BASEATTACK_COUNT", 6.0, 0.0, &[2500.0]);
        let c = combat(&base_mods(), 50.0);
        let (with, _) = effective(&c, &[(&s, 1)]);
        let (without, _) = effective(&c, &[]);
        assert!((with / without - 1.0 - 2.5 / 6.0).abs() < 1e-6, "{with} vs {without}");
    }

    #[test]
    fn additive_damage_bonus_counts() {
        let mut mods = base_mods();
        mods.push(Mod::new("IncreaseMeleeDamage", ModKind::Additive, 500.0).unwrap());
        let s = skill("dealing {0}% physical damage", "BASEATTACK_COUNT", 6.0, 0.0, &[2500.0]);
        let c = combat(&mods, 50.0);
        assert!((damage_bonus(&c, &s) - 1.5).abs() < 1e-9);
    }

    #[test]
    fn planner_respects_tiers_and_budget() {
        let nodes = vec![
            TreeNode { key: 1, group_req: 0, max_level: 3, kind: NodeKind::Passive { stat: "AttackDamage".into(), kind: ModKind::Flat, value: 10.0, name_pt: "".into() } },
            TreeNode { key: 2, group_req: 0, max_level: 5, kind: NodeKind::Passive { stat: "MaxHp".into(), kind: ModKind::Flat, value: 5.0, name_pt: "".into() } },
            TreeNode { key: 3, group_req: 5, max_level: 5, kind: NodeKind::Active(skill("dealing {0}% physical damage", "BASEATTACK_COUNT", 3.0, 0.0, &[5000.0, 6000.0, 7000.0, 8000.0, 9000.0])) },
        ];
        let fixed = base_mods();
        let p = Planner { fixed: &fixed, nodes: &nodes, slots: 1, dps_weight: 1.0, stage_level: 50.0 };
        let plan = p.plan(8);
        assert_eq!(plan.values().sum::<i64>(), 8);
        assert!(plan.get(&3).copied().unwrap_or(0) > 0, "a ativa forte deve receber pontos: {plan:?}");
        let spent_before_tier: i64 = plan.iter().filter(|(k, _)| **k != 3).map(|(_, v)| v).sum();
        assert!(spent_before_tier >= 5);
        assert_eq!(p.evaluate(&plan).equipped, vec![3]);
    }
}
