use super::*;
use crate::models::{
    entities::{active_storage_blob, membership},
    identity::browser::BrowserPrincipal,
    ids::{AccountId, PersonId},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use futures_util::StreamExt;
use image::{ImageFormat, ImageReader, Limits, imageops::FilterType};
use loco_rs::{Error, app::AppContext, bgworker::BackgroundWorker};
use md5::{Digest, Md5};
use sea_orm::{ConnectionTrait, DbBackend, Statement, TransactionTrait};
use serde::{Deserialize, Serialize};
use std::{io::Cursor, time::Duration};

fn account_avatar_presence_query(ids: &[i64]) -> sea_orm::Select<person::Entity> {
    use sea_orm::{
        QuerySelect, QueryTrait,
        sea_query::{Alias, Expr, ExprTrait, JoinType},
    };

    let mut query = person::Entity::find()
        .select_only()
        .column(person::Column::Id)
        .filter(person::Column::Id.is_in(ids.to_vec()));
    QueryTrait::query(&mut query)
        .join(
            JoinType::InnerJoin,
            account::Entity,
            Expr::col((account::Entity, account::Column::PersonId))
                .equals((person::Entity, person::Column::Id)),
        )
        .join(
            JoinType::InnerJoin,
            Alias::new("account_avatars"),
            Expr::col((Alias::new("account_avatars"), Alias::new("account_id")))
                .equals((account::Entity, account::Column::Id)),
        );
    query
}

pub(crate) async fn account_avatar_people(
    tenant: &TenantTransaction,
    ids: &[i64],
) -> Result<std::collections::HashSet<i64>, OperationError> {
    Ok(account_avatar_presence_query(ids)
        .into_tuple::<i64>()
        .all(tenant.transaction())
        .await?
        .into_iter()
        .collect())
}

pub(crate) const MAX_UPLOAD: usize = 5 * 1024 * 1024;
const OPERATION_TIMEOUT: Duration = Duration::from_secs(10);

pub struct Image {
    pub bytes: Vec<u8>,
    pub content_type: &'static str,
    pub checksum: String,
}

#[derive(PartialEq)]
pub struct Attachment {
    pub key: String,
    pub content_type: String,
    pub service_name: String,
}

pub struct Storage {
    operator: opendal::Operator,
    bucket: String,
}

#[derive(Clone, Deserialize, Serialize)]
pub struct RetiredAvatar {
    pub bucket: String,
    pub key: String,
}

pub struct AvatarRetirementWorker {
    ctx: AppContext,
}

#[async_trait::async_trait]
impl BackgroundWorker<RetiredAvatar> for AvatarRetirementWorker {
    fn build(ctx: &AppContext) -> Self {
        Self { ctx: ctx.clone() }
    }

    async fn perform(&self, retired: RetiredAvatar) -> loco_rs::Result<()> {
        crate::telemetry::units::job("avatar-retirement", async {
            crate::models::canary::work(&self.ctx).await?;
            let storage = Storage::configured(&self.ctx)
                .and_then(|storage| storage.at_bucket(&self.ctx, &retired.bucket))
                .map_err(|_| Error::string("Avatar storage unavailable"))?;
            delete_unretained(&self.ctx, &storage, &retired.key)
                .await
                .map_err(|_| Error::string("Avatar retirement failed"))
        })
        .await
    }
}

async fn lock_avatar_key<C: ConnectionTrait>(db: &C, key: &str) -> Result<(), sea_orm::DbErr> {
    db.query_one_raw(Statement::from_sql_and_values(
        DbBackend::Postgres,
        "SELECT pg_advisory_xact_lock(hashtextextended($1, 0))",
        [format!("medtracker.avatar:{key}").into()],
    ))
    .await?;
    Ok(())
}

async fn delete_unretained(
    ctx: &AppContext,
    storage: &Storage,
    key: &str,
) -> Result<(), OperationError> {
    let transaction = ctx.db.begin().await?;
    lock_avatar_key(&transaction, key).await?;
    let retained = transaction
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "SELECT public.avatar_key_retained($1) AS retained",
            [key.into()],
        ))
        .await?
        .ok_or_else(|| OperationError::unavailable("invariant"))?;
    if !retained.try_get::<bool>("", "retained")? {
        storage.delete(key).await?;
    }
    transaction.commit().await?;
    Ok(())
}

