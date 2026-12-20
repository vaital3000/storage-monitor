//! Tauri commands: thin wrappers over the scan manager and the core library. Payloads
//! are the camelCase types of `views.rs`; errors are strings for the UI.

use std::path::PathBuf;
use std::sync::Arc;

use storage_monitor_core::action::{ActionLog, LogTail, Mode, Preview};
use storage_monitor_core::cleanup::Request;
use storage_monitor_core::disk::{self, DiskUsage};
use storage_monitor_core::paths;
use storage_monitor_core::scan::{NodeId, Tree};
use storage_monitor_core::snapshot::Delta;
use storage_monitor_core::system::RealSystem;
use tauri::{AppHandle, Runtime, State};

use crate::actions::{self, BatchLock};
use crate::cleanup::{self, DEFAULT_ITEMS_LIMIT};
use crate::module_manager::{ModuleEmitter, ModuleManager};
use crate::scan_manager::ScanManager;
use crate::views::{
    BatchResult, CleanupPreviews, CleanupResult, ItemsPage, ModuleView, NodeView, ScanStatus,
};

const DEFAULT_CHILDREN_LIMIT: usize = 500;
const DEFAULT_GROWERS_LIMIT: usize = 10;

fn home() -> Result<PathBuf, String> {
    paths::home_dir().ok_or_else(|| "cannot determine the home folder".to_owned())
}

/// Starts a scan of `root` (default: the saved folder); progress arrives as events.
///
/// Generic over the runtime, as every command reached through a generic
/// [`configure`](crate::configure) has to be: the handle is the event sink, and the mock
/// runtime the registration test builds over has a handle of its own.
#[tauri::command]
pub fn scan_start<R: Runtime>(
    app: AppHandle<R>,
    manager: State<'_, ScanManager>,
    modules: State<'_, ModuleManager>,
    root: Option<String>,
) -> Result<ScanStatus, String> {
    let prefs = modules.preferences();
    let home = modules.home().ok_or("cannot determine the home folder")?;
    let settings = &prefs.settings;
    let root = root
        .map(PathBuf::from)
        .unwrap_or_else(|| settings.root(home).to_owned());
    if root != home
        && (!settings.folders.contains(&root)
            || !storage_monitor_core::action::Limits::available_folder(home, &root))
    {
        return Err("This folder is unavailable. Choose another folder in Settings.".into());
    }
    let mut options = storage_monitor_core::scan::ScanOptions::new(root);
    options.filters = settings.filters(&options.root)?;
    manager.start_configured(
        Arc::new(app),
        options,
        Some((home.to_path_buf(), settings.folders.clone())),
    )
}

#[tauri::command]
pub fn scan_status(manager: State<'_, ScanManager>) -> ScanStatus {
    manager.status()
}

#[tauri::command]
pub fn scan_cancel(manager: State<'_, ScanManager>) -> ScanStatus {
    manager.cancel()
}

/// One page of the last scan's tree: the node `id` (default: the root) with up to
/// `limit` children (default: 500).
#[tauri::command]
pub fn tree_node(
    manager: State<'_, ScanManager>,
    id: Option<NodeId>,
    limit: Option<usize>,
) -> Result<NodeView, String> {
    let id = id.unwrap_or(Tree::ROOT);
    let limit = limit.unwrap_or(DEFAULT_CHILDREN_LIMIT);
    manager
        .with_result(|result, previous| NodeView::build(&result.tree, id, limit, previous))
        .ok_or_else(|| "no scan result".to_owned())?
        .ok_or_else(|| format!("unknown node {id}"))
}

/// Resolve a snapshot path against the current tree. A splice can renumber
/// ids or remove the folder entirely, while the snapshot stays unchanged.
#[tauri::command]
pub fn tree_node_id(manager: State<'_, ScanManager>, path: PathBuf) -> Option<NodeId> {
    manager
        .with_result(|result, _| result.tree.find(&path))
        .flatten()
}

/// Usage of the volume holding `path` (default: the scan root, else the home folder).
#[tauri::command]
pub fn disk_usage(
    manager: State<'_, ScanManager>,
    path: Option<String>,
) -> Result<DiskUsage, String> {
    let path = match path {
        Some(path) => PathBuf::from(path),
        None => match manager.root() {
            Some(root) => root,
            None => home()?,
        },
    };
    disk::disk_usage(&path)
        .map_err(|err| format!("cannot read the volume of {}: {err}", path.display()))
}

/// The folders that grew the most since the previous snapshot, at most `limit` (default:
/// 10). The manager keeps only the [`GROWERS_KEPT`](crate::scan_manager::GROWERS_KEPT)
/// largest growers of a scan, so no `limit` returns more than 50.
#[tauri::command]
pub fn top_growers(manager: State<'_, ScanManager>, limit: Option<usize>) -> Vec<Delta> {
    manager.growers(limit.unwrap_or(DEFAULT_GROWERS_LIMIT))
}

