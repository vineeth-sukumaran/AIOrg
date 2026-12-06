//! The desktop shell: a window, and the commands the window may call.
//! All behaviour lives in the engine crate; this file only passes calls on.

use std::sync::Arc;

use omniforge_engine::chat::{Chat, ChatTurn};
use omniforge_engine::engine::{ProbeResult, SetupView, Snapshot};
use omniforge_engine::github::{GitInfo, NewRepositoryLink, RepositoryCheck};
use omniforge_engine::plan::{Part, Plan};
use omniforge_engine::setup::SetupState;
use omniforge_engine::tools::{Discovery, SignIn, ToolId, ToolInfo};
use omniforge_engine::work::{ChangeRequest, Urgency};
use omniforge_engine::{Engine, EngineError};
use serde::Serialize;
use tauri::{Manager, State};

type Shared = Arc<Engine>;
type CommandResult<T> = Result<T, EngineError>;

/// Runs engine work off the window's thread, so the window stays
/// responsive while a vendor tool is running.
async fn off_thread<T, F>(work: F) -> CommandResult<T>
where
    T: Send + 'static,
    F: FnOnce() -> CommandResult<T> + Send + 'static,
{
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|e| EngineError::Rule(format!("the task stopped unexpectedly: {e}")))?
}

#[derive(Serialize)]
struct AppInfo {
    version: String,
    data_dir: String,
}

#[tauri::command]
fn app_info(app: tauri::AppHandle, engine: State<'_, Shared>) -> AppInfo {
    AppInfo {
        version: app.package_info().version.to_string(),
        data_dir: engine.data_dir().display().to_string(),
    }
}

#[tauri::command]
async fn detect_tools(engine: State<'_, Shared>) -> CommandResult<Vec<ToolInfo>> {
    let engine = engine.inner().clone();
    off_thread(move || Ok(engine.detect_tools())).await
}

#[tauri::command]
async fn load_setup(engine: State<'_, Shared>) -> CommandResult<SetupView> {
    let engine = engine.inner().clone();
    off_thread(move || engine.setup()).await
}

#[tauri::command]
async fn save_setup(engine: State<'_, Shared>, state: SetupState) -> CommandResult<SetupView> {
    let engine = engine.inner().clone();
    off_thread(move || engine.save_setup(state)).await
}

#[tauri::command]
async fn finish_setup(engine: State<'_, Shared>) -> CommandResult<SetupView> {
    let engine = engine.inner().clone();
    off_thread(move || engine.finish_setup()).await
}

#[tauri::command]
async fn git_info(engine: State<'_, Shared>) -> CommandResult<GitInfo> {
    let engine = engine.inner().clone();
    off_thread(move || Ok(engine.git_info())).await
}

#[tauri::command]
async fn new_repository_link(
    engine: State<'_, Shared>,
    product: String,
) -> CommandResult<NewRepositoryLink> {
    let engine = engine.inner().clone();
    off_thread(move || engine.new_repository_link(&product)).await
}

#[tauri::command]
async fn check_repository(
    engine: State<'_, Shared>,
    url: String,
) -> CommandResult<RepositoryCheck> {
    let engine = engine.inner().clone();
    off_thread(move || Ok(engine.check_repository(&url))).await
}

#[tauri::command]
async fn entrance_test(
    engine: State<'_, Shared>,
    tool: ToolId,
    model: Option<String>,
) -> CommandResult<omniforge_engine::interview::TestResult> {
    let engine = engine.inner().clone();
    off_thread(move || engine.entrance_test(tool, model)).await
}

#[tauri::command]
async fn profile_propose(
    engine: State<'_, Shared>,
    command: String,
    tool: ToolId,
    model: Option<String>,
) -> CommandResult<omniforge_engine::profile::Profile> {
    let engine = engine.inner().clone();
    off_thread(move || engine.profile_propose(&command, tool, model)).await
}