impl Storage {
    pub fn configured(ctx: &AppContext) -> Result<Self, OperationError> {
        let bucket = crate::models::settings::text(
            ctx.config.settings.as_ref(),
            &["avatar_storage", "bucket"],
        )
        .map(str::to_owned)
        .ok_or_else(|| OperationError::unavailable("storage"))?;
        ctx.storage
            .as_store(crate::models::storage::AVATAR_STORE)
            .ok_or_else(|| OperationError::unavailable("storage"))?;
        let operator = ctx
            .shared_store
            .get::<crate::models::storage::Operators>()
            .and_then(|operators| operators.avatar)
            .ok_or_else(|| OperationError::unavailable("storage"))?;
        Ok(Self { operator, bucket })
    }

    pub fn at_bucket(&self, ctx: &AppContext, bucket: &str) -> Result<Self, OperationError> {
        if bucket == self.bucket {
            return Ok(Self {
                operator: self.operator.clone(),
                bucket: self.bucket.clone(),
            });
        }
        let operator =
            crate::models::storage::avatar_operator(ctx.config.settings.as_ref(), Some(bucket))
                .ok_or_else(|| OperationError::unavailable("storage"))?;
        Ok(Self {
            operator,
            bucket: bucket.to_owned(),
        })
    }

    pub async fn put(&self, key: &str, image: &Image) -> Result<(), OperationError> {
        tokio::time::timeout(
            OPERATION_TIMEOUT,
            self.operator
                .write_with(key, image.bytes.clone())
                .content_type(image.content_type),
        )
        .await
        .map_err(OperationError::from)?
        .map(|_| ())
        .map_err(OperationError::from)
    }

    pub async fn get(&self, key: &str) -> Result<Vec<u8>, OperationError> {
        const LIMIT: usize = 8 * 1024 * 1024;
        let reader = tokio::time::timeout(OPERATION_TIMEOUT, self.operator.reader(key))
            .await
            .map_err(OperationError::from)?
            .map_err(OperationError::from)?;
        let mut stream = tokio::time::timeout(OPERATION_TIMEOUT, reader.into_bytes_stream(..))
            .await
            .map_err(OperationError::from)?
            .map_err(OperationError::from)?;
        let mut bytes = Vec::new();
        let collect = async {
            while let Some(chunk) = stream.next().await {
                let chunk = chunk.map_err(OperationError::from)?;
                if bytes.len().saturating_add(chunk.len()) > LIMIT {
                    return Err(OperationError::unavailable("storage"));
                }
                bytes.extend_from_slice(&chunk);
            }
            Ok(())
        };
        tokio::time::timeout(OPERATION_TIMEOUT, collect)
            .await
            .map_err(OperationError::from)??;
        Ok(bytes)
    }

    pub async fn delete(&self, key: &str) -> Result<(), OperationError> {
        tokio::time::timeout(OPERATION_TIMEOUT, self.operator.delete(key))
            .await
            .map_err(OperationError::from)?
            .map_err(OperationError::from)
    }

    pub fn bucket(&self) -> &str {
        &self.bucket
    }
}

pub async fn discard_upload(ctx: &AppContext, storage: &Storage, key: &str) {
    if delete_unretained(ctx, storage, key).await.is_err() {
        tracing::error!("Avatar upload cleanup failed; queuing retry");
        let retired = RetiredAvatar {
            bucket: storage.bucket().to_owned(),
            key: key.to_owned(),
        };
        if AvatarRetirementWorker::perform_later(ctx, retired)
            .await
            .is_err()
        {
            tracing::error!("Avatar upload cleanup could not be queued");
        }
    }
}

