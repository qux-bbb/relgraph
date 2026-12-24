use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

use chrono::{DateTime, SecondsFormat, Utc};
use relgraph_core::{
    ChangeSet, Gender, LayoutKind, Library, LifeStatus, ParentFact, ParentNature, PartnerFact, PartnerNature,
    PartnerStatus, Period, Person, Pin, PinKey, RelationCategory, RelationDirection, RelationFact,
    export::clean_title,
};
use surrealdb::{
    Surreal,
    engine::local::{Db, SurrealKv},
    types::SurrealValue,
};

use crate::{
    LibraryBackend, LoadedLibrary, StoreError,
    error::io_error,
    manifest::{Manifest, SCHEMA_VERSION, data_dir, manifest_path, read_manifest, write_text_atomic},
};

const SCHEMA_DDL: &str = r#"
DEFINE TABLE person SCHEMAFULL;
DEFINE FIELD uid ON person TYPE string;
DEFINE FIELD name ON person TYPE string;
DEFINE FIELD aliases ON person TYPE array<string>;
DEFINE FIELD gender ON person TYPE string;
DEFINE FIELD life_status ON person TYPE string;
DEFINE FIELD birth_date ON person TYPE option<string>;
DEFINE FIELD death_date ON person TYPE option<string>;
DEFINE FIELD notes ON person TYPE string;
DEFINE FIELD created_at ON person TYPE string;
DEFINE FIELD updated_at ON person TYPE string;
DEFINE INDEX person_uid_unique ON person FIELDS uid UNIQUE;

DEFINE TABLE parent_link TYPE RELATION IN person OUT person SCHEMAFULL;
DEFINE FIELD uid ON parent_link TYPE string;
DEFINE FIELD parent_id ON parent_link TYPE string;
DEFINE FIELD child_id ON parent_link TYPE string;
DEFINE FIELD nature ON parent_link TYPE string;
DEFINE FIELD note ON parent_link TYPE string;
DEFINE FIELD created_at ON parent_link TYPE string;
DEFINE FIELD updated_at ON parent_link TYPE string;
DEFINE FIELD dedupe_key ON parent_link TYPE string;
DEFINE INDEX parent_uid_unique ON parent_link FIELDS uid UNIQUE;
DEFINE INDEX parent_dedupe_unique ON parent_link FIELDS dedupe_key UNIQUE;

DEFINE TABLE partner_link TYPE RELATION IN person OUT person SCHEMAFULL;
DEFINE FIELD uid ON partner_link TYPE string;
DEFINE FIELD a_id ON partner_link TYPE string;
DEFINE FIELD b_id ON partner_link TYPE string;
DEFINE FIELD nature ON partner_link TYPE string;
DEFINE FIELD status ON partner_link TYPE string;
DEFINE FIELD period_start ON partner_link TYPE option<string>;
DEFINE FIELD period_end ON partner_link TYPE option<string>;
DEFINE FIELD note ON partner_link TYPE string;
DEFINE FIELD created_at ON partner_link TYPE string;
DEFINE FIELD updated_at ON partner_link TYPE string;
DEFINE FIELD dedupe_key ON partner_link TYPE string;
DEFINE INDEX partner_uid_unique ON partner_link FIELDS uid UNIQUE;
DEFINE INDEX partner_dedupe_unique ON partner_link FIELDS dedupe_key UNIQUE;

DEFINE TABLE relation_link TYPE RELATION IN person OUT person SCHEMAFULL;
DEFINE FIELD uid ON relation_link TYPE string;
DEFINE FIELD from_id ON relation_link TYPE string;
DEFINE FIELD to_id ON relation_link TYPE string;
DEFINE FIELD category ON relation_link TYPE string;
DEFINE FIELD label ON relation_link TYPE string;
DEFINE FIELD direction ON relation_link TYPE string;
DEFINE FIELD period_start ON relation_link TYPE option<string>;
DEFINE FIELD period_end ON relation_link TYPE option<string>;
DEFINE FIELD note ON relation_link TYPE string;
DEFINE FIELD created_at ON relation_link TYPE string;
DEFINE FIELD updated_at ON relation_link TYPE string;
DEFINE FIELD dedupe_key ON relation_link TYPE string;
DEFINE INDEX relation_uid_unique ON relation_link FIELDS uid UNIQUE;
DEFINE INDEX relation_dedupe_unique ON relation_link FIELDS dedupe_key UNIQUE;

DEFINE TABLE layout_pin SCHEMAFULL;
DEFINE FIELD layout ON layout_pin TYPE string;
DEFINE FIELD person_id ON layout_pin TYPE string;
DEFINE FIELD x ON layout_pin TYPE float;
DEFINE FIELD y ON layout_pin TYPE float;

DEFINE TABLE library_meta SCHEMAFULL;
DEFINE FIELD schema_version ON library_meta TYPE int;
DEFINE FIELD revision ON library_meta TYPE int;
DEFINE FIELD library_id ON library_meta TYPE string;
DEFINE FIELD title ON library_meta TYPE string;
DEFINE FIELD created_at ON library_meta TYPE string;
DEFINE FIELD updated_at ON library_meta TYPE string;
"#;

const META_SELECT: &str =
    "SELECT schema_version, revision, library_id, title, created_at, updated_at FROM library_meta";
const PERSON_SELECT: &str = "SELECT uid, name, aliases, gender, life_status, birth_date, death_date, notes, created_at, updated_at FROM person";
const PARENT_SELECT: &str =
    "SELECT uid, parent_id, child_id, nature, note, created_at, updated_at FROM parent_link";
