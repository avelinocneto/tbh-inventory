import type { Goal, HeroView, Objective } from "./api";

export const SLOT_LABELS = [
  "Arma principal",
  "Arma secundária",
  "Elmo",
  "Armadura",
  "Luvas",
  "Botas",
  "Amuleto",
  "Brinco",
  "Anel",
  "Bracelete",
];

export const GEAR_LABELS: Record<string, string> = {
  SWORD: "Espada",
  BOW: "Arco",
  STAFF: "Cajado",
  SCEPTER: "Cetro",
  CROSSBOW: "Besta",
  AXE: "Machado",
  SHIELD: "Escudo",
  ARROW: "Flechas",
  ORB: "Orbe",
  TOME: "Tomo",
  BOLT: "Virotes",
  HATCHET: "Machadinha",
  HELMET: "Elmo",
  ARMOR: "Armadura",
  GLOVES: "Luvas",
  BOOTS: "Botas",
  AMULET: "Amuleto",
  EARING: "Brinco",
  RING: "Anel",
  BRACER: "Bracelete",
};

export const GRADE_LABELS: Record<string, string> = {
  COMMON: "Comum",
  UNCOMMON: "Incomum",
  RARE: "Raro",
  LEGENDARY: "Lendário",
  IMMORTAL: "Imortal",
  ARCANA: "Arcana",
  BEYOND: "Beyond",
  CELESTIAL: "Celestial",
  DIVINE: "Divino",
  COSMIC: "Cósmico",
};

export const GRADE_ORDER = Object.keys(GRADE_LABELS);

export const STAT_LABELS: Record<string, string> = {
  AttackDamage: "Dano de ataque",
  AttackSpeed: "Vel. de ataque",
  CriticalChance: "Chance crítica",
  CriticalDamage: "Dano crítico",
  MaxHp: "Vida máx.",
  Armor: "Armadura",
  MovementSpeed: "Vel. de movimento",
  AreaOfEffect: "Área de efeito",
  CooldownReduction: "Redução de recarga",
  CastSpeed: "Vel. de conjuração",
  BlockChance: "Chance de bloqueio",
  DodgeChance: "Chance de esquiva",
  Multistrike: "Multigolpe",
  HpLeech: "Roubo de vida",
  HpRegenPerSec: "Regen. de vida/s",
  AddHpPerHit: "Vida por acerto",
  AddHpPerKill: "Vida por abate",
  DamageReduction: "Redução de dano",
  PhysicalDamageReduction: "Redução de dano físico",
  AllElementalResistance: "Resist. elemental",
  FireResistance: "Resist. fogo",
  ColdResistance: "Resist. gelo",
  LightningResistance: "Resist. raio",
  ChaosResistance: "Resist. caos",
  PhysicalDamagePercent: "% dano físico",
  FireDamagePercent: "% dano de fogo",
  ColdDamagePercent: "% dano de gelo",
  LightningDamagePercent: "% dano de raio",
  ChaosDamagePercent: "% dano de caos",
  ProjectileCount: "Projéteis",
  IncreaseExpAmount: "Bônus de EXP",
  IncreaseGoldAmount: "Bônus de ouro",
  AdditionalExp: "EXP adicional",
  AddAllSkillLevel: "+Nível de habilidades",
  IncreaseMeleeDamage: "Dano corpo a corpo",
  IncreaseProjectileDamage: "Dano de projétil",
  IncreaseAreaOfEffectDamage: "Dano em área",
  IncreaseSummonDamage: "Dano de invocação",
};

export function statLabel(stat: string): string {
  return STAT_LABELS[stat] ?? stat.replace(/([a-z])([A-Z])/g, "$1 $2");
}

/** Stats que fazem sentido como objetivo "maximizar um stat". */
export const OBJECTIVE_STATS = [
  "IncreaseExpAmount",
  "IncreaseGoldAmount",
  "MovementSpeed",
  "MaxHp",
  "Armor",
  "AttackDamage",
  "AttackSpeed",
  "CriticalChance",
  "CriticalDamage",
  "CooldownReduction",
  "CastSpeed",
  "AreaOfEffect",
  "BlockChance",
  "DodgeChance",
  "HpRegenPerSec",
];

export function objectiveLabel(o: Objective): string {
  switch (o.kind) {
    case "dps":
      return "Máximo DPS";
    case "ehp":
      return "Máxima sobrevivência (EHP)";
    case "balanced":
      return `Equilibrado (${Math.round(o.dpsWeight * 100)}% DPS)`;
    case "stat":
      return `Máximo ${statLabel(o.stat)}`;
  }
}

export function goalLabel(g: Goal): string {
  let s = objectiveLabel(g.objective);
  if (g.minEhp) s += ` · EHP ≥ ${fmtNum(g.minEhp)}`;
  return s;
}

export function heroName(h: HeroView | undefined): string {
  if (!h) return "—";
  return h.namePt || h.nameEn;
}

export function fmtNum(n: number, digits = 0): string {
  if (!isFinite(n)) return "—";
  const abs = Math.abs(n);
  if (abs >= 1e9) return (n / 1e9).toFixed(2) + "B";
  if (abs >= 1e6) return (n / 1e6).toFixed(2) + "M";
  if (abs >= 1e4) return (n / 1e3).toFixed(1) + "k";
  return n.toLocaleString("pt-BR", { maximumFractionDigits: digits, minimumFractionDigits: digits });
}

export function fmtPct(n: number | null | undefined, digits = 1): string {
  if (n == null || !isFinite(n)) return "—";
  return `${n > 0 ? "+" : ""}${n.toFixed(digits)}%`;
}

export const LOCATION_LABELS: Record<string, string> = {
  equipped: "Equipado",
  inventory: "Inventário",
  stash: "Baú",
  trading: "Navio de troca",
  other: "Outro",
};

/** Códigos de moeda da Steam. */
export const CURRENCIES: Record<number, string> = { 7: "BRL", 1: "USD", 3: "EUR" };

export function fmtMoney(cents: number | null | undefined, currency: number | null | undefined): string {
  if (cents == null) return "—";
  const code = CURRENCIES[currency ?? 7] ?? "BRL";
  return (cents / 100).toLocaleString("pt-BR", { style: "currency", currency: code });
}

export function formationLabel(h: HeroView | undefined): string {
  if (!h) return "";
  return h.formationPos != null ? `Formação #${h.formationPos}` : "Reserva";
}