pub async fn enqueue_retirement(
    transaction: &sea_orm::DatabaseTransaction,
    bucket: &str,
    key: &str,
) -> Result<(), OperationError> {
    let payload = json!(RetiredAvatar {
        bucket: bucket.to_owned(),
        key: key.to_owned()
    });
    transaction.execute_raw(Statement::from_sql_and_values(
        DbBackend::Postgres,
        "INSERT INTO pg_loco_queue(id,task_data,name,run_at,priority) VALUES($1,$2,$3,clock_timestamp(),$4)",
        [ulid::Ulid::generate().to_string().into(),payload.into(),AvatarRetirementWorker::class_name().into(),0.into()],
    )).await?;
    Ok(())
}

struct ImageWorkers {
    admitted: tokio::sync::Semaphore,
    running: tokio::sync::Semaphore,
}

impl ImageWorkers {
    const fn new(active: usize, waiting: usize) -> Self {
        Self {
            admitted: tokio::sync::Semaphore::const_new(active + waiting),
            running: tokio::sync::Semaphore::const_new(active),
        }
    }

    async fn run<T: Send + 'static>(
        &'static self,
        work: impl FnOnce() -> Result<T, OperationError> + Send + 'static,
    ) -> Result<T, OperationError> {
        let admission = self
            .admitted
            .try_acquire()
            .map_err(|_| OperationError::Unavailable)?;
        let slot = tokio::time::timeout(OPERATION_TIMEOUT, self.running.acquire())
            .await?
            .map_err(|_| OperationError::Unavailable)?;
        tokio::task::spawn_blocking(move || {
            let _permits = (admission, slot);
            work()
        })
        .await
        .map_err(|_| OperationError::Unavailable)?
    }
}

static IMAGE_WORKERS: ImageWorkers = ImageWorkers::new(2, 8);
pub(crate) const PNG_TYPE: &str = "image/png";

pub(crate) async fn for_display(
    bytes: Vec<u8>,
    claimed_type: &str,
) -> Result<Vec<u8>, OperationError> {
    let claimed_type = claimed_type.to_owned();
    IMAGE_WORKERS
        .run(move || normalized_png(&bytes, &claimed_type))
        .await
}

pub(crate) async fn for_upload(
    bytes: bytes::Bytes,
    claimed_type: String,
) -> Result<Image, OperationError> {
    IMAGE_WORKERS
        .run(move || decode(&bytes, &claimed_type))
        .await
}

fn normalized_png(bytes: &[u8], claimed_type: &str) -> Result<Vec<u8>, OperationError> {
    if bytes.is_empty() || bytes.len() > MAX_UPLOAD {
        return Err(validation(
            "avatar",
            "must be a PNG, JPEG or WebP image under 5 MiB",
        ));
    }
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| validation("avatar", "is invalid"))?;
    let expected = match claimed_type {
        "image/png" => ImageFormat::Png,
        "image/jpeg" => ImageFormat::Jpeg,
        "image/webp" => ImageFormat::WebP,
        _ => return Err(validation("avatar", "must be a PNG, JPEG or WebP image")),
    };
    if reader.format() != Some(expected) {
        return Err(validation("avatar", "content type does not match image"));
    }
    let mut limits = Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(128 * 1024 * 1024);
    reader.limits(limits);
    let decoded = reader
        .decode()
        .map_err(|_| validation("avatar", "is invalid"))?;
    let decoded = if decoded.width() > 1024 || decoded.height() > 1024 {
        decoded.resize(1024, 1024, FilterType::Lanczos3)
    } else {
        decoded
    };
    let mut output = Cursor::new(Vec::new());
    decoded
        .write_to(&mut output, ImageFormat::Png)
        .map_err(|_| validation("avatar", "is invalid"))?;
    Ok(output.into_inner())
}

pub fn decode(bytes: &[u8], claimed_type: &str) -> Result<Image, OperationError> {
    let bytes = normalized_png(bytes, claimed_type)?;
    let checksum = STANDARD.encode(Md5::digest(&bytes));
    Ok(Image {
        bytes,
        content_type: PNG_TYPE,
        checksum,
    })
}