#[tauri::command]
async fn profile_check(
    engine: State<'_, Shared>,
    profile: omniforge_engine::profile::Profile,
) -> CommandResult<ProbeResult> {
    let engine = engine.inner().clone();
    off_thread(move || engine.profile_check(profile)).await
}

#[tauri::command]
async fn find_strongest(
    engine: State<'_, Shared>,
    tool: ToolId,
    model: Option<String>,
) -> CommandResult<omniforge_engine::frontier::Comparison> {
    let engine = engine.inner().clone();
    off_thread(move || engine.find_strongest(tool, model)).await
}

#[tauri::command]
async fn strongest(
    engine: State<'_, Shared>,
) -> CommandResult<Option<omniforge_engine::frontier::Comparison>> {
    let engine = engine.inner().clone();
    off_thread(move || engine.strongest()).await
}

#[tauri::command]
async fn entrance_results(
    engine: State<'_, Shared>,
) -> CommandResult<Vec<omniforge_engine::interview::TestResult>> {
    let engine = engine.inner().clone();
    off_thread(move || engine.entrance_results()).await
}

#[tauri::command]
async fn key_state(
    engine: State<'_, Shared>,
    variable: String,
) -> CommandResult<omniforge_engine::tools::KeyState> {
    let engine = engine.inner().clone();
    off_thread(move || Ok(engine.key_state(&variable))).await
}

#[tauri::command]
async fn open_key_entry(
    engine: State<'_, Shared>,
    variable: String,
    service: String,
) -> CommandResult<omniforge_engine::tools::Opened> {
    let engine = engine.inner().clone();
    off_thread(move || engine.open_key_entry(&variable, &service)).await
}

#[tauri::command]
async fn updates(
    engine: State<'_, Shared>,
) -> CommandResult<Vec<omniforge_engine::tools::update::Update>> {
    let engine = engine.inner().clone();
    off_thread(move || Ok(engine.updates())).await
}

#[tauri::command]
async fn open_tool_update(
    engine: State<'_, Shared>,
    id: String,
) -> CommandResult<omniforge_engine::tools::Opened> {
    let engine = engine.inner().clone();
    off_thread(move || engine.open_tool_update(&id)).await
}

#[tauri::command]
async fn update_window_open(engine: State<'_, Shared>, id: String) -> CommandResult<bool> {
    let engine = engine.inner().clone();
    off_thread(move || Ok(engine.update_window_open(&id))).await
}

#[tauri::command]
async fn profile_command(engine: State<'_, Shared>, command: String) -> CommandResult<String> {
    let engine = engine.inner().clone();
    off_thread(move || {
        engine
            .profile_command(&command)
            .map(|path| path.display().to_string())
    })
    .await
}

#[tauri::command]
async fn known_tools(
    engine: State<'_, Shared>,
) -> CommandResult<Vec<omniforge_engine::tools::known::KnownTool>> {
    let engine = engine.inner().clone();
    off_thread(move || Ok(engine.known_tools())).await
}

#[tauri::command]
async fn open_known(
    engine: State<'_, Shared>,
    id: String,
    action: omniforge_engine::tools::known::Action,
) -> CommandResult<omniforge_engine::tools::Opened> {
    let engine = engine.inner().clone();
    off_thread(move || engine.open_known(&id, action)).await
}

#[tauri::command]
async fn known_window_open(engine: State<'_, Shared>, id: String) -> CommandResult<bool> {
    let engine = engine.inner().clone();
    off_thread(move || Ok(engine.known_window_open(&id))).await
}

#[tauri::command]
async fn open_update(
    engine: State<'_, Shared>,
    tool: ToolId,
) -> CommandResult<omniforge_engine::tools::Opened> {
    let engine = engine.inner().clone();
    off_thread(move || engine.open_update(tool)).await
}

#[tauri::command]
async fn open_install(
    engine: State<'_, Shared>,
    tool: ToolId,
) -> CommandResult<omniforge_engine::tools::Opened> {
    let engine = engine.inner().clone();
    off_thread(move || engine.open_install(tool)).await
}

