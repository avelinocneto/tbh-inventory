# TBH Inventory

App desktop (Tauri 2 + React + SQLite) que lê o save do **TBH: Task Bar Hero**, mostra seu inventário e
calcula as **melhores combinações de equipamentos** para cada herói. Tudo roda local, sem servidor.

## Download

Baixe a versão mais recente em [Releases](../../releases):
- **`*_x64-setup.exe`**: instalador (recomendado)
- **`TBH-Inventory-portable.exe`**: executável único, sem instalar

Requer Windows 10/11 com WebView2, que já vem instalado.

## Privacidade

O save é lido e decriptado só no seu computador. O app não envia nenhum dado seu para lugar nenhum. As únicas
conexões externas são feitas quando você clica em "Atualizar dados do jogo" ou "Atualizar preços" e vão para a
taskbarhero.wiki, sem nenhum dado da sua conta.

## Funcionalidades

- **Importação direta do save** (`%USERPROFILE%\AppData\LocalLow\TesseractStudio\TaskbarHero\SaveFile_Live.es3`).
  O arquivo é decriptado localmente (Easy Save 3: AES-128-CBC + PBKDF2-SHA1) e nunca é modificado.
- **Configurador automático**: define sozinho o papel de cada herói pela classe (Knight = tanque, Priest = suporte,
  Slayer = lutador, Ranger/Hunter/Sorcerer = dano) e distribui os itens entre **todos os heróis ao mesmo tempo**, sem
  repetir item. Também mostra quais stats mais rendem para cada herói (para escolher encantamentos e gemas).
- **Regiões**: para cada um dos 120 estágios (Normal, Pesadelo, Inferno e Tormento), estima o tempo de cada herói
  para limpar as ondas e o chefe e se ele aguenta o dano (armadura contra o nível do estágio, resistência ao elemento
  dos monstros, esquiva, bloqueio, regeneração e roubo de vida). Sugere o melhor grupo, respeitando as vagas liberadas
  pelas runas, e mostra até onde cada herói vai sozinho. Funciona com as builds atuais ou com as do Configurador.
- **Mercado da Steam**: preço (menor oferta e mediana) de cada item negociável do inventário, valor total, item mais
  valioso e quanto dá para vender sem perder nada (itens descartáveis). Os preços vêm da taskbarhero.wiki, que
  acompanha o Mercado da Steam, e cada item abre a busca correspondente no mercado.
- **Inventário**: busca, filtros por tipo, raridade e local; stats base, inerentes e encantamentos;
  cadeado para proteger itens; notas.
- **Otimizador de build** por herói, com os objetivos:
  - Máximo DPS: `Dano × Vel. × (1 + Crit × (DanoCrit − 1))`
  - Máxima sobrevivência (EHP contra dano físico no nível de estágio escolhido)
  - Equilibrado: `DPS^w × EHP^(1−w)`
  - Maximizar um stat (ex.: bônus de EXP ou ouro para farm)
  - Restrição opcional de EHP mínimo
  - Opção de pegar itens equipados em outros heróis
- **Análise de itens**: classifica cada item como *Upgrade* (com % de ganho), *Manter*, *Descartável*
  (dominado em todos os stats por itens suficientes para todos os heróis que o usam), *Equipado* ou *Protegido*.
- **Builds salvas** no SQLite.
- **Catálogo do jogo** embutido (5.760 equipamentos, 6 heróis, passivas e runas), com botão para atualizar a
  partir da [taskbarhero.wiki](https://taskbarhero.wiki) após patches.

## Modelo de cálculo

Segue o modelo datamined publicado em taskbarhero.wiki/mechanics:

```
final = (base + Σ Flat) × (1 + Σ Additive) × Π (1 + Multiplicative)
```

Entram a base do herói, as passivas da árvore (níveis do save), as runas da conta e os itens.
Ficam de fora: mods únicos (★), habilidades ativas, pets (só dão bônus de drop/EXP/ouro) e
bônus por tipo de dano (corpo a corpo, projétil...). Duas escalas foram inferidas dos dados porque a tabela da wiki é
inconsistente: Chance de bloqueio (raw/1000) e Redução de dano (raw/10).

## Rodando

Pré-requisitos no Windows: [Rust](https://rustup.rs), [Bun](https://bun.sh) e o WebView2 (já vem no Windows 10/11).

```bash
bun install
bun run tauri dev      # desenvolvimento
bun run tauri build    # gera o instalador em src-tauri/target/release/bundle/
```

O banco fica em `%APPDATA%\dev.local.tbh-inventory\tbh.db`.

## Testes

```bash
cd src-tauri && cargo test
```

Os testes conferem a decriptação/parse do save, o modelo de stats (DPS base do Knight = 1,82, igual à wiki), o
otimizador (idêntico à força bruta em instâncias pequenas) e o fluxo importar → otimizar → analisar.

## Estrutura

```
src/                     frontend React (páginas em src/pages)
src-tauri/src/
  save.rs                decriptação e parse do SaveFile_Live.es3
  gamedata.rs            catálogo do jogo (snapshot embutido + download da wiki)
  stats.rs               modelo de stats, DPS e EHP
  optimizer.rs           busca das melhores builds (poda por dominância + beam search)
  regions.rs             modelo de combate por estágio (tempo para limpar e sobrevivência)
  market.rs              preços do Mercado da Steam
  service.rs             importação, consultas, otimização e análise
  db.rs                  schema SQLite e migrações
  lib.rs                 comandos Tauri
scripts/build_gamedata.py  regenera src-tauri/resources/gamedata.json.gz a partir dos JSON da wiki
```

## Avisos

- Projeto de fã, sem afiliação com a Tesseract Studio / Nugem Studio. Os dados do jogo vêm da wiki da comunidade.
- Se uma atualização do jogo mudar a senha do save, informe a nova em *Início → Avançado*.
