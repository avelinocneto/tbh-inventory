import { useCallback, useEffect, useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { api, errMsg, type AppStatus, type Goal, type HeroView, type ItemView, type UpdateInfo } from "./api";
import { DEFAULT_GOAL } from "./components";
import Home from "./pages/Home";
import Inventory from "./pages/Inventory";
import Optimizer from "./pages/Optimizer";
import Analysis from "./pages/Analysis";
import Builds from "./pages/Builds";
import Auto from "./pages/Auto";
import Market from "./pages/Market";
import Regions from "./pages/Regions";
import Skills from "./pages/Skills";

type Tab = "home" | "auto" | "skills" | "regions" | "inventory" | "optimizer" | "analysis" | "market" | "builds";

const TABS: [Tab, string][] = [
  ["home", "Início"],
  ["auto", "Configurador automático"],
  ["skills", "Habilidades"],
  ["regions", "Regiões"],
  ["inventory", "Inventário"],
  ["optimizer", "Otimizador manual"],
  ["analysis", "Análise de itens"],
  ["market", "Mercado"],
  ["builds", "Builds salvas"],
];

export default function App() {
  const [tab, setTab] = useState<Tab>("home");
  const [status, setStatus] = useState<AppStatus | null>(null);
  const [heroes, setHeroes] = useState<HeroView[]>([]);
  const [items, setItems] = useState<ItemView[]>([]);
  const [goal, setGoal] = useState<Goal>(DEFAULT_GOAL);
  const [heroKey, setHeroKey] = useState<number | null>(null);
  const [toast, setToast] = useState<{ msg: string; kind: "ok" | "err" } | null>(null);
  const [update, setUpdate] = useState<UpdateInfo | null>(null);
  const [updateHidden, setUpdateHidden] = useState(false);

  const checkUpdate = useCallback(
    async (manual = false) => {
      try {
        const u = await api.checkUpdate();
        setUpdate(u);
        setUpdateHidden(false);
        if (manual) notify(u.available ? `Nova versão ${u.latest} disponível.` : `Você já está na versão mais recente (v${u.current}).`);
      } catch (e) {
        if (manual) notify(`Não foi possível verificar: ${errMsg(e)}`, "err");
      }
    },
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [],
  );

  useEffect(() => {
    checkUpdate(false);
  }, [checkUpdate]);

  const notify = useCallback((msg: string, kind: "ok" | "err" = "ok") => {
    setToast({ msg, kind });
    window.setTimeout(() => setToast((t) => (t?.msg === msg ? null : t)), kind === "err" ? 8000 : 3500);
  }, []);

  const reload = useCallback(async () => {
    try {
      const [s, h, i] = await Promise.all([api.status(), api.heroes(), api.inventory()]);
      setStatus(s);
      setHeroes(h);
      setItems(i);
    } catch (e) {
      notify(errMsg(e), "err");
    }
  }, [notify]);

  useEffect(() => {
    reload();
  }, [reload]);

  return (
    <div className="app">
      <header className="topbar">
        <div className="brand">
          <span className="logo">◆</span> TBH Inventory
        </div>
        <nav>
          {TABS.map(([k, label]) => (
            <button key={k} className={tab === k ? "active" : ""} onClick={() => setTab(k)}>
              {label}
            </button>
          ))}
        </nav>
        <div className="status muted small">
          {status?.lastImport ? `Save: ${status.lastImport.importedAt}` : "Sem save importado"}
          <div>
            {update ? `v${update.current}` : ""}{" "}
            <button className="link small" onClick={() => checkUpdate(true)}>
              verificar atualização
            </button>
          </div>
        </div>
      </header>
      {update?.available && !updateHidden && (
        <div className="update-bar">
          <span>
            <b>Nova versão {update.latest} disponível</b> <span className="muted">(você está na v{update.current})</span>
          </span>
          <span className="spacer" />
          {update.installerUrl && (
            <button className="primary" onClick={() => openUrl(update.installerUrl!).catch((e) => notify(errMsg(e), "err"))}>
              Baixar e instalar
            </button>
          )}
          <button onClick={() => openUrl(update.releaseUrl).catch((e) => notify(errMsg(e), "err"))}>Ver novidades</button>
          <button className="link" onClick={() => setUpdateHidden(true)} title="Esconder até a próxima abertura">
            ✕
          </button>
        </div>
      )}
      <main>
        {tab === "home" && <Home status={status} heroes={heroes} onImported={reload} notify={notify} />}
        {tab === "inventory" && <Inventory items={items} heroes={heroes} onChanged={reload} notify={notify} />}
        {tab === "optimizer" && (
          <Optimizer heroes={heroes} goal={goal} setGoal={setGoal} heroKey={heroKey} setHeroKey={setHeroKey} notify={notify} />
        )}
        {tab === "analysis" && (
          <Analysis
            items={items}
            heroes={heroes}
            goal={goal}
            setGoal={setGoal}
            heroKey={heroKey}
            setHeroKey={setHeroKey}
            notify={notify}
          />
        )}
        {tab === "auto" && <Auto heroes={heroes} notify={notify} />}
        {tab === "skills" && <Skills heroes={heroes} hasItems={items.length > 0} notify={notify} />}
        {tab === "regions" && <Regions heroes={heroes} hasItems={items.length > 0} notify={notify} />}
        {tab === "market" && <Market heroes={heroes} hasItems={items.length > 0} notify={notify} />}
        {tab === "builds" && <Builds heroes={heroes} notify={notify} />}
      </main>
      {toast && (
        <div className={`toast ${toast.kind}`} onClick={() => setToast(null)}>
          {toast.msg}
        </div>
      )}
    </div>
  );
}