const PARTNER_SELECT: &str = "SELECT uid, a_id, b_id, nature, status, period_start, period_end, note, created_at, updated_at FROM partner_link";
const RELATION_SELECT: &str = "SELECT uid, from_id, to_id, category, label, direction, period_start, period_end, note, created_at, updated_at FROM relation_link";
const PIN_SELECT: &str = "SELECT layout, person_id, x, y FROM layout_pin";

#[derive(Debug, Clone)]
enum Bind {
    Text(String),
    Int(i64),
    Float(f64),
    List(Vec<String>),
}

pub struct SurrealBackend {
    db: Option<Surreal<Db>>,
    manifest: Manifest,
    path: PathBuf,
}

impl SurrealBackend {
    pub fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    async fn create_impl(path: PathBuf, title: String) -> Result<Self, StoreError> {
        let title = clean_title(&title).map_err(|err| StoreError::Validation(err.to_string()))?;
        if path.exists() {
            return Err(StoreError::AlreadyExists(path.display().to_string()));
        }
        if let Some(parent) = path.parent().filter(|parent| !parent.as_os_str().is_empty()) {
            fs::create_dir_all(parent).map_err(|err| io_error(parent, err))?;
        }
        fs::create_dir(&path).map_err(|err| io_error(&path, err))?;
        let manifest = Manifest::new(title);
        match Self::initialize_new(&path, manifest.clone()).await {
            Ok(db) => Ok(Self {
                db: Some(db),
                manifest,
                path,
            }),
            Err(err) => {
                let _ = fs::remove_dir_all(&path);
                Err(err)
            }
        }
    }

    async fn initialize_new(path: &Path, manifest: Manifest) -> Result<Surreal<Db>, StoreError> {
        let data_path = data_dir(path);
        fs::create_dir_all(&data_path).map_err(|err| io_error(&data_path, err))?;
        write_text_atomic(&manifest_path(path), &manifest.to_json()?)?;
        let db = connect(&data_path).await?;
        let initialized = async {
            db.query(SCHEMA_DDL).await.map_err(db_error)?.check().map_err(db_error)?;
            let now = format_timestamp(Utc::now());
            db.query(
                "CREATE library_meta:main SET schema_version = $schema_version, revision = 0, \
                 library_id = $library_id, title = $title, created_at = $created_at, updated_at = $updated_at",
            )
            .bind(("schema_version", i64::from(SCHEMA_VERSION)))
            .bind(("library_id", manifest.library_id.to_string()))
            .bind(("title", manifest.title.clone()))
            .bind(("created_at", now.clone()))
            .bind(("updated_at", now))
            .await
            .map_err(db_error)?
            .check()
            .map_err(db_error)?;
            Ok::<(), StoreError>(())
        }
        .await;
        if let Err(err) = initialized {
            let _ = db.shutdown().await;
            return Err(err);
        }
        Ok(db)
    }

    async fn open_impl(path: PathBuf) -> Result<Self, StoreError> {
        let manifest = read_manifest(&path)?;
        let data_path = data_dir(&path);
        let db = connect(&data_path).await?;
        let checked = async {
            let rows: Vec<MetaRow> = take_rows(&db, META_SELECT).await?;
            let meta = single_meta(rows)?;
            validate_meta(&manifest, &meta)
        }
        .await;
        if let Err(err) = checked {
            let _ = db.shutdown().await;
            return Err(err);
        }
        Ok(Self {
            db: Some(db),
            manifest,
            path,
        })
    }

    fn client(&self) -> Result<Surreal<Db>, StoreError> {
        self.db
            .clone()
            .ok_or_else(|| StoreError::Database("数据库连接已经关闭".to_owned()))
    }

    async fn load_impl(&mut self) -> Result<LoadedLibrary, StoreError> {
        let db = self.client()?;
        let rows: Vec<MetaRow> = take_rows(&db, META_SELECT).await?;
        let meta = single_meta(rows)?;
        validate_meta(&self.manifest, &meta)?;
        let revision = u64::try_from(meta.revision)
            .map_err(|_| StoreError::Corrupt(format!("资料库版本号无效：{}", meta.revision)))?;

        let rows: Vec<PersonRow> = take_rows(&db, PERSON_SELECT).await?;
        let mut people = BTreeMap::new();
        for row in rows {
            let person = row.into_person()?;
            if people.insert(person.id, person).is_some() {
                return Err(StoreError::Corrupt("人物 uid 重复".to_owned()));
            }
        }

        let rows: Vec<ParentRow> = take_rows(&db, PARENT_SELECT).await?;
        let mut parent_facts = BTreeMap::new();
        for row in rows {
            let fact = row.into_fact()?;
            if parent_facts.insert(fact.id, fact).is_some() {
                return Err(StoreError::Corrupt("亲子关系 uid 重复".to_owned()));
            }
        }

        let rows: Vec<PartnerRow> = take_rows(&db, PARTNER_SELECT).await?;
        let mut partner_facts = BTreeMap::new();
        for row in rows {
            let fact = row.into_fact()?;
            if partner_facts.insert(fact.id, fact).is_some() {
                return Err(StoreError::Corrupt("伴侣关系 uid 重复".to_owned()));
            }
        }

        let rows: Vec<RelationRow> = take_rows(&db, RELATION_SELECT).await?;
        let mut relation_facts = BTreeMap::new();
        for row in rows {
            let fact = row.into_fact()?;
            if relation_facts.insert(fact.id, fact).is_some() {
                return Err(StoreError::Corrupt("人际关系 uid 重复".to_owned()));
            }
        }

        let rows: Vec<PinRow> = take_rows(&db, PIN_SELECT).await?;
        let mut pins = BTreeMap::new();
        for row in rows {
            let pin = row.into_pin()?;
            if pins.insert(pin.key(), pin).is_some() {
                return Err(StoreError::Corrupt("同一布局中出现了重复的手工位置".to_owned()));
            }
        }

        let library = Library {
            revision,
            people,
            parent_facts,
            partner_facts,
            relation_facts,
            pins,
        };
        library
            .validate()
            .map_err(|err| StoreError::Corrupt(err.to_string()))?;
        Ok(LoadedLibrary {
            title: self.manifest.title.clone(),
            library,
        })
    }

