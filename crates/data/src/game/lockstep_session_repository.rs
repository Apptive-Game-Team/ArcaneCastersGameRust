//! 초기 상태·확정 입력과 종료 알림을 프로세스 수명 밖에 보존한다.
use crate::error::{DataError, DataResult};
use sqlx::{Postgres, Row, Transaction};

#[derive(Debug)]
pub struct DurableSession {
    pub session_id: String,
    pub placement_instance_id: String,
    pub start_json: String,
    pub creation_json: Option<String>,
    pub state_json: String,
    pub revision: i64,
    pub age_millis: i64,
    pub frames: Vec<String>,
    pub completed: bool,
}

fn rejected(message: &str) -> DataError {
    DataError::InvalidArgument(message.into())
}

pub async fn acquire(pool: &crate::PgPool, owner: &str, token: &str) -> DataResult<bool> {
    Ok(sqlx::query("INSERT INTO lockstep_server_leases(owner_key,lease_token,lease_until)
        VALUES($1,$2,clock_timestamp()+interval '10 seconds') ON CONFLICT(owner_key) DO UPDATE
        SET lease_token=$2,lease_until=clock_timestamp()+interval '10 seconds'
        WHERE lockstep_server_leases.lease_until <= clock_timestamp() OR lockstep_server_leases.lease_token=$2")
        .bind(owner).bind(token).execute(pool).await?.rows_affected()==1)
}

/// 기존 프로세스는 살아 있는 자기 lease만 연장한다. 만료 뒤 재취득하면 오래된 메모리를 재사용하게 된다.
pub async fn renew(pool: &crate::PgPool, owner: &str, token: &str) -> DataResult<bool> {
    Ok(sqlx::query(
        "UPDATE lockstep_server_leases SET lease_until=clock_timestamp()+interval '10 seconds'
        WHERE owner_key=$1 AND lease_token=$2 AND lease_until>clock_timestamp()",
    )
    .bind(owner)
    .bind(token)
    .execute(pool)
    .await?
    .rows_affected()
        == 1)
}

pub async fn fence(tx: &mut Transaction<'_, Postgres>, owner: &str, token: &str) -> DataResult<()> {
    let valid: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM lockstep_server_leases
        WHERE owner_key=$1 AND lease_token=$2 AND lease_until>clock_timestamp() FOR SHARE)",
    )
    .bind(owner)
    .bind(token)
    .fetch_one(&mut **tx)
    .await?;
    if !valid {
        return Err(rejected("lockstep server lease lost"));
    }
    Ok(())
}

pub struct NewSession<'a> {
    pub instance: &'a str,
    pub session_id: &'a str,
    pub attempt: Option<&'a str>,
    pub start: &'a str,
    pub creation: Option<&'a str>,
    pub state: &'a str,
}