/// What deleting `paths` would do, without touching anything: one row per path, with the
/// guards' verdict on it.
#[tauri::command]
pub async fn action_preview(
    manager: State<'_, ScanManager>,
    sys: State<'_, RealSystem>,
    paths: Vec<String>,
    mode: Mode,
) -> Result<Preview, String> {
    let (manager, sys) = (manager.inner().clone(), sys.inner().clone());
    let paths = to_paths(paths);
    off_the_event_loop(move || actions::preview_batch(&manager, &sys, &paths, mode)).await
}

/// Deletes `paths`, records the batch and patches the tree. The two warnings of
/// [`BatchResult`] come back with the outcome: an `Err` here means the batch did not run.
///
/// Takes paths and a mode, never a finished preview: a preview that came over the wire is a
/// claim, and the guards run here on this side of it.
#[tauri::command]
pub async fn action_run(
    manager: State<'_, ScanManager>,
    sys: State<'_, RealSystem>,
    log: State<'_, ActionLog>,
    batches: State<'_, Arc<BatchLock>>,
    paths: Vec<String>,
    mode: Mode,
) -> Result<BatchResult, String> {
    let (manager, sys, log, batches) = (
        manager.inner().clone(),
        sys.inner().clone(),
        log.inner().clone(),
        Arc::clone(batches.inner()),
    );
    let paths = to_paths(paths);
    off_the_event_loop(move || actions::run_batch(&manager, &sys, &log, &batches, paths, mode))
        .await
}

/// What the app has deleted, for the Activity screen: the last `limit` entries of the
/// action log, last line first, and how many lines could not be read.
///
/// [`actions::activity_tail`] is the contract — what `Err` means here, which answers stay
/// inside the `Ok`, the default `limit` and what the read costs. This is the door to it.
#[tauri::command]
pub fn activity_log(log: State<'_, ActionLog>, limit: Option<usize>) -> Result<LogTail, String> {
    actions::activity_tail(log.inner(), limit)
}

/// The webview supplies ids only. Resolve the URL from a held module fact.
#[tauri::command]
pub fn open_item_link<R: Runtime>(
    app: AppHandle<R>,
    modules: State<'_, ModuleManager>,
    item: String,
    key: String,
) -> Result<(), String> {
    use storage_monitor_core::module::FactValue;
    use tauri_plugin_opener::OpenerExt;
    let url = modules
        .with_held(|held| {
            let (_, entry) = held.get(&item)?;
            let fact = entry.facts.iter().find(|f| f.key == key)?;
            match &fact.value {
                FactValue::Link { url, .. } if url.starts_with("https://github.com/") => {
                    Some(url.clone())
                }
                _ => None,
            }
        })
        .ok_or("Link is unavailable")?;
    app.opener()
        .open_url(url, None::<&str>)
        .map_err(|e| e.to_string())
}

/// The cleanup modules of this build, where each stands and what it holds.
#[tauri::command]
pub fn modules_list(modules: State<'_, ModuleManager>) -> Vec<ModuleView> {
    modules.list()
}

/// Starts a discovery of the modules named in `ids` (every module when there are none); each
/// change of state arrives as a `modules:state` event. Answers the views once all of them are
/// `discovering`.
#[tauri::command]
pub fn modules_refresh<R: Runtime>(
    app: AppHandle<R>,
    modules: State<'_, ModuleManager>,
    ids: Option<Vec<String>>,
) -> Vec<ModuleView> {
    modules.refresh(Arc::new(app), &ids.unwrap_or_default())
}

/// What the modules hold, largest first: at most `limit` items (default: 2000), and how many
/// there are in all.
#[tauri::command]
pub fn cleanup_items(modules: State<'_, ModuleManager>, limit: Option<usize>) -> ItemsPage {
    let (items, total) = modules.items(limit.unwrap_or(DEFAULT_ITEMS_LIMIT));
    ItemsPage { items, total }
}

/// Requests only. No command lines cross back from the window.
#[tauri::command]
pub fn safe_cleanup_requests(modules: State<'_, ModuleManager>) -> Vec<Request> {
    modules.safe_requests()
}

/// What cleaning `requests` would do in each mode, with nothing touched.
#[tauri::command]
pub async fn cleanup_preview(
    modules: State<'_, ModuleManager>,
    requests: Vec<Request>,
) -> Result<CleanupPreviews, String> {
    let modules = modules.inner().clone();
    off_the_event_loop(move || cleanup::preview_cleanup(&modules, &requests)).await?
}