    async fn commit_impl(
        &mut self,
        expected_revision: u64,
        new_revision: u64,
        changes: &ChangeSet,
    ) -> Result<(), StoreError> {
        let db = self.client()?;
        let tx = db.begin().await.map_err(db_error)?;
        let applied = apply_changes_in_tx(&tx, expected_revision, new_revision, changes).await;
        match applied {
            Ok(()) => {
                tx.commit().await.map_err(db_error)?;
                Ok(())
            }
            Err(err) => {
                let _ = tx.cancel().await;
                Err(err)
            }
        }
    }

    async fn shutdown_impl(mut self) -> Result<(), StoreError> {
        if let Some(db) = self.db.take() {
            db.shutdown().await.map_err(db_error)?;
        }
        Ok(())
    }
}

impl LibraryBackend for SurrealBackend {
    fn create(
        path: PathBuf,
        title: String,
    ) -> impl std::future::Future<Output = Result<Self, StoreError>> + Send {
        Self::create_impl(path, title)
    }

    fn open(path: PathBuf) -> impl std::future::Future<Output = Result<Self, StoreError>> + Send {
        Self::open_impl(path)
    }

    fn load(&mut self) -> impl std::future::Future<Output = Result<LoadedLibrary, StoreError>> + Send {
        self.load_impl()
    }

    fn commit(
        &mut self,
        expected_revision: u64,
        new_revision: u64,
        changes: &ChangeSet,
    ) -> impl std::future::Future<Output = Result<(), StoreError>> + Send {
        self.commit_impl(expected_revision, new_revision, changes)
    }

    fn shutdown(self) -> impl std::future::Future<Output = Result<(), StoreError>> + Send {
        self.shutdown_impl()
    }
}

async fn connect(data_path: &Path) -> Result<Surreal<Db>, StoreError> {
    let target = data_path.to_string_lossy().into_owned();
    let db = Surreal::new::<SurrealKv>(target).await.map_err(db_error)?;
    db.use_ns("relgraph").use_db("library").await.map_err(db_error)?;
    Ok(db)
}

fn db_error(err: surrealdb::Error) -> StoreError {
    StoreError::Database(err.to_string())
}

fn format_timestamp(value: DateTime<Utc>) -> String {
    value.to_rfc3339_opts(SecondsFormat::AutoSi, true)
}

fn parse_timestamp(value: &str) -> Result<DateTime<Utc>, StoreError> {
    DateTime::parse_from_rfc3339(value)
        .map(|value| value.with_timezone(&Utc))
        .map_err(|err| StoreError::Corrupt(format!("时间戳无效 {value:?}：{err}")))
}

fn parse_uuid<T>(value: &str, what: &str) -> Result<T, StoreError>
where
    T: std::str::FromStr,
    T::Err: std::fmt::Display,
{
    value
        .parse::<T>()
        .map_err(|err| StoreError::Corrupt(format!("{what} {value:?} 无效：{err}")))
}

fn parse_enum<T>(value: &str, what: &str) -> Result<T, StoreError>
where
    T: std::str::FromStr,
    T::Err: std::fmt::Display,
{
    value
        .parse::<T>()
        .map_err(|err| StoreError::Corrupt(format!("{what} {value:?} 无效：{err}")))
}

fn parse_date(value: Option<String>, what: &str) -> Result<Option<relgraph_core::PartialDate>, StoreError> {
    value
        .map(|value| {
            value
                .parse::<relgraph_core::PartialDate>()
                .map_err(|err| StoreError::Corrupt(format!("{what} {value:?} 无效：{err}")))
        })
        .transpose()
}

async fn take_rows<R>(db: &Surreal<Db>, sql: &str) -> Result<Vec<R>, StoreError>
where
    R: SurrealValue,
{
    let mut response = db.query(sql).await.map_err(db_error)?;
    response.take(0).map_err(db_error)
}

fn single_meta(mut rows: Vec<MetaRow>) -> Result<MetaRow, StoreError> {
    if rows.len() != 1 {
        return Err(StoreError::Corrupt(format!(
            "资料库元数据应有一条，实际为 {} 条",
            rows.len()
        )));
    }
    Ok(rows.remove(0))
}

fn validate_meta(manifest: &Manifest, meta: &MetaRow) -> Result<(), StoreError> {
    if meta.schema_version != i64::from(manifest.schema_version) {
        return Err(StoreError::Corrupt("清单与数据库的结构版本不一致".to_owned()));
    }
    if meta.library_id != manifest.library_id.to_string() {
        return Err(StoreError::Corrupt("清单与数据库的资料库 ID 不一致".to_owned()));
    }
    if meta.title != manifest.title {
        return Err(StoreError::Corrupt("清单与数据库的资料库名称不一致".to_owned()));
    }
    if meta.schema_version != i64::from(SCHEMA_VERSION) {
        return Err(StoreError::Corrupt("资料库结构版本不受支持".to_owned()));
    }
    if meta.revision < 0 {
        return Err(StoreError::Corrupt("资料库版本号不能为负数".to_owned()));
    }
    Ok(())
}