pub async fn create(
    pool: &crate::PgPool,
    owner: &str,
    token: &str,
    record: NewSession<'_>,
) -> DataResult<()> {
    let NewSession {
        instance,
        session_id,
        attempt,
        start,
        creation,
        state,
    } = record;
    let mut tx = pool.begin().await?;
    fence(&mut tx, owner, token).await?;
    sqlx::query("INSERT INTO lockstep_sessions(session_id,owner_key,placement_instance_id,attempt_id,start_json,creation_json,state_json)
        VALUES($1,$2,$3,$4,$5::jsonb,$6::jsonb,$7::jsonb) ON CONFLICT(session_id) DO NOTHING")
        .bind(session_id).bind(owner).bind(instance).bind(attempt).bind(start).bind(creation).bind(state)
        .execute(&mut *tx).await?;
    let same:bool=sqlx::query_scalar("SELECT owner_key=$2 AND start_json=$3::jsonb AND creation_json IS NOT DISTINCT FROM $4::jsonb
        FROM lockstep_sessions WHERE session_id=$1")
        .bind(session_id).bind(owner).bind(start).bind(creation).fetch_one(&mut *tx).await?;
    if !same {
        return Err(rejected("conflicting durable session"));
    }
    tx.commit().await?;
    Ok(())
}

pub async fn save(
    pool: &crate::PgPool,
    owner: &str,
    token: &str,
    id: &str,
    revision: i64,
    state: &str,
    frame: Option<(u32, &str)>,
) -> DataResult<i64> {
    let mut tx = pool.begin().await?;
    fence(&mut tx, owner, token).await?;
    let row = sqlx::query(
        "SELECT revision,state_json=$3::jsonb AS same FROM lockstep_sessions
        WHERE session_id=$1 AND owner_key=$2 AND expires_at>clock_timestamp() FOR UPDATE",
    )
    .bind(id)
    .bind(owner)
    .bind(state)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| rejected("durable session expired"))?;
    let actual: i64 = row.try_get("revision")?;
    if actual != revision && !(actual == revision + 1 && row.try_get::<bool, _>("same")?) {
        return Err(rejected("stale durable session revision"));
    }
    if let Some((tick, payload)) = frame {
        let next: i32 = sqlx::query_scalar(
            "SELECT COALESCE(max(tick)+1,0) FROM lockstep_frames WHERE session_id=$1",
        )
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
        if next == tick as i32 {
            sqlx::query(
                "INSERT INTO lockstep_frames(session_id,tick,frame_json) VALUES($1,$2,$3::jsonb)",
            )
            .bind(id)
            .bind(tick as i32)
            .bind(payload)
            .execute(&mut *tx)
            .await?;
        } else {
            let same:bool=sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM lockstep_frames WHERE session_id=$1 AND tick=$2 AND frame_json=$3::jsonb)")
                .bind(id).bind(tick as i32).bind(payload).fetch_one(&mut *tx).await?;
            if !same {
                return Err(rejected("conflicting or nonconsecutive durable frame"));
            }
        }
    }
    if actual == revision {
        sqlx::query("UPDATE lockstep_sessions SET state_json=$2::jsonb,revision=revision+1,updated_at=clock_timestamp() WHERE session_id=$1")
            .bind(id).bind(state).execute(&mut *tx).await?;
    }
    tx.commit().await?;
    Ok(revision + 1)
}

