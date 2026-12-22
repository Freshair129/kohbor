//! Worker lifecycle, capture pipeline, and crash-safe write path.

use super::helpers::*;
use super::*;
use std::fs::File;
use std::sync::mpsc::TryRecvError;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum WritePhase {
    RunManifest,
    Artifact,
    SetRecord,
    Viewer,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum StoreEntryKind {
    File,
    Directory,
    Other,
}

#[derive(Clone, Debug)]
pub(super) struct StoreEntry {
    pub(super) path: PathBuf,
    pub(super) kind: StoreEntryKind,
}

pub(super) trait EvidenceStore: Send + Sync {
    fn create_dir_all(&self, path: &Path) -> io::Result<()>;
    fn create_dir(&self, path: &Path) -> io::Result<()>;
    fn read_file(&self, path: &Path) -> io::Result<Vec<u8>>;
    fn entries(&self, path: &Path) -> io::Result<Vec<StoreEntry>>;
    fn file_len(&self, path: &Path) -> io::Result<u64>;
    fn write_atomic(
        &self,
        root: &Path,
        path: &Path,
        bytes: &[u8],
        phase: WritePhase,
    ) -> io::Result<()>;
    fn write_ledger(&self, root: &Path, path: &Path, ledger: &CapLedger) -> io::Result<()>;
    fn open_index(&self, root: &Path, path: &Path) -> io::Result<Box<dyn Write + Send>>;
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()>;
    fn remove_partial(&self, path: &Path) -> io::Result<()>;
}

pub(super) struct FsEvidenceStore;

const ROOT_ERROR_CODE: &str = "root_not_a_plain_directory";
const PATH_ERROR_CODE: &str = "evidence_path_not_a_plain_directory";

/// A fast, read-only startup check lets status report an invalid root as soon as `start` returns.
pub(super) fn startup_root_error(root: &Path) -> Option<&'static str> {
    let Some(parent) = root.parent() else {
        return Some(ROOT_ERROR_CODE);
    };
    if root.file_name().is_none() || !matches!(is_plain_directory(parent), Ok(true)) {
        return Some(ROOT_ERROR_CODE);
    }
    match fs::symlink_metadata(root) {
        Ok(metadata) if metadata.is_dir() && !metadata_is_reparse_point(&metadata) => None,
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        _ => Some(ROOT_ERROR_CODE),
    }
}

fn root_error() -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, ROOT_ERROR_CODE)
}

fn path_error() -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, PATH_ERROR_CODE)
}

fn is_generated_component(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && !name.contains(['/', '\\'])
        && Path::new(name).file_name().and_then(|file| file.to_str()) == Some(name)
}

fn metadata_is_reparse_point(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        metadata.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        metadata.file_type().is_symlink()
    }
}

fn is_plain_directory(path: &Path) -> io::Result<bool> {
    let metadata = fs::symlink_metadata(path)?;
    Ok(metadata.is_dir() && !metadata_is_reparse_point(&metadata))
}

/// Validate the fixed lab parent first, then create only the missing evidence-root leaf.
fn ensure_evidence_root(root: &Path, create_missing: bool) -> io::Result<()> {
    let Some(parent) = root.parent() else {
        return Err(root_error());
    };
    if !is_plain_directory(parent).map_err(|_| root_error())? {
        return Err(root_error());
    }
    if root.file_name().is_none() {
        return Err(root_error());
    }
    match fs::symlink_metadata(root) {
        Ok(metadata) if metadata.is_dir() && !metadata_is_reparse_point(&metadata) => Ok(()),
        Ok(_) => Err(root_error()),
        Err(error) if error.kind() == io::ErrorKind::NotFound && create_missing => {
            fs::create_dir(root).map_err(|_| root_error())?;
            match fs::symlink_metadata(root) {
                Ok(metadata) if metadata.is_dir() && !metadata_is_reparse_point(&metadata) => {
                    Ok(())
                }
                _ => Err(root_error()),
            }
        }
        Err(_) => Err(root_error()),
    }
}

/// Validate or create the fixed `data_dir/lab/ui-evidence` chain one plain leaf at a time.
pub(super) fn ensure_service_root(root: &Path, create_missing: bool) -> io::Result<()> {
    let Some(lab_dir) = root.parent() else {
        return Err(root_error());
    };
    let Some(data_dir) = lab_dir.parent() else {
        return Err(root_error());
    };
    if !is_plain_directory(data_dir).map_err(|_| root_error())? {
        return Err(root_error());
    }
    match fs::symlink_metadata(lab_dir) {
        Ok(metadata) if metadata.is_dir() && !metadata_is_reparse_point(&metadata) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound && create_missing => {
            fs::create_dir(lab_dir).map_err(|_| root_error())?;
            if !is_plain_directory(lab_dir).map_err(|_| root_error())? {
                return Err(root_error());
            }
        }
        _ => return Err(root_error()),
    }
    ensure_evidence_root(root, create_missing)
}

pub(super) fn viewer_is_ready(root: &Path) -> bool {
    if ensure_service_root(root, false).is_err() {
        return false;
    }
    let path = root.join(VIEWER_FILE_NAME);
    fs::symlink_metadata(path)
        .is_ok_and(|metadata| metadata.is_file() && !metadata_is_reparse_point(&metadata))
}

/// Delete exactly one validated run directory, then reconstruct the cap ledger and offline viewer
/// from the remaining plain tree. No link or reparse point is traversed.
pub(super) fn delete_run_from_disk(
    root: &Path,
    run_id: &RunId,
    counted_at_utc: String,
    store: &dyn EvidenceStore,
) -> Result<RemovedRun, &'static str> {
    ensure_service_root(root, false).map_err(|_| "UI_EVIDENCE_PATH_UNSAFE")?;
    let runs_path = root.join(RUNS_DIR_NAME);
    match is_plain_directory(&runs_path) {
        Ok(true) => {}
        Ok(false) => return Err("UI_EVIDENCE_PATH_UNSAFE"),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Err("UI_EVIDENCE_RUN_NOT_FOUND");
        }
        Err(_) => return Err("UI_EVIDENCE_PATH_UNSAFE"),
    }
    let run_path = runs_path.join(run_id.as_str());
    if run_path.parent() != Some(runs_path.as_path()) {
        return Err("UI_EVIDENCE_PATH_UNSAFE");
    }
    match fs::symlink_metadata(&run_path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Err("UI_EVIDENCE_RUN_NOT_FOUND");
        }
        Ok(metadata) if metadata.is_dir() && !metadata_is_reparse_point(&metadata) => {}
        Ok(_) => return Err("UI_EVIDENCE_PATH_UNSAFE"),
        Err(_) => return Err("UI_EVIDENCE_PATH_UNSAFE"),
    }
    validate_plain_tree(&run_path).map_err(|_| "UI_EVIDENCE_PATH_UNSAFE")?;
    validate_plain_tree(&runs_path).map_err(|_| "UI_EVIDENCE_PATH_UNSAFE")?;

    let removed = RemovedRun {
        sets: count_run_sets(&run_path).map_err(|_| "UI_EVIDENCE_PATH_UNSAFE")?,
        bytes: scan_run_bytes(store, &run_path).map_err(|_| "UI_EVIDENCE_PATH_UNSAFE")?,
        viewer_rebuilt: false,
    };
    fs::remove_dir_all(&run_path).map_err(|_| "UI_EVIDENCE_DELETE_FAILED")?;

    validate_plain_tree(&runs_path).map_err(|_| "UI_EVIDENCE_PATH_UNSAFE")?;
    let total = scan_run_bytes(store, &runs_path).map_err(|_| "UI_EVIDENCE_PATH_UNSAFE")?;
    let ledger = CapLedger::new(counted_at_utc, total);
    store
        .write_ledger(root, &root.join(LEDGER_FILE_NAME), &ledger)
        .map_err(|_| "UI_EVIDENCE_LEDGER_REBUILD_FAILED")?;

    let viewer_rebuilt = match load_viewer_runs(store, &runs_path) {
        Ok(mut runs) => {
            for run in &mut runs {
                sanitize_viewer_switch(&mut run.run.switches.env.kohbor_lab);
                sanitize_viewer_switch(&mut run.run.switches.env.kohbor_lab_debug_clips);
                sanitize_viewer_switch(&mut run.run.switches.env.kohbor_lab_ui_evidence);
                sanitize_viewer_switch(&mut run.run.switches.env.kohbor_demo);
                sanitize_viewer_switch(&mut run.run.switches.env.kohbor_capture);
                sanitize_viewer_switch(&mut run.run.switches.env.kohbor_hide_overlays_from_capture);
            }
            let html = viewer::render_viewer(&runs);
            store
                .write_atomic(
                    root,
                    &root.join(VIEWER_FILE_NAME),
                    html.as_bytes(),
                    WritePhase::Viewer,
                )
                .is_ok()
        }
        Err(_) => false,
    };
    Ok(RemovedRun {
        viewer_rebuilt,
        ..removed
    })
}

fn validate_plain_tree(path: &Path) -> io::Result<()> {
    let metadata = fs::symlink_metadata(path)?;
    if metadata_is_reparse_point(&metadata) {
        return Err(path_error());
    }
    if metadata.is_dir() {
        for entry in fs::read_dir(path)? {
            validate_plain_tree(&entry?.path())?;
        }
        Ok(())
    } else if metadata.is_file() {
        Ok(())
    } else {
        Err(path_error())
    }
}

fn count_run_sets(run_path: &Path) -> io::Result<u64> {
    let sets_path = run_path.join(SETS_DIR_NAME);
    let entries = match fs::read_dir(sets_path) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(0),
        Err(error) => return Err(error),
    };
    let mut count = 0_u64;
    for entry in entries {
        let entry = entry?;
        let metadata = fs::symlink_metadata(entry.path())?;
        if metadata_is_reparse_point(&metadata) {
            return Err(path_error());
        }
        if metadata.is_dir() && !entry.file_name().to_string_lossy().ends_with(".partial") {
            count = count.saturating_add(1);
        }
    }
    Ok(count)
}