pub async fn attachment(
    tenant: &TenantTransaction,
    account_id: i64,
    access: PersonAccess,
) -> Result<Option<Attachment>, OperationError> {
    linked_person(tenant, account_id, access).await?;
    account_attachment(
        tenant.transaction(),
        crate::models::ids::AccountId::from_database(account_id),
    )
    .await
}

#[derive(PartialEq)]
struct PersonPhoto {
    person_id: PersonId,
    owner_id: Option<AccountId>,
    attachment_id: Option<i64>,
    attachment: Attachment,
}

pub(crate) struct BrowserPhoto {
    viewer: membership::Model,
    photo: PersonPhoto,
}

impl BrowserPhoto {
    pub(crate) fn attachment(&self) -> &Attachment {
        &self.photo.attachment
    }

    pub(crate) async fn recheck(
        &self,
        tenant: &TenantTransaction,
        principal: &BrowserPrincipal,
        slug: &str,
    ) -> Result<(), OperationError> {
        let viewer = tenant.membership();
        if viewer.id != self.viewer.id
            || viewer.person_id != self.viewer.person_id
            || viewer.household_id != self.viewer.household_id
            || viewer.role != self.viewer.role
            || viewer.permissions_version != self.viewer.permissions_version
        {
            return Err(OperationError::Forbidden);
        }
        let query = access::person_queries::household_people(tenant.scope())
            .filter(person::Column::Id.eq(self.photo.person_id.get()))
            .filter(principal.live_household(tenant, slug));
        let current = read_photo(tenant, query, OperationError::Forbidden).await?;
        if current.as_ref() != Some(&self.photo) {
            return Err(OperationError::NotFound);
        }
        Ok(())
    }
}

#[derive(sea_orm::FromQueryResult)]
struct PhotoRow {
    #[sea_orm(nested)]
    person: person::Model,
    owner_id: Option<i64>,
    attachment_id: Option<i64>,
    photo_key: Option<String>,
    photo_content_type: Option<String>,
    photo_service: Option<String>,
}

pub(crate) async fn browser_photo(
    tenant: &TenantTransaction,
    principal: &BrowserPrincipal,
    slug: &str,
    person: &str,
) -> Result<BrowserPhoto, OperationError> {
    let query =
        people::selected_query(tenant, person).filter(principal.live_household(tenant, slug));
    let photo = read_photo(tenant, query, OperationError::NotFound)
        .await?
        .ok_or(OperationError::NotFound)?;
    Ok(BrowserPhoto {
        viewer: tenant.membership().clone(),
        photo,
    })
}

pub async fn person_attachment(
    tenant: &TenantTransaction,
    person_id: i64,
) -> Result<Option<Attachment>, OperationError> {
    access::recheck(tenant).await?;
    let query = access::person_queries::household_people(tenant.scope())
        .filter(person::Column::Id.eq(person_id));
    Ok(read_photo(tenant, query, OperationError::Forbidden)
        .await?
        .map(|photo| photo.attachment))
}

async fn read_photo(
    tenant: &TenantTransaction,
    query: sea_orm::Select<person::Entity>,
    missing: OperationError,
) -> Result<Option<PersonPhoto>, OperationError> {
    use active_storage_blob::Column as Blob;
    use sea_orm::sea_query::{Alias, Expr, Func};

    let field = |name: &'static str, column: Blob| {
        Func::coalesce([
            Expr::col((Alias::new("account_avatars"), Alias::new(name))),
            Expr::col(column.as_column_ref()),
        ])
    };
    let row = shell_identity::join_portrait(tenant, query)
        .column_as(account::Column::Id, "owner_id")
        .column_as(active_storage_attachment::Column::Id, "attachment_id")
        .expr_as(field("key", Blob::Key), "photo_key")
        .expr_as(
            field("content_type", Blob::ContentType),
            "photo_content_type",
        )
        .expr_as(field("service_name", Blob::ServiceName), "photo_service")
        .into_model::<PhotoRow>()
        .one(tenant.transaction())
        .await?
        .ok_or(missing)?;
    if !access::can_access_loaded_person(tenant, &row.person, PersonAccess::View).await? {
        return Err(OperationError::Forbidden);
    }
    if !super::avatar_choice::Source::from_code(row.person.avatar_source).shows_photo() {
        return Ok(None);
    }
    if row.photo_key.is_none() && row.attachment_id.is_none() {
        return Ok(None);
    }
    let service_name = row
        .photo_service
        .ok_or_else(|| OperationError::unavailable("invariant"))?;
    require_supported_service(&service_name)?;
    Ok(Some(PersonPhoto {
        person_id: PersonId::from_database(row.person.id),
        owner_id: row.owner_id.map(AccountId::from_database),
        attachment_id: row.attachment_id,
        attachment: Attachment {
            key: row
                .photo_key
                .ok_or_else(|| OperationError::unavailable("invariant"))?,
            content_type: row.photo_content_type.unwrap_or_else(|| "image/png".into()),
            service_name,
        },
    }))
}