async fn apply_changes_in_tx(
    tx: &surrealdb::method::Transaction<Db>,
    expected_revision: u64,
    new_revision: u64,
    changes: &ChangeSet,
) -> Result<(), StoreError> {
    let mut response = tx.query(META_SELECT).await.map_err(db_error)?;
    let rows: Vec<MetaRow> = response.take(0).map_err(db_error)?;
    let meta = single_meta(rows)?;
    if meta.revision < 0 || meta.revision as u64 != expected_revision {
        return Err(StoreError::RevisionConflict);
    }

    // Deletions run before upserts. Facts are deleted before people. Every
    // statement is scoped to an id or key from the validated ChangeSet.
    for key in &changes.delete_pins {
        run_sql(tx, &format!("DELETE {}", pin_record(*key)), vec![]).await?;
    }
    for id in &changes.delete_relations {
        run_sql(
            tx,
            &format!("DELETE {}", record("relation_link", &id.to_string())),
            vec![],
        )
        .await?;
    }
    for id in &changes.delete_partners {
        run_sql(
            tx,
            &format!("DELETE {}", record("partner_link", &id.to_string())),
            vec![],
        )
        .await?;
    }
    for id in &changes.delete_parents {
        run_sql(
            tx,
            &format!("DELETE {}", record("parent_link", &id.to_string())),
            vec![],
        )
        .await?;
    }
    for id in &changes.delete_people {
        run_sql(
            tx,
            &format!("DELETE {}", record("person", &id.to_string())),
            vec![],
        )
        .await?;
    }

    for person in &changes.upsert_people {
        write_person(tx, person).await?;
    }
    for fact in &changes.upsert_parents {
        run_sql(
            tx,
            &format!("DELETE {}", record("parent_link", &fact.id.to_string())),
            vec![],
        )
        .await?;
        write_parent(tx, fact).await?;
    }
    for fact in &changes.upsert_partners {
        run_sql(
            tx,
            &format!("DELETE {}", record("partner_link", &fact.id.to_string())),
            vec![],
        )
        .await?;
        write_partner(tx, fact).await?;
    }
    for fact in &changes.upsert_relations {
        run_sql(
            tx,
            &format!("DELETE {}", record("relation_link", &fact.id.to_string())),
            vec![],
        )
        .await?;
        write_relation(tx, fact).await?;
    }
    for pin in &changes.upsert_pins {
        run_sql(tx, &format!("DELETE {}", pin_record(pin.key())), vec![]).await?;
        let sql = format!(
            "CREATE {} SET layout = $layout, person_id = $person_id, x = $x, y = $y",
            pin_record(pin.key())
        );
        run_sql(
            tx,
            &sql,
            vec![
                ("layout", Bind::Text(pin.layout.as_str().to_owned())),
                ("person_id", Bind::Text(pin.person.to_string())),
                ("x", Bind::Float(pin.x)),
                ("y", Bind::Float(pin.y)),
            ],
        )
        .await?;
    }

    let updated_at = format_timestamp(Utc::now());
    run_sql(
        tx,
        "UPDATE library_meta:main SET revision = $revision, updated_at = $updated_at",
        vec![
            (
                "revision",
                Bind::Int(i64::try_from(new_revision).unwrap_or(i64::MAX)),
            ),
            ("updated_at", Bind::Text(updated_at)),
        ],
    )
    .await?;
    Ok(())
}

async fn run_sql(
    tx: &surrealdb::method::Transaction<Db>,
    sql: &str,
    vars: Vec<(&str, Bind)>,
) -> Result<(), StoreError> {
    let mut query = tx.query(sql.to_owned());
    for (key, value) in vars {
        query = match value {
            Bind::Text(value) => query.bind((key, value)),
            Bind::Int(value) => query.bind((key, value)),
            Bind::Float(value) => query.bind((key, value)),
            Bind::List(value) => query.bind((key, value)),
        };
    }
    query.await.map_err(db_error)?.check().map_err(db_error)?;
    Ok(())
}

async fn write_person(tx: &surrealdb::method::Transaction<Db>, person: &Person) -> Result<(), StoreError> {
    let mut set = vec![
        "uid = $uid".to_owned(),
        "name = $name".to_owned(),
        "aliases = $aliases".to_owned(),
        "gender = $gender".to_owned(),
        "life_status = $life_status".to_owned(),
        "notes = $notes".to_owned(),
        "created_at = $created_at".to_owned(),
        "updated_at = $updated_at".to_owned(),
    ];
    let mut vars = vec![
        ("uid", Bind::Text(person.id.to_string())),
        ("name", Bind::Text(person.name.clone())),
        ("aliases", Bind::List(person.aliases.clone())),
        ("gender", Bind::Text(person.gender.as_str().to_owned())),
        ("life_status", Bind::Text(person.life_status.as_str().to_owned())),
        ("notes", Bind::Text(person.notes.clone())),
        ("created_at", Bind::Text(format_timestamp(person.created_at))),
        ("updated_at", Bind::Text(format_timestamp(person.updated_at))),
    ];
    if let Some(date) = person.birth_date {
        set.push("birth_date = $birth_date".to_owned());
        vars.push(("birth_date", Bind::Text(date.to_string())));
    } else {
        // Upsert keeps the person record (deleting it would make SurrealDB
        // cascade-delete its edges), so cleared optional fields must be reset
        // explicitly instead of merely omitted.
        set.push("birth_date = NONE".to_owned());
    }
    if let Some(date) = person.death_date {
        set.push("death_date = $death_date".to_owned());
        vars.push(("death_date", Bind::Text(date.to_string())));
    } else {
        set.push("death_date = NONE".to_owned());
    }
    run_sql(
        tx,
        &format!(
            "UPSERT {} SET {}",
            record("person", &person.id.to_string()),
            set.join(", ")
        ),
        vars,
    )
    .await
}

