//! Journal entry and source document operations.

use std::collections::{HashSet, VecDeque};

use anyhow::{Context, Result, anyhow, bail};
use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use sea_orm::{
    ActiveModelTrait, ActiveValue::Set, ColumnTrait, ConnectionTrait, DatabaseBackend,
    DatabaseConnection, EntityTrait, QueryFilter, QueryOrder, Statement, TransactionTrait,
};

use lariv_formula::decimal;

use crate::{
    account_validation::validate_leaf_account_balance_type,
    balance_type::BalanceType,
    entities::{
        journal::{self, Entity as JournalEntity},
        journal_entry::{self, Entity as JournalEntryEntity},
        journal_entry_item::{self, Entity as JournalEntryItemEntity},
        source_doc::{self},
    },
    source_doc_label::resolve_source_doc_display,
    source_doc_registry::SourceDocRegistry,
};

#[derive(Clone, Debug)]
pub struct JournalLineSpec {
    pub account_id: i64,
    pub amount: Decimal,
}

pub async fn create_source_doc<C: ConnectionTrait>(db: &C, source_doc_type: &str) -> Result<i64> {
    let now = Utc::now();
    let am = source_doc::ActiveModel {
        source_doc_type: Set(source_doc_type.to_string()),
        source_doc_id: Set(0),
        created_at: Set(Some(now)),
        updated_at: Set(Some(now)),
        ..Default::default()
    };
    let m = am.insert(db).await?;
    Ok(m.id)
}

pub async fn update_source_doc_id<C: ConnectionTrait>(
    db: &C,
    doc_id: i64,
    source_doc_id: i64,
) -> Result<()> {
    let mut am: source_doc::ActiveModel = source_doc::Entity::find_by_id(doc_id)
        .one(db)
        .await?
        .context("source doc not found")?
        .into();
    am.source_doc_id = Set(source_doc_id);
    am.updated_at = Set(Some(Utc::now()));
    am.update(db).await?;
    Ok(())
}

pub async fn insert_journal_entry<C: ConnectionTrait>(
    db: &C,
    datetime: DateTime<Utc>,
    journal_id: i64,
    source_doc_id: i64,
    lines: &[JournalLineSpec],
) -> Result<(i64, Vec<journal_entry_item::Model>)> {
    if lines.is_empty() {
        bail!("journal entry requires at least one line");
    }
    let now = Utc::now();
    let je_am = journal_entry::ActiveModel {
        datetime: Set(datetime),
        source_doc_id: Set(source_doc_id),
        journal_id: Set(journal_id),
        created_at: Set(Some(now)),
        updated_at: Set(Some(now)),
        ..Default::default()
    };
    let je = je_am.insert(db).await?;
    let mut items = Vec::with_capacity(lines.len());
    for line in lines {
        let item_am = journal_entry_item::ActiveModel {
            datetime: Set(datetime),
            account_id: Set(line.account_id),
            amount: Set(decimal::normalize(line.amount)),
            journal_entry_id: Set(je.id),
            created_at: Set(Some(now)),
            updated_at: Set(Some(now)),
            ..Default::default()
        };
        items.push(item_am.insert(db).await?);
    }
    let balance: Decimal = items.iter().map(|i| i.amount).sum();
    if !decimal::dec_is_zero(balance) {
        bail!("internal error: journal entry does not balance");
    }
    Ok((je.id, items))
}

/// Update `entry`'s items to match `lines`, preserving row ids where possible.
///
/// Existing items (id order) are updated in place so foreign keys that point at
/// them (posted invoice lines, purchase lines, etc.) stay valid. Extra submitted
/// lines are inserted; leftover items are deleted only when nothing references
/// them.
pub async fn replace_journal_entry_lines<C: ConnectionTrait>(
    db: &C,
    entry: &journal_entry::Model,
    lines: &[JournalLineSpec],
) -> Result<()> {
    if lines.is_empty() {
        bail!("journal entry requires at least one line");
    }
    let mut balance = Decimal::ZERO;
    for line in lines {
        balance = decimal::dec_sum(balance, decimal::normalize(line.amount));
    }
    if !decimal::dec_is_zero(balance) {
        bail!("journal entry does not balance");
    }

    let existing = JournalEntryItemEntity::find()
        .filter(journal_entry_item::Column::JournalEntryId.eq(entry.id))
        .order_by_asc(journal_entry_item::Column::Id)
        .all(db)
        .await?;

    let now = Utc::now();
    let shared = existing.len().min(lines.len());
    for (item, line) in existing.iter().zip(lines.iter()).take(shared) {
        let mut am: journal_entry_item::ActiveModel = item.clone().into();
        am.datetime = Set(entry.datetime);
        am.account_id = Set(line.account_id);
        am.amount = Set(decimal::normalize(line.amount));
        am.updated_at = Set(Some(now));
        am.update(db).await?;
    }
    for line in lines.iter().skip(shared) {
        journal_entry_item::ActiveModel {
            datetime: Set(entry.datetime),
            account_id: Set(line.account_id),
            amount: Set(decimal::normalize(line.amount)),
            journal_entry_id: Set(entry.id),
            created_at: Set(Some(now)),
            updated_at: Set(Some(now)),
            ..Default::default()
        }
        .insert(db)
        .await?;
    }
    for item in existing.iter().skip(shared) {
        if journal_entry_item_is_referenced(db, item.id).await? {
            bail!(
                "Cannot remove journal line #{} because a posted document line references it",
                item.id
            );
        }
        JournalEntryItemEntity::delete_by_id(item.id)
            .exec(db)
            .await?;
    }
    Ok(())
}

const JOURNAL_ENTRY_ITEM_REF_TABLES: &[&str] = &[
    "posted_invoice_lines",
    "cancelled_invoice_lines",
    "posted_invoice_goods_lines",
    "posted_invoice_service_lines",
    "cancelled_invoice_goods_lines",
    "cancelled_invoice_service_lines",
    "posted_purchase_lines",
    "cancelled_purchase_lines",
    "posted_purchase_goods_lines",
    "posted_purchase_service_lines",
    "cancelled_purchase_goods_lines",
    "cancelled_purchase_service_lines",
];