pub(crate) async fn account_attachment(
    transaction: &sea_orm::DatabaseTransaction,
    account_id: crate::models::ids::AccountId,
) -> Result<Option<Attachment>, OperationError> {
    let row = transaction
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "SELECT key,content_type,service_name FROM account_avatars WHERE account_id=$1",
            [account_id.get().into()],
        ))
        .await?;
    row.map(|row| {
        let service_name: String = row.try_get("", "service_name")?;
        require_supported_service(&service_name)?;
        Ok(Attachment {
            key: row.try_get("", "key")?,
            content_type: row.try_get("", "content_type")?,
            service_name,
        })
    })
    .transpose()
}

pub(super) fn require_supported_service(service: &str) -> Result<(), OperationError> {
    if matches!(service, "s3" | "s3_with_persistent_mirror") {
        Ok(())
    } else {
        Err(OperationError::unavailable("storage"))
    }
}

async fn lock_account(
    transaction: &sea_orm::DatabaseTransaction,
    account_id: crate::models::ids::AccountId,
) -> Result<(), OperationError> {
    account::Entity::find_by_id(account_id.get())
        .lock(sea_orm::sea_query::LockType::NoKeyUpdate)
        .one(transaction)
        .await?
        .ok_or(OperationError::Unauthenticated)?;
    crate::models::access::verify_account(transaction, account_id.get()).await
}

#[derive(Clone, Copy)]
pub(crate) enum UploadOrigin<'a> {
    Profile,
    AccountApi,
    HouseholdApi(&'a TenantTransaction),
}

