import { useState } from "react";
import type { Goal, ItemView, Objective, Summary } from "./api";
import { GEAR_LABELS, GRADE_LABELS, OBJECTIVE_STATS, fmtNum, statLabel } from "./labels";

export function GradeBadge({ grade }: { grade: string | null | undefined }) {
  if (!grade) return null;
  return <span className={`grade grade-${grade.toLowerCase()}`}>{GRADE_LABELS[grade] ?? grade}</span>;
}

export function ItemName({ name, grade }: { name: string; grade: string }) {
  return <span className={`item-name text-${grade.toLowerCase()}`}>{name}</span>;
}

export function GearLabel({ gear }: { gear: string | null | undefined }) {
  return <>{gear ? GEAR_LABELS[gear] ?? gear : "—"}</>;
}

const SRC_LABEL: Record<string, string> = { base: "base", inherent: "inerente", enchant: "encant." };

export function ModsList({ item, compact }: { item: ItemView; compact?: boolean }) {
  return (
    <ul className={compact ? "mods compact" : "mods"}>
      {item.mods.map((m, i) => (
        <li key={i} className={`mod src-${m.src}`} title={`${m.kind} · raw ${m.raw}`}>
          <span className="mod-val">{m.display}</span> <span className="mod-stat">{statLabel(m.stat)}</span>
          {!compact && <span className="mod-src">{SRC_LABEL[m.src] ?? m.src}{m.tier ? ` T${m.tier}` : ""}</span>}
        </li>
      ))}
      {item.uniqueMod && <li className="mod unique">★ {item.uniqueMod}</li>}
    </ul>
  );
}

export const DEFAULT_GOAL: Goal = { objective: { kind: "dps" }, stageLevel: 50, minEhp: null };

export function GoalForm({ goal, onChange }: { goal: Goal; onChange: (g: Goal) => void }) {
  const o = goal.objective;
  const setObj = (objective: Objective) => onChange({ ...goal, objective });
  const [useMin, setUseMin] = useState(goal.minEhp != null);
  return (
    <div className="goal-form">
      <label>
        Objetivo
        <select
          value={o.kind}
          onChange={(e) => {
            const k = e.target.value as Objective["kind"];
            setObj(
              k === "balanced"
                ? { kind: "balanced", dpsWeight: 0.7 }
                : k === "stat"
                  ? { kind: "stat", stat: "IncreaseExpAmount" }
                  : { kind: k },
            );
          }}
        >
          <option value="dps">Máximo DPS</option>
          <option value="ehp">Máxima sobrevivência (EHP)</option>
          <option value="balanced">Equilibrado DPS × EHP</option>
          <option value="stat">Maximizar um stat (farm, etc.)</option>
        </select>
      </label>
      {o.kind === "balanced" && (
        <label>
          Peso do DPS: {Math.round(o.dpsWeight * 100)}%
          <input
            type="range"
            min={0}
            max={1}
            step={0.05}
            value={o.dpsWeight}
            onChange={(e) => setObj({ kind: "balanced", dpsWeight: Number(e.target.value) })}
          />
        </label>
      )}
      {o.kind === "stat" && (
        <label>
          Stat
          <select value={o.stat} onChange={(e) => setObj({ kind: "stat", stat: e.target.value })}>
            {OBJECTIVE_STATS.map((s) => (
              <option key={s} value={s}>
                {statLabel(s)}
              </option>
            ))}
          </select>
        </label>
      )}
      <label title="Usado no cálculo da armadura: redução = A / (A + 14 × nível + 12), máx. 75%">
        Nível do estágio (armadura)
        <input
          type="number"
          min={1}
          max={200}
          value={goal.stageLevel}
          onChange={(e) => onChange({ ...goal, stageLevel: Math.max(1, Number(e.target.value) || 1) })}
        />
      </label>
      <label className="inline">
        <input
          type="checkbox"
          checked={useMin}
          onChange={(e) => {
            setUseMin(e.target.checked);
            onChange({ ...goal, minEhp: e.target.checked ? goal.minEhp ?? 10000 : null });
          }}
        />
        Exigir EHP mínimo
      </label>
      {useMin && (
        <label>
          EHP mínimo
          <input
            type="number"
            min={0}
            step={1000}
            value={goal.minEhp ?? 0}
            onChange={(e) => onChange({ ...goal, minEhp: Number(e.target.value) || 0 })}
          />
        </label>
      )}
    </div>
  );
}

export function SummaryTable({ s, compare }: { s: Summary; compare?: Summary }) {
  const rows: [string, keyof Summary, (n: number) => string][] = [
    ["DPS", "dps", (n) => fmtNum(n, 1)],
    ["EHP", "ehp", (n) => fmtNum(n)],
    ["Dano de ataque", "attackDamage", (n) => fmtNum(n)],
    ["Vel. de ataque", "attackSpeed", (n) => n.toFixed(2) + "/s"],
    ["Chance crítica", "critChance", (n) => (n * 100).toFixed(1) + "%"],
    ["Dano crítico", "critDamage", (n) => Math.round(n * 100) + "%"],
    ["Vida máx.", "maxHp", (n) => fmtNum(n)],
    ["Armadura", "armor", (n) => fmtNum(n) ],
    ["Redução (armadura)", "armorReduction", (n) => (n * 100).toFixed(1) + "%"],
    ["Redução de dano", "damageReduction", (n) => n.toFixed(1) + "%"],
    ["Bônus EXP", "expMultiplier", (n) => Math.round(n * 100) + "%"],
    ["Bônus ouro", "goldMultiplier", (n) => Math.round(n * 100) + "%"],
  ];
  return (
    <table className="summary">
      <tbody>
        {rows.map(([label, key, f]) => {
          const v = s[key];
          const c = compare?.[key];
          const diff = c != null && c !== 0 ? (v / c - 1) * 100 : null;
          return (
            <tr key={key}>
              <th>{label}</th>
              <td>{f(v)}</td>
              {compare && (
                <td className={diff == null || Math.abs(diff) < 0.05 ? "muted" : diff > 0 ? "pos" : "neg"}>
                  {diff == null || Math.abs(diff) < 0.05 ? "" : `${diff > 0 ? "+" : ""}${diff.toFixed(1)}%`}
                </td>
              )}
            </tr>
          );
        })}
      </tbody>
    </table>
  );
}