pub async fn load(
    pool: &crate::PgPool,
    owner: &str,
    token: &str,
) -> DataResult<Vec<DurableSession>> {
    let mut tx = pool.begin().await?;
    fence(&mut tx, owner, token).await?;
    let rows=sqlx::query("SELECT session_id,placement_instance_id,start_json::text,creation_json::text,state_json::text,revision,
        (EXTRACT(EPOCH FROM(clock_timestamp()-created_at))*1000)::bigint AS age_millis,
        EXISTS(SELECT 1 FROM lockstep_completed_results c WHERE c.session_id=lockstep_sessions.session_id) AS completed
        FROM lockstep_sessions WHERE owner_key=$1 AND expires_at>clock_timestamp() ORDER BY created_at LIMIT 64")
        .bind(owner).fetch_all(&mut *tx).await?;
    let mut sessions = Vec::new();
    for row in rows {
        let id: String = row.try_get("session_id")?;
        let frames: Vec<String> = sqlx::query_scalar(
            "SELECT frame_json::text FROM lockstep_frames WHERE session_id=$1 ORDER BY tick",
        )
        .bind(&id)
        .fetch_all(&mut *tx)
        .await?;
        sessions.push(DurableSession {
            session_id: id,
            placement_instance_id: row.try_get("placement_instance_id")?,
            start_json: row.try_get("start_json")?,
            creation_json: row.try_get("creation_json")?,
            state_json: row.try_get("state_json")?,
            revision: row.try_get("revision")?,
            age_millis: row.try_get("age_millis")?,
            frames,
            completed: row.try_get("completed")?,
        });
    }
    tx.commit().await?;
    Ok(sessions)
}

pub async fn enqueue_end(tx: &mut Transaction<'_, Postgres>, id: &str) -> DataResult<bool> {
    let inserted = sqlx::query(
        "INSERT INTO lockstep_end_outbox(session_id,owner_key,instance_id)
        SELECT session_id,owner_key,placement_instance_id FROM lockstep_sessions WHERE session_id=$1
        ON CONFLICT(session_id) DO NOTHING",
    )
    .bind(id)
    .execute(&mut **tx)
    .await?;
    Ok(inserted.rows_affected() == 1)
}

pub async fn claim_end(
    pool: &crate::PgPool,
    owner: &str,
    token: &str,
) -> DataResult<Option<(String, String)>> {
    let row=sqlx::query("UPDATE lockstep_end_outbox SET lease_token=$2,lease_until=clock_timestamp()+interval '15 seconds',attempts=attempts+1
        WHERE session_id=(SELECT session_id FROM lockstep_end_outbox WHERE owner_key=$1 AND delivered_at IS NULL
        AND next_attempt_at<=clock_timestamp() AND (lease_until IS NULL OR lease_until<=clock_timestamp())
        ORDER BY created_at FOR UPDATE SKIP LOCKED LIMIT 1) RETURNING session_id,instance_id")
        .bind(owner).bind(token).fetch_optional(pool).await?;
    row.map(|r| Ok((r.try_get("session_id")?, r.try_get("instance_id")?)))
        .transpose()
}

pub async fn finish_end(
    pool: &crate::PgPool,
    id: &str,
    token: &str,
    delivered: bool,
) -> DataResult<()> {
    sqlx::query("UPDATE lockstep_end_outbox SET delivered_at=CASE WHEN $3 THEN clock_timestamp() ELSE NULL END,
        lease_token=NULL,lease_until=NULL,next_attempt_at=clock_timestamp()+interval '2 seconds'
        WHERE session_id=$1 AND lease_token=$2 AND delivered_at IS NULL")
        .bind(id).bind(token).bind(delivered).execute(pool).await?;
    Ok(())
}

/// 보상 transaction에서 내구 로그의 종단/프레임/초기 상태를 다시 확인한다.
pub async fn replay_checkpoints(
    tx: &mut Transaction<'_, Postgres>,
    owner: &str,
    session_id: &str,
    initial_hash: &str,
    frames: u32,
) -> DataResult<String> {
    let durable = sqlx::query(
        "SELECT state_json->>'ended' AS ended, (state_json->'checkpoints')::text AS checkpoints, start_json->>'initialHash' AS initial_hash,
        (SELECT count(*) FROM lockstep_frames f WHERE f.session_id=s.session_id) AS frames
        FROM lockstep_sessions s WHERE session_id=$1 AND owner_key=$2 FOR UPDATE",
    )
    .bind(session_id)
    .bind(owner)
    .fetch_optional(&mut **tx)
    .await?
    .ok_or_else(|| rejected("missing durable battle"))?;
    if durable.try_get::<Option<String>, _>("ended")?.is_some()
        || durable.try_get::<String, _>("initial_hash")? != initial_hash
        || durable.try_get::<i64, _>("frames")? != i64::from(frames)
    {
        return Err(rejected("stale or terminated durable battle"));
    }
    Ok(durable.try_get("checkpoints")?)
}

/// 재시작 인스턴스도 없는 세션과 비참가자를 쓰기 lease 취득 전에 구분한다.
pub async fn exists_for_member(
    pool: &crate::PgPool,
    session_id: &str,
    member_id: i64,
) -> DataResult<bool> {
    Ok(sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM lockstep_sessions WHERE session_id=$1 AND $2>0
        AND start_json->'participants' @> jsonb_build_array($2::bigint) AND expires_at>clock_timestamp())")
        .bind(session_id).bind(member_id).fetch_one(pool).await?)
}
