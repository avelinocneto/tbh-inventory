mod db;
mod gamedata;
mod market;
mod optimizer;
mod regions;
mod save;
mod service;
mod skills;
mod stats;
mod updates;

use std::path::PathBuf;
use std::sync::Mutex;

use rusqlite::Connection;
use tauri::{Manager, State};

use optimizer::Goal;
use service::{
    AppStatus, AutoResponse, BuildView, HeroView, ImportInfo, ItemAdvice, ItemView, MarketReport, OptimizeRequest, RegionReport, SkillPlan,
    OptimizeResponse, Res, SavedBuild,
};

pub struct AppState {
    db: Mutex<Connection>,
    db_path: PathBuf,
}

impl AppState {
    fn conn(&self) -> Res<std::sync::MutexGuard<'_, Connection>> {
        self.db.lock().map_err(|_| "banco de dados indisponível".to_string())
    }
}

#[tauri::command]
fn app_status(state: State<'_, AppState>) -> Res<AppStatus> {
    service::status(&*state.conn()?, &state.db_path.to_string_lossy())
}

#[tauri::command]
fn import_save(state: State<'_, AppState>, path: Option<String>, password: Option<String>) -> Res<ImportInfo> {
    let path = match path.filter(|p| !p.trim().is_empty()) {
        Some(p) => PathBuf::from(p),
        None => save::default_save_path().ok_or("Não foi possível localizar a pasta do usuário")?,
    };
    if !path.exists() {
        return Err(format!("Save não encontrado em {}", path.display()));
    }
    service::import_save_file(&mut *state.conn()?, &path, password.as_deref())
}

#[tauri::command]
async fn refresh_game_data(state: State<'_, AppState>) -> Res<usize> {
    let raw = gamedata::RawGameData::download().await?;
    let mut conn = state.conn()?;
    gamedata::ingest(&mut conn, &raw, "taskbarhero.wiki (atualizado)").map_err(|e| e.to_string())
}

#[tauri::command]
fn list_heroes(state: State<'_, AppState>) -> Res<Vec<HeroView>> {
    service::heroes(&*state.conn()?)
}

#[tauri::command]
fn list_inventory(state: State<'_, AppState>) -> Res<Vec<ItemView>> {
    service::inventory(&*state.conn()?)
}

#[tauri::command]
fn set_item_flag(state: State<'_, AppState>, uid: String, locked: bool, note: String) -> Res<()> {
    service::set_item_flag(&*state.conn()?, &uid, locked, &note)
}

#[tauri::command]
async fn optimize(state: State<'_, AppState>, req: OptimizeRequest) -> Res<OptimizeResponse> {
    service::optimize(&*state.conn()?, &req)
}

#[tauri::command]
async fn analyze_items(state: State<'_, AppState>, hero_key: i64, goal: Goal) -> Res<Vec<ItemAdvice>> {
    service::analyze(&*state.conn()?, hero_key, &goal)
}

#[tauri::command]
fn save_build(state: State<'_, AppState>, name: String, hero_key: i64, objective: String, build: BuildView) -> Res<i64> {
    service::save_build(&*state.conn()?, &name, hero_key, &objective, &build)
}

#[tauri::command]
fn list_builds(state: State<'_, AppState>) -> Res<Vec<SavedBuild>> {
    service::list_builds(&*state.conn()?)
}

#[tauri::command]
fn delete_build(state: State<'_, AppState>, id: i64) -> Res<()> {
    service::delete_build(&*state.conn()?, id)
}

#[tauri::command]
async fn auto_configure(state: State<'_, AppState>, stage_level: f64, include_trading: bool) -> Res<AutoResponse> {
    service::auto_configure(&*state.conn()?, stage_level, include_trading)
}

#[tauri::command]
async fn refresh_prices(state: State<'_, AppState>, currency: i64) -> Res<usize> {
    let keys = service::marketable_keys(&*state.conn()?)?;
    if keys.is_empty() {
        return Ok(0);
    }
    let prices = market::fetch_prices(&keys, currency).await?;
    service::store_prices(&mut *state.conn()?, currency, &prices)
}

#[tauri::command]
fn market_report(state: State<'_, AppState>) -> Res<MarketReport> {
    service::market_report(&*state.conn()?)
}

#[tauri::command]
async fn region_report(state: State<'_, AppState>, use_suggested: bool, reference_stage: Option<i64>) -> Res<RegionReport> {
    service::region_report(&*state.conn()?, use_suggested, reference_stage)
}

#[tauri::command]
async fn skill_plan(
    state: State<'_, AppState>,
    hero_key: i64,
    budget: Option<i64>,
    slots: Option<usize>,
    use_suggested: bool,
) -> Res<SkillPlan> {
    service::skill_plan(&*state.conn()?, hero_key, budget, slots, use_suggested)
}

#[tauri::command]
async fn check_update() -> Res<updates::UpdateInfo> {
    updates::check(env!("CARGO_PKG_VERSION")).await
}

#[tauri::command]
fn list_grades() -> Vec<&'static str> {
    service::grades()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            let db_path = dir.join("tbh.db");
            let mut conn = db::open(&db_path)?;
            gamedata::ensure_loaded(&mut conn)?;
            app.manage(AppState { db: Mutex::new(conn), db_path });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            app_status,
            import_save,
            refresh_game_data,
            list_heroes,
            list_inventory,
            set_item_flag,
            optimize,
            analyze_items,
            save_build,
            list_builds,
            delete_build,
            list_grades,
            auto_configure,
            refresh_prices,
            market_report,
            region_report,
            skill_plan,
            check_update,
        ])
        .run(tauri::generate_context!())
        .expect("erro ao iniciar o aplicativo");
}