async fn audit_account(
    transaction: &sea_orm::DatabaseTransaction,
    account_id: crate::models::ids::AccountId,
    request_id: &str,
    before: bool,
    after: bool,
    source_change: Option<[&'static str; 2]>,
) -> Result<(), OperationError> {
    let mut object = json!({"avatar_attached":before});
    let mut changes = json!({"avatar_attached":[before,after]});
    if let Some(change) = source_change {
        object["avatar_source"] = json!(change[0]);
        changes["avatar_source"] = json!(change);
    }
    version::ActiveModel {
        item_type: Set("Account".into()),
        item_id: Set(account_id.get()),
        event: Set("update".into()),
        object: Set(Some(object.to_string())),
        object_changes: Set(Some(changes.to_string())),
        whodunnit: Set(None),
        request_id: Set(Some(request_id.to_owned())),
        audit_context: Set(json!({"actor_account_id":account_id.get(),"request_id":request_id,"server_trace_id":uuid::Uuid::new_v4().to_string(),"policy_query":"update_own_account_avatar"})),
        created_at: Set(Some(Utc::now().naive_utc())),
        ..Default::default()
    }.insert(transaction).await?;
    Ok(())
}

async fn lock_current(tenant: &TenantTransaction, account_id: i64) -> Result<(), OperationError> {
    let current = linked_person(tenant, account_id, PersonAccess::Manage).await?;
    lock_account(
        tenant.transaction(),
        crate::models::ids::AccountId::from_database(account_id),
    )
    .await?;
    person::Entity::find_by_id(current.id)
        .lock_exclusive()
        .one(tenant.transaction())
        .await?
        .ok_or(OperationError::Forbidden)?;
    linked_person(tenant, account_id, PersonAccess::Manage).await?;
    Ok(())
}

pub async fn replace(
    tenant: &TenantTransaction,
    account_id: i64,
    key: String,
    image: &Image,
    bucket: &str,
) -> Result<Option<String>, OperationError> {
    lock_current(tenant, account_id).await?;
    replace_account_guarded(
        tenant.transaction(),
        crate::models::ids::AccountId::from_database(account_id),
        &tenant.scope().request_id,
        key,
        image,
        bucket,
        UploadOrigin::HouseholdApi(tenant),
    )
    .await
}

pub async fn remove(
    tenant: &TenantTransaction,
    account_id: i64,
    bucket: &str,
) -> Result<Option<String>, OperationError> {
    lock_current(tenant, account_id).await?;
    remove_account_guarded(
        tenant.transaction(),
        crate::models::ids::AccountId::from_database(account_id),
        &tenant.scope().request_id,
        bucket,
        Some(tenant),
    )
    .await
}

pub(crate) async fn replace_account(
    transaction: &sea_orm::DatabaseTransaction,
    account_id: crate::models::ids::AccountId,
    request_id: &str,
    key: String,
    image: &Image,
    bucket: &str,
    origin: UploadOrigin<'_>,
) -> Result<Option<String>, OperationError> {
    replace_account_guarded(
        transaction,
        account_id,
        request_id,
        key,
        image,
        bucket,
        origin,
    )
    .await
}

async fn recheck_household(
    household: Option<&TenantTransaction>,
    account_id: crate::models::ids::AccountId,
) -> Result<(), OperationError> {
    if let Some(tenant) = household {
        linked_person(tenant, account_id.get(), PersonAccess::Manage).await?;
    }
    Ok(())
}

async fn replace_account_guarded(
    transaction: &sea_orm::DatabaseTransaction,
    account_id: crate::models::ids::AccountId,
    request_id: &str,
    key: String,
    image: &Image,
    bucket: &str,
    origin: UploadOrigin<'_>,
) -> Result<Option<String>, OperationError> {
    lock_account(transaction, account_id).await?;
    let source_change = if matches!(origin, UploadOrigin::Profile) {
        None
    } else {
        super::avatar_choice::apply_api_display_change(
            transaction,
            account_id,
            super::avatar_choice::ApiDisplayChange::Upload,
        )
        .await?
    };
    let previous = account_attachment(transaction, account_id).await?;
    let mut keys = vec![key.as_str()];
    if let Some(old) = &previous {
        keys.push(&old.key);
    }
    keys.sort_unstable();
    keys.dedup();
    for key in keys {
        lock_avatar_key(transaction, key).await?;
    }
    if let UploadOrigin::HouseholdApi(tenant) = origin {
        recheck_household(Some(tenant), account_id).await?;
    }
    transaction.execute_raw(Statement::from_sql_and_values(DbBackend::Postgres,
        "INSERT INTO account_avatars(account_id,key,content_type,service_name,byte_size,checksum) VALUES($1,$2,$3,'s3',$4,$5) ON CONFLICT(account_id) DO UPDATE SET key=EXCLUDED.key,content_type=EXCLUDED.content_type,service_name=EXCLUDED.service_name,byte_size=EXCLUDED.byte_size,checksum=EXCLUDED.checksum,updated_at=clock_timestamp()",
        [account_id.get().into(),key.into(),image.content_type.into(),(image.bytes.len() as i64).into(),image.checksum.clone().into()]
    )).await?;
    audit_account(
        transaction,
        account_id,
        request_id,
        previous.is_some(),
        true,
        source_change,
    )
    .await?;
    if let Some(old) = &previous {
        enqueue_retirement(transaction, bucket, &old.key).await?;
    }
    Ok(previous.map(|old| old.key))
}

pub(crate) async fn remove_account(
    transaction: &sea_orm::DatabaseTransaction,
    account_id: crate::models::ids::AccountId,
    request_id: &str,
    bucket: &str,
) -> Result<Option<String>, OperationError> {
    remove_account_guarded(transaction, account_id, request_id, bucket, None).await
}

async fn remove_account_guarded(
    transaction: &sea_orm::DatabaseTransaction,
    account_id: crate::models::ids::AccountId,
    request_id: &str,
    bucket: &str,
    household: Option<&TenantTransaction>,
) -> Result<Option<String>, OperationError> {
    lock_account(transaction, account_id).await?;
    let previous = account_attachment(transaction, account_id).await?;
    if let Some(old) = &previous {
        lock_avatar_key(transaction, &old.key).await?;
    }
    recheck_household(household, account_id).await?;
    if let Some(old) = &previous {
        transaction
            .execute_raw(Statement::from_sql_and_values(
                DbBackend::Postgres,
                "DELETE FROM account_avatars WHERE account_id=$1",
                [account_id.get().into()],
            ))
            .await?;
        audit_account(transaction, account_id, request_id, true, false, None).await?;
        enqueue_retirement(transaction, bucket, &old.key).await?;
    }
    Ok(previous.map(|old| old.key))
}

#[cfg(test)]
mod bounded_read_tests {
    use super::*;
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[tokio::test]
    async fn avatar_read_stops_an_oversized_stream_before_consuming_it() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let sent = Arc::new(AtomicUsize::new(0));
        let observed = sent.clone();
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut request = Vec::new();
            while !request.ends_with(b"\r\n\r\n") {
                request.push(socket.read_u8().await.unwrap());
            }
            socket.write_all(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nContent-Type: image/png\r\nConnection: close\r\n\r\n").await.unwrap();
            let chunk = vec![0_u8; 65536];
            for _ in 0..1024 {
                if socket.write_all(b"10000\r\n").await.is_err()
                    || socket.write_all(&chunk).await.is_err()
                    || socket.write_all(b"\r\n").await.is_err()
                {
                    return;
                }
                sent.fetch_add(1, Ordering::SeqCst);
            }
            let _ = socket.write_all(b"0\r\n\r\n").await;
        });
        opendal::install_default();
        let operator = opendal::Operator::new(
            opendal::services::S3::default()
                .bucket("synthetic")
                .endpoint(&format!("http://{address}"))
                .region("us-east-1")
                .access_key_id("synthetic")
                .secret_access_key("synthetic"),
        )
        .unwrap();
        let storage = Storage {
            operator,
            bucket: "synthetic".into(),
        };
        assert!(storage.get("oversized").await.is_err());
        let consumed = observed.load(Ordering::SeqCst);
        assert!(consumed > 0, "Avatar read never reached the stream");
        assert!(
            consumed < 512,
            "Oversized avatar response was consumed in full"
        );
        server.abort();
    }
}

