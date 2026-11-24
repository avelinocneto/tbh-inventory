//! Otimizador de builds.
//!
//! Cada herói tem 10 slots, cada um com 1 item. O objetivo (DPS, EHP, ...) não
//! é linear: os stats se multiplicam. Por isso a busca é feita em etapas:
//!
//! 1. Corta itens dominados por slot. Um item dominado tem todos os
//!    componentes relevantes ≤ aos de outro, logo nunca melhora o resultado.
//! 2. Gera uma solução gulosa por descida coordenada (troca um slot por vez).
//! 3. Limita os candidatos de cada slot aos melhores no contexto dessa solução.
//! 4. Faz um beam search slot a slot. Cada build parcial é avaliada
//!    completando os slots restantes com a escolha gulosa. Se o beam nunca
//!    precisa cortar, o resultado é exato (busca exaustiva).

use serde::{Deserialize, Serialize};

use crate::stats::{self, dps_of, ehp_of, stat_index, Acc, Mod, StatSet};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Objective {
    /// Maximiza o DPS: AD × AS × (1 + CC × (CD − 1))
    Dps,
    /// Maximiza a vida efetiva contra dano físico no nível de estágio dado
    Ehp,
    /// Maximiza DPS^w × EHP^(1−w)
    #[serde(rename_all = "camelCase")]
    Balanced { dps_weight: f64 },
    /// Maximiza um único stat final (ex.: IncreaseExpAmount para farm)
    Stat { stat: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Goal {
    pub objective: Objective,
    #[serde(default = "default_stage")]
    pub stage_level: f64,
    /// Restrição opcional: EHP mínimo exigido
    #[serde(default)]
    pub min_ehp: Option<f64>,
}

fn default_stage() -> f64 {
    50.0
}

impl Goal {
    pub fn relevant_stats(&self) -> Vec<usize> {
        let dps = vec![stats::AD, stats::AS, stats::CC, stats::CD];
        let ehp = vec![stats::HP, stats::ARMOR, stats::dr_idx(), stats::pdr_idx()];
        let mut v = match &self.objective {
            Objective::Dps => dps,
            Objective::Ehp => ehp.clone(),
            Objective::Balanced { .. } => [dps, ehp.clone()].concat(),
            Objective::Stat { stat } => vec![stat_index(stat).unwrap_or(stats::AD)],
        };
        if self.min_ehp.is_some() {
            v.extend(ehp);
        }
        v
    }

    /// Valor do objetivo (sem penalidade) e se cumpre as restrições.
    pub fn score(&self, set: &StatSet, acc: &Acc) -> (f64, bool) {
        let value = match &self.objective {
            Objective::Dps => dps_of(set, acc),
            Objective::Ehp => ehp_of(set, acc, self.stage_level),
            Objective::Balanced { dps_weight } => {
                let w = dps_weight.clamp(0.0, 1.0);
                let d = dps_of(set, acc).max(1e-9);
                let e = ehp_of(set, acc, self.stage_level).max(1e-9);
                d.powf(w) * e.powf(1.0 - w)
            }
            Objective::Stat { stat } => set.value(acc, stat_index(stat).unwrap_or(stats::AD)),
        };
        let meets = match self.min_ehp {
            Some(min) if min > 0.0 => ehp_of(set, acc, self.stage_level) >= min,
            _ => true,
        };
        (value, meets)
    }

    /// Valor usado para ranquear durante a busca (penaliza restrição violada).
    pub fn rank(&self, set: &StatSet, acc: &Acc) -> f64 {
        let (value, meets) = self.score(set, acc);
        if meets {
            return value;
        }
        let min = self.min_ehp.unwrap_or(1.0).max(1e-9);
        let ratio = (ehp_of(set, acc, self.stage_level) / min).clamp(0.0, 1.0);
        value * ratio.powi(3) * 0.5
    }
}

#[derive(Debug, Clone)]
pub struct ItemCand {
    pub id: String,
    pub mods: Vec<Mod>,
}

#[derive(Debug, Clone)]
pub struct OptOptions {
    pub top_n: usize,
    pub beam_width: usize,
    pub per_slot_limit: usize,
}

impl Default for OptOptions {
    fn default() -> Self {
        OptOptions { top_n: 5, beam_width: 4000, per_slot_limit: 40 }
    }
}

#[derive(Debug, Clone)]
pub struct OptBuild {
    pub picks: Vec<Option<String>>,
    pub value: f64,
    pub meets: bool,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OptStats {
    pub candidates_per_slot: Vec<usize>,
    pub after_pruning: Vec<usize>,
    pub evaluated: u64,
    pub exhaustive: bool,
}

/// Remove candidatos dominados e duplicados (no espaço dos stats relevantes).
fn prune(cands: Vec<(usize, Acc)>) -> Vec<(usize, Acc)> {
    let mut keep: Vec<(usize, Acc)> = Vec::with_capacity(cands.len());
    'outer: for (i, (idx, acc)) in cands.iter().enumerate() {
        for (j, (_, other)) in cands.iter().enumerate() {
            if i == j {
                continue;
            }
            if other.dominates(acc) || (j < i && other == acc) {
                continue 'outer;
            }
        }
        keep.push((*idx, acc.clone()));
    }
    keep
}

pub fn optimize(backdrop: &[Mod], slots: &[Vec<ItemCand>], goal: &Goal, opt: &OptOptions) -> (Vec<OptBuild>, OptStats) {
    let set = StatSet::new(goal.relevant_stats());
    let base = set.acc_from(backdrop);
    let zero = Acc::zero(set.len());
    let n = slots.len();
    let mut info = OptStats { candidates_per_slot: slots.iter().map(|s| s.len()).collect(), ..Default::default() };

    let mut cands: Vec<Vec<(usize, Acc)>> = slots
        .iter()
        .map(|s| prune(s.iter().enumerate().map(|(i, c)| (i, set.acc_from(&c.mods))).collect()))
        .collect();
    info.after_pruning = cands.iter().map(|c| c.len()).collect();

    // --- solução gulosa por descida coordenada -----------------------------
    let mut pick: Vec<Option<usize>> = vec![None; n];
    let others_acc = |pick: &Vec<Option<usize>>, cands: &Vec<Vec<(usize, Acc)>>, skip: usize| {
        let mut acc = base.clone();
        for (s, p) in pick.iter().enumerate() {
            if s != skip {
                if let Some(p) = p {
                    acc.merge(&cands[s][*p].1);
                }
            }
        }
        acc
    };
    for _ in 0..8 {
        let mut changed = false;
        for s in 0..n {
            if cands[s].is_empty() {
                continue;
            }
            let others = others_acc(&pick, &cands, s);
            let best = (0..cands[s].len())
                .map(|c| (c, goal.rank(&set, &others.merged(&cands[s][c].1))))
                .max_by(|a, b| a.1.total_cmp(&b.1))
                .map(|x| x.0);
            if best != pick[s] {
                pick[s] = best;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }

    // --- limita candidatos por slot -----------------------------------------
    let mut capped = false;
    for s in 0..n {
        if cands[s].len() <= opt.per_slot_limit {
            continue;
        }
        capped = true;
        let others = others_acc(&pick, &cands, s);
        let greedy_idx = pick[s].map(|p| cands[s][p].0);
        let mut scored: Vec<(f64, (usize, Acc))> = cands[s]
            .drain(..)
            .map(|c| (goal.rank(&set, &others.merged(&c.1)), c))
            .collect();
        scored.sort_by(|a, b| b.0.total_cmp(&a.0));
        scored.truncate(opt.per_slot_limit);
        cands[s] = scored.into_iter().map(|x| x.1).collect();
        pick[s] = cands[s].iter().position(|c| Some(c.0) == greedy_idx).or(Some(0));
    }

    // --- preenchimento guloso dos slots restantes ---------------------------
    let mut suffix = vec![zero.clone(); n + 1];
    for s in (0..n).rev() {
        let mut acc = suffix[s + 1].clone();
        if let Some(p) = pick[s] {
            acc.merge(&cands[s][p].1);
        }
        suffix[s] = acc;
    }

    // --- beam search --------------------------------------------------------
    struct Partial {
        acc: Acc,
        picks: Vec<Option<usize>>,
    }
    let mut beam = vec![Partial { acc: base.clone(), picks: Vec::with_capacity(n) }];
    let mut exhaustive = true;
    for s in 0..n {
        if cands[s].is_empty() {
            for p in beam.iter_mut() {
                p.picks.push(None);
            }
            continue;
        }
        let mut next: Vec<(f64, Partial)> = Vec::with_capacity(beam.len() * cands[s].len());
        for p in &beam {
            for (ci, c) in cands[s].iter().enumerate() {
                let acc = p.acc.merged(&c.1);
                let r = goal.rank(&set, &acc.merged(&suffix[s + 1]));
                let mut picks = p.picks.clone();
                picks.push(Some(ci));
                next.push((r, Partial { acc, picks }));
            }
        }
        info.evaluated += next.len() as u64;
        if next.len() > opt.beam_width {
            exhaustive = false;
            next.select_nth_unstable_by(opt.beam_width, |a, b| b.0.total_cmp(&a.0));
            next.truncate(opt.beam_width);
        }
        beam = next.into_iter().map(|x| x.1).collect();
    }
    // Cortar itens dominados não perde a melhor build; cortar pelo limite ou
    // pelo beam pode perder.
    info.exhaustive = exhaustive && !capped;

    let mut builds: Vec<OptBuild> = beam
        .into_iter()
        .map(|p| {
            let (value, meets) = goal.score(&set, &p.acc);
            OptBuild {
                picks: p
                    .picks
                    .iter()
                    .enumerate()
                    .map(|(s, ci)| ci.map(|ci| slots[s][cands[s][ci].0].id.clone()))
                    .collect(),
                value,
                meets,
            }
        })
        .collect();
    builds.sort_by(|a, b| b.meets.cmp(&a.meets).then(b.value.total_cmp(&a.value)));
    builds.truncate(opt.top_n.max(1));
    (builds, info)
}

/// Pontuação de uma build específica (lista de mods completa).
pub fn evaluate(mods: &[Mod], goal: &Goal) -> (f64, bool) {
    let set = StatSet::new(goal.relevant_stats());
    goal.score(&set, &set.acc_from(mods))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stats::ModKind;

    struct Lcg(u64);
    impl Lcg {
        fn next(&mut self) -> f64 {
            self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            ((self.0 >> 33) as f64) / ((1u64 << 31) as f64)
        }
    }

    fn random_slots(seed: u64, n_slots: usize, per_slot: usize) -> Vec<Vec<ItemCand>> {
        let mut rng = Lcg(seed);
        let kinds = [ModKind::Flat, ModKind::Additive, ModKind::Multiplicative];
        (0..n_slots)
            .map(|s| {
                (0..per_slot)
                    .map(|i| {
                        let mods = (0..3)
                            .map(|_| Mod {
                                stat: [stats::AD, stats::AS, stats::CC, stats::CD, stats::HP, stats::ARMOR]
                                    [(rng.next() * 6.0) as usize % 6],
                                kind: kinds[(rng.next() * 3.0) as usize % 3],
                                raw: (rng.next() * 400.0).round(),
                            })
                            .collect();
                        ItemCand { id: format!("{s}-{i}"), mods }
                    })
                    .collect()
            })
            .collect()
    }

    fn backdrop() -> Vec<Mod> {
        [("AttackDamage", 20.0), ("AttackSpeed", 90.0), ("CriticalChance", 50.0), ("CriticalDamage", 1400.0), ("MaxHp", 300.0), ("Armor", 50.0)]
            .iter()
            .map(|(s, r)| Mod::new(s, ModKind::Flat, *r).unwrap())
            .collect()
    }

    fn brute_force(slots: &[Vec<ItemCand>], goal: &Goal) -> f64 {
        let bd = backdrop();
        let mut best = f64::MIN;
        let mut idx = vec![0usize; slots.len()];
        loop {
            let mut mods = bd.clone();
            for (s, i) in idx.iter().enumerate() {
                mods.extend(slots[s][*i].mods.iter().copied());
            }
            let (v, meets) = evaluate(&mods, goal);
            if meets && v > best {
                best = v;
            }
            let mut s = 0;
            loop {
                if s == slots.len() {
                    return best;
                }
                idx[s] += 1;
                if idx[s] < slots[s].len() {
                    break;
                }
                idx[s] = 0;
                s += 1;
            }
        }
    }

    #[test]
    fn matches_brute_force() {
        for seed in 1..15 {
            let slots = random_slots(seed, 5, 6);
            for goal in [
                Goal { objective: Objective::Dps, stage_level: 50.0, min_ehp: None },
                Goal { objective: Objective::Ehp, stage_level: 50.0, min_ehp: None },
                Goal { objective: Objective::Balanced { dps_weight: 0.6 }, stage_level: 30.0, min_ehp: None },
            ] {
                let expected = brute_force(&slots, &goal);
                let (builds, _) = optimize(&backdrop(), &slots, &goal, &OptOptions::default());
                assert!(
                    (builds[0].value - expected).abs() <= expected.abs() * 1e-9,
                    "seed {seed} {:?}: {} vs {}",
                    goal.objective,
                    builds[0].value,
                    expected
                );
            }
        }
    }

    #[test]
    fn small_beam_stays_close() {
        let slots = random_slots(99, 10, 30);
        let goal = Goal { objective: Objective::Dps, stage_level: 50.0, min_ehp: None };
        let (exact, _) = optimize(&backdrop(), &slots, &goal, &OptOptions { top_n: 1, beam_width: 200_000, per_slot_limit: 100 });
        let (approx, info) = optimize(&backdrop(), &slots, &goal, &OptOptions { top_n: 1, beam_width: 50, per_slot_limit: 10 });
        assert!(approx[0].value >= exact[0].value * 0.98, "{} vs {} ({info:?})", approx[0].value, exact[0].value);
    }

    #[test]
    fn respects_min_ehp() {
        let slots = random_slots(7, 4, 6);
        let free = Goal { objective: Objective::Dps, stage_level: 50.0, min_ehp: None };
        let (b0, _) = optimize(&backdrop(), &slots, &free, &OptOptions::default());
        // Exige um pouco mais de EHP do que a melhor build de DPS tem
        let set = StatSet::all();
        let mut mods = backdrop();
        for (s, id) in b0[0].picks.iter().enumerate() {
            let id = id.as_ref().unwrap();
            mods.extend(slots[s].iter().find(|c| &c.id == id).unwrap().mods.iter().copied());
        }
        let ehp = ehp_of(&set, &set.acc_from(&mods), 50.0);
        let goal = Goal { min_ehp: Some(ehp * 1.05), ..free };
        let expected = brute_force(&slots, &goal);
        let (b1, _) = optimize(&backdrop(), &slots, &goal, &OptOptions::default());
        if expected > f64::MIN {
            assert!(b1[0].meets);
            assert!((b1[0].value - expected).abs() <= expected * 1e-9);
        }
    }
}
