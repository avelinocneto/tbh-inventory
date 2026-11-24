import { Fragment, useMemo, useState } from "react";
import { api, errMsg, type HeroView, type ItemView } from "../api";
import { GearLabel, GradeBadge, ItemName, ModsList } from "../components";
import { GEAR_LABELS, GRADE_LABELS, GRADE_ORDER, LOCATION_LABELS, SLOT_LABELS, heroName } from "../labels";

interface Props {
  items: ItemView[];
  heroes: HeroView[];
  onChanged: () => void;
  notify: (msg: string, kind?: "ok" | "err") => void;
}

type SortKey = "grade" | "level" | "name" | "gear";

export default function Inventory({ items, heroes, onChanged, notify }: Props) {
  const [q, setQ] = useState("");
  const [gear, setGear] = useState("");
  const [minGrade, setMinGrade] = useState(0);
  const [loc, setLoc] = useState("");
  const [sort, setSort] = useState<SortKey>("grade");
  const [open, setOpen] = useState<string | null>(null);

  const heroByKey = useMemo(() => new Map(heroes.map((h) => [h.heroKey, h])), [heroes]);

  const filtered = useMemo(() => {
    const s = q.trim().toLowerCase();
    const list = items.filter(
      (i) =>
        (!gear || i.gear === gear) &&
        i.gradeRank >= minGrade &&
        (!loc || i.location === loc) &&
        (!s ||
          i.namePt.toLowerCase().includes(s) ||
          i.nameEn.toLowerCase().includes(s) ||
          i.mods.some((m) => m.stat.toLowerCase().includes(s)) ||
          i.note.toLowerCase().includes(s)),
    );
    const cmp: Record<SortKey, (a: ItemView, b: ItemView) => number> = {
      grade: (a, b) => b.gradeRank - a.gradeRank || b.level - a.level,
      level: (a, b) => b.level - a.level || b.gradeRank - a.gradeRank,
      name: (a, b) => (a.namePt || a.nameEn).localeCompare(b.namePt || b.nameEn),
      gear: (a, b) => a.gear.localeCompare(b.gear) || b.gradeRank - a.gradeRank,
    };
    return [...list].sort(cmp[sort]);
  }, [items, q, gear, minGrade, loc, sort]);

  const gearsPresent = useMemo(() => [...new Set(items.map((i) => i.gear))].sort(), [items]);

  async function toggleLock(i: ItemView) {
    try {
      await api.setItemFlag(i.uid, !i.locked, i.note);
      onChanged();
    } catch (e) {
      notify(errMsg(e), "err");
    }
  }

  async function saveNote(i: ItemView, note: string) {
    if (note === i.note) return;
    try {
      await api.setItemFlag(i.uid, i.locked, note);
      onChanged();
    } catch (e) {
      notify(errMsg(e), "err");
    }
  }

  if (!items.length) {
    return <div className="page empty">Importe seu save na aba Início para ver o inventário.</div>;
  }

  return (
    <div className="page">
      <div className="toolbar">
        <input className="search" placeholder="Buscar por nome, stat ou nota…" value={q} onChange={(e) => setQ(e.target.value)} />
        <select value={gear} onChange={(e) => setGear(e.target.value)}>
          <option value="">Todos os tipos</option>
          {gearsPresent.map((g) => (
            <option key={g} value={g}>
              {GEAR_LABELS[g] ?? g}
            </option>
          ))}
        </select>
        <select value={minGrade} onChange={(e) => setMinGrade(Number(e.target.value))}>
          {GRADE_ORDER.map((g, i) => (
            <option key={g} value={i}>
              {i === 0 ? "Qualquer raridade" : `${GRADE_LABELS[g]} ou melhor`}
            </option>
          ))}
        </select>
        <select value={loc} onChange={(e) => setLoc(e.target.value)}>
          <option value="">Todos os locais</option>
          {Object.entries(LOCATION_LABELS).map(([k, v]) => (
            <option key={k} value={k}>
              {v}
            </option>
          ))}
        </select>
        <select value={sort} onChange={(e) => setSort(e.target.value as SortKey)}>
          <option value="grade">Ordenar: raridade</option>
          <option value="level">Ordenar: nível</option>
          <option value="gear">Ordenar: tipo</option>
          <option value="name">Ordenar: nome</option>
        </select>
        <span className="muted">
          {filtered.length} de {items.length}
        </span>
      </div>

      <table className="grid items">
        <thead>
          <tr>
            <th></th>
            <th>Item</th>
            <th>Tipo</th>
            <th>Raridade</th>
            <th>Nível</th>
            <th>Onde</th>
            <th>Stats</th>
          </tr>
        </thead>
        <tbody>
          {filtered.map((i) => (
            <Fragment key={i.uid}>
              <tr className={open === i.uid ? "open" : ""} onClick={() => setOpen(open === i.uid ? null : i.uid)}>
                <td>
                  <button
                    className={`icon-btn ${i.locked ? "on" : ""}`}
                    title={i.locked ? "Protegido: nunca sugerir descartar" : "Proteger item"}
                    onClick={(e) => {
                      e.stopPropagation();
                      toggleLock(i);
                    }}
                  >
                    {i.locked ? "🔒" : "🔓"}
                  </button>
                </td>
                <td>
                  <ItemName name={i.namePt || i.nameEn} grade={i.grade} />
                  {i.uniqueMod && <span className="star" title={i.uniqueMod}> ★</span>}
                  {i.note && <div className="note">{i.note}</div>}
                </td>
                <td>
                  <GearLabel gear={i.gear} />
                </td>
                <td>
                  <GradeBadge grade={i.grade} />
                </td>
                <td>{i.level}</td>
                <td>
                  {i.location === "equipped" && i.heroKey != null
                    ? `${heroName(heroByKey.get(i.heroKey))} · ${SLOT_LABELS[i.slot ?? 0]}`
                    : LOCATION_LABELS[i.location]}
                </td>
                <td>
                  <ModsList item={i} compact />
                </td>
              </tr>
              {open === i.uid && (
                <tr className="detail">
                  <td></td>
                  <td colSpan={6}>
                    <div className="detail-grid">
                      <ModsList item={i} />
                      <label>
                        Nota
                        <input defaultValue={i.note} placeholder="ex.: guardar para o Sorcerer" onBlur={(e) => saveNote(i, e.target.value)} />
                      </label>
                      <div className="muted small">
                        {i.nameEn} · ID {i.itemKey} · UID {i.uid}
                      </div>
                    </div>
                  </td>
                </tr>
              )}
            </Fragment>
          ))}
        </tbody>
      </table>
    </div>
  );
}