async fn journal_entry_item_is_referenced<C: ConnectionTrait>(
    db: &C,
    item_id: i64,
) -> Result<bool> {
    for table in JOURNAL_ENTRY_ITEM_REF_TABLES {
        if !relation_exists(db, table).await? {
            continue;
        }
        if query_optional_i64(
            db,
            &format!("SELECT 1 FROM {table} WHERE journal_entry_item_id = $1 LIMIT 1"),
            item_id,
        )
        .await?
        .is_some()
        {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Replace lines on a journal entry when its journal is mutable.
pub async fn update_journal_entry_lines(
    db: &DatabaseConnection,
    entry_id: i64,
    lines: &[JournalLineSpec],
) -> Result<(), String> {
    let entry = JournalEntryEntity::find_by_id(entry_id)
        .one(db)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "Journal entry not found".to_string())?;
    let journal = JournalEntity::find_by_id(entry.journal_id)
        .one(db)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "Journal not found".to_string())?;
    if !journal.is_mutable {
        return Err(
            "This journal is immutable. Enable Mutable on the journal edit page before editing entries."
                .into(),
        );
    }
    let now = Utc::now();
    let txn = db.begin().await.map_err(|e| e.to_string())?;
    replace_journal_entry_lines(&txn, &entry, lines)
        .await
        .map_err(|e| e.to_string())?;
    let mut entry_am: journal_entry::ActiveModel = entry.into();
    entry_am.updated_at = Set(Some(now));
    entry_am.update(&txn).await.map_err(|e| e.to_string())?;
    txn.commit().await.map_err(|e| e.to_string())?;
    Ok(())
}

/// Context plus every underlying cause. `Display` on the outer error is only the wrapper.
pub fn error_text(err: &anyhow::Error) -> String {
    let mut parts = Vec::new();
    for cause in err.chain() {
        let msg = cause.to_string();
        if parts.last().is_none_or(|prev| prev != &msg) {
            parts.push(msg);
        }
    }
    parts.join(": ")
}

/// Create one journal, rebuild the selected journal's entries from current
/// templates, and point every remaining foreign key at the new journal.
///
/// Line computation reads committed data on `db`, so product, tax, and payment
/// templates already saved are what get posted. Writes stay on one transaction.
/// The old journal row stays.
pub async fn migrate_to_new_journal(
    db: &DatabaseConnection,
    registry: &SourceDocRegistry,
    name: String,
    is_active: bool,
    currency_id: i64,
    old_journal_id: i64,
) -> Result<journal::Model> {
    if old_journal_id <= 0 {
        bail!("select the journal to migrate");
    }
    let txn = db.begin().await?;
    if JournalEntity::find_by_id(old_journal_id)
        .one(&txn)
        .await?
        .is_none()
    {
        bail!("journal {old_journal_id} not found");
    }
    let now = Utc::now();
    let saved = journal::ActiveModel {
        created_at: Set(Some(now)),
        updated_at: Set(Some(now)),
        name: Set(name),
        is_active: Set(is_active),
        is_mutable: Set(false),
        currency_id: Set(currency_id),
        ..Default::default()
    }
    .insert(&txn)
    .await?;

    let doc_ids = query_i64_col(
        &txn,
        "SELECT DISTINCT source_doc_id FROM journal_entries WHERE journal_id = $1 ORDER BY source_doc_id",
        old_journal_id,
    )
    .await?;
    for doc_id in doc_ids {
        let Some(doc) = source_doc::Entity::find_by_id(doc_id).one(&txn).await? else {
            bail!("source document {doc_id} not found");
        };
        rebuild_source_doc_on_journal(&txn, db, registry, &doc, saved.id).await?;
    }

    repoint_journal_foreign_keys(&txn, old_journal_id, saved.id).await?;
    txn.commit().await?;
    Ok(saved)
}

/// Rebuild every source document's entry in `journal_id` from its current
/// journal lines, in one transaction.
///
/// Each source document's `journal_lines` is called, the freshly generated entry
/// is inserted into the same journal, the backing document is pointed at it, and
/// the old entry is deleted. Source docs without a backing document are skipped.
/// Returns the number of source documents regenerated.
pub async fn regenerate_journal(
    db: &DatabaseConnection,
    registry: &SourceDocRegistry,
    journal_id: i64,
) -> Result<usize> {
    let txn = db.begin().await?;
    if JournalEntity::find_by_id(journal_id)
        .one(&txn)
        .await?
        .is_none()
    {
        bail!("journal {journal_id} not found");
    }
    let doc_ids = query_i64_col(
        &txn,
        "SELECT DISTINCT source_doc_id FROM journal_entries WHERE journal_id = $1 ORDER BY source_doc_id",
        journal_id,
    )
    .await?;
    let mut regenerated = 0;
    for doc_id in doc_ids {
        let Some(doc) = source_doc::Entity::find_by_id(doc_id).one(&txn).await? else {
            bail!("source document {doc_id} not found");
        };
        if doc.source_doc_id <= 0 {
            continue;
        }
        regenerate_source_doc_entry(&txn, db, registry, &doc, journal_id).await?;
        regenerated += 1;
    }
    txn.commit().await?;
    Ok(regenerated)
}

async fn regenerate_source_doc_entry(
    txn: &sea_orm::DatabaseTransaction,
    db: &DatabaseConnection,
    registry: &SourceDocRegistry,
    doc: &source_doc::Model,
    journal_id: i64,
) -> Result<()> {
    let typ = doc.source_doc_type.trim();
    let loader = registry
        .get(typ)
        .ok_or_else(|| anyhow!("source document {} has unknown type {typ:?}", doc.id))?;
    let label = format!("source document {} ({typ} #{})", doc.id, doc.source_doc_id);
    let spec = loader
        .journal_lines(db, doc.source_doc_id)
        .await
        .with_context(|| format!("journal lines for {label}"))?;
    if spec.lines.is_empty() {
        bail!("{label} produced no journal lines");
    }
    let old_entry_ids: Vec<i64> = JournalEntryEntity::find()
        .filter(journal_entry::Column::SourceDocId.eq(doc.id))
        .filter(journal_entry::Column::JournalId.eq(journal_id))
        .all(txn)
        .await?
        .into_iter()
        .map(|entry| entry.id)
        .collect();
    let lines: Vec<JournalLineSpec> = spec
        .lines
        .iter()
        .map(|line| JournalLineSpec {
            account_id: line.account_id,
            amount: line.amount,
        })
        .collect();
    let (new_entry_id, new_items) =
        insert_journal_entry(txn, spec.datetime, journal_id, doc.id, &lines)
            .await
            .with_context(|| format!("insert journal entry for {label}"))?;
    let item_ids: Vec<i64> = new_items.iter().map(|item| item.id).collect();
    loader
        .adopt_journal_entry(
            txn,
            doc.source_doc_id,
            journal_id,
            new_entry_id,
            &item_ids,
            &spec.line_item_indexes,
        )
        .await
        .with_context(|| format!("repoint {label} at journal entry {new_entry_id}"))?;
    for old_entry_id in old_entry_ids {
        delete_where(
            txn,
            "DELETE FROM journal_entry_items WHERE journal_entry_id = $1",
            old_entry_id,
        )
        .await?;
        delete_where(
            txn,
            "DELETE FROM journal_entries WHERE id = $1",
            old_entry_id,
        )
        .await
        .with_context(|| format!("delete old journal entry {old_entry_id} of {label}"))?;
    }
    Ok(())
}

/// Create a new journal with the same name (suffixed), currency, and flags.
/// Entries are not copied.
pub async fn copy_journal(db: &DatabaseConnection, journal_id: i64) -> Result<journal::Model> {
    let src = JournalEntity::find_by_id(journal_id)
        .one(db)
        .await?
        .ok_or_else(|| anyhow!("journal {journal_id} not found"))?;
    let now = Utc::now();
    Ok(journal::ActiveModel {
        created_at: Set(Some(now)),
        updated_at: Set(Some(now)),
        name: Set(format!("{} (copy)", src.name)),
        is_active: Set(src.is_active),
        is_mutable: Set(src.is_mutable),
        currency_id: Set(src.currency_id),
        ..Default::default()
    }
    .insert(db)
    .await?)
}

/// Replace one source document's entries with lines from its current template.
async fn rebuild_source_doc_on_journal(
    txn: &sea_orm::DatabaseTransaction,
    db: &DatabaseConnection,
    registry: &SourceDocRegistry,
    doc: &source_doc::Model,
    journal_id: i64,
) -> Result<()> {
    let typ = doc.source_doc_type.trim();
    if typ.is_empty() {
        bail!("source document {} has an empty type", doc.id);
    }
    if doc.source_doc_id <= 0 {
        bail!(
            "source document {} ({typ}) is not linked to a backing document",
            doc.id
        );
    }
    let loader = registry
        .get(typ)
        .ok_or_else(|| anyhow!("source document {} has unknown type {typ:?}", doc.id))?;
    let spec = loader
        .journal_lines(db, doc.source_doc_id)
        .await
        .with_context(|| {
            format!(
                "journal lines for source document {} ({typ} #{})",
                doc.id, doc.source_doc_id
            )
        })?;
    if spec.lines.is_empty() {
        bail!(
            "source document {} ({typ} #{}) produced no journal lines",
            doc.id,
            doc.source_doc_id
        );
    }
    let old_entry_ids = query_i64_col(
        txn,
        "SELECT id FROM journal_entries WHERE source_doc_id = $1",
        doc.id,
    )
    .await?;
    let new_doc_id = create_source_doc(txn, typ).await?;
    update_source_doc_id(txn, new_doc_id, doc.source_doc_id).await?;
    let line_item_indexes = spec.line_item_indexes.clone();
    let lines: Vec<JournalLineSpec> = spec
        .lines
        .into_iter()
        .map(|line| JournalLineSpec {
            account_id: line.account_id,
            amount: line.amount,
        })
        .collect();
    let (new_entry_id, new_items) =
        insert_journal_entry(txn, spec.datetime, journal_id, new_doc_id, &lines)
            .await
            .with_context(|| {
                format!(
                    "insert journal entry for source document {} ({typ} #{})",
                    doc.id, doc.source_doc_id
                )
            })?;
    let item_ids: Vec<i64> = new_items.iter().map(|item| item.id).collect();
    loader
        .adopt_journal_entry(
            txn,
            doc.source_doc_id,
            journal_id,
            new_entry_id,
            &item_ids,
            &line_item_indexes,
        )
        .await
        .with_context(|| {
            format!(
                "repoint source document {} ({typ} #{}) at journal entry {new_entry_id}",
                doc.id, doc.source_doc_id
            )
        })?;
    for old_entry_id in old_entry_ids {
        delete_where(
            txn,
            "DELETE FROM journal_entry_items WHERE journal_entry_id = $1",
            old_entry_id,
        )
        .await?;
        delete_where(
            txn,
            "DELETE FROM journal_entries WHERE id = $1",
            old_entry_id,
        )
        .await?;
    }
    delete_where(txn, "DELETE FROM source_docs WHERE id = $1", doc.id).await?;
    Ok(())
}

/// `UPDATE` every column whose foreign key references `journals(id)`.
async fn repoint_journal_foreign_keys<C: ConnectionTrait>(
    db: &C,
    old_journal_id: i64,
    new_journal_id: i64,
) -> Result<()> {
    if old_journal_id == new_journal_id {
        return Ok(());
    }
    let rows = db
        .query_all_raw(Statement::from_string(
            DatabaseBackend::Postgres,
            r#"SELECT DISTINCT n.nspname AS schema_name,
                      rel.relname AS table_name,
                      att.attname AS column_name
                 FROM pg_constraint AS c
                 JOIN pg_class AS rel ON rel.oid = c.conrelid
                 JOIN pg_namespace AS n ON n.oid = rel.relnamespace
                 JOIN LATERAL unnest(c.conkey) AS cols(attnum) ON true
                 JOIN pg_attribute AS att
                   ON att.attrelid = c.conrelid
                  AND att.attnum = cols.attnum
                  AND NOT att.attisdropped
                WHERE c.contype = 'f'
                  AND c.confrelid = 'public.journals'::regclass
                  AND n.nspname <> 'pg_catalog'"#
                .to_string(),
        ))
        .await?;
    for row in rows {
        let schema: String = row.try_get("", "schema_name")?;
        let table: String = row.try_get("", "table_name")?;
        let column: String = row.try_get("", "column_name")?;
        let sql = format!(
            "UPDATE {}.{} SET {} = $1 WHERE {} = $2",
            quote_ident(&schema),
            quote_ident(&table),
            quote_ident(&column),
            quote_ident(&column),
        );
        db.execute_raw(Statement::from_sql_and_values(
            DatabaseBackend::Postgres,
            &sql,
            [new_journal_id.into(), old_journal_id.into()],
        ))
        .await
        .with_context(|| {
            format!("repoint {schema}.{table}.{column} from journal {old_journal_id}")
        })?;
    }
    Ok(())
}

fn quote_ident(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

pub async fn create_journal_entry_with_lines(
    db: &DatabaseConnection,
    datetime: DateTime<Utc>,
    journal_id: i64,
    source_doc_type: &str,
    lines: &[JournalLineSpec],
) -> Result<(i64, Vec<journal_entry_item::Model>)> {
    let txn = db.begin().await?;
    let doc_id = create_source_doc(&txn, source_doc_type).await?;
    let (je_id, items) = insert_journal_entry(&txn, datetime, journal_id, doc_id, lines).await?;
    txn.commit().await?;
    Ok((je_id, items))
}

pub async fn load_journal_entry_lines(
    db: &DatabaseConnection,
    journal_entry_id: i64,
) -> Result<Vec<journal_entry_item::Model>> {
    Ok(JournalEntryItemEntity::find()
        .filter(journal_entry_item::Column::JournalEntryId.eq(journal_entry_id))
        .order_by_desc(journal_entry_item::Column::Id)
        .all(db)
        .await?)
}

pub async fn create_reversing_journal_entry_in_txn<C: ConnectionTrait>(
    db: &C,
    original_entry_id: i64,
    datetime: DateTime<Utc>,
    source_doc_type: &str,
) -> Result<(i64, i64)> {
    let orig = JournalEntryEntity::find_by_id(original_entry_id)
        .one(db)
        .await?
        .context("load journal entry")?;
    let items = JournalEntryItemEntity::find()
        .filter(journal_entry_item::Column::JournalEntryId.eq(original_entry_id))
        .order_by_asc(journal_entry_item::Column::Id)
        .all(db)
        .await?;
    if items.is_empty() {
        bail!("journal entry has no lines to reverse");
    }
    let doc_id = create_source_doc(db, source_doc_type).await?;
    let rev_lines: Vec<JournalLineSpec> = items
        .iter()
        .map(|it| JournalLineSpec {
            account_id: it.account_id,
            amount: decimal::dec_neg(it.amount),
        })
        .collect();
    let (rev_id, _) =
        insert_journal_entry(db, datetime, orig.journal_id, doc_id, &rev_lines).await?;
    Ok((doc_id, rev_id))
}

pub async fn validate_leaf_account_for_posting(
    db: &DatabaseConnection,
    account_id: i64,
    want: BalanceType,
    label: &str,
) -> Result<()> {
    validate_leaf_account_balance_type(db, account_id, want, label)
        .await
        .map_err(|e| anyhow::anyhow!(e))
}

pub fn debit_balance_type() -> BalanceType {
    BalanceType::Debit
}

pub fn credit_balance_type() -> BalanceType {
    BalanceType::Credit
}

#[derive(Clone, Debug, Default)]
pub struct CascadeGraph {
    pub journal_entry_ids: HashSet<i64>,
    pub source_doc_ids: HashSet<i64>,
    pub posted_invoice_ids: HashSet<i64>,
    pub payment_ids: HashSet<i64>,
    pub credit_note_ids: HashSet<i64>,
    pub cancelled_invoice_ids: HashSet<i64>,
    pub posted_purchase_ids: HashSet<i64>,
    pub cancelled_purchase_ids: HashSet<i64>,
    pub custom_source_doc_ids: HashSet<i64>,
}

#[derive(Clone, Debug)]
pub struct CascadeDeleteItem {
    pub kind: String,
    pub label: String,
    pub url: String,
}

#[derive(Default)]
struct CascadeWork {
    journal_entries: VecDeque<i64>,
    posted_invoices: VecDeque<i64>,
    credit_notes: VecDeque<i64>,
    cancelled_invoices: VecDeque<i64>,
    posted_purchases: VecDeque<i64>,
    cancelled_purchases: VecDeque<i64>,
}

/// Walk journal entries, source docs, and related finance rows without deleting.
pub async fn collect_journal_entry_cascade<C: ConnectionTrait>(
    db: &C,
    entry_id: i64,
) -> Result<CascadeGraph> {
    let mut graph = CascadeGraph::default();
    let mut work = CascadeWork::default();
    work.journal_entries.push_back(entry_id);

    loop {
        if let Some(je_id) = work.journal_entries.pop_front() {
            if graph.journal_entry_ids.insert(je_id) {
                seed_from_journal_entry(db, je_id, &mut graph, &mut work).await?;
            }
            continue;
        }
        if let Some(posted_id) = work.posted_invoices.pop_front() {
            if graph.posted_invoice_ids.insert(posted_id) {
                seed_from_posted_invoice(db, posted_id, &mut graph, &mut work).await?;
            }
            continue;
        }
        if let Some(cn_id) = work.credit_notes.pop_front() {
            if graph.credit_note_ids.insert(cn_id) {
                seed_from_credit_note(db, cn_id, &mut work).await?;
            }
            continue;
        }
        if let Some(cancelled_id) = work.cancelled_invoices.pop_front() {
            if graph.cancelled_invoice_ids.insert(cancelled_id) {
                seed_from_cancelled_invoice(db, cancelled_id, &mut work).await?;
            }
            continue;
        }
        if let Some(posted_id) = work.posted_purchases.pop_front() {
            if graph.posted_purchase_ids.insert(posted_id) {
                seed_from_posted_purchase(db, posted_id, &mut work).await?;
            }
            continue;
        }
        if let Some(cancelled_id) = work.cancelled_purchases.pop_front() {
            if graph.cancelled_purchase_ids.insert(cancelled_id) {
                seed_from_cancelled_purchase(db, cancelled_id, &mut work).await?;
            }
            continue;
        }
        break;
    }

    Ok(graph)
}

/// Hard-delete a journal entry and every finance row reachable through FKs that
/// reference journal entries / items, recursively collecting sibling journal entries.
///
/// Credit notes do not take the original posting with them: only the reversing
/// entry is collected. Cancelled invoices that require the credit note are still
/// removed.
pub async fn delete_journal_entry_recursive(db: &DatabaseConnection, entry_id: i64) -> Result<()> {
    let txn = db.begin().await?;
    let graph = collect_journal_entry_cascade(&txn, entry_id).await?;
    apply_cascade_deletes(&txn, &graph).await?;
    txn.commit().await?;
    Ok(())
}

/// What `confirm_delete_journal_entry` would permanently remove.
///
/// `can_confirm` is false when the journal is immutable or the cascade cannot be listed.
pub async fn journal_entry_delete_request(
    db: &DatabaseConnection,
    entry_id: i64,
) -> Result<serde_json::Value, String> {
    let entry = JournalEntryEntity::find_by_id(entry_id)
        .one(db)
        .await
        .map_err(|error| error.to_string())?
        .ok_or_else(|| format!("journal entry {entry_id} not found"))?;
    let journal = JournalEntity::find_by_id(entry.journal_id)
        .one(db)
        .await
        .map_err(|error| error.to_string())?
        .ok_or_else(|| format!("journal {} not found", entry.journal_id))?;
    if !journal.is_mutable {
        return Ok(serde_json::json!({
            "journal_entry_id": entry.id,
            "journal_id": journal.id,
            "can_confirm": false,
            "error": "This journal is immutable. Enable Mutable on the journal edit page before deleting entries.",
            "deletes": [],
        }));
    }
    let (deletes, error) = journal_entry_cascade_items(db, entry.id).await;
    Ok(serde_json::json!({
        "journal_entry_id": entry.id,
        "journal_id": journal.id,
        "can_confirm": error.is_none(),
        "error": error,
        "deletes": deletes,
    }))
}

/// Delete one journal entry after the same checks as the delete button.
pub async fn delete_mutable_journal_entry(
    db: &DatabaseConnection,
    entry_id: i64,
) -> Result<(), String> {
    let entry = JournalEntryEntity::find_by_id(entry_id)
        .one(db)
        .await
        .map_err(|error| error.to_string())?
        .ok_or_else(|| format!("journal entry {entry_id} not found"))?;
    let journal = JournalEntity::find_by_id(entry.journal_id)
        .one(db)
        .await
        .map_err(|error| error.to_string())?
        .ok_or_else(|| format!("journal {} not found", entry.journal_id))?;
    if !journal.is_mutable {
        return Err(
            "This journal is immutable. Enable Mutable on the journal edit page before deleting entries."
                .into(),
        );
    }
    delete_journal_entry_recursive(db, entry.id)
        .await
        .map_err(|error| error.to_string())
}

/// Records that deleting this journal entry would remove, with an error when the list cannot be built.
pub async fn journal_entry_cascade_items(
    db: &DatabaseConnection,
    entry_id: i64,
) -> (Vec<serde_json::Value>, Option<String>) {
    let registry = crate::source_doc_registry::installed_source_doc_registry();
    match collect_journal_entry_cascade(db, entry_id).await {
        Ok(graph) => match cascade_delete_preview(db, &registry, &graph).await {
            Ok(items) => (
                items
                    .into_iter()
                    .map(|item| {
                        serde_json::json!({
                            "kind": item.kind,
                            "label": item.label,
                            "url": item.url,
                        })
                    })
                    .collect(),
                None,
            ),
            Err(error) => (Vec::new(), Some(error.to_string())),
        },
        Err(error) => (Vec::new(), Some(error.to_string())),
    }
}

/// Labeled rows for the delete confirmation modal.
pub async fn cascade_delete_preview(
    db: &DatabaseConnection,
    registry: &SourceDocRegistry,
    graph: &CascadeGraph,
) -> Result<Vec<CascadeDeleteItem>> {
    let mut items = Vec::new();

    for id in sorted_ids(&graph.journal_entry_ids) {
        let Some(entry) = JournalEntryEntity::find_by_id(id).one(db).await? else {
            continue;
        };
        let journal_name = JournalEntity::find_by_id(entry.journal_id)
            .one(db)
            .await?
            .map(|j| j.name)
            .unwrap_or_else(|| "—".into());
        let dt = entry.datetime.format("%Y-%m-%d %H:%M").to_string();
        items.push(CascadeDeleteItem {
            kind: "Journal entry".into(),
            label: format!("Entry #{id} · {journal_name} · {dt}"),
            url: crate::routes::JournalEntryDetailRouteTag::new(id).url(),
        });
    }

    for id in sorted_ids(&graph.source_doc_ids) {
        let display = resolve_source_doc_display(db, registry, id).await;
        items.push(CascadeDeleteItem {
            kind: "Source document".into(),
            label: display.summary_label(),
            url: display.detail_url,
        });
    }

    for id in sorted_ids(&graph.posted_invoice_ids) {
        let number =
            query_optional_text(db, "SELECT number FROM posted_invoices WHERE id = $1", id)
                .await?
                .unwrap_or_default();
        items.push(CascadeDeleteItem {
            kind: "Posted invoice".into(),
            label: invoice_label(id, &number),
            url: registry
                .type_detail_url("p_finance_invoices.PostedInvoice", id)
                .unwrap_or_else(|| {
                    lariv_core::http::route_tag::nav_url(&format!("/finance-invoices/posted/{id}"))
                }),
        });
    }

    for id in sorted_ids(&graph.payment_ids) {
        items.push(CascadeDeleteItem {
            kind: "Payment".into(),
            label: format!("Payment #{id}"),
            url: registry
                .type_detail_url("p_finance_payments.Payment", id)
                .unwrap_or_else(|| {
                    lariv_core::http::route_tag::nav_url(&format!(
                        "/finance-payments/payments/{id}"
                    ))
                }),
        });
    }

    for id in sorted_ids(&graph.credit_note_ids) {
        items.push(CascadeDeleteItem {
            kind: "Credit note".into(),
            label: format!("Credit note #{id}"),
            url: registry
                .type_detail_url("p_finance_creditnotes.CreditNote", id)
                .unwrap_or_else(|| {
                    lariv_core::http::route_tag::nav_url(&format!("/finance-credit-notes/c/{id}"))
                }),
        });
    }

    for id in sorted_ids(&graph.cancelled_invoice_ids) {
        let number = query_optional_text(
            db,
            "SELECT number FROM cancelled_invoices WHERE id = $1",
            id,
        )
        .await?
        .unwrap_or_default();
        items.push(CascadeDeleteItem {
            kind: "Cancelled invoice".into(),
            label: invoice_label(id, &number),
            url: lariv_core::http::route_tag::nav_url(&format!("/finance-invoices/cancelled/{id}")),
        });
    }

    for id in sorted_ids(&graph.posted_purchase_ids) {
        let number =
            query_optional_text(db, "SELECT number FROM posted_purchases WHERE id = $1", id)
                .await?
                .unwrap_or_default();
        items.push(CascadeDeleteItem {
            kind: "Posted purchase".into(),
            label: invoice_label(id, &number),
            url: registry
                .type_detail_url("p_finance_purchases.PostedPurchase", id)
                .unwrap_or_else(|| {
                    lariv_core::http::route_tag::nav_url(&format!("/finance-purchases/posted/{id}"))
                }),
        });
    }

    for id in sorted_ids(&graph.custom_source_doc_ids) {
        let title =
            query_optional_text(db, "SELECT title FROM custom_source_docs WHERE id = $1", id)
                .await?
                .unwrap_or_default();
        let label = if title.trim().is_empty() {
            format!("Transaction #{id}")
        } else {
            title
        };
        items.push(CascadeDeleteItem {
            kind: "Transaction".into(),
            label,
            url: registry
                .type_detail_url("p_finance_accounts.CustomSourceDoc", id)
                .unwrap_or_else(|| crate::routes::CustomSourceDocDetailRouteTag::new(id).url()),
        });
    }

    for id in sorted_ids(&graph.cancelled_purchase_ids) {
        let number = query_optional_text(
            db,
            "SELECT number FROM cancelled_purchases WHERE id = $1",
            id,
        )
        .await?
        .unwrap_or_default();
        items.push(CascadeDeleteItem {
            kind: "Cancelled purchase".into(),
            label: invoice_label(id, &number),
            url: registry
                .type_detail_url("p_finance_purchases.PurchaseReversal", id)
                .unwrap_or_else(|| {
                    lariv_core::http::route_tag::nav_url(&format!(
                        "/finance-purchases/cancelled/{id}"
                    ))
                }),
        });
    }

    Ok(items)
}

fn invoice_label(id: i64, number: &str) -> String {
    if number.is_empty() {
        format!("#{id}")
    } else {
        number.to_string()
    }
}

fn sorted_ids(ids: &HashSet<i64>) -> Vec<i64> {
    let mut out: Vec<i64> = ids.iter().copied().filter(|id| *id > 0).collect();
    out.sort_unstable();
    out
}

async fn seed_from_journal_entry<C: ConnectionTrait>(
    db: &C,
    je_id: i64,
    graph: &mut CascadeGraph,
    work: &mut CascadeWork,
) -> Result<()> {
    push_ids(
        &mut work.credit_notes,
        query_i64_col(
            db,
            "SELECT id FROM credit_notes \
             WHERE journal_entry_id = $1 OR reversed_journal_entry_id = $1",
            je_id,
        )
        .await?,
    );

    push_ids(
        &mut work.posted_invoices,
        query_i64_col(
            db,
            "SELECT id FROM posted_invoices WHERE journal_entry_id = $1",
            je_id,
        )
        .await?,
    );

    if relation_exists(db, "posted_purchases").await? {
        push_ids(
            &mut work.posted_purchases,
            query_i64_col(
                db,
                "SELECT id FROM posted_purchases WHERE journal_entry_id = $1",
                je_id,
            )
            .await?,
        );
    }
    if relation_exists(db, "custom_source_docs").await? {
        for id in query_i64_col(
            db,
            "SELECT id FROM custom_source_docs WHERE journal_entry_id = $1",
            je_id,
        )
        .await?
        {
            graph.custom_source_doc_ids.insert(id);
        }
    }
    if relation_exists(db, "cancelled_purchases").await? {
        push_ids(
            &mut work.cancelled_purchases,
            query_i64_col(
                db,
                "SELECT id FROM cancelled_purchases WHERE reversed_journal_entry_id = $1",
                je_id,
            )
            .await?,
        );
    }

    let payment_rows = db
        .query_all_raw(Statement::from_sql_and_values(
            DatabaseBackend::Postgres,
            "SELECT p.id, s.posted_invoice_id FROM payments p \
             LEFT JOIN ( \
               SELECT payment_id, posted_invoice_id FROM paid_invoices \
               UNION \
               SELECT payment_id, posted_invoice_id FROM partially_paid_invoices \
             ) s ON s.payment_id = p.id \
             WHERE p.journal_entry_id = $1",
            [je_id.into()],
        ))
        .await?;
    for row in payment_rows {
        let payment_id: i64 = row.try_get("", "id")?;
        let posted_invoice_id: Option<i64> = row.try_get("", "posted_invoice_id")?;
        graph.payment_ids.insert(payment_id);
        if let Some(posted_invoice_id) = posted_invoice_id {
            work.posted_invoices.push_back(posted_invoice_id);
        }
    }

    let item_ids = query_i64_col(
        db,
        "SELECT id FROM journal_entry_items WHERE journal_entry_id = $1",
        je_id,
    )
    .await?;
    for item_id in item_ids {
        push_ids(
            &mut work.posted_invoices,
            query_i64_col(
                db,
                "SELECT DISTINCT posted_invoice_id FROM posted_invoice_lines \
                 WHERE journal_entry_item_id = $1",
                item_id,
            )
            .await?,
        );
        push_ids(
            &mut work.cancelled_invoices,
            query_i64_col(
                db,
                "SELECT DISTINCT cancelled_invoice_id FROM cancelled_invoice_lines \
                 WHERE journal_entry_item_id = $1",
                item_id,
            )
            .await?,
        );
    }

    if let Some(doc_id) = query_optional_i64(
        db,
        "SELECT source_doc_id FROM journal_entries WHERE id = $1",
        je_id,
    )
    .await?
    {
        if doc_id > 0 {
            graph.source_doc_ids.insert(doc_id);
            push_ids(
                &mut work.journal_entries,
                query_i64_col(
                    db,
                    "SELECT id FROM journal_entries WHERE source_doc_id = $1",
                    doc_id,
                )
                .await?,
            );
        }
    }

    Ok(())
}

async fn seed_from_posted_invoice<C: ConnectionTrait>(
    db: &C,
    posted_id: i64,
    graph: &mut CascadeGraph,
    work: &mut CascadeWork,
) -> Result<()> {
    if let Some(je_id) = query_optional_i64(
        db,
        "SELECT journal_entry_id FROM posted_invoices WHERE id = $1",
        posted_id,
    )
    .await?
    {
        push_je(&mut work.journal_entries, je_id);
    }

    let payment_rows = db
        .query_all_raw(Statement::from_sql_and_values(
            DatabaseBackend::Postgres,
            "SELECT p.id, p.journal_entry_id FROM payments p \
             WHERE p.id IN ( \
               SELECT payment_id FROM paid_invoices WHERE posted_invoice_id = $1 \
               UNION \
               SELECT payment_id FROM partially_paid_invoices WHERE posted_invoice_id = $1 \
             )",
            [posted_id.into()],
        ))
        .await?;
    for row in payment_rows {
        let payment_id: i64 = row.try_get("", "id")?;
        let je_id: i64 = row.try_get("", "journal_entry_id")?;
        graph.payment_ids.insert(payment_id);
        push_je(&mut work.journal_entries, je_id);
    }

    push_ids(
        &mut work.cancelled_invoices,
        query_i64_col(
            db,
            "SELECT id FROM cancelled_invoices WHERE posted_invoice_id = $1",
            posted_id,
        )
        .await?,
    );

    Ok(())
}

async fn seed_from_posted_purchase<C: ConnectionTrait>(
    db: &C,
    posted_id: i64,
    work: &mut CascadeWork,
) -> Result<()> {
    if let Some(je_id) = query_optional_i64(
        db,
        "SELECT journal_entry_id FROM posted_purchases WHERE id = $1",
        posted_id,
    )
    .await?
    {
        push_je(&mut work.journal_entries, je_id);
    }
    if relation_exists(db, "cancelled_purchases").await? {
        push_ids(
            &mut work.cancelled_purchases,
            query_i64_col(
                db,
                "SELECT id FROM cancelled_purchases WHERE posted_purchase_id = $1",
                posted_id,
            )
            .await?,
        );
    }
    Ok(())
}

async fn seed_from_cancelled_purchase<C: ConnectionTrait>(
    db: &C,
    cancelled_id: i64,
    work: &mut CascadeWork,
) -> Result<()> {
    if let Some(je_id) = query_optional_i64(
        db,
        "SELECT reversed_journal_entry_id FROM cancelled_purchases WHERE id = $1",
        cancelled_id,
    )
    .await?
    {
        push_je(&mut work.journal_entries, je_id);
    }
    Ok(())
}

async fn relation_exists<C: ConnectionTrait>(db: &C, name: &str) -> Result<bool> {
    let row = db
        .query_one_raw(Statement::from_sql_and_values(
            DatabaseBackend::Postgres,
            "SELECT (to_regclass($1) IS NOT NULL) AS present",
            [name.into()],
        ))
        .await?;
    let Some(row) = row else {
        return Ok(false);
    };
    Ok(row.try_get("", "present")?)
}

async fn seed_from_cancelled_invoice<C: ConnectionTrait>(
    db: &C,
    cancelled_id: i64,
    work: &mut CascadeWork,
) -> Result<()> {
    let row = db
        .query_one_raw(Statement::from_sql_and_values(
            DatabaseBackend::Postgres,
            "SELECT credit_note_id FROM cancelled_invoices WHERE id = $1",
            [cancelled_id.into()],
        ))
        .await?;
    let Some(row) = row else {
        return Ok(());
    };
    // Do not walk posted_invoice_id: that posting and its original journal
    // entry must survive deleting a credit note / reversing entry.
    let credit_note_id: i64 = row.try_get("", "credit_note_id")?;
    work.credit_notes.push_back(credit_note_id);
    Ok(())
}

async fn seed_from_credit_note<C: ConnectionTrait>(
    db: &C,
    credit_note_id: i64,
    work: &mut CascadeWork,
) -> Result<()> {
    let row = db
        .query_one_raw(Statement::from_sql_and_values(
            DatabaseBackend::Postgres,
            "SELECT reversed_journal_entry_id FROM credit_notes WHERE id = $1",
            [credit_note_id.into()],
        ))
        .await?;
    let Some(row) = row else {
        return Ok(());
    };
    // Only the reversal belongs to the credit note. journal_entry_id is the
    // original posting being reversed and must not be collected.
    let reversed_journal_entry_id: i64 = row.try_get("", "reversed_journal_entry_id")?;
    push_je(&mut work.journal_entries, reversed_journal_entry_id);

    push_ids(
        &mut work.cancelled_invoices,
        query_i64_col(
            db,
            "SELECT id FROM cancelled_invoices WHERE credit_note_id = $1",
            credit_note_id,
        )
        .await?,
    );

    Ok(())
}

fn push_je(queue: &mut VecDeque<i64>, je_id: i64) {
    if je_id > 0 {
        queue.push_back(je_id);
    }
}

fn push_ids(queue: &mut VecDeque<i64>, ids: Vec<i64>) {
    for id in ids {
        if id > 0 {
            queue.push_back(id);
        }
    }
}

async fn apply_cascade_deletes<C: ConnectionTrait>(db: &C, graph: &CascadeGraph) -> Result<()> {
    // Settlements keyed by posted invoice
    for &posted_id in &graph.posted_invoice_ids {
        delete_where(
            db,
            "DELETE FROM paid_invoices WHERE posted_invoice_id = $1",
            posted_id,
        )
        .await?;
        delete_where(
            db,
            "DELETE FROM partially_paid_invoices WHERE posted_invoice_id = $1",
            posted_id,
        )
        .await?;
    }

    delete_by_ids(db, "payments", &graph.payment_ids).await?;

    for &cancelled_id in &graph.cancelled_invoice_ids {
        delete_where(
            db,
            "DELETE FROM cancelled_invoice_lines WHERE cancelled_invoice_id = $1",
            cancelled_id,
        )
        .await?;
    }
    delete_by_ids(db, "cancelled_invoices", &graph.cancelled_invoice_ids).await?;

    for &posted_id in &graph.posted_invoice_ids {
        delete_where(
            db,
            "DELETE FROM posted_invoice_lines WHERE posted_invoice_id = $1",
            posted_id,
        )
        .await?;
    }
    delete_by_ids(db, "posted_invoices", &graph.posted_invoice_ids).await?;
    delete_by_ids(db, "credit_notes", &graph.credit_note_ids).await?;

    for &cancelled_id in &graph.cancelled_purchase_ids {
        delete_where(
            db,
            "DELETE FROM cancelled_purchase_lines WHERE cancelled_purchase_id = $1",
            cancelled_id,
        )
        .await?;
    }
    delete_by_ids(db, "cancelled_purchases", &graph.cancelled_purchase_ids).await?;

    for &posted_id in &graph.posted_purchase_ids {
        delete_where(
            db,
            "DELETE FROM posted_purchase_lines WHERE posted_purchase_id = $1",
            posted_id,
        )
        .await?;
    }
    delete_by_ids(db, "posted_purchases", &graph.posted_purchase_ids).await?;

    delete_by_ids(db, "custom_source_docs", &graph.custom_source_doc_ids).await?;

    for &je_id in &graph.journal_entry_ids {
        delete_where(
            db,
            "DELETE FROM journal_entry_items WHERE journal_entry_id = $1",
            je_id,
        )
        .await?;
    }
    delete_by_ids(db, "journal_entries", &graph.journal_entry_ids).await?;
    delete_by_ids(db, "source_docs", &graph.source_doc_ids).await?;

    Ok(())
}

async fn delete_by_ids<C: ConnectionTrait>(db: &C, table: &str, ids: &HashSet<i64>) -> Result<()> {
    for &id in ids {
        delete_where(db, &format!("DELETE FROM {table} WHERE id = $1"), id).await?;
    }
    Ok(())
}

async fn delete_where<C: ConnectionTrait>(db: &C, sql: &str, id: i64) -> Result<()> {
    db.execute_raw(Statement::from_sql_and_values(
        DatabaseBackend::Postgres,
        sql,
        [id.into()],
    ))
    .await?;
    Ok(())
}

async fn query_i64_col<C: ConnectionTrait>(db: &C, sql: &str, id: i64) -> Result<Vec<i64>> {
    let rows = db
        .query_all_raw(Statement::from_sql_and_values(
            DatabaseBackend::Postgres,
            sql,
            [id.into()],
        ))
        .await?;
    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        // Column alias varies; take the first column value.
        let cols = row.column_names();
        let name = cols.first().map(|s| s.as_str()).unwrap_or("id");
        out.push(row.try_get("", name)?);
    }
    Ok(out)
}

async fn query_optional_text<C: ConnectionTrait>(
    db: &C,
    sql: &str,
    id: i64,
) -> Result<Option<String>> {
    let row = db
        .query_one_raw(Statement::from_sql_and_values(
            DatabaseBackend::Postgres,
            sql,
            [id.into()],
        ))
        .await?;
    let Some(row) = row else {
        return Ok(None);
    };
    let cols = row.column_names();
    let name = cols.first().map(|s| s.as_str()).unwrap_or("number");
    Ok(Some(row.try_get("", name)?))
}

async fn query_optional_i64<C: ConnectionTrait>(db: &C, sql: &str, id: i64) -> Result<Option<i64>> {
    let row = db
        .query_one_raw(Statement::from_sql_and_values(
            DatabaseBackend::Postgres,
            sql,
            [id.into()],
        ))
        .await?;
    let Some(row) = row else {
        return Ok(None);
    };
    let cols = row.column_names();
    let name = cols.first().map(|s| s.as_str()).unwrap_or("id");
    Ok(Some(row.try_get("", name)?))
}