#[tauri::command]
async fn probe_tool(
    engine: State<'_, Shared>,
    tool: ToolId,
    model: Option<String>,
) -> CommandResult<ProbeResult> {
    let engine = engine.inner().clone();
    off_thread(move || engine.probe(tool, model)).await
}

#[tauri::command]
async fn open_sign_in(engine: State<'_, Shared>, tool: ToolId) -> CommandResult<SignIn> {
    let engine = engine.inner().clone();
    off_thread(move || engine.open_sign_in(tool)).await
}

#[tauri::command]
async fn discover_tool(engine: State<'_, Shared>, tool: ToolId) -> CommandResult<Discovery> {
    let engine = engine.inner().clone();
    off_thread(move || engine.discover(tool)).await
}

#[tauri::command]
async fn discoveries(engine: State<'_, Shared>) -> CommandResult<Vec<Discovery>> {
    let engine = engine.inner().clone();
    off_thread(move || engine.discoveries()).await
}

#[tauri::command]
async fn snapshot(engine: State<'_, Shared>) -> CommandResult<Snapshot> {
    let engine = engine.inner().clone();
    off_thread(move || engine.snapshot()).await
}

#[tauri::command]
async fn chat_history(engine: State<'_, Shared>) -> CommandResult<Chat> {
    let engine = engine.inner().clone();
    off_thread(move || engine.chat_history()).await
}

#[tauri::command]
async fn chat_send(engine: State<'_, Shared>, message: String) -> CommandResult<ChatTurn> {
    let engine = engine.inner().clone();
    off_thread(move || engine.chat_send(&message)).await
}

#[tauri::command]
async fn plan(engine: State<'_, Shared>) -> CommandResult<Option<Plan>> {
    let engine = engine.inner().clone();
    off_thread(move || engine.plan()).await
}

#[tauri::command]
async fn plan_draft(engine: State<'_, Shared>, changes: Option<String>) -> CommandResult<Plan> {
    let engine = engine.inner().clone();
    off_thread(move || engine.plan_draft(changes.as_deref())).await
}

#[tauri::command]
async fn plan_approve(engine: State<'_, Shared>, part: Part) -> CommandResult<Plan> {
    let engine = engine.inner().clone();
    off_thread(move || engine.plan_approve(part)).await
}

#[tauri::command]
async fn plan_save(engine: State<'_, Shared>) -> CommandResult<Plan> {
    let engine = engine.inner().clone();
    off_thread(move || engine.plan_save()).await
}

#[tauri::command]
async fn add_change_request(
    engine: State<'_, Shared>,
    text: String,
    urgency: Urgency,
) -> CommandResult<ChangeRequest> {
    let engine = engine.inner().clone();
    off_thread(move || engine.add_change_request(&text, urgency)).await
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            // OMNIFORGE_DATA_DIR names another data folder, so a test run or a
            // second product does not touch the customer's own data.
            let data_dir = match std::env::var_os("OMNIFORGE_DATA_DIR") {
                Some(dir) if !dir.is_empty() => std::path::PathBuf::from(dir),
                _ => app.path().app_data_dir()?,
            };
            let engine = Engine::open(data_dir)?;
            app.manage::<Shared>(Arc::new(engine));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            app_info,
            detect_tools,
            load_setup,
            save_setup,
            finish_setup,
            git_info,
            new_repository_link,
            check_repository,
            probe_tool,
            key_state,
            open_key_entry,
            open_install,
            open_update,
            updates,
            open_tool_update,
            update_window_open,
            profile_command,
            known_tools,
            open_known,
            known_window_open,
            entrance_test,
            entrance_results,
            profile_propose,
            profile_check,
            find_strongest,
            strongest,
            open_sign_in,
            discover_tool,
            discoveries,
            snapshot,
            chat_history,
            chat_send,
            plan,
            plan_draft,
            plan_approve,
            plan_save,
            add_change_request,
        ])
        .run(tauri::generate_context!())
        .expect("OmniForge could not start");
}
