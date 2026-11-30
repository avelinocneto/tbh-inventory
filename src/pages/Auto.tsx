import { useMemo, useState } from "react";
import { api, errMsg, type AutoResponse, type HeroView } from "../api";
import { GearLabel, GradeBadge, ItemName } from "../components";
import { SLOT_LABELS, fmtNum, fmtPct, formationLabel, goalLabel, heroName } from "../labels";

interface Props {
  heroes: HeroView[];
  notify: (msg: string, kind?: "ok" | "err") => void;
}

function pctDiff(a: number, b: number): number | null {
  return b > 0 ? (a / b - 1) * 100 : null;
}

export default function Auto({ heroes, notify }: Props) {
  const [stage, setStage] = useState(50);
  const [includeTrading, setIncludeTrading] = useState(false);
  const [res, setRes] = useState<AutoResponse | null>(null);
  const [busy, setBusy] = useState(false);
  const heroByKey = useMemo(() => new Map(heroes.map((h) => [h.heroKey, h])), [heroes]);

  async function run() {
    setBusy(true);
    try {
      setRes(await api.autoConfigure(stage, includeTrading));
    } catch (e) {
      notify(errMsg(e), "err");
    } finally {
      setBusy(false);
    }
  }

  async function saveAll() {
    if (!res) return;
    try {
      for (const h of res.heroes) {
        await api.saveBuild(`Auto — ${heroName(heroByKey.get(h.heroKey))} (${h.role})`, h.heroKey, goalLabel(h.goal), h.suggested);
      }
      notify(`${res.heroes.length} builds salvas.`);
    } catch (e) {
      notify(errMsg(e), "err");
    }
  }

  return (
    <div className="page">
      <section className="card auto-head">
        <div>
          <h2>Configurador automático</h2>
          <p className="muted">
            Define o papel de cada herói pela classe (tanque, suporte, lutador, dano) e escolhe o equilíbrio entre dano e
            sobrevivência adequado. Depois distribui seus itens entre <b>todos os heróis desbloqueados ao mesmo tempo</b>,
            sem repetir item. Quem está na formação escolhe primeiro, e itens idênticos não são trocados entre heróis.
          </p>
        </div>
        <div className="auto-controls">
          <label title="Afeta o valor da armadura: redução = A / (A + 14 × nível + 12), máx. 75%">
            Nível do estágio onde você joga
            <input type="number" min={1} max={200} value={stage} onChange={(e) => setStage(Math.max(1, Number(e.target.value) || 1))} />
          </label>
          <label className="inline">
            <input type="checkbox" checked={includeTrading} onChange={(e) => setIncludeTrading(e.target.checked)} />
            Usar itens do navio de troca
          </label>
          <button className="primary" disabled={busy} onClick={run}>
            {busy ? "Calculando…" : "Sugerir o melhor para cada herói"}
          </button>
          {res && <button onClick={saveAll}>Salvar todas as builds</button>}
        </div>
      </section>

      {!res && <div className="empty">Clique em “Sugerir o melhor para cada herói”. Precisa ter importado o save.</div>}

      {res?.heroes.map((h) => {
        const hero = heroByKey.get(h.heroKey);
        const changes = h.suggested.picks.filter((p) => p.changed);
        const dDps = pctDiff(h.suggested.summary.dps, h.current.summary.dps);
        const dEhp = pctDiff(h.suggested.summary.ehp, h.current.summary.ehp);
        return (
          <section className="card auto-hero" key={h.heroKey}>
            <header className="row">
              <h3>
                {heroName(hero)} <span className="muted">{hero?.class}</span>
              </h3>
              <span className="role">{h.role}</span>
              <span className={hero?.formationPos != null ? "formation" : "formation bench"}>{formationLabel(hero)}</span>
              <span className="muted small">{goalLabel(h.goal)}</span>
              <span className="spacer" />
              <span className={dDps != null && dDps > 0.05 ? "pos" : dDps != null && dDps < -0.05 ? "neg" : "muted"}>DPS {fmtPct(dDps)}</span>
              <span className={dEhp != null && dEhp > 0.05 ? "pos" : dEhp != null && dEhp < -0.05 ? "neg" : "muted"}>EHP {fmtPct(dEhp)}</span>
            </header>
            <p className="reason">{h.reason}</p>
            <div className="cols">
              <div>
                {changes.length === 0 ? (
                  <p className="pos">A build atual já é a melhor com os seus itens. ✔</p>
                ) : (
                  <table className="grid picks">
                    <thead>
                      <tr>
                        <th>Slot</th>
                        <th>Trocar</th>
                        <th>Por</th>
                      </tr>
                    </thead>
                    <tbody>
                      {changes.map((p) => {
                        const cur = h.current.picks[p.slot];
                        return (
                          <tr key={p.slot} className="changed">
                            <td>
                              {SLOT_LABELS[p.slot]}
                              <div className="muted small">
                                <GearLabel gear={p.gear} />
                              </div>
                            </td>
                            <td>
                              {cur.uid ? <ItemName name={cur.namePt || cur.nameEn || "?"} grade={cur.grade ?? "COMMON"} /> : <span className="muted">vazio</span>}
                            </td>
                            <td>
                              {p.uid ? (
                                <>
                                  <ItemName name={p.namePt || p.nameEn || "?"} grade={p.grade ?? "COMMON"} /> <GradeBadge grade={p.grade} />{" "}
                                  <span className="muted small">nv {p.level}</span>
                                  {p.takenFromHero != null && (
                                    <div className="warn small">hoje está com {heroName(heroByKey.get(p.takenFromHero))}</div>
                                  )}
                                </>
                              ) : (
                                <span className="muted">deixar vazio</span>
                              )}
                            </td>
                          </tr>
                        );
                      })}
                    </tbody>
                  </table>
                )}
              </div>
              <div>
                <h4>O que mais rende para este herói agora</h4>
                <ol className="priorities">
                  {h.priorities.map((g, i) => (
                    <li key={g.label} className={i === 0 ? "top" : ""}>
                      <span>{g.label}</span>
                      <b className={g.gainPct > 0.05 ? "pos" : "muted"}>{fmtPct(g.gainPct)}</b>
                    </li>
                  ))}
                </ol>
                <p className="muted small">
                  Ganho no objetivo do herói com um pouco a mais de cada stat. Use para escolher encantamentos, gemas e
                  gravações. DPS sugerido {fmtNum(h.suggested.summary.dps, 1)} · EHP {fmtNum(h.suggested.summary.ehp)}
                </p>
              </div>
            </div>
          </section>
        );
      })}
      {res && <p className="muted small">Distribuição estabilizou em {res.rounds} rodada(s).</p>}
    </div>
  );
}