/// Cleans `requests` in `mode`: plans them again, runs them with `cleanup:progress` events,
/// records the batch, patches the Explorer's tree and starts a rediscovery of the modules
/// involved. An `Err` means the batch did not run; what it could not finish afterwards comes
/// back in the result.
///
/// Takes the requests, never a preview: a preview carries commands, and the only commands that
/// run are the ones a module plans in this call.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn cleanup_run<R: Runtime>(
    app: AppHandle<R>,
    modules: State<'_, ModuleManager>,
    manager: State<'_, ScanManager>,
    log: State<'_, ActionLog>,
    batches: State<'_, Arc<BatchLock>>,
    requests: Vec<Request>,
    mode: Mode,
) -> Result<CleanupResult, String> {
    let (modules, manager, log, batches) = (
        modules.inner().clone(),
        manager.inner().clone(),
        log.inner().clone(),
        Arc::clone(batches.inner()),
    );
    off_the_event_loop(move || {
        let states: Arc<dyn ModuleEmitter> = Arc::new(app.clone());
        cleanup::run_cleanup(
            &modules, &manager, &log, &batches, states, &app, requests, mode,
        )
    })
    .await?
}

fn to_paths(paths: Vec<String>) -> Vec<PathBuf> {
    paths.into_iter().map(PathBuf::from).collect()
}

/// Runs `body` on a blocking thread, so the window keeps painting while a batch deletes and
/// walks the disk — seconds of work, where every other command is a lookup. A panic in it,
/// and the rebuild of the arena carries a live assertion, comes back as an error for the
/// dialog instead of taking the window down.
async fn off_the_event_loop<T: Send + 'static>(
    body: impl FnOnce() -> T + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(body)
        .await
        .map_err(|err| format!("the batch did not finish: {err}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_body_that_returns_comes_back_as_its_value() {
        let value = tauri::async_runtime::block_on(off_the_event_loop(|| 7)).unwrap();
        assert_eq!(value, 7);
    }

    /// A panic on the blocking thread reaches the UI as an error, which reads as "the batch
    /// did not run" — and that is a lie about any panic raised *after* the entries were
    /// deleted. It is why `run_batch` catches the splice itself: what happens here must stay
    /// the report of a batch that never got that far.
    #[test]
    fn a_panicking_body_comes_back_as_an_error() {
        let err = tauri::async_runtime::block_on(off_the_event_loop(|| {
            panic!("the arena rebuild ran past its ceiling")
        }))
        .unwrap_err();
        assert!(err.contains("did not finish"), "{err}");
    }

    /// The command over the [`ActionLog`] the app manages. The batch is written through an
    /// `ActionLog` of this test's own, built over the same path, and read back through the
    /// command's `State<'_, ActionLog>` — and the two being separate handles is the point:
    /// what comes back proves that the state resolves and that `log.inner()` forwards the
    /// log the app was given, rather than proving that one object can see its own writes.
    ///
    /// The three answers themselves are pinned in `actions.rs`, against
    /// [`actions::activity_tail`] directly, and the registration of this command is pinned
    /// in `lib.rs` over real IPC with a sentinel line. What is left here that neither of
    /// those has is the forwarding — so if this file ever gets crowded, this test is the
    /// first thing to go, and it is the reason to keep it that should go first with it.
    #[test]
    fn the_activity_command_reads_the_log_the_app_manages() {
        use storage_monitor_core::action::{EntryOutcome, EntryResult, Outcome};
        use storage_monitor_core::scan::NodeKind;
        use tauri::Manager;

        let app = tauri::test::mock_app();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("actions.jsonl");
        app.manage(ActionLog::new(path.clone()));

        assert_eq!(
            activity_log(app.state(), None).expect("nothing has been deleted yet"),
            LogTail::default(),
            "a log that was never written is an empty list, not a failure"
        );

        let entry = |name: &str| EntryOutcome {
            path: PathBuf::from(name),
            kind: NodeKind::File,
            result: EntryResult::Removed { bytes: 1_024 },
        };
        ActionLog::new(path.clone())
            .append(&Outcome {
                entries: vec![entry("/h/older"), entry("/h/newer")],
                freed_bytes: 2_048,
                at: chrono::Utc::now(),
                mode: Mode::Trash,
            })
            .expect("the log is written");
        let tail = activity_log(app.state(), Some(1)).expect("the log reads");
        assert_eq!(
            tail.entries.len(),
            1,
            "the limit reaches the read: {tail:?}"
        );
        assert_eq!(
            tail.entries[0].path.as_deref(),
            Some("/h/newer"),
            "newest first"
        );

        // The same log, now impossible to read: a directory in its place.
        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir(&path).unwrap();
        let err = activity_log(app.state(), None)
            .expect_err("a read that failed must not reach the screen as an empty list");
        assert!(err.contains("action log"), "{err}");
    }
}