#[cfg(test)]
mod processing_tests {
    use super::*;

    #[tokio::test]
    async fn image_work_leaves_the_request_worker() {
        let request = std::thread::current().id();
        let worker = IMAGE_WORKERS
            .run(|| Ok(std::thread::current().id()))
            .await
            .unwrap();
        assert_ne!(request, worker);
    }

    #[tokio::test]
    async fn cancelled_request_holds_capacity_until_the_image_worker_exits() {
        static WORKERS: ImageWorkers = ImageWorkers::new(1, 0);
        let (started, ready) = tokio::sync::oneshot::channel();
        let (release, finish) = std::sync::mpsc::channel();
        let job = tokio::spawn(WORKERS.run(move || {
            started.send(()).unwrap();
            finish.recv_timeout(Duration::from_secs(5)).unwrap();
            Ok(())
        }));
        ready.await.unwrap();
        job.abort();
        assert!(job.await.unwrap_err().is_cancelled());
        assert_eq!(
            WORKERS.run(|| Ok(1)).await,
            Err(OperationError::Unavailable)
        );
        release.send(()).unwrap();
        tokio::time::timeout(Duration::from_secs(5), async {
            let permit = WORKERS.admitted.acquire().await.unwrap();
            drop(permit);
        })
        .await
        .unwrap();
        assert_eq!(WORKERS.run(|| Ok(2)).await, Ok(2));
    }
}