async fn write_parent(tx: &surrealdb::method::Transaction<Db>, fact: &ParentFact) -> Result<(), StoreError> {
    let sql = format!(
        "RELATE {}->{}->{} SET uid = $uid, parent_id = $parent_id, child_id = $child_id, \
         nature = $nature, note = $note, created_at = $created_at, updated_at = $updated_at, dedupe_key = $dedupe_key",
        record("person", &fact.parent.to_string()),
        record("parent_link", &fact.id.to_string()),
        record("person", &fact.child.to_string()),
    );
    run_sql(
        tx,
        &sql,
        vec![
            ("uid", Bind::Text(fact.id.to_string())),
            ("parent_id", Bind::Text(fact.parent.to_string())),
            ("child_id", Bind::Text(fact.child.to_string())),
            ("nature", Bind::Text(fact.nature.as_str().to_owned())),
            ("note", Bind::Text(fact.note.clone())),
            ("created_at", Bind::Text(format_timestamp(fact.created_at))),
            ("updated_at", Bind::Text(format_timestamp(fact.updated_at))),
            ("dedupe_key", Bind::Text(fact.dedupe_key())),
        ],
    )
    .await
}

async fn write_partner(
    tx: &surrealdb::method::Transaction<Db>,
    fact: &PartnerFact,
) -> Result<(), StoreError> {
    let mut set = vec![
        "uid = $uid".to_owned(),
        "a_id = $a_id".to_owned(),
        "b_id = $b_id".to_owned(),
        "nature = $nature".to_owned(),
        "status = $status".to_owned(),
        "note = $note".to_owned(),
        "created_at = $created_at".to_owned(),
        "updated_at = $updated_at".to_owned(),
        "dedupe_key = $dedupe_key".to_owned(),
    ];
    let mut vars = vec![
        ("uid", Bind::Text(fact.id.to_string())),
        ("a_id", Bind::Text(fact.a.to_string())),
        ("b_id", Bind::Text(fact.b.to_string())),
        ("nature", Bind::Text(fact.nature.as_str().to_owned())),
        ("status", Bind::Text(fact.status.as_str().to_owned())),
        ("note", Bind::Text(fact.note.clone())),
        ("created_at", Bind::Text(format_timestamp(fact.created_at))),
        ("updated_at", Bind::Text(format_timestamp(fact.updated_at))),
        ("dedupe_key", Bind::Text(fact.dedupe_key())),
    ];
    if let Some(date) = fact.period.start {
        set.push("period_start = $period_start".to_owned());
        vars.push(("period_start", Bind::Text(date.to_string())));
    }
    if let Some(date) = fact.period.end {
        set.push("period_end = $period_end".to_owned());
        vars.push(("period_end", Bind::Text(date.to_string())));
    }
    let sql = format!(
        "RELATE {}->{}->{} SET {}",
        record("person", &fact.a.to_string()),
        record("partner_link", &fact.id.to_string()),
        record("person", &fact.b.to_string()),
        set.join(", ")
    );
    run_sql(tx, &sql, vars).await
}

async fn write_relation(
    tx: &surrealdb::method::Transaction<Db>,
    fact: &RelationFact,
) -> Result<(), StoreError> {
    let mut set = vec![
        "uid = $uid".to_owned(),
        "from_id = $from_id".to_owned(),
        "to_id = $to_id".to_owned(),
        "category = $category".to_owned(),
        "label = $label".to_owned(),
        "direction = $direction".to_owned(),
        "note = $note".to_owned(),
        "created_at = $created_at".to_owned(),
        "updated_at = $updated_at".to_owned(),
        "dedupe_key = $dedupe_key".to_owned(),
    ];
    let mut vars = vec![
        ("uid", Bind::Text(fact.id.to_string())),
        ("from_id", Bind::Text(fact.from.to_string())),
        ("to_id", Bind::Text(fact.to.to_string())),
        ("category", Bind::Text(fact.category.as_str().to_owned())),
        ("label", Bind::Text(fact.label.clone())),
        ("direction", Bind::Text(fact.direction.as_str().to_owned())),
        ("note", Bind::Text(fact.note.clone())),
        ("created_at", Bind::Text(format_timestamp(fact.created_at))),
        ("updated_at", Bind::Text(format_timestamp(fact.updated_at))),
        ("dedupe_key", Bind::Text(fact.dedupe_key())),
    ];
    if let Some(date) = fact.period.start {
        set.push("period_start = $period_start".to_owned());
        vars.push(("period_start", Bind::Text(date.to_string())));
    }
    if let Some(date) = fact.period.end {
        set.push("period_end = $period_end".to_owned());
        vars.push(("period_end", Bind::Text(date.to_string())));
    }
    let sql = format!(
        "RELATE {}->{}->{} SET {}",
        record("person", &fact.from.to_string()),
        record("relation_link", &fact.id.to_string()),
        record("person", &fact.to.to_string()),
        set.join(", ")
    );
    run_sql(tx, &sql, vars).await
}