/// Adds a lexical root boundary and checks every directory component before each disk operation.
struct CheckedEvidenceStore {
    root: PathBuf,
    inner: Arc<dyn EvidenceStore>,
}

impl CheckedEvidenceStore {
    fn check_directory(&self, path: &Path) -> io::Result<()> {
        ensure_evidence_root(&self.root, false)?;
        let relative = path.strip_prefix(&self.root).map_err(|_| path_error())?;
        let mut current = self.root.clone();
        for component in relative.components() {
            let std::path::Component::Normal(name) = component else {
                return Err(path_error());
            };
            current.push(name);
            if !is_plain_directory(&current).map_err(|_| path_error())? {
                return Err(path_error());
            }
        }
        Ok(())
    }

    fn check_parent(&self, path: &Path) -> io::Result<()> {
        let parent = path.parent().ok_or_else(path_error)?;
        self.check_directory(parent)
    }

    fn check_directory_if_present(&self, path: &Path) -> io::Result<()> {
        ensure_evidence_root(&self.root, false)?;
        let relative = path.strip_prefix(&self.root).map_err(|_| path_error())?;
        let mut current = self.root.clone();
        for component in relative.components() {
            let std::path::Component::Normal(name) = component else {
                return Err(path_error());
            };
            current.push(name);
            match fs::symlink_metadata(&current) {
                Ok(metadata) if metadata.is_dir() && !metadata_is_reparse_point(&metadata) => {}
                Ok(_) => return Err(path_error()),
                Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
                Err(_) => return Err(path_error()),
            }
        }
        Ok(())
    }

    fn check_file(&self, path: &Path, allow_missing: bool) -> io::Result<()> {
        self.check_parent(path)?;
        match fs::symlink_metadata(path) {
            Ok(metadata) if metadata.is_file() && !metadata_is_reparse_point(&metadata) => Ok(()),
            Ok(_) => Err(path_error()),
            Err(error) if error.kind() == io::ErrorKind::NotFound && allow_missing => Ok(()),
            Err(error) => Err(error),
        }
    }

    fn create_scoped_directories(&self, path: &Path) -> io::Result<()> {
        ensure_evidence_root(&self.root, false)?;
        let relative = path.strip_prefix(&self.root).map_err(|_| path_error())?;
        let mut current = self.root.clone();
        for component in relative.components() {
            let std::path::Component::Normal(name) = component else {
                return Err(path_error());
            };
            current.push(name);
            match fs::symlink_metadata(&current) {
                Ok(metadata) if metadata.is_dir() && !metadata_is_reparse_point(&metadata) => {}
                Ok(_) => return Err(path_error()),
                Err(error) if error.kind() == io::ErrorKind::NotFound => {
                    self.check_parent(&current)?;
                    self.inner.create_dir(&current)?;
                    self.check_directory(&current)?;
                }
                Err(error) => return Err(error),
            }
        }
        Ok(())
    }
}

impl EvidenceStore for CheckedEvidenceStore {
    fn create_dir_all(&self, path: &Path) -> io::Result<()> {
        self.create_scoped_directories(path)
    }

    fn create_dir(&self, path: &Path) -> io::Result<()> {
        self.check_parent(path)?;
        match fs::symlink_metadata(path) {
            Ok(_) => return Err(io::Error::new(io::ErrorKind::AlreadyExists, "path exists")),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        self.inner.create_dir(path)?;
        self.check_directory(path)
    }

    fn read_file(&self, path: &Path) -> io::Result<Vec<u8>> {
        self.check_file(path, false)?;
        self.inner.read_file(path)
    }

    fn entries(&self, path: &Path) -> io::Result<Vec<StoreEntry>> {
        self.check_directory_if_present(path)?;
        self.inner.entries(path)
    }

    fn file_len(&self, path: &Path) -> io::Result<u64> {
        self.check_file(path, false)?;
        self.inner.file_len(path)
    }

    fn write_atomic(
        &self,
        _root: &Path,
        path: &Path,
        bytes: &[u8],
        phase: WritePhase,
    ) -> io::Result<()> {
        self.check_file(path, true)?;
        self.inner.write_atomic(&self.root, path, bytes, phase)
    }

    fn write_ledger(&self, _root: &Path, path: &Path, ledger: &CapLedger) -> io::Result<()> {
        self.check_file(path, true)?;
        self.inner.write_ledger(&self.root, path, ledger)
    }

    fn open_index(&self, _root: &Path, path: &Path) -> io::Result<Box<dyn Write + Send>> {
        self.check_file(path, true)?;
        let inner = self.inner.open_index(&self.root, path)?;
        Ok(Box::new(CheckedIndexWriter {
            root: self.root.clone(),
            path: path.to_path_buf(),
            inner,
        }))
    }

    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        self.check_directory(from)?;
        self.check_parent(to)?;
        match fs::symlink_metadata(to) {
            Ok(_) => return Err(io::Error::new(io::ErrorKind::AlreadyExists, "path exists")),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        self.inner.rename(from, to)?;
        self.check_directory(to)
    }

    fn remove_partial(&self, path: &Path) -> io::Result<()> {
        self.check_directory(path)?;
        self.inner.remove_partial(path)
    }
}

struct CheckedIndexWriter {
    root: PathBuf,
    path: PathBuf,
    inner: Box<dyn Write + Send>,
}

fn check_open_index_path(root: &Path, path: &Path) -> io::Result<()> {
    ensure_evidence_root(root, false)?;
    let relative = path.strip_prefix(root).map_err(|_| path_error())?;
    let Some(file_name) = relative.file_name() else {
        return Err(path_error());
    };
    let mut current = root.to_path_buf();
    if let Some(parent) = relative.parent() {
        for component in parent.components() {
            let std::path::Component::Normal(name) = component else {
                return Err(path_error());
            };
            current.push(name);
            if !is_plain_directory(&current).map_err(|_| path_error())? {
                return Err(path_error());
            }
        }
    }
    current.push(file_name);
    let metadata = fs::symlink_metadata(&current).map_err(|_| path_error())?;
    if !metadata.is_file() || metadata_is_reparse_point(&metadata) {
        return Err(path_error());
    }
    Ok(())
}

impl Write for CheckedIndexWriter {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        check_open_index_path(&self.root, &self.path)?;
        self.inner.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        check_open_index_path(&self.root, &self.path)?;
        self.inner.flush()
    }
}

pub(super) struct CapturedArtifact {
    pub(super) role: ArtifactRole,
    pub(super) image: EncodedImage,
    pub(super) method: ArtifactMethod,
    pub(super) source_rect: Option<Rect>,
    pub(super) main_thread_us: Option<Nullable<u64>>,
}

impl EvidenceStore for FsEvidenceStore {
    fn create_dir_all(&self, path: &Path) -> io::Result<()> {
        fs::create_dir_all(path)
    }

    fn create_dir(&self, path: &Path) -> io::Result<()> {
        fs::create_dir(path)
    }

    fn read_file(&self, path: &Path) -> io::Result<Vec<u8>> {
        fs::read(path)
    }

    fn entries(&self, path: &Path) -> io::Result<Vec<StoreEntry>> {
        let metadata = fs::symlink_metadata(path)?;
        if metadata.file_type().is_symlink() || !metadata.is_dir() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "directory path is not a regular directory",
            ));
        }
        fs::read_dir(path)?
            .map(|result| {
                let entry = result?;
                let file_type = entry.file_type()?;
                let kind = if file_type.is_symlink() {
                    StoreEntryKind::Other
                } else if file_type.is_dir() {
                    StoreEntryKind::Directory
                } else if file_type.is_file() {
                    StoreEntryKind::File
                } else {
                    StoreEntryKind::Other
                };
                Ok(StoreEntry {
                    path: entry.path(),
                    kind,
                })
            })
            .collect()
    }

    fn file_len(&self, path: &Path) -> io::Result<u64> {
        let metadata = fs::symlink_metadata(path)?;
        if metadata.file_type().is_symlink() || !metadata.is_file() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "file path is not a regular file",
            ));
        }
        Ok(metadata.len())
    }

    fn write_atomic(
        &self,
        root: &Path,
        path: &Path,
        bytes: &[u8],
        _phase: WritePhase,
    ) -> io::Result<()> {
        super::super::config::write_atomic_scoped(root, path, bytes)
    }

    fn write_ledger(&self, root: &Path, path: &Path, ledger: &CapLedger) -> io::Result<()> {
        let bytes = serde_json::to_vec_pretty(ledger.record())
            .map_err(|_| io::Error::other("ledger_serialize_failed"))?;
        super::super::config::write_atomic_scoped(root, path, &bytes)
    }

    fn open_index(&self, root: &Path, path: &Path) -> io::Result<Box<dyn Write + Send>> {
        super::super::config::validate_target_file(root, path)?;
        let file = OpenOptions::new().write(true).create_new(true).open(path)?;
        let metadata = fs::symlink_metadata(path)?;
        if !metadata.is_file() || metadata_is_reparse_point(&metadata) {
            return Err(path_error());
        }
        Ok(Box::new(DurableIndexFile(file)))
    }

    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        fs::rename(from, to)
    }

    /// Removes one failed `<name>.partial` set folder this service created: only a plain
    /// directory with the `.partial` suffix, only regular files directly inside it, never
    /// recursively and never through a reparse point (design 6.6 `remove_own_partial`).
    fn remove_partial(&self, path: &Path) -> io::Result<()> {
        let is_partial_name = path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.len() > ".partial".len() && name.ends_with(".partial"));
        if !is_partial_name {
            return Err(path_error());
        }
        match fs::symlink_metadata(path) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(error),
            Ok(metadata) if !metadata.is_dir() || metadata_is_reparse_point(&metadata) => {
                return Err(path_error());
            }
            Ok(_) => {}
        }
        for entry in fs::read_dir(path)? {
            let entry_path = entry?.path();
            let metadata = fs::symlink_metadata(&entry_path)?;
            if !metadata.is_file() || metadata_is_reparse_point(&metadata) {
                return Err(path_error());
            }
            fs::remove_file(&entry_path)?;
        }
        fs::remove_dir(path)
    }
}

