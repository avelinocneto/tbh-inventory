import { useEffect, useMemo, useState } from "react";
import { api, errMsg, type HeroView, type SkillNodeView, type SkillPlan } from "../api";
import { fmtNum, fmtPct, heroName } from "../labels";

interface Props {
  heroes: HeroView[];
  hasItems: boolean;
  notify: (msg: string, kind?: "ok" | "err") => void;
}

const CATEGORY: Record<string, string> = {
  dano: "Dano",
  buff: "Buff",
  sobrevivencia: "Sobrevivência",
  utilidade: "Utilidade",
};

function LevelCell({ n }: { n: SkillNodeView }) {
  const diff = n.recommendedLevel - n.currentLevel;
  return (
    <span>
      <span className="muted">{n.currentLevel}</span>
      {diff !== 0 && (
        <>
          {" → "}
          <b className={diff > 0 ? "pos" : "neg"}>{n.recommendedLevel}</b>
        </>
      )}
      <span className="muted small"> / {n.maxLevel}</span>
    </span>
  );
}

export default function Skills({ heroes, hasItems, notify }: Props) {
  const available = heroes.filter((h) => h.unlocked).length ? heroes.filter((h) => h.unlocked) : heroes;
  const [heroKey, setHeroKey] = useState<number | null>(null);
  const [budget, setBudget] = useState<number | null>(null);
  const [slots, setSlots] = useState<number | null>(null);
  const [suggested, setSuggested] = useState(true);
  const [plan, setPlan] = useState<SkillPlan | null>(null);
  const [busy, setBusy] = useState(false);
  const [onlyChanges, setOnlyChanges] = useState(false);

  useEffect(() => {
    if (heroKey == null && available.length) setHeroKey(available[0].heroKey);
  }, [available, heroKey]);

  async function run(k = heroKey, b = budget, s = slots) {
    if (k == null) return;
    setBusy(true);
    try {
      const p = await api.skillPlan(k, b, s, suggested);
      setPlan(p);
      setBudget(p.budget);
      setSlots(p.slots);
    } catch (e) {
      notify(errMsg(e), "err");
    } finally {
      setBusy(false);
    }
  }

  useEffect(() => {
    if (heroKey != null && hasItems) run(heroKey, null, slots);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [heroKey, suggested, hasItems]);

  const tiers = useMemo(() => {
    const m = new Map<number, SkillNodeView[]>();
    for (const n of plan?.nodes ?? []) {
      if (onlyChanges && n.currentLevel === n.recommendedLevel) continue;
      m.set(n.tier, [...(m.get(n.tier) ?? []), n]);
    }
    return [...m.entries()].sort((a, b) => a[0] - b[0]);
  }, [plan, onlyChanges]);

  if (!hasItems) return <div className="page empty">Importe seu save na aba Início primeiro.</div>;

  const equipped = plan?.nodes.filter((n) => n.equippedRecommended) ?? [];
  const hero = heroes.find((h) => h.heroKey === heroKey);

  return (
    <div className="page optimizer">
      <aside className="card side">
        <h2>Habilidades</h2>
        <label>
          Herói
          <select value={heroKey ?? ""} onChange={(e) => setHeroKey(Number(e.target.value))}>
            {available.map((h) => (
              <option key={h.heroKey} value={h.heroKey}>
                {heroName(h)} ({h.class})
              </option>
            ))}
          </select>
        </label>
        <label title="1 ponto por nível do herói. Por padrão, os pontos que você já gastou no save.">
          Pontos para distribuir
          <input type="number" min={1} max={200} value={budget ?? ""} onChange={(e) => setBudget(Number(e.target.value) || null)} />
        </label>
        <label title="Vagas de habilidade ativa: 2 de base (suposição) + runa Skill Slot">
          Vagas de habilidade ativa
          <input type="number" min={1} max={6} value={slots ?? ""} onChange={(e) => setSlots(Number(e.target.value) || null)} />
        </label>
        <div className="seg">
          <button className={suggested ? "active" : ""} onClick={() => setSuggested(true)}>
            Itens sugeridos
          </button>
          <button className={!suggested ? "active" : ""} onClick={() => setSuggested(false)}>
            Itens atuais
          </button>
        </div>
        <button className="primary" disabled={busy} onClick={() => run()}>
          {busy ? "Calculando…" : "Recalcular"}
        </button>
        <p className="muted small">
          A árvore libera um novo nível a cada 10 pontos gastos. O objetivo segue o papel do herói ({plan?.role ?? "—"}),
          igual ao Configurador automático. Ativas de dano viram DPS pelos dados do jogo (multiplicador, recarga ou "a cada
          N ataques", bônus de elemento e de entrega). Buffs contam pelo tempo ativo, e curas e escudos contam como vida
          extra numa luta de 30 s.
        </p>
      </aside>

      <section className="results">
        {plan && (
          <>
            <div className="stat-row">
              <div className="card stat">
                <span className="muted small">Ganho no objetivo ({plan.role})</span>
                <b className={plan.deltaPct > 0.05 ? "pos" : "muted"}>{fmtPct(plan.deltaPct)}</b>
                <span className="muted small">
                  {plan.budget} pontos · você gastou {plan.currentPoints}
                </span>
              </div>
              <div className="card stat">
                <span className="muted small">DPS com habilidades</span>
                <b>{fmtNum(plan.recommended.dps, 1)}</b>
                <span className="muted small">atual {fmtNum(plan.current.dps, 1)}</span>
              </div>
              <div className="card stat">
                <span className="muted small">EHP com habilidades</span>
                <b>{fmtNum(plan.recommended.ehp)}</b>
                <span className="muted small">atual {fmtNum(plan.current.ehp)}</span>
              </div>
              <div className="card stat">
                <span className="muted small">Equipar nas {plan.slots} vagas</span>
                <b className="small-b">{equipped.length ? equipped.map((n) => n.namePt).join(" + ") : "nenhuma ativa"}</b>
              </div>
            </div>

            <div className="toolbar">
              <span className="muted">
                {heroName(hero)} · {hero?.class}
              </span>
              <span className="spacer" />
              <label className="inline">
                <input type="checkbox" checked={onlyChanges} onChange={(e) => setOnlyChanges(e.target.checked)} />
                Mostrar só o que muda
              </label>
            </div>

            {tiers.map(([tier, nodes]) => (
              <section className="card" key={tier}>
                <h3>
                  Nível {tier} da árvore <span className="muted small">libera com {nodes[0].groupReq} pontos gastos</span>
                </h3>
                <table className="grid skills">
                  <tbody>
                    {nodes.map((n) => (
                      <tr key={n.key} className={n.recommendedLevel !== n.currentLevel ? "changed" : ""}>
                        <td style={{ width: "34%" }}>
                          <b>{n.namePt}</b>
                          <div className="muted small">
                            {n.active ? `Ativa · ${CATEGORY[n.category ?? "utilidade"]}` : "Passiva"}
                            {n.equippedRecommended && <span className="role slot-tag">Equipar</span>}
                          </div>
                        </td>
                        <td className="small">{n.detail}</td>
                        <td style={{ width: 110, textAlign: "right" }}>
                          <LevelCell n={n} />
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </section>
            ))}
            <p className="muted small">
              Não entram no cálculo: dano em área contra vários alvos, sangramento, congelamento e lentidão, e efeitos
              especiais como armadilhas. Habilidades de grupo (bênçãos, cura, ressurreição) contam só para o próprio
              herói.
            </p>
          </>
        )}
        {!plan && <div className="empty">{busy ? "Calculando…" : "Escolha um herói."}</div>}
      </section>
    </div>
  );
}
