import { useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { api, errMsg, type AppStatus, type HeroView } from "../api";
import { fmtNum, formationLabel, heroName } from "../labels";

interface Props {
  status: AppStatus | null;
  heroes: HeroView[];
  onImported: () => void;
  notify: (msg: string, kind?: "ok" | "err") => void;
}

export default function Home({ status, heroes, onImported, notify }: Props) {
  const [busy, setBusy] = useState<string | null>(null);
  const [showAdv, setShowAdv] = useState(false);
  const [password, setPassword] = useState("");

  async function doImport(path: string | null) {
    setBusy("Importando save…");
    try {
      const info = await api.importSave(path, password || null);
      notify(`Save importado: ${info.items} equipamentos, ${info.heroes} heróis.`);
      onImported();
    } catch (e) {
      notify(errMsg(e), "err");
    } finally {
      setBusy(null);
    }
  }

  async function pickFile() {
    const path = await open({
      multiple: false,
      directory: false,
      defaultPath: status?.defaultSavePath ?? undefined,
      filters: [{ name: "Save do TBH", extensions: ["es3", "bak"] }],
    });
    if (typeof path === "string") await doImport(path);
  }

  async function refreshData() {
    setBusy("Baixando dados da taskbarhero.wiki…");
    try {
      const n = await api.refreshGameData();
      notify(`Catálogo atualizado: ${n} equipamentos.`);
      onImported();
    } catch (e) {
      notify(`Falha ao atualizar: ${errMsg(e)}`, "err");
    } finally {
      setBusy(null);
    }
  }

  const imp = status?.lastImport;
  const unlocked = heroes.filter((h) => h.unlocked);

  return (
    <div className="page home">
      <section className="card hero-card">
        <h2>1. Importar o save do jogo</h2>
        <p>
          O app lê o arquivo <code>SaveFile_Live.es3</code> do TBH direto do seu PC. O arquivo não é alterado nem
          enviado para lugar nenhum.
        </p>
        <p className="path">
          <code>{status?.defaultSavePath ?? "%USERPROFILE%\\AppData\\LocalLow\\TesseractStudio\\TaskbarHero\\SaveFile_Live.es3"}</code>{" "}
          {status && (status.defaultSaveExists ? <span className="pos">✔ encontrado</span> : <span className="neg">✖ não encontrado</span>)}
        </p>
        <div className="actions">
          <button className="primary" disabled={!!busy || !status?.defaultSaveExists} onClick={() => doImport(null)}>
            Importar save do jogo
          </button>
          <button disabled={!!busy} onClick={pickFile}>
            Escolher arquivo…
          </button>
          <button className="link" onClick={() => setShowAdv(!showAdv)}>
            {showAdv ? "▾" : "▸"} Avançado
          </button>
        </div>
        {showAdv && (
          <label className="adv">
            Senha ES3 personalizada (só se uma atualização do jogo mudar a senha)
            <input value={password} onChange={(e) => setPassword(e.target.value)} placeholder="padrão" />
          </label>
        )}
        {busy && <p className="busy">{busy}</p>}
        <p className="hint">Dica: feche o jogo ou espere ele salvar antes de importar para pegar o estado mais recente.</p>
      </section>

      <section className="card">
        <h2>Estado</h2>
        {imp ? (
          <ul className="kv">
            <li>
              <span>Última importação</span>
              <b>{imp.importedAt}</b>
            </li>
            <li>
              <span>Equipamentos</span>
              <b>{imp.items}</b>
            </li>
            <li>
              <span>Heróis desbloqueados</span>
              <b>
                {unlocked.length} / {heroes.length}
              </b>
            </li>
            {imp.unknownItems > 0 && (
              <li>
                <span>Itens não reconhecidos</span>
                <b title="Materiais, caixas ou equipamentos novos. Atualize os dados do jogo se faltar algum equipamento.">
                  {imp.unknownItems}
                </b>
              </li>
            )}
          </ul>
        ) : (
          <p className="muted">Nenhum save importado ainda.</p>
        )}
        <ul className="kv">
          <li>
            <span>Catálogo do jogo</span>
            <b>
              {status ? `${status.gameItems} itens · ${status.gameDataSource}` : "…"}
            </b>
          </li>
          <li>
            <span>Banco local</span>
            <b className="small">{status?.dbPath}</b>
          </li>
        </ul>
        <button disabled={!!busy} onClick={refreshData}>
          Atualizar dados do jogo (wiki)
        </button>
      </section>

      {unlocked.length > 0 && (
        <section className="card wide">
          <h2>Seus heróis (build atual)</h2>
          <table className="grid">
            <thead>
              <tr>
                <th>Herói</th>
                <th>Formação</th>
                <th>DPS</th>
                <th>EHP (estágio 50)</th>
                <th>Dano</th>
                <th>Vel. ataque</th>
                <th>Crítico</th>
                <th>Vida</th>
                <th>Armadura</th>
              </tr>
            </thead>
            <tbody>
              {unlocked.map((h) => (
                <tr key={h.heroKey}>
                  <td>
                    <b>{heroName(h)}</b> <span className="muted">{h.class}</span>
                  </td>
                  <td className={h.formationPos != null ? "" : "muted"}>{formationLabel(h)}</td>
                  <td>{fmtNum(h.summary.dps, 1)}</td>
                  <td>{fmtNum(h.summary.ehp)}</td>
                  <td>{fmtNum(h.summary.attackDamage)}</td>
                  <td>{h.summary.attackSpeed.toFixed(2)}</td>
                  <td>
                    {(h.summary.critChance * 100).toFixed(1)}% × {Math.round(h.summary.critDamage * 100)}%
                  </td>
                  <td>{fmtNum(h.summary.maxHp)}</td>
                  <td>{fmtNum(h.summary.armor)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </section>
      )}

      <section className="card wide muted small">
        Os cálculos seguem o modelo datamined publicado pela comunidade em taskbarhero.wiki: stat final = (base + Σflat)
        × (1 + Σaditivo) × Π(1 + multiplicativo), DPS = Dano × Vel. × (1 + Crit × (DanoCrit − 1)). Entram a base do
        herói, as passivas da árvore, as runas da conta e os itens (stats base, inerentes e encantamentos). Mods únicos
        (★) e habilidades ativas não entram no número.
      </section>
    </div>
  );
}