struct DurableIndexFile(File);

impl Write for DurableIndexFile {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()?;
        self.0.sync_all()
    }
}

struct RunWriter {
    record: RunRecord,
    folder: PathBuf,
    sets_folder: PathBuf,
    index: IndexSink,
    previous_hash: String,
    next_index_n: u64,
    sequence: EvidenceSequence,
    sets_saved: u64,
    bytes_this_run: u64,
    last_topology_seq: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ActiveSetCompletion {
    Pending,
    Saved,
    Released,
}

pub(super) struct Worker {
    config: UiEvidenceConfig,
    effective: Effective,
    deps: ServiceDeps,
    log: Arc<dyn LogSink>,
    store: Arc<dyn EvidenceStore>,
    shared: Arc<SharedStatus>,
    budget: BudgetState,
    ledger: CapLedger,
    run: Option<RunWriter>,
    topology_tracker: TopologyTracker,
    pending_events: Vec<BudgetEvent>,
    skipped_since_last: BTreeMap<String, u64>,
    reported_external_skips: BTreeSet<SkipReason>,
    reported_named_skips: BTreeSet<String>,
    seen_busy_skips: u64,
    cap_warning_reported: bool,
    cap_reached_latched: bool,
    cap_indexed: bool,
    run_closed: bool,
    root_ready: bool,
    active_set_completion: Option<ActiveSetCompletion>,
}

impl Worker {
    pub(super) fn new(
        config: UiEvidenceConfig,
        effective: Effective,
        deps: ServiceDeps,
        log: Arc<dyn LogSink>,
        store: Arc<dyn EvidenceStore>,
        shared: Arc<SharedStatus>,
        budget_config: BudgetConfig,
    ) -> Self {
        let root_ready = ensure_evidence_root(&deps.root, true).is_ok();
        let store: Arc<dyn EvidenceStore> = Arc::new(CheckedEvidenceStore {
            root: deps.root.clone(),
            inner: store,
        });
        let scanned = if root_ready {
            scan_run_bytes(store.as_ref(), &deps.root.join(RUNS_DIR_NAME))
        } else {
            Err(root_error())
        };
        let mut ledger = if root_ready {
            match store.read_file(&deps.root.join(LEDGER_FILE_NAME)) {
                Ok(bytes) => serde_json::from_slice::<LedgerRecord>(&bytes)
                    .ok()
                    .filter(|record| record.total_cap_bytes == DEFAULT_TOTAL_CAP_BYTES)
                    .and_then(|record| CapLedger::from_record(record).ok())
                    .unwrap_or_else(|| {
                        CapLedger::new(
                            deps.clock.wall_utc(),
                            scanned.as_ref().copied().unwrap_or(0),
                        )
                    }),
                Err(error) if error.kind() == io::ErrorKind::NotFound => CapLedger::new(
                    deps.clock.wall_utc(),
                    scanned.as_ref().copied().unwrap_or(0),
                ),
                Err(_) => CapLedger::new(
                    deps.clock.wall_utc(),
                    scanned.as_ref().copied().unwrap_or(0),
                ),
            }
        } else {
            CapLedger::new(deps.clock.wall_utc(), 0)
        };
        let mut initial_error = None;
        if !root_ready {
            initial_error = Some(ROOT_ERROR_CODE.to_owned());
        } else {
            match scanned {
                Ok(total) => ledger.reconcile_at(total, deps.clock.wall_utc()),
                Err(_) => initial_error = Some("folder_scan_failed".to_owned()),
            }
        }
        if let Some(error) = initial_error {
            set_last_error(&shared, &error);
        }
        let cap_reached_latched = ledger.record().stopped.as_ref().is_some()
            || ledger.record().total_bytes >= ledger.record().total_cap_bytes;
        let mut budget = BudgetState::with_config(budget_config, deps.clock.now_ms());
        budget.total_bytes = ledger.record().total_bytes;
        budget.total_stopped = cap_reached_latched;
        {
            let mut status = shared
                .snapshot
                .write()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            status.total_bytes = ledger.record().total_bytes;
            status.cap_reached = ledger.record().stopped.as_ref().is_some();
        }
        Self {
            config,
            effective,
            deps: deps.clone(),
            log,
            store,
            shared,
            budget,
            ledger,
            run: None,
            topology_tracker: TopologyTracker::default(),
            pending_events: Vec::new(),
            skipped_since_last: BTreeMap::new(),
            reported_external_skips: BTreeSet::new(),
            reported_named_skips: BTreeSet::new(),
            seen_busy_skips: 0,
            cap_warning_reported: false,
            cap_reached_latched,
            cap_indexed: false,
            run_closed: false,
            root_ready,
            active_set_completion: None,
        }
    }

    pub(super) fn run(mut self, receiver: Receiver<Message>) {
        if std::panic::catch_unwind(std::panic::AssertUnwindSafe(self.deps.set_priority)).is_err() {
            self.set_error("priority_hook_failed");
        }
        loop {
            self.flush_busy_skips();
            match receiver.try_recv() {
                Ok(Message::Trigger(request)) => {
                    self.handle_trigger(request);
                    continue;
                }
                Ok(Message::DeleteRun { run_id, reply }) => {
                    self.delete_run(&run_id, reply);
                    continue;
                }
                Ok(Message::Stop) => {
                    self.advance_due_pending();
                    self.cancel_queued_sets();
                    break;
                }
                Err(TryRecvError::Disconnected) => {
                    self.advance_due_pending();
                    self.cancel_queued_sets();
                    break;
                }
                #[cfg(test)]
                Ok(Message::SeedBudgetForTest(budget)) => {
                    self.budget = *budget;
                    continue;
                }
                Err(TryRecvError::Empty) => {}
            }
            if self.budget.active.is_some() {
                self.capture_active_set();
                continue;
            }
            if let Some(deadline) = self
                .budget
                .pending
                .as_ref()
                .map(|pending| pending.settle_until_ms)
            {
                let now = self.deps.clock.now_ms();
                if now >= deadline {
                    self.advance_due_pending();
                    continue;
                }
                let remaining = deadline.saturating_sub(now);
                let wait_ms = remaining.min(25);
                match receiver.recv_timeout(Duration::from_millis(wait_ms)) {
                    Ok(Message::Trigger(request)) => {
                        self.handle_trigger(request);
                    }
                    Ok(Message::DeleteRun { run_id, reply }) => {
                        self.delete_run(&run_id, reply);
                    }
                    Ok(Message::Stop) | Err(RecvTimeoutError::Disconnected) => {
                        self.advance_due_pending();
                        self.cancel_queued_sets();
                        break;
                    }
                    #[cfg(test)]
                    Ok(Message::SeedBudgetForTest(budget)) => {
                        self.budget = *budget;
                    }
                    Err(RecvTimeoutError::Timeout) => {
                        self.advance_due_pending();
                    }
                }
            } else {
                match receiver.recv() {
                    Ok(Message::Trigger(request)) => {
                        self.handle_trigger(request);
                    }
                    Ok(Message::DeleteRun { run_id, reply }) => {
                        self.delete_run(&run_id, reply);
                    }
                    Ok(Message::Stop) | Err(_) => {
                        self.advance_due_pending();
                        self.cancel_queued_sets();
                        break;
                    }
                    #[cfg(test)]
                    Ok(Message::SeedBudgetForTest(budget)) => {
                        self.budget = *budget;
                    }
                }
            }
        }
        self.close_run();
    }

    fn delete_run(
        &mut self,
        run_id: &RunId,
        reply: std::sync::mpsc::SyncSender<Result<RemovedRun, &'static str>>,
    ) {
        let active_run_id = self.run.as_ref().map(|run| run.record.run_id.to_string());
        let result = super::delete_run_if_not_active_with_store(
            &self.deps.root,
            run_id.as_str(),
            active_run_id.as_deref(),
            self.store.as_ref(),
        );
        if let Ok(removed) = &result {
            self.set_viewer_rebuilt(removed.viewer_rebuilt, "UI_EVIDENCE_VIEWER_REBUILD_FAILED");
        }
        let _ = reply.send(result);
    }

    /// Apply a trigger, then immediately advance any settle deadline that is already due. This
    /// preserves channel order while ensuring a queued Stop cannot cancel a due set before its
    /// capture begins.
    fn handle_trigger(&mut self, request: TriggerRequest) {
        if self.on_trigger(request) {
            self.capture_active_set();
        }
        self.advance_due_pending();
    }