fn record(table: &str, id: &str) -> String {
    format!("{table}:⟨{id}⟩")
}

fn pin_record(key: PinKey) -> String {
    record(
        "layout_pin",
        &format!("{}_{}", key.layout.as_str(), key.person.as_uuid()),
    )
}

#[derive(Debug, SurrealValue)]
struct MetaRow {
    schema_version: i64,
    revision: i64,
    library_id: String,
    title: String,
    #[allow(dead_code)]
    created_at: String,
    #[allow(dead_code)]
    updated_at: String,
}

#[derive(Debug, SurrealValue)]
struct PersonRow {
    uid: String,
    name: String,
    aliases: Vec<String>,
    gender: String,
    life_status: String,
    birth_date: Option<String>,
    death_date: Option<String>,
    notes: String,
    created_at: String,
    updated_at: String,
}

impl PersonRow {
    fn into_person(self) -> Result<Person, StoreError> {
        Ok(Person {
            id: parse_uuid(&self.uid, "人物 ID")?,
            name: self.name,
            aliases: self.aliases,
            gender: parse_enum::<Gender>(&self.gender, "性别")?,
            life_status: parse_enum::<LifeStatus>(&self.life_status, "生命状态")?,
            birth_date: parse_date(self.birth_date, "出生日期")?,
            death_date: parse_date(self.death_date, "去世日期")?,
            notes: self.notes,
            created_at: parse_timestamp(&self.created_at)?,
            updated_at: parse_timestamp(&self.updated_at)?,
        })
    }
}

#[derive(Debug, SurrealValue)]
struct ParentRow {
    uid: String,
    parent_id: String,
    child_id: String,
    nature: String,
    note: String,
    created_at: String,
    updated_at: String,
}

impl ParentRow {
    fn into_fact(self) -> Result<ParentFact, StoreError> {
        Ok(ParentFact {
            id: parse_uuid(&self.uid, "亲子关系 ID")?,
            parent: parse_uuid(&self.parent_id, "父母 ID")?,
            child: parse_uuid(&self.child_id, "子女 ID")?,
            nature: parse_enum::<ParentNature>(&self.nature, "亲子性质")?,
            note: self.note,
            created_at: parse_timestamp(&self.created_at)?,
            updated_at: parse_timestamp(&self.updated_at)?,
        })
    }
}

#[derive(Debug, SurrealValue)]
struct PartnerRow {
    uid: String,
    a_id: String,
    b_id: String,
    nature: String,
    status: String,
    period_start: Option<String>,
    period_end: Option<String>,
    note: String,
    created_at: String,
    updated_at: String,
}

impl PartnerRow {
    fn into_fact(self) -> Result<PartnerFact, StoreError> {
        Ok(PartnerFact {
            id: parse_uuid(&self.uid, "伴侣关系 ID")?,
            a: parse_uuid(&self.a_id, "伴侣 ID")?,
            b: parse_uuid(&self.b_id, "伴侣 ID")?,
            nature: parse_enum::<PartnerNature>(&self.nature, "伴侣性质")?,
            status: parse_enum::<PartnerStatus>(&self.status, "伴侣状态")?,
            period: Period {
                start: parse_date(self.period_start, "伴侣关系开始日期")?,
                end: parse_date(self.period_end, "伴侣关系结束日期")?,
            },
            note: self.note,
            created_at: parse_timestamp(&self.created_at)?,
            updated_at: parse_timestamp(&self.updated_at)?,
        })
    }
}

#[derive(Debug, SurrealValue)]
struct RelationRow {
    uid: String,
    from_id: String,
    to_id: String,
    category: String,
    label: String,
    direction: String,
    period_start: Option<String>,
    period_end: Option<String>,
    note: String,
    created_at: String,
    updated_at: String,
}

impl RelationRow {
    fn into_fact(self) -> Result<RelationFact, StoreError> {
        Ok(RelationFact {
            id: parse_uuid(&self.uid, "人际关系 ID")?,
            from: parse_uuid(&self.from_id, "关系起点")?,
            to: parse_uuid(&self.to_id, "关系终点")?,
            category: parse_enum::<RelationCategory>(&self.category, "关系类别")?,
            label: self.label,
            direction: parse_enum::<RelationDirection>(&self.direction, "关系方向")?,
            period: Period {
                start: parse_date(self.period_start, "关系开始日期")?,
                end: parse_date(self.period_end, "关系结束日期")?,
            },
            note: self.note,
            created_at: parse_timestamp(&self.created_at)?,
            updated_at: parse_timestamp(&self.updated_at)?,
        })
    }
}

#[derive(Debug, SurrealValue)]
struct PinRow {
    layout: String,
    person_id: String,
    x: f64,
    y: f64,
}

