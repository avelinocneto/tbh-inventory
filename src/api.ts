import { invoke } from "@tauri-apps/api/core";

export type ModKind = "FLAT" | "ADDITIVE" | "MULTIPLICATIVE";

export interface ImportInfo {
  file: string;
  importedAt: string;
  items: number;
  heroes: number;
  unknownItems: number;
}

export interface AppStatus {
  gameDataSource: string;
  gameItems: number;
  lastImport: ImportInfo | null;
  defaultSavePath: string | null;
  defaultSaveExists: boolean;
  dbPath: string;
}

export interface ModView {
  src: "base" | "inherent" | "enchant";
  stat: string;
  kind: ModKind;
  raw: number;
  display: string;
  tier: number | null;
}

export interface ItemView {
  uid: string;
  itemKey: number;
  known: boolean;
  nameEn: string;
  namePt: string;
  grade: string;
  gradeRank: number;
  gear: string;
  level: number;
  icon: string | null;
  uniqueMod: string | null;
  location: "equipped" | "inventory" | "stash" | "trading" | "other";
  heroKey: number | null;
  slot: number | null;
  locked: boolean;
  note: string;
  mods: ModView[];
}

export interface Summary {
  dps: number;
  ehp: number;
  attackDamage: number;
  attackSpeed: number;
  critChance: number;
  critDamage: number;
  maxHp: number;
  armor: number;
  armorReduction: number;
  damageReduction: number;
  physicalDamageReduction: number;
  movementSpeed: number;
  cooldownReduction: number;
  expMultiplier: number;
  goldMultiplier: number;
}

export interface HeroView {
  heroKey: number;
  class: string;
  nameEn: string;
  namePt: string;
  mainGear: string;
  subGear: string;
  unlocked: boolean;
  equipped: (string | null)[];
  summary: Summary;
}

export type Objective =
  | { kind: "dps" }
  | { kind: "ehp" }
  | { kind: "balanced"; dpsWeight: number }
  | { kind: "stat"; stat: string };

export interface Goal {
  objective: Objective;
  stageLevel: number;
  minEhp: number | null;
}

export interface PickView {
  slot: number;
  gear: string | null;
  uid: string | null;
  itemKey: number | null;
  nameEn: string | null;
  namePt: string | null;
  grade: string | null;
  level: number | null;
  icon: string | null;
  changed: boolean;
  takenFromHero: number | null;
}

export interface BuildView {
  picks: PickView[];
  summary: Summary;
  value: number;
  meets: boolean;
  deltaPct: number | null;
}

export interface OptStats {
  candidatesPerSlot: number[];
  afterPruning: number[];
  evaluated: number;
  exhaustive: boolean;
}

export interface OptimizeResponse {
  heroKey: number;
  current: BuildView;
  builds: BuildView[];
  stats: OptStats;
}

export interface ItemAdvice {
  uid: string;
  slot: number | null;
  swapDeltaPct: number | null;
  dominatedBy: number;
  usableHeroes: number;
  verdict: "equipped" | "locked" | "upgrade" | "discard" | "keep";
}

export interface SavedBuild {
  id: number;
  name: string;
  heroKey: number;
  objective: string;
  score: number;
  build: BuildView;
  createdAt: string;
}

export const api = {
  status: () => invoke<AppStatus>("app_status"),
  importSave: (path: string | null, password: string | null) =>
    invoke<ImportInfo>("import_save", { path, password }),
  refreshGameData: () => invoke<number>("refresh_game_data"),
  heroes: () => invoke<HeroView[]>("list_heroes"),
  inventory: () => invoke<ItemView[]>("list_inventory"),
  setItemFlag: (uid: string, locked: boolean, note: string) =>
    invoke<void>("set_item_flag", { uid, locked, note }),
  optimize: (req: {
    heroKey: number;
    goal: Goal;
    includeOtherHeroes: boolean;
    includeTrading: boolean;
    topN: number;
  }) => invoke<OptimizeResponse>("optimize", { req }),
  analyze: (heroKey: number, goal: Goal) => invoke<ItemAdvice[]>("analyze_items", { heroKey, goal }),
  saveBuild: (name: string, heroKey: number, objective: string, build: BuildView) =>
    invoke<number>("save_build", { name, heroKey, objective, build }),
  builds: () => invoke<SavedBuild[]>("list_builds"),
  deleteBuild: (id: number) => invoke<void>("delete_build", { id }),
};

export function errMsg(e: unknown): string {
  return typeof e === "string" ? e : e instanceof Error ? e.message : JSON.stringify(e);
}
