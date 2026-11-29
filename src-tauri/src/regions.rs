//! Avaliação de heróis por região (estágio).
//!
//! Modelo simplificado, alvo único: o herói mata os monstros da onda um a um.
//! Enquanto isso, os vivos atacam: com N monstros, o dano total da onda é
//! dano/s × tempo para matar × N(N+1)/2. A "margem" é
//! (vida + cura durante a onda) / dano recebido. Com margem ≥ 1, o herói
//! aguenta a onda partindo de vida cheia.
//!
//! Mitigação conforme taskbarhero.wiki/mechanics:
//! - Físico: armadura A²/(A² + (14·nível+12)(A + 0,4·dano)), máx. 75%, depois
//!   redução de dano e redução de dano físico.
//! - Elemental: (1 − resistência/100), com resistência = do elemento + todas,
//!   limitada a 75% + "Max <Elemento> Resistance" (o limite base de 75% é uma suposição).
//! - Esquiva anula o golpe, bloqueio corta pela metade (ambos limitados a 75%).

use serde::{Deserialize, Serialize};

use crate::stats::{self, stat_index, Mod, StatSet};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Enemy {
    pub name_en: String,
    pub name_pt: String,
    pub hp: f64,
    pub atk: f64,
    pub attack_speed: f64,
    pub element: String,
    pub spawn_pct: f64,
}

#[derive(Debug, Clone)]
pub struct Fighter {
    pub dps: f64,
    pub hp: f64,
    armor: f64,
    dr: f64,
    pdr: f64,
    /// fogo, gelo, raio, caos
    res: [f64; 4],
    max_res: [f64; 4],
    elem_dr: [f64; 4],
    dodge: f64,
    block: f64,
    elem_dodge: f64,
    elem_block: f64,
    regen: f64,
    leech: f64,
    hp_per_kill: f64,
}

const ELEMENTS: [&str; 4] = ["Fire", "Cold", "Lightning", "Chaos"];

impl Fighter {
    pub fn from_mods(mods: &[Mod]) -> Fighter {
        let set = StatSet::all();
        let acc = set.acc_from(mods);
        let v = |name: &str| stat_index(name).map(|i| set.value(&acc, i)).unwrap_or(0.0);
        let all_res = v("AllElementalResistance");
        Fighter {
            dps: stats::dps_of(&set, &acc),
            hp: v("MaxHp"),
            armor: v("Armor"),
            dr: (v("DamageReduction") / 100.0).clamp(0.0, 0.9),
            pdr: (v("PhysicalDamageReduction") / 100.0).clamp(0.0, 0.9),
            res: ELEMENTS.map(|e| v(&format!("{e}Resistance")) + all_res),
            max_res: ELEMENTS.map(|e| 75.0 + v(&format!("Max{e}Resistance"))),
            elem_dr: ELEMENTS.map(|e| (v(&format!("{e}DamageReduction")) / 100.0).clamp(0.0, 0.9)),
            dodge: v("DodgeChance").clamp(0.0, 0.75),
            block: v("BlockChance").clamp(0.0, 0.75),
            elem_dodge: v("ElementalDodgeChance").clamp(0.0, 0.75),
            elem_block: v("ElementalBlockChance").clamp(0.0, 0.75),
            regen: v("HpRegenPerSec").max(0.0),
            leech: (v("HpLeech") / 100.0).max(0.0),
            hp_per_kill: v("AddHpPerKill").max(0.0),
        }
    }

