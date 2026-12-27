use std::{
    fs,
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, Sender, TryRecvError},
    thread::{self, JoinHandle},
    time::Duration,
};

use relgraph_core::{
    ChangeSet, Command, ExportError, Library,
    export::{MAX_IMPORT_BYTES, export_json, import_json},
};
use tokio::runtime::Builder;

use crate::{
    LibraryBackend, LoadedLibrary, StoreError, SurrealBackend,
    error::io_error,
    manifest::{cleanup_stale_staging, write_text_atomic},
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkerError {
    pub message: String,
}

impl WorkerError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl std::fmt::Display for WorkerError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for WorkerError {}

impl From<StoreError> for WorkerError {
    fn from(value: StoreError) -> Self {
        Self::new(value.to_string())
    }
}

impl From<ExportError> for WorkerError {
    fn from(value: ExportError) -> Self {
        Self::new(value.to_string())
    }
}

#[derive(Debug, Clone)]
pub struct OpenedLibrary {
    pub title: String,
    pub path: PathBuf,
    pub library: Library,
}

#[derive(Debug, Clone)]
pub struct CommitOutcome {
    pub library: Library,
}

#[derive(Debug)]
pub enum StoreRequest {
    Create {
        id: u64,
        path: PathBuf,
        title: String,
    },
    Open {
        id: u64,
        path: PathBuf,
    },
    Apply {
        id: u64,
        command: Command,
    },
    ExportBackup {
        id: u64,
        path: PathBuf,
    },
    ImportNew {
        id: u64,
        source: PathBuf,
        target: PathBuf,
    },
    Close {
        id: u64,
    },
    Shutdown,
}

#[derive(Debug)]
pub enum StoreEvent {
    LibraryOpened {
        id: u64,
        result: Result<OpenedLibrary, WorkerError>,
    },
    CommandApplied {
        id: u64,
        result: Result<CommitOutcome, WorkerError>,
    },
    BackupExported {
        id: u64,
        result: Result<PathBuf, WorkerError>,
    },
    LibraryClosed {
        id: u64,
        result: Result<(), WorkerError>,
    },
}

impl StoreEvent {
    pub fn id(&self) -> u64 {
        match self {
            Self::LibraryOpened { id, .. }
            | Self::CommandApplied { id, .. }
            | Self::BackupExported { id, .. }
            | Self::LibraryClosed { id, .. } => *id,
        }
    }
}

pub struct StoreClient {
    request_tx: Sender<StoreRequest>,
    event_rx: Receiver<StoreEvent>,
    join: Option<JoinHandle<()>>,
}

impl StoreClient {
    pub fn send(&self, request: StoreRequest) -> Result<(), WorkerError> {
        self.request_tx
            .send(request)
            .map_err(|_| WorkerError::new("存储线程已停止，无法发送请求"))
    }

    /// Non-blocking poll for the next worker event. UI event loops call this
    /// periodically; tests can poll in a loop with a deadline.
    pub fn try_next(&self) -> Result<Option<StoreEvent>, WorkerError> {
        match self.event_rx.try_recv() {
            Ok(event) => Ok(Some(event)),
            Err(TryRecvError::Empty) => Ok(None),
            Err(TryRecvError::Disconnected) => Err(WorkerError::new("存储线程已停止；请重启应用")),
        }
    }

    fn stop(&mut self) {
        let _ = self.request_tx.send(StoreRequest::Shutdown);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

impl Drop for StoreClient {
    fn drop(&mut self) {
        self.stop();
    }
}

pub fn spawn_surreal_worker() -> StoreClient {
    spawn_worker::<SurrealBackend>()
}

pub fn spawn_worker<B: LibraryBackend + 'static>() -> StoreClient {
    let (request_tx, request_rx) = mpsc::channel();
    let (event_tx, event_rx) = mpsc::channel();
    let join = thread::Builder::new()
        .name("relgraph-store".to_owned())
        .spawn(move || {
            let runtime = match Builder::new_multi_thread()
                .worker_threads(2)
                .thread_stack_size(10 * 1024 * 1024)
                .enable_all()
                .build()
            {
                Ok(runtime) => runtime,
                Err(_) => return,
            };
            runtime.block_on(worker_loop::<B>(request_rx, event_tx));
            runtime.shutdown_timeout(Duration::from_secs(2));
        })
        .expect("failed to spawn RelGraph storage thread");
    StoreClient {
        request_tx,
        event_rx,
        join: Some(join),
    }
}

struct Session<B: LibraryBackend> {
    backend: B,
    title: String,
    path: PathBuf,
    library: Library,
}

impl<B: LibraryBackend> Session<B> {
    fn opened(&self) -> OpenedLibrary {
        OpenedLibrary {
            title: self.title.clone(),
            path: self.path.clone(),
            library: self.library.clone(),
        }
    }
}

async fn worker_loop<B: LibraryBackend>(request_rx: Receiver<StoreRequest>, event_tx: Sender<StoreEvent>) {
    let mut session: Option<Session<B>> = None;
    while let Ok(request) = request_rx.recv() {
        match request {
            StoreRequest::Shutdown => break,
            StoreRequest::Create { id, path, title } => {
                let result = match create_session::<B>(path, title).await {
                    Ok(new_session) => {
                        replace_session(&mut session, new_session).await;
                        Ok(session.as_ref().expect("new session was installed").opened())
                    }
                    Err(err) => Err(WorkerError::from(err)),
                };
                let _ = event_tx.send(StoreEvent::LibraryOpened { id, result });
            }
            StoreRequest::Open { id, path } => {
                // Re-opening the library that is already active should be a
                // harmless no-op; the embedded store holds an exclusive lock
                // on its directory, so opening it a second time would fail.
                let already_open = session
                    .as_ref()
                    .is_some_and(|active| same_directory(&active.path, &path));
                let result = if already_open {
                    Ok(session.as_ref().expect("checked above").opened())
                } else {
                    match open_session::<B>(path).await {
                        Ok(new_session) => {
                            replace_session(&mut session, new_session).await;
                            Ok(session.as_ref().expect("new session was installed").opened())
                        }
                        Err(err) => Err(WorkerError::from(err)),
                    }
                };
                let _ = event_tx.send(StoreEvent::LibraryOpened { id, result });
            }
            StoreRequest::ImportNew { id, source, target } => {
                let result = match import_new_session::<B>(&source, &target).await {
                    Ok(new_session) => {
                        replace_session(&mut session, new_session).await;
                        Ok(session.as_ref().expect("new session was installed").opened())
                    }
                    Err(err) => Err(WorkerError::from(err)),
                };
                let _ = event_tx.send(StoreEvent::LibraryOpened { id, result });
            }
            StoreRequest::Apply { id, command } => {
                let result = apply_command(&mut session, command).await;
                let _ = event_tx.send(StoreEvent::CommandApplied { id, result });
            }
            StoreRequest::ExportBackup { id, path } => {
                let result = export_backup(&session, &path).await;
                let _ = event_tx.send(StoreEvent::BackupExported { id, result });
            }
            StoreRequest::Close { id } => {
                let result = close_session(&mut session).await.map_err(WorkerError::from);
                let _ = event_tx.send(StoreEvent::LibraryClosed { id, result });
            }
        }
    }
    if let Some(active) = session.take() {
        let _ = active.backend.shutdown().await;
    }
}

fn same_directory(left: &Path, right: &Path) -> bool {
    if left == right {
        return true;
    }
    match (fs::canonicalize(left), fs::canonicalize(right)) {
        (Ok(left), Ok(right)) => left == right,
        _ => false,
    }
}

async fn replace_session<B: LibraryBackend>(session: &mut Option<Session<B>>, new_session: Session<B>) {
    if let Some(old) = session.take() {
        let _ = old.backend.shutdown().await;
    }
    *session = Some(new_session);
}

async fn create_session<B: LibraryBackend>(path: PathBuf, title: String) -> Result<Session<B>, StoreError> {
    let mut backend = B::create(path.clone(), title.clone()).await?;
    match backend.load().await {
        Ok(LoadedLibrary { title, library }) => Ok(Session {
            backend,
            title,
            path,
            library,
        }),
        Err(err) => {
            let _ = backend.shutdown().await;
            let _ = fs::remove_dir_all(&path);
            Err(err)
        }
    }
}

async fn open_session<B: LibraryBackend>(path: PathBuf) -> Result<Session<B>, StoreError> {
    let mut backend = B::open(path.clone()).await?;
    match backend.load().await {
        Ok(LoadedLibrary { title, library }) => Ok(Session {
            backend,
            title,
            path,
            library,
        }),
        Err(err) => {
            let _ = backend.shutdown().await;
            Err(err)
        }
    }
}

async fn close_session<B: LibraryBackend>(session: &mut Option<Session<B>>) -> Result<(), StoreError> {
    if let Some(active) = session.take() {
        active.backend.shutdown().await?;
    }
    Ok(())
}

async fn apply_command<B: LibraryBackend>(
    session: &mut Option<Session<B>>,
    command: Command,
) -> Result<CommitOutcome, WorkerError> {
    let Some(active) = session.as_mut() else {
        return Err(WorkerError::new("请先新建或打开一个资料库"));
    };
    let applied = active
        .library
        .apply(command)
        .map_err(|err| WorkerError::new(err.to_string()))?;
    if applied.changes.is_empty() {
        return Ok(CommitOutcome {
            library: active.library.clone(),
        });
    }
    active
        .backend
        .commit(
            active.library.revision,
            applied.library.revision,
            &applied.changes,
        )
        .await
        .map_err(WorkerError::from)?;
    active.library = applied.library;
    Ok(CommitOutcome {
        library: active.library.clone(),
    })
}

async fn export_backup<B: LibraryBackend>(
    session: &Option<Session<B>>,
    path: &Path,
) -> Result<PathBuf, WorkerError> {
    let Some(active) = session.as_ref() else {
        return Err(WorkerError::new("当前没有打开的资料库"));
    };
    let json = export_json(&active.library, &active.title).map_err(WorkerError::from)?;
    write_text_atomic(path, &json).map_err(WorkerError::from)?;
    Ok(path.to_path_buf())
}

async fn import_new_session<B: LibraryBackend>(
    source: &Path,
    target: &Path,
) -> Result<Session<B>, StoreError> {
    if target.exists() {
        return Err(StoreError::AlreadyExists(target.display().to_string()));
    }
    let metadata = fs::metadata(source).map_err(|err| io_error(source, err))?;
    if metadata.len() > MAX_IMPORT_BYTES as u64 {
        return Err(StoreError::Validation(format!(
            "导入文件超过 {} MB 的上限",
            MAX_IMPORT_BYTES / (1024 * 1024)
        )));
    }
    let bytes = fs::read(source).map_err(|err| io_error(source, err))?;
    if bytes.len() > MAX_IMPORT_BYTES {
        return Err(StoreError::Validation(format!(
            "导入文件超过 {} MB 的上限",
            MAX_IMPORT_BYTES / (1024 * 1024)
        )));
    }
    let text =
        String::from_utf8(bytes).map_err(|_| StoreError::Validation("导入文件不是 UTF-8 文本".to_owned()))?;
    let imported = import_json(&text).map_err(|err| StoreError::Validation(err.to_string()))?;
    let title = imported.title.clone();
    let mut expected = imported.library;

    let parent = target
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    fs::create_dir_all(&parent).map_err(|err| io_error(&parent, err))?;
    cleanup_stale_staging(&parent);
    // The final directory did not exist before this import. Creating it
    // directly and removing it on any failure is equivalent to a staged
    // directory, while avoiding a Windows directory rename across shells that
    // can outlive SurrealKV's shutdown for a short moment.
    let mut cleanup = RemoveOnDrop {
        path: target.to_path_buf(),
        armed: true,
    };
    let mut backend = B::create(target.to_path_buf(), title.clone()).await?;
    let filled = fill_imported_library(&mut backend, &mut expected).await;
    if let Err(err) = filled {
        let _ = backend.shutdown().await;
        return Err(err);
    }
    backend.shutdown().await?;

    // Reopen the new directory and compare it with the validated import
    // before exposing it at the final path. This catches adapter/persistence
    // bugs, not just JSON schema mistakes.
    let mut verifier = B::open(target.to_path_buf()).await?;
    let loaded = match verifier.load().await {
        Ok(loaded) => loaded,
        Err(err) => {
            let _ = verifier.shutdown().await;
            return Err(err);
        }
    };
    let verified = loaded.title == title && loaded.library == expected;
    verifier.shutdown().await?;
    if !verified {
        return Err(StoreError::Corrupt(
            "导入回读的数据与校验后的内容不一致，已放弃导入".to_owned(),
        ));
    }
    cleanup.armed = false;
    open_session::<B>(target.to_path_buf()).await
}

async fn fill_imported_library<B: LibraryBackend>(
    backend: &mut B,
    expected: &mut Library,
) -> Result<(), StoreError> {
    let changes = ChangeSet {
        upsert_people: expected.people.values().cloned().collect(),
        upsert_parents: expected.parent_facts.values().cloned().collect(),
        upsert_partners: expected.partner_facts.values().cloned().collect(),
        upsert_relations: expected.relation_facts.values().cloned().collect(),
        upsert_pins: expected.pins.values().copied().collect(),
        ..Default::default()
    };
    if !changes.is_empty() {
        backend.commit(0, 1, &changes).await?;
        expected.revision = 1;
    }
    Ok(())
}

struct RemoveOnDrop {
    path: PathBuf,
    armed: bool,
}

impl Drop for RemoveOnDrop {
    fn drop(&mut self) {
        if self.armed && self.path.exists() {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use relgraph_core::{
        Gender, LifeStatus, NewParentLink, NewParentsPartner, NewRelationship, ParentNature, PartnerNature,
        PartnerStatus, PersonInput, PersonRef,
    };
    use tempfile::TempDir;

    fn block_on<F: std::future::Future>(future: F) -> F::Output {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_stack_size(10 * 1024 * 1024)
            .enable_all()
            .build()
            .unwrap()
            .block_on(future)
    }

    fn wait_event(client: &StoreClient, id: u64) -> StoreEvent {
        let deadline = std::time::Instant::now() + Duration::from_secs(30);
        loop {
            match client.try_next().expect("worker channel must remain alive") {
                Some(event) if event.id() == id => return event,
                Some(other) => panic!("unexpected event while waiting for {id}: {other:?}"),
                None if std::time::Instant::now() >= deadline => panic!("timed out waiting for event {id}"),
                None => thread::sleep(Duration::from_millis(15)),
            }
        }
    }

    fn person(name: &str) -> PersonInput {
        PersonInput {
            name: name.into(),
            aliases: vec![],
            gender: Gender::Unknown,
            life_status: LifeStatus::Unknown,
            birth_date: None,
            death_date: None,
            notes: String::new(),
        }
    }

    #[test]
    fn worker_creates_applies_exports_imports_and_keeps_session_on_bad_import() {
        let temp = TempDir::new().unwrap();
        let client = spawn_surreal_worker();
        let path_a = temp.path().join("A.relgraph");

        client
            .send(StoreRequest::Create {
                id: 1,
                path: path_a.clone(),
                title: "工作流".into(),
            })
            .unwrap();
        let opened = match wait_event(&client, 1) {
            StoreEvent::LibraryOpened {
                result: Ok(opened), ..
            } => opened,
            other => panic!("create failed: {other:?}"),
        };
        assert_eq!(opened.title, "工作流");
        assert!(opened.library.people.is_empty());

        client
            .send(StoreRequest::Apply {
                id: 2,
                command: Command::CreatePerson(person("张三")),
            })
            .unwrap();
        match wait_event(&client, 2) {
            StoreEvent::CommandApplied {
                result: Ok(outcome), ..
            } => {
                assert_eq!(outcome.library.people.len(), 1);
                assert_eq!(outcome.library.revision, 1);
            }
            other => panic!("apply failed: {other:?}"),
        }

        // Invalid commands keep the previous snapshot.
        client
            .send(StoreRequest::Apply {
                id: 3,
                command: Command::CreatePerson(person("   ")),
            })
            .unwrap();
        match wait_event(&client, 3) {
            StoreEvent::CommandApplied { result: Err(err), .. } => assert!(!err.message.is_empty()),
            other => panic!("invalid person should fail: {other:?}"),
        }

        let backup = temp.path().join("A.relgraph.json");
        client
            .send(StoreRequest::ExportBackup {
                id: 4,
                path: backup.clone(),
            })
            .unwrap();
        match wait_event(&client, 4) {
            StoreEvent::BackupExported { result: Ok(path), .. } => assert_eq!(path, backup),
            other => panic!("backup failed: {other:?}"),
        }
        let json = fs::read_to_string(&backup).unwrap();
        assert!(json.contains("relgraph.export"));

        let path_b = temp.path().join("B.relgraph");
        client
            .send(StoreRequest::ImportNew {
                id: 5,
                source: backup.clone(),
                target: path_b.clone(),
            })
            .unwrap();
        let imported = match wait_event(&client, 5) {
            StoreEvent::LibraryOpened {
                result: Ok(opened), ..
            } => opened,
            other => panic!("import failed: {other:?}"),
        };
        assert_eq!(imported.title, "工作流");
        assert_eq!(imported.path, path_b);
        assert_eq!(imported.library.people.len(), 1);
        assert_eq!(imported.library.revision, 1);
        assert!(path_b.join("manifest.json").exists());

        // Re-opening the already active directory is a harmless no-op; the
        // embedded SurrealKV store still holds its exclusive directory lock.
        client
            .send(StoreRequest::Open {
                id: 50,
                path: path_b.clone(),
            })
            .unwrap();
        match wait_event(&client, 50) {
            StoreEvent::LibraryOpened {
                result: Ok(opened), ..
            } => {
                assert_eq!(opened.path, path_b);
                assert_eq!(opened.library.people.len(), 1);
                assert_eq!(opened.library.revision, 1);
            }
            other => panic!("reopening the active library should succeed: {other:?}"),
        }

        // A broken import must not replace or damage the currently open library.
        let bad = temp.path().join("bad.json");
        fs::write(&bad, "{ not json").unwrap();
        client
            .send(StoreRequest::ImportNew {
                id: 6,
                source: bad,
                target: temp.path().join("C.relgraph"),
            })
            .unwrap();
        assert!(matches!(
            wait_event(&client, 6),
            StoreEvent::LibraryOpened { result: Err(_), .. }
        ));
        client
            .send(StoreRequest::Apply {
                id: 7,
                command: Command::CreatePerson(person("李四")),
            })
            .unwrap();
        match wait_event(&client, 7) {
            StoreEvent::CommandApplied {
                result: Ok(outcome), ..
            } => {
                assert_eq!(outcome.library.people.len(), 2, "session B must remain active");
            }
            other => panic!("apply after failed import failed: {other:?}"),
        }

        client.send(StoreRequest::Close { id: 8 }).unwrap();
        assert!(matches!(
            wait_event(&client, 8),
            StoreEvent::LibraryClosed { result: Ok(()), .. }
        ));
        drop(client);

        // Both libraries are independent, and the commit after the failed
        // import was durable.
        let reopened_b = block_on(async {
            let mut backend = SurrealBackend::open(path_b.clone()).await.unwrap();
            let loaded = backend.load().await.unwrap();
            backend.shutdown().await.unwrap();
            loaded.library
        });
        assert_eq!(reopened_b.people.len(), 2);
        let reopened_a = block_on(async {
            let mut backend = SurrealBackend::open(path_a.clone()).await.unwrap();
            let loaded = backend.load().await.unwrap();
            backend.shutdown().await.unwrap();
            loaded.library
        });
        assert_eq!(reopened_a.people.len(), 1);
        // path_a and path_b are independent libraries.
        assert!(path_a.join("manifest.json").exists());
        assert!(path_b.join("surreal").exists());
    }

    #[test]
    fn worker_commits_new_person_and_relationship_in_one_revision_and_reloads_both() {
        let temp = TempDir::new().unwrap();
        let path = temp.path().join("Together.relgraph");
        let client = spawn_surreal_worker();
        client
            .send(StoreRequest::Create {
                id: 1,
                path: path.clone(),
                title: "一起创建".into(),
            })
            .unwrap();
        assert!(matches!(
            wait_event(&client, 1),
            StoreEvent::LibraryOpened { result: Ok(_), .. }
        ));
        client
            .send(StoreRequest::Apply {
                id: 2,
                command: Command::CreatePerson(person("孩子")),
            })
            .unwrap();
        let child = match wait_event(&client, 2) {
            StoreEvent::CommandApplied {
                result: Ok(outcome), ..
            } => *outcome.library.people.keys().next().unwrap(),
            other => panic!("initial person failed: {other:?}"),
        };
        client
            .send(StoreRequest::Apply {
                id: 3,
                command: Command::CreateRelationship {
                    relationship: NewRelationship::Parent {
                        parent: PersonRef::New(PersonInput {
                            name: "新父亲".into(),
                            aliases: vec!["老爸".into()],
                            gender: Gender::Male,
                            life_status: LifeStatus::Deceased,
                            birth_date: Some("1950-02".parse().unwrap()),
                            death_date: Some("2020-11-03".parse().unwrap()),
                            notes: "由关系表单填入的可选资料".into(),
                        }),
                        child: PersonRef::Existing(child),
                        nature: ParentNature::Biological,
                        note: "由加关系时创建".into(),
                    },
                },
            })
            .unwrap();
        match wait_event(&client, 3) {
            StoreEvent::CommandApplied {
                result: Ok(outcome), ..
            } => {
                assert_eq!(outcome.library.people.len(), 2);
                assert_eq!(outcome.library.parent_facts.len(), 1);
                assert_eq!(outcome.library.revision, 2);
                let fact = outcome.library.parent_facts.values().next().unwrap();
                assert_eq!(fact.child, child);
                assert_ne!(fact.parent, child);
                let father = &outcome.library.people[&fact.parent];
                assert_eq!(father.name, "新父亲");
                assert_eq!(father.gender, Gender::Male);
                assert_eq!(father.life_status, LifeStatus::Deceased);
                assert_eq!(
                    father.birth_date.map(|date| date.to_string()).as_deref(),
                    Some("1950-02")
                );
                assert_eq!(
                    father.death_date.map(|date| date.to_string()).as_deref(),
                    Some("2020-11-03")
                );
                assert_eq!(father.aliases, vec!["老爸"]);
                assert_eq!(father.notes, "由关系表单填入的可选资料");
            }
            other => panic!("combined creation failed: {other:?}"),
        }
        // A rejected combined command must not persist its new person either.
        client
            .send(StoreRequest::Apply {
                id: 4,
                command: Command::CreateRelationship {
                    relationship: NewRelationship::Relation {
                        from: PersonRef::New(person("不应落库")),
                        to: PersonRef::Existing(child),
                        category: relgraph_core::RelationCategory::Social,
                        label: "   ".into(),
                        direction: relgraph_core::RelationDirection::Symmetric,
                        period: relgraph_core::Period {
                            start: None,
                            end: None,
                        },
                        note: String::new(),
                    },
                },
            })
            .unwrap();
        match wait_event(&client, 4) {
            StoreEvent::CommandApplied { result: Err(err), .. } => {
                assert!(!err.message.is_empty());
            }
            other => panic!("invalid combined command should fail: {other:?}"),
        }
        client.send(StoreRequest::Close { id: 5 }).unwrap();
        assert!(matches!(
            wait_event(&client, 5),
            StoreEvent::LibraryClosed { result: Ok(()), .. }
        ));
        drop(client);
        let reopened = block_on(async {
            let mut backend = SurrealBackend::open(path).await.unwrap();
            let loaded = backend.load().await.unwrap();
            backend.shutdown().await.unwrap();
            loaded.library
        });
        assert_eq!(reopened.revision, 2);
        assert_eq!(reopened.people.len(), 2);
        assert_eq!(reopened.parent_facts.len(), 1);
        assert!(reopened.people.values().all(|person| person.name != "不应落库"));
        let father = reopened
            .people
            .values()
            .find(|person| person.name == "新父亲")
            .unwrap();
        assert_eq!(father.gender, Gender::Male);
        assert_eq!(father.life_status, LifeStatus::Deceased);
        assert_eq!(
            father.birth_date.map(|date| date.to_string()).as_deref(),
            Some("1950-02")
        );
        assert_eq!(
            father.death_date.map(|date| date.to_string()).as_deref(),
            Some("2020-11-03")
        );
        assert_eq!(father.aliases, vec!["老爸"]);
        assert_eq!(father.notes, "由关系表单填入的可选资料");
    }

    #[test]
    fn worker_persists_two_parents_optional_partner_and_existing_parent_completion() {
        let temp = TempDir::new().unwrap();
        let path = temp.path().join("Parents.relgraph");
        let client = spawn_surreal_worker();
        client
            .send(StoreRequest::Create {
                id: 1,
                path: path.clone(),
                title: "两位父母".into(),
            })
            .unwrap();
        assert!(matches!(
            wait_event(&client, 1),
            StoreEvent::LibraryOpened { result: Ok(_), .. }
        ));
        client
            .send(StoreRequest::Apply {
                id: 2,
                command: Command::CreatePerson(person("大儿子")),
            })
            .unwrap();
        let first_child = match wait_event(&client, 2) {
            StoreEvent::CommandApplied {
                result: Ok(outcome), ..
            } => *outcome.library.people.keys().next().unwrap(),
            other => panic!("seed child failed: {other:?}"),
        };
        client
            .send(StoreRequest::Apply {
                id: 3,
                command: Command::CreateRelationship {
                    relationship: NewRelationship::Parents {
                        first: Box::new(NewParentLink {
                            parent: PersonRef::New(person("父亲")),
                            record_fact: true,
                            nature: ParentNature::Biological,
                            note: "父方记录".into(),
                        }),
                        second: Some(Box::new(NewParentLink {
                            parent: PersonRef::New(PersonInput {
                                name: "母亲".into(),
                                aliases: vec!["妈妈".into()],
                                gender: Gender::Female,
                                life_status: LifeStatus::Living,
                                birth_date: Some("1970-06".parse().unwrap()),
                                death_date: None,
                                notes: "母方资料".into(),
                            }),
                            record_fact: true,
                            nature: ParentNature::Biological,
                            note: "母方记录".into(),
                        })),
                        child: PersonRef::Existing(first_child),
                        partner: Some(Box::new(NewParentsPartner {
                            nature: PartnerNature::Marriage,
                            status: PartnerStatus::Ongoing,
                            period: relgraph_core::Period {
                                start: None,
                                end: None,
                            },
                            note: "夫妻".into(),
                        })),
                    },
                },
            })
            .unwrap();
        let (father, mother) = match wait_event(&client, 3) {
            StoreEvent::CommandApplied {
                result: Ok(outcome), ..
            } => {
                assert_eq!(outcome.library.people.len(), 3);
                assert_eq!(outcome.library.parent_facts.len(), 2);
                assert_eq!(outcome.library.partner_facts.len(), 1);
                assert_eq!(outcome.library.revision, 2);
                let father = outcome
                    .library
                    .people
                    .values()
                    .find(|person| person.name == "父亲")
                    .unwrap()
                    .id;
                let mother = outcome
                    .library
                    .people
                    .values()
                    .find(|person| person.name == "母亲")
                    .unwrap()
                    .id;
                let stored_mother = &outcome.library.people[&mother];
                assert_eq!(stored_mother.aliases, vec!["妈妈"]);
                assert_eq!(
                    stored_mother.birth_date.map(|date| date.to_string()).as_deref(),
                    Some("1970-06")
                );
                assert_eq!(stored_mother.notes, "母方资料");
                assert!(outcome.library.parent_facts.values().all(|fact| {
                    fact.child == first_child
                        && (fact.parent == father || fact.parent == mother)
                        && !fact.note.is_empty()
                }));
                let partner = outcome.library.partner_facts.values().next().unwrap();
                assert_eq!((partner.a, partner.b), (father.min(mother), father.max(mother)));
                assert_eq!(partner.note, "夫妻");
                (father, mother)
            }
            other => panic!("two-parent creation failed: {other:?}"),
        };

        // A second child with only the father recorded; adding the existing
        // mother as another parent must not duplicate the father's fact.
        client
            .send(StoreRequest::Apply {
                id: 4,
                command: Command::CreatePerson(person("小儿子")),
            })
            .unwrap();
        let second_child = match wait_event(&client, 4) {
            StoreEvent::CommandApplied {
                result: Ok(outcome), ..
            } => {
                outcome
                    .library
                    .people
                    .values()
                    .find(|person| person.name == "小儿子")
                    .unwrap()
                    .id
            }
            other => panic!("seed second child failed: {other:?}"),
        };
        client
            .send(StoreRequest::Apply {
                id: 5,
                command: Command::CreateParent(relgraph_core::ParentInput {
                    parent: father,
                    child: second_child,
                    nature: ParentNature::Biological,
                    note: "先记录父亲".into(),
                }),
            })
            .unwrap();
        assert!(matches!(
            wait_event(&client, 5),
            StoreEvent::CommandApplied { result: Ok(_), .. }
        ));
        client
            .send(StoreRequest::Apply {
                id: 6,
                command: Command::CreateRelationship {
                    relationship: NewRelationship::Parents {
                        first: Box::new(NewParentLink {
                            parent: PersonRef::Existing(father),
                            record_fact: false,
                            nature: ParentNature::Biological,
                            note: String::new(),
                        }),
                        second: Some(Box::new(NewParentLink {
                            parent: PersonRef::Existing(mother),
                            record_fact: true,
                            nature: ParentNature::Biological,
                            note: "补录母亲".into(),
                        })),
                        child: PersonRef::Existing(second_child),
                        partner: None,
                    },
                },
            })
            .unwrap();
        match wait_event(&client, 6) {
            StoreEvent::CommandApplied {
                result: Ok(outcome), ..
            } => {
                assert_eq!(outcome.library.people.len(), 4);
                assert_eq!(outcome.library.parent_facts.len(), 4);
                assert_eq!(outcome.library.partner_facts.len(), 1);
                assert_eq!(outcome.library.revision, 5);
                let second_parents: Vec<_> = outcome
                    .library
                    .parent_facts
                    .values()
                    .filter(|fact| fact.child == second_child)
                    .collect();
                assert_eq!(second_parents.len(), 2);
                assert!(second_parents.iter().any(|fact| fact.parent == father));
                assert!(second_parents.iter().any(|fact| fact.parent == mother));
            }
            other => panic!("completing second parent failed: {other:?}"),
        }
        client.send(StoreRequest::Close { id: 7 }).unwrap();
        assert!(matches!(
            wait_event(&client, 7),
            StoreEvent::LibraryClosed { result: Ok(()), .. }
        ));
        drop(client);
        let reopened = block_on(async {
            let mut backend = SurrealBackend::open(path).await.unwrap();
            let loaded = backend.load().await.unwrap();
            backend.shutdown().await.unwrap();
            loaded.library
        });
        assert_eq!(reopened.revision, 5);
        assert_eq!(reopened.people.len(), 4);
        assert_eq!(reopened.parent_facts.len(), 4);
        assert_eq!(reopened.partner_facts.len(), 1);
        assert_eq!(
            reopened
                .parent_facts
                .values()
                .filter(|fact| fact.child == first_child)
                .count(),
            2
        );
        assert_eq!(
            reopened
                .parent_facts
                .values()
                .filter(|fact| fact.child == second_child)
                .count(),
            2
        );
        assert!(
            reopened
                .people
                .values()
                .any(|person| person.name == "母亲" && person.aliases == ["妈妈"])
        );
    }
}