impl PinRow {
    fn into_pin(self) -> Result<Pin, StoreError> {
        let layout = parse_enum::<LayoutKind>(&self.layout, "布局")?;
        let person = parse_uuid(&self.person_id, "手工位置的人物 ID")?;
        Ok(Pin {
            layout,
            person,
            x: self.x,
            y: self.y,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::{future::Future, path::PathBuf};

    use chrono::Utc;
    use relgraph_core::{
        Command, FactId, Gender, LayoutKind, LifeStatus, ParentInput, ParentNature, PartnerInput,
        PartnerNature, PartnerStatus, Period, Person, PersonId, PersonInput, RelationCategory,
        RelationDirection, RelationInput,
    };
    use tempfile::TempDir;
    use uuid::Uuid;

    use crate::LibraryBackend;

    use super::{Library, SCHEMA_VERSION, StoreError, SurrealBackend};

    fn block_on<F: Future>(future: F) -> F::Output {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_stack_size(10 * 1024 * 1024)
            .enable_all()
            .build()
            .unwrap()
            .block_on(future)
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

    fn path_in(temp: &TempDir) -> PathBuf {
        temp.path().join("测试家族.relgraph")
    }

    fn by_name(library: &Library, name: &str) -> PersonId {
        *library
            .people
            .iter()
            .find(|(_, person)| person.name == name)
            .unwrap()
            .0
    }

    async fn commit(backend: &mut SurrealBackend, current: &Library, command: Command) -> Library {
        let applied = current.apply(command).expect("domain command should be valid");
        backend
            .commit(current.revision, applied.library.revision, &applied.changes)
            .await
            .expect("database commit should succeed");
        applied.library
    }

    async fn build_fixture(backend: &mut SurrealBackend) -> Library {
        let mut current = Library::empty();
        current = commit(
            backend,
            &current,
            Command::CreatePerson(PersonInput {
                name: "张三".into(),
                aliases: vec!["三儿".into(), "阿三".into()],
                gender: Gender::Male,
                life_status: LifeStatus::Living,
                birth_date: Some("1987-06".parse().unwrap()),
                death_date: None,
                notes: "建筑师，现居杭州。".into(),
            }),
        )
        .await;
        current = commit(
            backend,
            &current,
            Command::CreatePerson(PersonInput {
                name: "李四".into(),
                aliases: vec![],
                gender: Gender::Female,
                life_status: LifeStatus::Living,
                birth_date: Some("1985".parse().unwrap()),
                death_date: None,
                notes: String::new(),
            }),
        )
        .await;
        current = commit(
            backend,
            &current,
            Command::CreatePerson(PersonInput {
                name: "张父".into(),
                aliases: vec![],
                gender: Gender::Male,
                life_status: LifeStatus::Deceased,
                birth_date: Some("1955".parse().unwrap()),
                death_date: Some("2020".parse().unwrap()),
                notes: "已故".into(),
            }),
        )
        .await;
        current = commit(
            backend,
            &current,
            Command::CreatePerson(PersonInput {
                name: "张母".into(),
                aliases: vec![],
                gender: Gender::Female,
                life_status: LifeStatus::Living,
                birth_date: Some("1958".parse().unwrap()),
                death_date: None,
                notes: String::new(),
            }),
        )
        .await;
        let (zs, ls, zf, zm) = (
            by_name(&current, "张三"),
            by_name(&current, "李四"),
            by_name(&current, "张父"),
            by_name(&current, "张母"),
        );
        current = commit(
            backend,
            &current,
            Command::CreateParent(ParentInput {
                parent: zf,
                child: zs,
                nature: ParentNature::Biological,
                note: "父亲".into(),
            }),
        )
        .await;
        current = commit(
            backend,
            &current,
            Command::CreateParent(ParentInput {
                parent: zm,
                child: zs,
                nature: ParentNature::Biological,
                note: String::new(),
            }),
        )
        .await;
        current = commit(
            backend,
            &current,
            Command::CreatePartner(PartnerInput {
                a: zs,
                b: ls,
                nature: PartnerNature::Marriage,
                status: PartnerStatus::Ongoing,
                period: Period {
                    start: Some("2010-05".parse().unwrap()),
                    end: None,
                },
                note: "婚姻".into(),
            }),
        )
        .await;
        current = commit(
            backend,
            &current,
            Command::CreateRelation(RelationInput {
                from: zf,
                to: zm,
                category: RelationCategory::Family,
                label: "夫妻".into(),
                direction: RelationDirection::Symmetric,
                period: Period {
                    start: Some("1980".parse().unwrap()),
                    end: None,
                },
                note: String::new(),
            }),
        )
        .await;
        commit(
            backend,
            &current,
            Command::SetPin {
                layout: LayoutKind::Family,
                person: zs,
                x: 25.0,
                y: -10.0,
            },
        )
        .await
    }

    #[test]
    fn commits_every_field_survives_reopen_and_clean_shutdown() {
        block_on(async {
            let temp = TempDir::new().unwrap();
            let path = path_in(&temp);
            let mut backend = SurrealBackend::create(path.clone(), " 测试家族 ".into())
                .await
                .unwrap();
            let mut current = build_fixture(&mut backend).await;
            let expected = current.clone();
            assert_eq!(expected.people.len(), 4);
            assert_eq!(expected.parent_facts.len(), 2);
            assert_eq!(expected.partner_facts.len(), 1);
            assert_eq!(expected.relation_facts.len(), 1);
            assert_eq!(expected.pins.len(), 1);
            let loaded = backend.load().await.unwrap();
            assert_eq!(loaded.title, "测试家族");
            assert_eq!(loaded.library, expected);
            backend.shutdown().await.unwrap();

            let mut reopened = SurrealBackend::open(path.clone()).await.unwrap();
            let loaded = reopened.load().await.unwrap();
            assert_eq!(loaded.title, "测试家族");
            assert_eq!(loaded.library, expected);

            // Edit a person, edit a fact, and delete a person with dependants.
            let zs = by_name(&current, "张三");
            let ls = by_name(&current, "李四");
            current = commit(
                &mut reopened,
                &current,
                Command::UpdatePerson {
                    id: zs,
                    input: PersonInput {
                        name: "张三丰".into(),
                        aliases: vec!["三儿".into()],
                        gender: Gender::Male,
                        life_status: LifeStatus::Living,
                        birth_date: Some("1987-06".parse().unwrap()),
                        death_date: None,
                        notes: "更新后的备注".into(),
                    },
                },
            )
            .await;
            assert_eq!(
                reopened.load().await.unwrap().library,
                current,
                "after updating person"
            );
            let parent_id = *current.parent_facts.keys().next().unwrap();
            let zf = by_name(&current, "张父");
            current = commit(
                &mut reopened,
                &current,
                Command::UpdateParent {
                    id: parent_id,
                    input: ParentInput {
                        parent: zf,
                        child: zs,
                        nature: ParentNature::Adoptive,
                        note: "更新".into(),
                    },
                },
            )
            .await;
            assert_eq!(
                reopened.load().await.unwrap().library,
                current,
                "after updating parent"
            );
            current = commit(&mut reopened, &current, Command::DeletePerson { id: ls }).await;
            assert_eq!(
                reopened.load().await.unwrap().library,
                current,
                "after deleting person"
            );
            let loaded = reopened.load().await.unwrap();
            assert_eq!(loaded.library, current);
            assert!(!loaded.library.people.contains_key(&ls));
            assert!(loaded.library.partner_facts.is_empty());
            assert_eq!(loaded.library.parent_facts.len(), 2);
            reopened.shutdown().await.unwrap();

            let mut again = SurrealBackend::open(path).await.unwrap();
            assert_eq!(again.load().await.unwrap().library, current);
            again.shutdown().await.unwrap();
        });
    }

    #[test]
    fn wrong_revision_is_rejected_without_changing_data() {
        block_on(async {
            let temp = TempDir::new().unwrap();
            let mut backend = SurrealBackend::create(path_in(&temp), "回滚测试".into())
                .await
                .unwrap();
            let current = build_fixture(&mut backend).await;
            let applied = current.apply(Command::CreatePerson(person("迟到的人"))).unwrap();
            let result = backend
                .commit(0, applied.library.revision, &applied.changes)
                .await;
            assert!(matches!(result, Err(StoreError::RevisionConflict)));
            assert_eq!(backend.load().await.unwrap().library, current);

            // The failed transaction was cancelled; the connection remains usable.
            let next = commit(&mut backend, &current, Command::CreatePerson(person("正常提交"))).await;
            assert_eq!(next.people.len(), 5);
            assert_eq!(backend.load().await.unwrap().library, next);
            backend.shutdown().await.unwrap();
        });
    }

    #[test]
    fn failed_multi_statement_transaction_rolls_back_everything() {
        block_on(async {
            let temp = TempDir::new().unwrap();
            let mut backend = SurrealBackend::create(path_in(&temp), "事务测试".into())
                .await
                .unwrap();
            let mut current = Library::empty();
            current = commit(&mut backend, &current, Command::CreatePerson(person("甲"))).await;
            current = commit(&mut backend, &current, Command::CreatePerson(person("乙"))).await;
            let a = by_name(&current, "甲");
            let b = by_name(&current, "乙");
            let now = Utc::now();
            let stranger = Person {
                id: PersonId::from(Uuid::now_v7()),
                name: "不应留下的人".into(),
                aliases: vec![],
                gender: Gender::Unknown,
                life_status: LifeStatus::Unknown,
                birth_date: None,
                death_date: None,
                notes: String::new(),
                created_at: now,
                updated_at: now,
            };
            let make_parent = |id| relgraph_core::ParentFact {
                id,
                parent: a,
                child: b,
                nature: ParentNature::Biological,
                note: String::new(),
                created_at: now,
                updated_at: now,
            };
            // Two different ids with the same semantic key violate the unique
            // index. The person insert earlier in the transaction must vanish.
            let changes = relgraph_core::ChangeSet {
                upsert_people: vec![stranger],
                upsert_parents: vec![
                    make_parent(FactId::from(Uuid::now_v7())),
                    make_parent(FactId::from(Uuid::now_v7())),
                ],
                ..Default::default()
            };
            let result = backend
                .commit(current.revision, current.revision + 1, &changes)
                .await;
            assert!(
                result.is_err(),
                "duplicate semantic key must be rejected by SurrealDB"
            );
            assert_eq!(backend.load().await.unwrap().library, current);
            assert_eq!(current.people.len(), 2);
            assert!(current.parent_facts.is_empty());
            backend.shutdown().await.unwrap();
        });
    }

    #[test]
    fn open_rejects_missing_manifest_and_newer_schema_without_creating_data() {
        block_on(async {
            let temp = TempDir::new().unwrap();
            let empty = temp.path().join("not-a-library");
            let error = SurrealBackend::open(empty.clone()).await.err().unwrap();
            assert!(matches!(error, StoreError::NotALibrary(_)));
            assert!(
                !empty.exists(),
                "opening must not initialize an arbitrary directory"
            );

            let path = path_in(&temp);
            let backend = SurrealBackend::create(path.clone(), "版本测试".into())
                .await
                .unwrap();
            backend.shutdown().await.unwrap();
            let manifest_file = path.join("manifest.json");
            let mut manifest: serde_json::Value =
                serde_json::from_str(&std::fs::read_to_string(&manifest_file).unwrap()).unwrap();
            manifest["schema_version"] = serde_json::json!(SCHEMA_VERSION + 1);
            std::fs::write(&manifest_file, serde_json::to_string_pretty(&manifest).unwrap()).unwrap();
            let error = SurrealBackend::open(path).await.err().unwrap();
            assert!(
                matches!(error, StoreError::UnsupportedSchema { found, supported } if found == SCHEMA_VERSION + 1 && supported == SCHEMA_VERSION)
            );
        });
    }
}
