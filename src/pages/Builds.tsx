import { useEffect, useState } from "react";
import { api, errMsg, type HeroView, type SavedBuild } from "../api";
import { GradeBadge, ItemName, SummaryTable } from "../components";
import { SLOT_LABELS, fmtNum, heroName } from "../labels";

interface Props {
  heroes: HeroView[];
  notify: (msg: string, kind?: "ok" | "err") => void;
}

export default function Builds({ heroes, notify }: Props) {
  const [builds, setBuilds] = useState<SavedBuild[]>([]);
  const heroByKey = new Map(heroes.map((h) => [h.heroKey, h]));

  async function load() {
    try {
      setBuilds(await api.builds());
    } catch (e) {
      notify(errMsg(e), "err");
    }
  }
  useEffect(() => {
    load();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  async function remove(id: number) {
    try {
      await api.deleteBuild(id);
      load();
    } catch (e) {
      notify(errMsg(e), "err");
    }
  }

  if (!builds.length) return <div className="page empty">Nenhuma build salva. Use “Salvar build” no Otimizador.</div>;

  return (
    <div className="page builds">
      {builds.map((b) => (
        <section className="card" key={b.id}>
          <header className="row">
            <h3>{b.name}</h3>
            <span className="muted">
              {heroName(heroByKey.get(b.heroKey))} · {b.objective} · {b.createdAt}
            </span>
            <button className="danger" onClick={() => remove(b.id)}>
              Excluir
            </button>
          </header>
          <div className="cols">
            <ul className="build-list">
              {b.build.picks.map((p) => (
                <li key={p.slot}>
                  <span className="muted">{SLOT_LABELS[p.slot]}</span>{" "}
                  {p.uid ? (
                    <>
                      <ItemName name={p.namePt || p.nameEn || "?"} grade={p.grade ?? "COMMON"} /> <GradeBadge grade={p.grade} />
                    </>
                  ) : (
                    <span className="muted">vazio</span>
                  )}
                </li>
              ))}
            </ul>
            <div>
              <SummaryTable s={b.build.summary} />
              <p className="muted small">Pontuação: {fmtNum(b.score, 2)}</p>
            </div>
          </div>
        </section>
      ))}
    </div>
  );
}