    /// Dano por segundo que um monstro causa neste herói.
    pub fn incoming_dps(&self, e: &Enemy, stage_level: f64) -> f64 {
        let d = e.atk.max(0.0);
        let taken = match ELEMENTS.iter().position(|x| x.eq_ignore_ascii_case(&e.element)) {
            None => {
                let a = self.armor.max(0.0);
                let red = if a > 0.0 {
                    (a * a / (a * a + (14.0 * stage_level.max(1.0) + 12.0) * (a + 0.4 * d))).min(0.75)
                } else {
                    0.0
                };
                d * (1.0 - red) * (1.0 - self.dr) * (1.0 - self.pdr) * (1.0 - self.dodge) * (1.0 - self.block * 0.5)
            }
            Some(i) => {
                let r = self.res[i].min(self.max_res[i]);
                let mult = if r >= 0.0 { 1.0 - r / 100.0 } else { 1.0 + r.abs() / 100.0 };
                d * mult.max(0.0)
                    * (1.0 - self.dr)
                    * (1.0 - self.elem_dr[i])
                    * (1.0 - self.elem_dodge)
                    * (1.0 - self.elem_block * 0.5)
            }
        };
        taken.max(0.0) * e.attack_speed
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HeroStage {
    pub hero_key: i64,
    pub dps: f64,
    /// Tempo estimado para limpar o estágio inteiro (ondas + chefe), em segundos
    pub clear_secs: f64,
    /// Margem de sobrevivência numa onda (≥ 1 aguenta)
    pub wave_margin: Option<f64>,
    /// Margem de sobrevivência contra o chefe (≥ 1 aguenta)
    pub boss_margin: Option<f64>,
    /// facil | ok | arriscado | impossivel
    pub verdict: String,
}

pub struct StageInput<'a> {
    pub level: f64,
    pub waves: f64,
    pub per_wave: f64,
    pub monsters: &'a [Enemy],
    pub boss: Option<&'a Enemy>,
}

fn margin(f: &Fighter, fight_secs: f64, kills: f64, damage: f64) -> f64 {
    let heal = f.regen * fight_secs + f.leech * f.dps * fight_secs + f.hp_per_kill * kills;
    if damage <= 0.0 {
        return 99.0;
    }
    ((f.hp + heal) / damage).min(99.0)
}

pub fn evaluate(hero_key: i64, f: &Fighter, st: &StageInput) -> HeroStage {
    let dps = f.dps.max(1e-9);
    let mut clear = 0.0;
    let mut wave_margin = None;
    let total_pct: f64 = st.monsters.iter().map(|m| m.spawn_pct.max(0.0)).sum();
    if !st.monsters.is_empty() && st.per_wave > 0.0 && st.waves > 0.0 {
        let w = |m: &Enemy| if total_pct > 0.0 { m.spawn_pct.max(0.0) / total_pct } else { 1.0 / st.monsters.len() as f64 };
        let hp_avg: f64 = st.monsters.iter().map(|m| w(m) * m.hp).sum();
        let in_avg: f64 = st.monsters.iter().map(|m| w(m) * f.incoming_dps(m, st.level)).sum();
        let ttk = hp_avg / dps;
        let n = st.per_wave;
        let wave_secs = ttk * n;
        let damage = in_avg * ttk * n * (n + 1.0) / 2.0;
        wave_margin = Some(margin(f, wave_secs, n, damage));
        clear += wave_secs * st.waves;
    }
    let boss_margin = st.boss.map(|b| {
        let ttk = b.hp / dps;
        clear += ttk;
        margin(f, ttk, 1.0, f.incoming_dps(b, st.level) * ttk)
    });
    let worst = [wave_margin, boss_margin].into_iter().flatten().fold(f64::INFINITY, f64::min);
    let verdict = if worst >= 3.0 {
        "facil"
    } else if worst >= 1.0 {
        "ok"
    } else if worst >= 0.5 {
        "arriscado"
    } else {
        "impossivel"
    };
    HeroStage { hero_key, dps: f.dps, clear_secs: clear, wave_margin, boss_margin, verdict: verdict.into() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stats::ModKind;

    fn fighter(ad: f64, hp: f64, armor: f64) -> Fighter {
        let mods: Vec<Mod> = [
            ("AttackDamage", ad),
            ("AttackSpeed", 100.0),
            ("CriticalChance", 0.0),
            ("CriticalDamage", 1500.0),
            ("MaxHp", hp),
            ("Armor", armor),
        ]
        .iter()
        .map(|(s, r)| Mod::new(s, ModKind::Flat, *r).unwrap())
        .collect();
        Fighter::from_mods(&mods)
    }

    fn enemy(hp: f64, atk: f64, element: &str) -> Enemy {
        Enemy { name_en: "x".into(), name_pt: "x".into(), hp, atk, attack_speed: 1.0, element: element.into(), spawn_pct: 100.0 }
    }

    #[test]
    fn stronger_hero_clears_faster_and_survives() {
        let mons = [enemy(1000.0, 50.0, "Physical")];
        let st = StageInput { level: 30.0, waves: 10.0, per_wave: 5.0, monsters: &mons, boss: None };
        let weak = evaluate(1, &fighter(50.0, 500.0, 50.0), &st);
        let strong = evaluate(2, &fighter(500.0, 5000.0, 800.0), &st);
        assert!(strong.clear_secs < weak.clear_secs);
        assert!(strong.wave_margin.unwrap() > weak.wave_margin.unwrap());
        assert_eq!(weak.verdict, "impossivel");
        assert_eq!(strong.verdict, "facil");
    }

    #[test]
    fn armor_does_not_reduce_elemental() {
        let f = fighter(100.0, 1000.0, 5000.0);
        let phys = f.incoming_dps(&enemy(1.0, 100.0, "Physical"), 50.0);
        let fire = f.incoming_dps(&enemy(1.0, 100.0, "Fire"), 50.0);
        assert!(phys < fire);
        assert!((fire - 100.0).abs() < 1e-9);
    }
}