    fn capture_active_set(&mut self) {
        let Some(active) = self.budget.active.clone() else {
            self.record_internal_error("budget_capture_without_active_set");
            return;
        };
        self.active_set_completion = Some(ActiveSetCompletion::Pending);
        let result =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.capture_set(active)));
        if result.is_err() {
            self.record_internal_error("worker_capture_panicked");
            self.release_active_without_save();
        } else if self.active_set_completion == Some(ActiveSetCompletion::Pending) {
            self.record_internal_error("worker_capture_incomplete");
            self.release_active_without_save();
        }
        self.active_set_completion = None;
    }

    /// Advance a set whose settle deadline has arrived. A newly active set is captured now; a set
    /// queued behind an already-active capture is left for the bounded shutdown drain.
    fn advance_due_pending(&mut self) -> bool {
        let is_due = self
            .budget
            .pending
            .as_ref()
            .is_some_and(|pending| self.deps.clock.now_ms() >= pending.settle_until_ms);
        if !is_due {
            return false;
        }
        if self.advance_budget() {
            self.capture_active_set();
        }
        true
    }

    fn cancel_queued_sets(&mut self) {
        if let Some(pending) = self.budget.pending.as_ref() {
            let deadline = pending.settle_until_ms;
            let transition = self.budget.advance(deadline);
            self.budget = transition.state;
            for event in transition.events {
                match &event {
                    BudgetEvent::SkipReported { reason, .. } => self.log_skip_once(*reason),
                    BudgetEvent::RunBudgetReached { which } => self.mark_run_budget(*which),
                    BudgetEvent::CapReached { .. } => {
                        self.cap_reached_latched = true;
                        self.mark_cap_reached();
                        self.append_cap_reached_once();
                        self.warn_cap_once();
                    }
                    BudgetEvent::FlapSuppressed { .. } => {}
                }
                self.pending_events.push(event);
            }
            match transition.outcome {
                BudgetOutcome::Started | BudgetOutcome::Queued => {}
                BudgetOutcome::Skipped { reason, .. } => self.increment_skip(reason),
                _ => self.record_internal_error("budget_cancel_transition_failed"),
            }
        }
        let drain_limit = self.budget.queue.len().saturating_add(1);
        for _ in 0..drain_limit {
            if self.budget.active.is_none() {
                break;
            }
            self.active_set_completion = Some(ActiveSetCompletion::Pending);
            self.release_active_without_save();
            self.active_set_completion = None;
        }
        if self.budget.active.is_some() || !self.budget.queue.is_empty() {
            self.record_internal_error("shutdown_drain_limit");
        }
    }

    fn on_trigger(&mut self, request: TriggerRequest) -> bool {
        if !self.root_is_ready() {
            return false;
        }
        if request.trigger.kind == TriggerKind::Interval
            || !self.config.trigger_enabled(request.trigger.kind)
        {
            self.external_skip(SkipReason::Disabled);
            return false;
        }
        let had_active = self.budget.active.is_some();
        let transition = self.budget.transition(request, self.deps.clock.now_ms());
        self.budget = transition.state;
        for event in transition.events {
            match &event {
                BudgetEvent::SkipReported { reason, .. } => {
                    self.log_skip_once(*reason);
                }
                BudgetEvent::RunBudgetReached { which } => {
                    self.mark_run_budget(*which);
                }
                BudgetEvent::CapReached { .. } => {
                    self.cap_reached_latched = true;
                    self.mark_cap_reached();
                    self.append_cap_reached_once();
                    self.warn_cap_once();
                }
                BudgetEvent::FlapSuppressed { .. } => {}
            }
            self.pending_events.push(event);
        }
        match transition.outcome {
            BudgetOutcome::Skipped { reason, .. } => {
                self.refresh_budget_status();
                self.increment_skip(reason);
            }
            BudgetOutcome::Scheduled | BudgetOutcome::Merged | BudgetOutcome::Queued => {}
            _ => self.record_internal_error("budget_admit_transition_unexpected"),
        }
        !had_active && self.budget.active.is_some()
    }

    fn advance_budget(&mut self) -> bool {
        let transition = self.budget.advance(self.deps.clock.now_ms());
        let started = transition.outcome == BudgetOutcome::Started;
        self.budget = transition.state;
        for event in transition.events {
            match &event {
                BudgetEvent::SkipReported { reason, .. } => self.log_skip_once(*reason),
                BudgetEvent::RunBudgetReached { which } => self.mark_run_budget(*which),
                BudgetEvent::CapReached { .. } => {
                    self.cap_reached_latched = true;
                    self.mark_cap_reached();
                    self.append_cap_reached_once();
                    self.warn_cap_once();
                }
                BudgetEvent::FlapSuppressed { .. } => {}
            }
            self.pending_events.push(event);
        }
        match transition.outcome {
            BudgetOutcome::Skipped { reason, .. } => self.increment_skip(reason),
            BudgetOutcome::Idle | BudgetOutcome::Started | BudgetOutcome::Queued => {}
            _ => self.record_internal_error("budget_advance_transition_unexpected"),
        }
        started
    }

    fn capture_set(&mut self, pending: PendingSet) {
        if !self.root_is_ready() {
            self.release_active_without_save();
            return;
        }
        if self.run.is_none() {
            self.topology_tracker = TopologyTracker::default();
        }
        let observed = ObservedTopology::new(self.deps.topology.as_ref());
        let snapshot = topology::probe(&observed);
        let control_fact = observed.control_fact();
        let dota_fact = observed.dota_fact();
        let tracker_state = self.topology_tracker.observe(&snapshot);
        let topology_record = TopologyTracker::build_topology(&snapshot, tracker_state);
        self.update_topology_status(snapshot.class);
        if self.cap_reached_latched {
            self.flush_pending_events();
            self.mark_cap_reached();
            self.warn_cap_once();
            self.release_active_without_save();
            return;
        }

        let facts = self.deps.host_facts.host_facts();
        let report = self.deps.host_facts.renderer_report();
        let mut plan = topology::plan(&snapshot);
        let names_guard = facts.player_names_displayed != Some(false);
        if names_guard {
            let blocked_roles = plan
                .attempts
                .iter()
                .map(|attempt| attempt.role)
                .filter(|role| {
                    matches!(
                        role,
                        ArtifactRole::KohborMonitor
                            | ArtifactRole::KohborView
                            | ArtifactRole::SharedMonitor
                    )
                })
                .collect::<BTreeSet<_>>();
            plan.attempts.retain(|attempt| {
                !matches!(
                    attempt.role,
                    ArtifactRole::KohborMonitor
                        | ArtifactRole::KohborView
                        | ArtifactRole::SharedMonitor
                )
            });
            for role in blocked_roles {
                add_unavailable(
                    &mut plan.unavailable,
                    role,
                    UnavailableReason::NamesDisplayedNoDecision,
                );
            }
        }

        let (copy_requests, mut pre_unavailable) = self.copy_requests(&snapshot, &plan);
        let copy_bound = worst_case_bound(
            &copy_requests,
            plan.attempts
                .iter()
                .any(|attempt| attempt.role == ArtifactRole::KohborView),
        );
        let reservation_bound = copy_bound
            .saturating_add(SET_METADATA_BOUND)
            .saturating_add(INDEX_AND_CLOSE_BOUND);

        let run_id = match self.ensure_run(&snapshot, tracker_state) {
            Some(run_id) => run_id,
            None => {
                self.release_active_without_save();
                return;
            }
        };
        self.flush_pending_events();
        if let Some(run) = self.run.as_mut() {
            if tracker_state.topology_seq > run.last_topology_seq {
                let line = IndexLine::TopologyChanged {
                    v: 1,
                    n: run.next_index_n,
                    run_id: run.record.run_id.clone(),
                    at_utc: self.deps.clock.wall_utc(),
                    mono_ms: self.deps.clock.now_ms(),
                    prev_sha256: run.previous_hash.clone(),
                    topology_seq: tracker_state.topology_seq,
                    class: snapshot.class.as_str().to_owned(),
                };
                if self.append_line(line).is_err() {
                    self.release_active_without_save();
                    return;
                }
                if let Some(run) = self.run.as_mut() {
                    run.last_topology_seq = tracker_state.topology_seq;
                }
            }
        }

        if !self.reconcile_ledger() {
            self.release_active_without_save();
            return;
        }
        let run_bytes = match self
            .run
            .as_ref()
            .map(|run| scan_run_bytes(self.store.as_ref(), &run.folder))
        {
            Some(Ok(bytes)) => bytes,
            _ => {
                self.set_error("folder_scan_failed");
                self.release_active_without_save();
                return;
            }
        };
        let cap_decision = self.ledger.check_before_write(
            &run_id,
            self.budget.config.run_byte_cap,
            run_bytes,
            reservation_bound,
            self.deps.clock.wall_utc(),
        );
        match cap_decision {
            CapDecision::Allowed => {}
            CapDecision::RunCap => {
                self.mark_run_budget(RunBudgetWhich::Bytes);
                self.append_budget_reached(RunBudgetWhich::Bytes);
                self.release_active_without_save();
                return;
            }
            CapDecision::TotalCap | CapDecision::AlreadyStopped => {
                let should_index = cap_decision == CapDecision::TotalCap;
                self.cap_reached_latched = true;
                self.mark_cap_reached();
                if should_index {
                    self.append_cap_reached_once();
                    self.persist_ledger();
                }
                self.warn_cap_once();
                self.release_active_without_save();
                return;
            }
        }

        let t0 = self.deps.clock.now_ms();
        let copied = screen_copy::copy_frames(self.deps.screen.as_ref(), &copy_requests, &|| {
            self.deps.clock.now_ms()
        });
        let monitor_skew = screen_copy::monitor_skew_ms(&copied);
        let view_attempt = plan
            .attempts
            .iter()
            .any(|attempt| attempt.role == ArtifactRole::KohborView)
            && !names_guard;
        let view_outcome = if view_attempt {
            Some(self.deps.view.capture_png(VIEW_TIMEOUT_MS))
        } else {
            None
        };
        let mut view_capture = None;
        if let Some(outcome) = view_outcome {
            match view_capture::finish_view(outcome) {
                Ok(mut image) => {
                    image.captured_mono_ms = self.deps.clock.now_ms();
                    view_capture = Some((image, ArtifactMethod::Webview2CapturePreview, None));
                }
                Err(failure) => {
                    match self.try_crop_fallback(
                        &snapshot,
                        control_fact.as_ref(),
                        facts
                            .control
                            .as_ref()
                            .and_then(|control| control.client_rect.as_ref()),
                        &copied,
                        t0,
                    ) {
                        Ok(fallback) => view_capture = Some(fallback),
                        Err(reason) => add_unavailable(
                            &mut pre_unavailable,
                            ArtifactRole::KohborView,
                            if reason == UnavailableReason::ViewCaptureFailed {
                                failure.reason
                            } else {
                                reason
                            },
                        ),
                    }
                }
            }
        }

        let mut encoded = Vec::new();
        for frame in copied {
            let role = frame.role;
            match screen_copy::finish_frame(frame) {
                Ok(image) => encoded.push(CapturedArtifact {
                    role,
                    image,
                    method: ArtifactMethod::GdiBitblt,
                    source_rect: None,
                    main_thread_us: None,
                }),
                Err(failure) => add_unavailable(&mut pre_unavailable, role, failure.reason),
            }
        }
        if let Some((image, method, source_rect)) = view_capture {
            let main_thread_us = Some(Nullable(image.main_thread_us));
            encoded.push(CapturedArtifact {
                role: ArtifactRole::KohborView,
                image: EncodedImage {
                    png: image.png,
                    byte_size: image.byte_size,
                    sha256: image.sha256,
                    pixel_width: image.pixel_width,
                    pixel_height: image.pixel_height,
                    pixel_check: image.pixel_check,
                    captured_mono_ms: image.captured_mono_ms,
                },
                method,
                source_rect,
                main_thread_us,
            });
        }
        self.finish_set(
            pending,
            &snapshot,
            topology_record,
            tracker_state,
            &facts,
            &report,
            control_fact.as_ref(),
            dota_fact.as_ref(),
            encoded,
            pre_unavailable,
            t0,
            monitor_skew,
        );
    }

    fn copy_requests(
        &self,
        snapshot: &TopologySnapshot,
        plan: &topology::CapturePlan,
    ) -> (Vec<CopyRequest>, Vec<(ArtifactRole, UnavailableReason)>) {
        let mut requests = Vec::new();
        let mut unavailable = plan.unavailable.clone();
        for attempt in &plan.attempts {
            if attempt.role == ArtifactRole::KohborView {
                continue;
            }
            if matches!(
                attempt.role,
                ArtifactRole::DotaMonitor | ArtifactRole::SharedMonitor
            ) && screen_copy::dota_monitor_skip_reason(self.deps.screen.as_ref()).is_some()
            {
                add_unavailable(
                    &mut unavailable,
                    attempt.role,
                    UnavailableReason::DotaExclusiveFullscreen,
                );
                continue;
            }
            let Some(index) = attempt.monitor_index else {
                add_unavailable(
                    &mut unavailable,
                    attempt.role,
                    UnavailableReason::MonitorQueryFailed,
                );
                continue;
            };
            let Some(monitor) = snapshot
                .monitors
                .iter()
                .find(|monitor| monitor.monitor_index == index)
            else {
                add_unavailable(
                    &mut unavailable,
                    attempt.role,
                    UnavailableReason::MonitorQueryFailed,
                );
                continue;
            };
            requests.push(CopyRequest {
                role: attempt.role,
                rect: monitor.rect.clone(),
            });
        }
        (requests, unavailable)
    }

    fn try_crop_fallback(
        &self,
        snapshot: &TopologySnapshot,
        control_fact: Option<&ControlWindowFact>,
        control_rect: Option<&Rect>,
        copied: &[CopiedFrame],
        t0: u64,
    ) -> Result<(ViewImage, ArtifactMethod, Option<Rect>), UnavailableReason> {
        view_capture::fallback_may_be_used(control_fact).map_err(|failure| failure.reason)?;
        let control_rect = control_rect
            .cloned()
            .ok_or(UnavailableReason::ViewCaptureUnsupported)?;
        let control_index = snapshot
            .control_monitor_index
            .ok_or(UnavailableReason::ViewCaptureUnsupported)?;
        let monitor = snapshot
            .monitors
            .iter()
            .find(|monitor| monitor.monitor_index == control_index)
            .ok_or(UnavailableReason::ViewCaptureUnsupported)?;
        let source = copied
            .iter()
            .find(|frame| {
                matches!(
                    frame.role,
                    ArtifactRole::KohborMonitor | ArtifactRole::SharedMonitor
                )
            })
            .ok_or(UnavailableReason::ViewCaptureFailed)?;
        let raw = source
            .result
            .as_ref()
            .map_err(|_| UnavailableReason::ViewCaptureFailed)?;
        let cropped = view_capture::crop_view_from_monitor_frame(raw, &monitor.rect, &control_rect)
            .map_err(|failure| failure.reason)?;
        let copied_crop = CopiedFrame {
            role: ArtifactRole::KohborView,
            result: Ok(cropped),
            captured_mono_ms: self.deps.clock.now_ms().max(t0),
        };
        let encoded = screen_copy::finish_frame(copied_crop).map_err(|failure| failure.reason)?;
        Ok((
            ViewImage {
                png: encoded.png,
                byte_size: encoded.byte_size,
                sha256: encoded.sha256,
                pixel_width: encoded.pixel_width,
                pixel_height: encoded.pixel_height,
                pixel_check: encoded.pixel_check,
                captured_mono_ms: encoded.captured_mono_ms,
                main_thread_us: None,
            },
            ArtifactMethod::GdiCropOfMonitorFrame,
            Some(control_rect),
        ))
    }

    // One commit consumes a single correlated capture snapshot and its derived facts.
    #[allow(clippy::too_many_arguments)] // Keep the correlated snapshot inputs together for this commit.
    fn finish_set(
        &mut self,
        pending: PendingSet,
        snapshot: &TopologySnapshot,
        topology_record: model::Topology,
        tracker_state: topology::TrackerState,
        facts: &HostFacts,
        report: &RendererReport,
        control_fact: Option<&ControlWindowFact>,
        dota_fact: Option<&DotaWindowFact>,
        encoded: Vec<CapturedArtifact>,
        unavailable: Vec<(ArtifactRole, UnavailableReason)>,
        t0: u64,
        monitor_skew: Option<i64>,
    ) {
        let Some(run_id) = self.run.as_ref().map(|run| run.record.run_id.clone()) else {
            self.release_active_without_save();
            return;
        };
        let mut run = match self.run.take() {
            Some(run) => run,
            None => {
                self.release_active_without_save();
                return;
            }
        };
        let evidence_id = match run.sequence.next() {
            Ok(id) => id,
            Err(_) => {
                self.run = Some(run);
                self.set_error("sequence_exhausted");
                self.release_active_without_save();
                return;
            }
        };
        let seq = evidence_id.seq();
        if encoded.is_empty() {
            self.run = Some(run);
            self.append_set_failed("no_capture", seq);
            self.external_named_skip("no_capture");
            self.release_active_without_save();
            return;
        }
        let captured_at_utc = self.deps.clock.wall_utc();
        let captured_unix_ms = self.deps.clock.unix_ms();
        let mono_ms = self.deps.clock.now_ms();
        let folder_name = set_folder_name(seq, &captured_at_utc, pending.first_trigger);
        if !is_generated_component(&folder_name) {
            self.run = Some(run);
            self.set_error("generated_path_component_invalid");
            self.release_active_without_save();
            return;
        }
        let folder = run.sets_folder.join(&folder_name);
        let partial = run.sets_folder.join(format!("{folder_name}.partial"));
        let view_lag = encoded
            .iter()
            .find(|artifact| artifact.role == ArtifactRole::KohborView)
            .map(|artifact| signed_delta(artifact.image.captured_mono_ms, t0));
        let trigger_records = pending.triggers.clone();
        let artifacts = make_artifact_records(
            &evidence_id,
            &encoded,
            snapshot,
            control_fact,
            dota_fact,
            facts,
            t0,
        );
        let mut unavailable_records = make_unavailable_records(unavailable);
        if !matches!(report_state(report), RendererReportState::Fresh) {
            let reason = if report.record.is_none() || report.age_ms.is_none() {
                UnavailableReason::RendererReportNever
            } else {
                UnavailableReason::RendererReportStale
            };
            add_unavailable_record(&mut unavailable_records, "renderer_report", reason);
        }
        let state = make_state_record(facts, report, snapshot, control_fact, dota_fact);
        let trigger_settle_ms = pending.settle_until_ms.saturating_sub(
            trigger_records
                .first()
                .map(|trigger| trigger.fired_mono_ms)
                .unwrap_or(mono_ms),
        );
        let before_run_bytes = match scan_run_bytes(self.store.as_ref(), &run.folder) {
            Ok(bytes) => bytes,
            Err(_) => {
                self.run = Some(run);
                self.set_error("folder_scan_failed");
                self.release_active_without_save();
                return;
            }
        };
        let artifact_bytes = artifacts.iter().fold(0_u64, |total, artifact| {
            total.saturating_add(artifact.byte_size)
        });
        let mut record = SetRecord {
            schema: "kohbor-lab-ui-evidence-set/1".to_owned(),
            schema_version: 1,
            evidence_id: evidence_id.clone(),
            run_id: run_id.clone(),
            seq,
            folder: folder_name.clone(),
            triggers: trigger_records,
            captured_at_utc,
            captured_unix_ms,
            mono_ms,
            settle_ms: trigger_settle_ms,
            topology: topology_record,
            artifacts,
            unavailable: unavailable_records,
            timing: TimingRecord {
                t0_mono_ms: t0,
                monitor_skew_ms: Nullable(monitor_skew),
                view_lag_ms: Nullable(view_lag),
                skew_limit_ms: screen_copy::SKEW_LIMIT_MS,
                skew_exceeded: screen_copy::skew_exceeded(monitor_skew, screen_copy::SKEW_LIMIT_MS),
            },
            state,
            budget: BudgetRecord {
                run_auto_sets: self.budget.auto_sets,
                run_manual_sets: self.budget.manual_sets,
                run_bytes: before_run_bytes.saturating_add(artifact_bytes),
                total_bytes_after: self
                    .ledger
                    .record()
                    .total_bytes
                    .saturating_add(artifact_bytes),
                total_cap_bytes: self.ledger.record().total_cap_bytes,
            },
            redaction: REDACTION_TEXT.to_owned(),
            privacy: "whole-monitor frames are unredacted and remain local".to_owned(),
            evidence: EVIDENCE_TEXT.to_owned(),
            evidence_role: EVIDENCE_ROLE_TEXT.to_owned(),
        };
        let set_bytes = match serialize_set_with_budget(
            &mut record,
            artifact_bytes,
            before_run_bytes,
            self.ledger.record().total_bytes,
        ) {
            Some(bytes) => bytes,
            None => {
                self.run = Some(run);
                self.set_error("set_record_invalid");
                self.append_set_failed("set_record_invalid", seq);
                self.release_active_without_save();
                return;
            }
        };
        if record.validate().is_err() {
            self.run = Some(run);
            self.set_error("set_record_invalid");
            self.append_set_failed("set_record_invalid", seq);
            self.release_active_without_save();
            return;
        }

        if self.store.create_dir_all(&run.sets_folder).is_err() {
            self.run = Some(run);
            self.set_error("set_directory_create_failed");
            self.append_set_failed("set_directory_create_failed", seq);
            self.release_active_without_save();
            return;
        }
        if self.store.create_dir(&partial).is_err() {
            self.run = Some(run);
            self.set_error("partial_directory_create_failed");
            self.append_set_failed("partial_directory_create_failed", seq);
            self.release_active_without_save();
            return;
        }
        let mut write_failed = None;
        for (captured, artifact) in encoded.iter().zip(record.artifacts.iter()) {
            if !is_generated_component(&artifact.file) {
                write_failed = Some("generated_path_component_invalid");
                break;
            }
            let artifact_path = partial.join(&artifact.file);
            if self
                .store
                .write_atomic(
                    &self.deps.root,
                    &artifact_path,
                    &captured.image.png,
                    WritePhase::Artifact,
                )
                .is_err()
            {
                write_failed = Some("artifact_write_failed");
                break;
            }
        }
        if write_failed.is_none()
            && self
                .store
                .write_atomic(
                    &self.deps.root,
                    &partial.join("set.json"),
                    &set_bytes,
                    WritePhase::SetRecord,
                )
                .is_err()
        {
            write_failed = Some("set_record_write_failed");
        }
        if write_failed.is_some() {
            let _ = self.store.remove_partial(&partial);
            self.run = Some(run);
            let failure = write_failed.unwrap_or("set_write_failed");
            self.set_error(failure);
            self.append_set_failed(failure, seq);
            self.release_active_without_save();
            return;
        }
        if self.store.rename(&partial, &folder).is_err() {
            let _ = self.store.remove_partial(&partial);
            self.run = Some(run);
            self.set_error("set_commit_failed");
            self.append_set_failed("set_commit_failed", seq);
            self.release_active_without_save();
            return;
        }
        let set_sha256 = index::sha256(&set_bytes);
        let saved_line = IndexLine::SetSaved {
            v: 1,
            n: run.next_index_n,
            run_id: run_id.clone(),
            at_utc: self.deps.clock.wall_utc(),
            mono_ms: self.deps.clock.now_ms(),
            prev_sha256: run.previous_hash.clone(),
            evidence_id: Box::new(evidence_id),
            seq: u64::from(seq),
            folder: folder_name,
            set_sha256,
            trigger: pending.first_trigger.as_str().to_owned(),
            topology_class: snapshot.class.as_str().to_owned(),
            host_phase: Nullable(facts.phase.map(|phase| phase.as_str().to_owned())),
            idle_headline: report.record.as_ref().map(|renderer| {
                match renderer.idle_headline.as_ref() {
                    Some(headline) => Nullable::some(headline.as_str().to_owned()),
                    None => Nullable::none(),
                }
            }),
            layout: report
                .record
                .as_ref()
                .map(|renderer| match renderer.layout_mode.as_ref() {
                    Some(layout) => Nullable::some(layout.as_str().to_owned()),
                    None => Nullable::none(),
                }),
            artifacts: u64::try_from(record.artifacts.len()).unwrap_or(u64::MAX),
            unavailable: u64::try_from(record.unavailable.len()).unwrap_or(u64::MAX),
            bytes: artifact_bytes
                .saturating_add(u64::try_from(set_bytes.len()).unwrap_or(u64::MAX)),
            skipped_since_last: self.skipped_since_last.clone(),
        };
        let index_line_bytes = serde_json::to_vec(&saved_line)
            .ok()
            .and_then(|bytes| u64::try_from(bytes.len()).ok())
            .and_then(|bytes| bytes.checked_add(1));
        let Some(actual_delta) = index_line_bytes
            .and_then(|index_bytes| artifact_bytes.checked_add(index_bytes))
            .and_then(|bytes| {
                u64::try_from(set_bytes.len())
                    .ok()
                    .and_then(|set_len| bytes.checked_add(set_len))
            })
        else {
            self.run = Some(run);
            self.set_error("saved_byte_count_failed");
            self.append_set_failed("saved_byte_count_failed", seq);
            self.release_active_without_save();
            return;
        };
        let index_ok = match run.index.append(&saved_line) {
            Ok(hash) => {
                run.previous_hash = hash;
                run.next_index_n = run.next_index_n.saturating_add(1);
                true
            }
            Err(_) => false,
        };
        if !index_ok {
            self.set_error("index_append_failed");
            // The renamed set is complete and recoverable as "saved, not indexed". The poisoned
            // append-only writer is retired; the next trigger starts a new run.
            self.reconcile_ledger();
            self.persist_ledger();
            self.run = None;
            self.release_active_without_save();
            return;
        }
        self.skipped_since_last.clear();
        self.complete_active_saved(actual_delta);
        let ledger_result =
            self.ledger
                .record_saved(&run_id, actual_delta, self.deps.clock.wall_utc());
        if ledger_result.is_err() {
            self.set_error("ledger_record_failed");
        }
        if self.ledger.record().stopped.as_ref().is_some() {
            self.cap_reached_latched = true;
            self.mark_cap_reached();
            self.append_cap_reached_once();
            self.warn_cap_once();
        }
        let mut ledger_ok = true;
        if self
            .store
            .write_ledger(
                &self.deps.root,
                &self.deps.root.join(LEDGER_FILE_NAME),
                &self.ledger,
            )
            .is_err()
        {
            ledger_ok = false;
            self.set_error("ledger_write_failed");
        }
        run.sets_saved = run.sets_saved.saturating_add(1);
        run.bytes_this_run = run.bytes_this_run.saturating_add(actual_delta);
        run.last_topology_seq = tracker_state.topology_seq;
        let sets_saved = run.sets_saved;
        let bytes_this_run = run.bytes_this_run;
        let current_id = run.record.run_id.to_string();
        self.run = Some(run);
        self.flush_pending_events();
        self.update_saved_status(
            current_id,
            sets_saved,
            bytes_this_run,
            self.ledger.record().total_bytes,
            record.captured_at_utc.clone(),
        );
        if !ledger_ok {
            // The set is already complete and indexed. The folder scan repairs this cache on the
            // next operation; retracting it would make the append-only index lie.
        }
        self.regenerate_viewer();
        self.flush_busy_skips();
    }

    fn ensure_run(
        &mut self,
        snapshot: &TopologySnapshot,
        tracker_state: topology::TrackerState,
    ) -> Option<RunId> {
        if let Some(run) = self.run.as_ref() {
            return Some(run.record.run_id.clone());
        }
        if self
            .store
            .create_dir_all(&self.deps.root.join(RUNS_DIR_NAME))
            .is_err()
        {
            self.set_error("run_directory_create_failed");
            return None;
        }
        if !self.reconcile_ledger() {
            return None;
        }
        let start_fits = self
            .ledger
            .record()
            .total_bytes
            .checked_add(RUN_START_BOUND_BYTES)
            .and_then(|total| total.checked_add(INDEX_AND_CLOSE_BOUND))
            .is_some_and(|total| total <= self.ledger.record().total_cap_bytes);
        if !start_fits {
            self.cap_reached_latched = true;
            self.mark_cap_reached();
            self.warn_cap_once();
            return None;
        }
        let started_at_utc = self.deps.clock.wall_utc();
        let compact = compact_timestamp(&started_at_utc)?;
        let build_sha = match (&self.deps.build.git_sha_short, self.deps.build.git_dirty) {
            (Some(sha), Some(_)) => Some(sha.as_str()),
            (None, None) => None,
            _ => {
                self.set_error("build_identity_incomplete");
                return None;
            }
        };
        let dirty = self.deps.build.git_dirty.unwrap_or(false);
        let mut chosen = None;
        for _ in 0..8 {
            let id = match RunId::new(&compact, build_sha, dirty, self.deps.random.as_ref()) {
                Ok(id) => id,
                Err(_) => {
                    self.set_error("run_id_create_failed");
                    return None;
                }
            };
            if !is_generated_component(id.as_str()) {
                self.set_error("generated_path_component_invalid");
                return None;
            }
            let folder = self.deps.root.join(RUNS_DIR_NAME).join(id.as_str());
            match self.store.create_dir(&folder) {
                Ok(()) => {
                    chosen = Some((id, folder));
                    break;
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(_) => {
                    self.set_error("run_directory_create_failed");
                    return None;
                }
            }
        }
        let Some((run_id, folder)) = chosen else {
            self.set_error("run_id_collision");
            return None;
        };
        let run_record =
            self.make_run_record(run_id.clone(), started_at_utc, snapshot, tracker_state);
        if run_record.validate().is_err() {
            self.set_error("run_record_invalid");
            return None;
        }
        let run_bytes = match serde_json::to_vec_pretty(&run_record) {
            Ok(bytes) => bytes,
            Err(_) => {
                self.set_error("run_record_serialize_failed");
                return None;
            }
        };
        if self
            .store
            .write_atomic(
                &self.deps.root,
                &folder.join("run.json"),
                &run_bytes,
                WritePhase::RunManifest,
            )
            .is_err()
        {
            self.set_error("run_manifest_write_failed");
            return None;
        }
        let index_path = folder.join("index.jsonl");
        let output = match self.store.open_index(&self.deps.root, &index_path) {
            Ok(output) => output,
            Err(_) => {
                self.set_error("index_create_failed");
                return None;
            }
        };
        let run_hash = index::sha256(&run_bytes);
        let mut index_writer = match IndexWriter::new(output, run_id.clone(), run_hash.clone()) {
            Ok(writer) => writer,
            Err(_) => {
                self.set_error("index_create_failed");
                return None;
            }
        };
        let started_line = IndexLine::RunStarted {
            v: 1,
            n: 1,
            run_id: run_id.clone(),
            at_utc: self.deps.clock.wall_utc(),
            mono_ms: self.deps.clock.now_ms(),
            prev_sha256: run_hash.clone(),
            run_json_sha256: run_hash.clone(),
        };
        let previous_hash = match index_writer.append(&started_line) {
            Ok(hash) => hash,
            Err(_) => {
                self.set_error("index_start_failed");
                return None;
            }
        };
        let sets_folder = folder.join(SETS_DIR_NAME);
        self.run = Some(RunWriter {
            record: run_record,
            folder,
            sets_folder,
            index: index_writer,
            previous_hash,
            next_index_n: 2,
            sequence: EvidenceSequence::new(run_id.clone()),
            sets_saved: 0,
            bytes_this_run: 0,
            last_topology_seq: tracker_state.topology_seq,
        });
        self.update_run_status(run_id.to_string());
        if let Ok(scanned) =
            scan_run_bytes(self.store.as_ref(), &self.deps.root.join(RUNS_DIR_NAME))
        {
            self.ledger
                .reconcile_at(scanned, self.deps.clock.wall_utc());
        }
        Some(run_id)
    }

    fn make_run_record(
        &self,
        run_id: RunId,
        started_at_utc: String,
        snapshot: &TopologySnapshot,
        tracker_state: topology::TrackerState,
    ) -> RunRecord {
        let build = &self.deps.build;
        let environment = SwitchEnvironment {
            kohbor_lab: build.environment.kohbor_lab.clone(),
            kohbor_lab_debug_clips: build.environment.kohbor_lab_debug_clips.clone(),
            kohbor_lab_ui_evidence: Nullable(self.effective.env_value.map(str::to_owned)),
            kohbor_demo: build.environment.kohbor_demo.clone(),
            kohbor_capture: build.environment.kohbor_capture.clone(),
            kohbor_hide_overlays_from_capture: build
                .environment
                .kohbor_hide_overlays_from_capture
                .clone(),
        };
        let sha_known = build.git_sha_short.is_some() && build.git_dirty.is_some();
        let features = BuildFeatures {
            lab: true,
            demo: true,
        };
        let config = ConfigRecord {
            triggers: self
                .config
                .triggers
                .iter()
                .map(|(kind, enabled)| (kind.as_str().to_owned(), *enabled))
                .collect(),
            total_cap_bytes: DEFAULT_TOTAL_CAP_BYTES,
            run_cap_bytes: DEFAULT_RUN_CAP_BYTES,
            run_auto_sets: BudgetConfig::default().auto_set_cap,
            run_manual_sets: BudgetConfig::default().manual_set_cap,
            min_spacing_ms: BudgetConfig::default().auto_spacing_ms,
            skew_limit_ms: screen_copy::SKEW_LIMIT_MS,
        };
        RunRecord {
            schema: "kohbor-lab-ui-evidence-run/1".to_owned(),
            schema_version: 1,
            run_id,
            run_kind: "app_launch".to_owned(),
            started_at_utc: started_at_utc.clone(),
            started_unix_ms: self.deps.clock.unix_ms(),
            build: BuildRecord {
                app_version: build.app_version.clone(),
                git_sha_short: Nullable(if sha_known {
                    build.git_sha_short.clone()
                } else {
                    None
                }),
                git_dirty: Nullable(if sha_known { build.git_dirty } else { None }),
                source_revision_full: Nullable(build.source_revision_full.clone()),
                build_date: Nullable(build.build_date.clone()),
                profile: build.profile,
                features,
                exe_sha256: Nullable(build.exe_sha256.clone()),
                exe_sha256_state: if build.exe_sha256.is_some() {
                    ExeSha256State::Hashed
                } else {
                    ExeSha256State::Unreadable
                },
                exe_bytes: Nullable(build.exe_bytes),
            },
            machine: MachineRecord {
                machine_tag: Nullable(build.machine_tag.clone()),
                os_build: Nullable(build.os_build.clone()),
            },
            log: LogRecord {
                first_log_file: Nullable(None),
            },
            switches: SwitchesRecord {
                ui_evidence_enabled_by: match self.effective.source {
                    EffectiveSource::SavedSetting => UiEvidenceEnabledBy::SavedSetting,
                    EffectiveSource::Environment => UiEvidenceEnabledBy::Environment,
                },
                env: environment,
                minimap_recorder_enabled: Nullable(build.minimap_recorder_enabled),
                debug_clips_enabled: build.debug_clips_enabled,
            },
            config,
            topology_at_start: TopologyTracker::build_topology(snapshot, tracker_state),
            prior_run: PriorRunRecord {
                run_id: Nullable(None),
                closed: Nullable(None),
            },
            redaction: REDACTION_TEXT.to_owned(),
            privacy: "whole-monitor frames are unredacted and remain local".to_owned(),
            evidence: EVIDENCE_TEXT.to_owned(),
        }
    }

    fn flush_pending_events(&mut self) {
        let events = std::mem::take(&mut self.pending_events);
        for event in events {
            match event {
                BudgetEvent::FlapSuppressed {
                    from,
                    to,
                    count,
                    suppress_ms,
                } => {
                    let pair = format!("{from}->{to}");
                    let line =
                        self.next_line(|run, n, at_utc, mono_ms| IndexLine::FlapSuppressed {
                            v: 1,
                            n,
                            run_id: run.record.run_id.clone(),
                            at_utc,
                            mono_ms,
                            prev_sha256: run.previous_hash.clone(),
                            pair,
                            count: u64::from(count),
                            suppress_ms,
                        });
                    if let Some(line) = line {
                        let _ = self.append_line(line);
                    }
                }
                BudgetEvent::RunBudgetReached { which } => self.append_budget_reached(which),
                BudgetEvent::CapReached { .. } => {
                    self.cap_reached_latched = true;
                    self.mark_cap_reached();
                    self.append_cap_reached_once();
                    self.warn_cap_once();
                }
                BudgetEvent::SkipReported { .. } => {}
            }
        }
    }

    fn next_line(
        &self,
        build: impl FnOnce(&RunWriter, u64, String, u64) -> IndexLine,
    ) -> Option<IndexLine> {
        let run = self.run.as_ref()?;
        Some(build(
            run,
            run.next_index_n,
            self.deps.clock.wall_utc(),
            self.deps.clock.now_ms(),
        ))
    }

    fn append_line(&mut self, line: IndexLine) -> Result<(), ()> {
        let Some(run) = self.run.as_mut() else {
            return Err(());
        };
        match run.index.append(&line) {
            Ok(hash) => {
                run.previous_hash = hash;
                run.next_index_n = run.next_index_n.saturating_add(1);
                Ok(())
            }
            Err(_) => {
                self.set_error("index_append_failed");
                Err(())
            }
        }
    }

    fn append_set_failed(&mut self, code: &'static str, seq: u32) {
        let line = self.next_line(|run, n, at_utc, mono_ms| IndexLine::SetFailed {
            v: 1,
            n,
            run_id: run.record.run_id.clone(),
            at_utc,
            mono_ms,
            prev_sha256: run.previous_hash.clone(),
            seq: u64::from(seq),
            code: code.to_owned(),
        });
        if let Some(line) = line {
            let _ = self.append_line(line);
        }
    }

    fn append_budget_reached(&mut self, which: RunBudgetWhich) {
        let line = self.next_line(|run, n, at_utc, mono_ms| IndexLine::RunBudgetReached {
            v: 1,
            n,
            run_id: run.record.run_id.clone(),
            at_utc,
            mono_ms,
            prev_sha256: run.previous_hash.clone(),
            which,
        });
        if let Some(line) = line {
            let _ = self.append_line(line);
        }
    }

    fn append_cap_reached_once(&mut self) {
        if self.cap_indexed {
            return;
        }
        let line = self.next_line(|run, n, at_utc, mono_ms| IndexLine::CapReached {
            v: 1,
            n,
            run_id: run.record.run_id.clone(),
            at_utc,
            mono_ms,
            prev_sha256: run.previous_hash.clone(),
            total_bytes: self.ledger.record().total_bytes,
            cap_bytes: self.ledger.record().total_cap_bytes,
        });
        if let Some(line) = line {
            if self.append_line(line).is_ok() {
                self.cap_indexed = true;
            }
        }
    }

    fn reconcile_ledger(&mut self) -> bool {
        if !self.root_is_ready() {
            return false;
        }
        match scan_run_bytes(self.store.as_ref(), &self.deps.root.join(RUNS_DIR_NAME)) {
            Ok(total) => {
                self.ledger.reconcile_at(total, self.deps.clock.wall_utc());
                self.update_total_status(total);
                true
            }
            Err(_) => {
                self.set_error("folder_scan_failed");
                false
            }
        }
    }

    fn persist_ledger(&mut self) {
        if !self.root_is_ready() {
            return;
        }
        if self
            .store
            .write_ledger(
                &self.deps.root,
                &self.deps.root.join(LEDGER_FILE_NAME),
                &self.ledger,
            )
            .is_err()
        {
            self.set_error("ledger_write_failed");
        }
    }

    fn regenerate_viewer(&mut self) {
        if !self.root_is_ready() {
            self.set_viewer_rebuilt(false, "viewer_write_failed");
            return;
        }
        let mut runs =
            match load_viewer_runs(self.store.as_ref(), &self.deps.root.join(RUNS_DIR_NAME)) {
                Ok(runs) => runs,
                Err(_) => {
                    self.set_viewer_rebuilt(false, "viewer_write_failed");
                    return;
                }
            };
        for run in &mut runs {
            // run.json keeps raw schema values; the viewer receives only known boolean tokens.
            let environment = &mut run.run.switches.env;
            sanitize_viewer_switch(&mut environment.kohbor_lab);
            sanitize_viewer_switch(&mut environment.kohbor_lab_debug_clips);
            sanitize_viewer_switch(&mut environment.kohbor_lab_ui_evidence);
            sanitize_viewer_switch(&mut environment.kohbor_demo);
            sanitize_viewer_switch(&mut environment.kohbor_capture);
            sanitize_viewer_switch(&mut environment.kohbor_hide_overlays_from_capture);
        }
        let html = viewer::render_viewer(&runs);
        let viewer_rebuilt = self
            .store
            .write_atomic(
                &self.deps.root,
                &self.deps.root.join(VIEWER_FILE_NAME),
                html.as_bytes(),
                WritePhase::Viewer,
            )
            .is_ok();
        self.set_viewer_rebuilt(viewer_rebuilt, "viewer_write_failed");
    }

    fn close_run(&mut self) {
        if self.run_closed {
            return;
        }
        if !self.root_is_ready() {
            self.run_closed = true;
            return;
        }
        if self.run.is_some() {
            self.flush_pending_events();
        }
        self.run_closed = true;
        if let Some(mut run) = self.run.take() {
            let skipped_total = self.status_snapshot().skip_counts;
            let line = IndexLine::RunClosed {
                v: 1,
                n: run.next_index_n,
                run_id: run.record.run_id.clone(),
                at_utc: self.deps.clock.wall_utc(),
                mono_ms: self.deps.clock.now_ms(),
                prev_sha256: run.previous_hash.clone(),
                sets: run.sets_saved,
                bytes: run.bytes_this_run,
                skipped_total,
            };
            if let Ok(hash) = run.index.append(&line) {
                run.previous_hash = hash;
                run.next_index_n = run.next_index_n.saturating_add(1);
                self.ledger.close_run(&run.record.run_id);
            } else {
                self.set_error("run_close_index_failed");
            }
            self.run = Some(run);
        }
        if self.reconcile_ledger() {
            self.persist_ledger();
        }
        self.regenerate_viewer();
    }

    fn root_is_ready(&mut self) -> bool {
        if ensure_evidence_root(&self.deps.root, false).is_ok() {
            self.root_ready = true;
            true
        } else {
            self.root_ready = false;
            self.set_error(ROOT_ERROR_CODE);
            false
        }
    }

    fn complete_active_saved(&mut self, actual_bytes: u64) {
        if self.active_set_completion != Some(ActiveSetCompletion::Pending) {
            self.record_internal_error("budget_saved_without_active_set");
            return;
        }
        if self.budget.active.is_none() {
            self.active_set_completion = Some(ActiveSetCompletion::Saved);
            self.record_internal_error("budget_saved_transition_failed");
            return;
        }
        let exceeded_reservation = self
            .budget
            .active
            .as_ref()
            .is_some_and(|active| actual_bytes > active.worst_case_bytes);
        let transition = self.budget.saved(actual_bytes);
        let succeeded = transition.outcome == BudgetOutcome::Saved;
        self.budget = transition.state;
        if succeeded {
            self.active_set_completion = Some(ActiveSetCompletion::Saved);
            self.pending_events.extend(transition.events);
            if exceeded_reservation {
                self.record_internal_error("bound_exceeded");
            }
        } else {
            self.record_internal_error("budget_saved_transition_failed");
            self.release_active_without_save();
        }
        self.refresh_budget_status();
    }

    fn release_active_without_save(&mut self) {
        match self.active_set_completion {
            Some(ActiveSetCompletion::Saved | ActiveSetCompletion::Released) => return,
            Some(ActiveSetCompletion::Pending) => {}
            None => {
                self.record_internal_error("budget_release_without_active_set");
                return;
            }
        }
        let had_active = self.budget.active.is_some();
        let transition = self.budget.release_active();
        let released = transition.outcome == BudgetOutcome::Released;
        self.budget = transition.state;
        self.active_set_completion = Some(ActiveSetCompletion::Released);
        if !released || !had_active {
            self.record_internal_error("budget_release_transition_failed");
        }
        self.refresh_budget_status();
    }

    fn external_skip(&mut self, reason: SkipReason) {
        let name = skip_name(reason).to_owned();
        let count = {
            let mut status = self.status_guard();
            let count = status.skip_counts.entry(name.clone()).or_default();
            *count = count.saturating_add(1);
            *count
        };
        let first_report = self.reported_external_skips.insert(reason);
        self.skipped_since_last
            .entry(name.clone())
            .and_modify(|value| *value = value.saturating_add(1))
            .or_insert(1);
        if first_report {
            self.log.write(
                LogLevel::Info,
                "lab_ui_evidence_skipped",
                &[field("reason", name), field("count", count.to_string())],
            );
        }
    }

    fn external_named_skip(&mut self, name: &str) {
        let mut status = self.status_guard();
        let count = status.skip_counts.entry(name.to_owned()).or_default();
        *count = count.saturating_add(1);
        let value = *count;
        drop(status);
        if self.reported_named_skips.insert(name.to_owned()) {
            self.log.write(
                LogLevel::Info,
                "lab_ui_evidence_skipped",
                &[
                    field("reason", name.to_owned()),
                    field("count", value.to_string()),
                ],
            );
        }
    }

    fn increment_skip(&mut self, reason: SkipReason) {
        let name = skip_name(reason).to_owned();
        let count = match reason {
            SkipReason::Busy => self
                .shared
                .busy_skips
                .load(Ordering::Acquire)
                .saturating_add(self.budget.skip_count(reason)),
            _ => self.budget.skip_count(reason),
        };
        let mut status = self.status_guard();
        status.skip_counts.insert(name.clone(), count);
        drop(status);
        if reason == SkipReason::Busy {
            self.shared.busy_reflected.store(
                self.shared.busy_skips.load(Ordering::Acquire),
                Ordering::Release,
            );
        }
        let next = self.skipped_since_last.entry(name).or_default();
        *next = next.saturating_add(1);
    }

    fn log_skip_once(&mut self, reason: SkipReason) {
        if self.reported_external_skips.insert(reason) {
            self.log.write(
                LogLevel::Info,
                "lab_ui_evidence_skipped",
                &[
                    field("reason", skip_name(reason).to_owned()),
                    field(
                        "count",
                        self.budget
                            .skip_count(reason)
                            .saturating_add(if reason == SkipReason::Busy {
                                self.shared.busy_skips.load(Ordering::Acquire)
                            } else {
                                0
                            })
                            .to_string(),
                    ),
                ],
            );
        }
    }

    fn flush_busy_skips(&mut self) {
        let busy = self.shared.busy_skips.load(Ordering::Acquire);
        if busy > self.seen_busy_skips {
            let added = busy.saturating_sub(self.seen_busy_skips);
            self.seen_busy_skips = busy;
            let next = self
                .skipped_since_last
                .entry("busy".to_owned())
                .or_default();
            *next = next.saturating_add(added);
            let mut status = self.status_guard();
            let total = busy.saturating_add(self.budget.skip_count(SkipReason::Busy));
            status.skip_counts.insert("busy".to_owned(), total);
            drop(status);
            self.shared.busy_reflected.store(busy, Ordering::Release);
            if !self.reported_external_skips.contains(&SkipReason::Busy) {
                self.reported_external_skips.insert(SkipReason::Busy);
                self.log.write(
                    LogLevel::Info,
                    "lab_ui_evidence_skipped",
                    &[
                        field("reason", "busy".to_owned()),
                        field("count", total.to_string()),
                    ],
                );
            }
        }
    }

    fn mark_run_budget(&mut self, which: RunBudgetWhich) {
        {
            let mut status = self.status_guard();
            status.run_budget_reached = true;
        }
        self.log.write(
            LogLevel::Warn,
            "lab_ui_evidence_run_budget_reached",
            &[field("which", run_budget_name(which).to_owned())],
        );
    }

    fn mark_cap_reached(&mut self) {
        let mut status = self.status_guard();
        status.cap_reached = true;
    }

    fn warn_cap_once(&mut self) {
        if self.cap_warning_reported {
            return;
        }
        self.cap_warning_reported = true;
        self.log.write(
            LogLevel::Warn,
            "lab_ui_evidence_cap_reached",
            &[field(
                "cap_bytes",
                self.ledger.record().total_cap_bytes.to_string(),
            )],
        );
    }

    fn set_error(&mut self, code: &str) {
        self.status_guard().last_error = Some(code.to_owned());
    }

    fn set_viewer_rebuilt(&mut self, viewer_rebuilt: bool, failure_code: &str) {
        self.status_guard().viewer_stale = !viewer_rebuilt;
        super::record_viewer_rebuild(viewer_rebuilt);
        if !viewer_rebuilt {
            self.set_error(failure_code);
        }
    }

    fn record_internal_error(&mut self, code: &str) {
        let mut status = self.status_guard();
        status.last_error = Some(code.to_owned());
        status.internal_error_count = status.internal_error_count.saturating_add(1);
    }

    fn update_topology_status(&mut self, class: TopologyClass) {
        self.status_guard().current_topology_class = Some(class.as_str().to_owned());
    }

    fn update_run_status(&mut self, run_id: String) {
        let mut status = self.status_guard();
        status.run_id = Some(run_id);
        status.sets_saved = 0;
        status.bytes_this_run = 0;
        status.run_budget_reached = false;
        status.cap_reached = self.ledger.record().stopped.as_ref().is_some();
    }

    fn update_saved_status(
        &mut self,
        run_id: String,
        sets_saved: u64,
        bytes_this_run: u64,
        total_bytes: u64,
        last_set_time: String,
    ) {
        let mut status = self.status_guard();
        status.run_id = Some(run_id);
        status.sets_saved = sets_saved;
        status.bytes_this_run = bytes_this_run;
        status.total_bytes = total_bytes;
        status.last_set_time = Some(last_set_time);
    }

    fn update_total_status(&mut self, total_bytes: u64) {
        self.status_guard().total_bytes = total_bytes;
    }

    fn refresh_budget_status(&mut self) {
        let mut status = self.status_guard();
        for reason in all_skip_reasons() {
            let count = if reason == SkipReason::Busy {
                self.shared
                    .busy_skips
                    .load(Ordering::Acquire)
                    .saturating_add(self.budget.skip_count(reason))
            } else {
                self.budget.skip_count(reason)
            };
            if count > 0 {
                status
                    .skip_counts
                    .insert(skip_name(reason).to_owned(), count);
            }
        }
        self.shared.busy_reflected.store(
            self.shared.busy_skips.load(Ordering::Acquire),
            Ordering::Release,
        );
    }

    fn status_snapshot(&self) -> StatusSnapshot {
        self.shared
            .snapshot
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    fn status_guard(&self) -> std::sync::RwLockWriteGuard<'_, StatusSnapshot> {
        self.shared
            .snapshot
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

fn sanitize_viewer_switch(value: &mut Nullable<String>) {
    if value
        .0
        .as_deref()
        .is_some_and(|text| !matches!(text, "0" | "1"))
    {
        value.0 = None;
    }
}
