//! 서버가 보관한 로그를 공통 C# 시뮬레이션으로 재생한다. 결과 저장은 호출자가 담당한다.

use std::collections::HashSet;
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::Semaphore;

use crate::lockstep::{ConfirmedFrame, SIMULATION_VERSION, SessionStart};

static RUNNING: Semaphore = Semaphore::const_new(2);

#[derive(Debug, Deserialize, Serialize, PartialEq, Eq)]
pub enum VerifiedLoser {
    LeftPlayer,
    RightPlayer,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct VerifiedMagicUse {
    pub user_id: i64,
    pub magic_id: i64,
    pub count: u32,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct VerifiedBattle {
    // 외부 검증기 응답 대신 서버가 실제 전달한 확정 로그에서 계산한다.
    #[serde(skip)]
    pub confirmed_input_hash: String,
    pub schema_version: u32,
    pub session_id: String,
    pub simulation_version: String,
    pub initial_hash: String,
    pub frames: u32,
    pub loser: Option<VerifiedLoser>,
    pub left_hp: i32,
    pub right_hp: i32,
    pub magics: Vec<VerifiedMagicUse>,
}

impl VerifiedBattle {
    pub fn statistics(
        &self,
        start: &SessionStart,
        elapsed: Duration,
    ) -> Result<ac_data::statistic::game_result::GameResult, VerifyError> {
        use ac_data::statistic::game_result::{
            GameOutcome, GameResult, SessionType, StatisticDeck, StatisticMagic,
        };
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct InitialDecks {
            session_type: String,
            left_deck: Vec<i64>,
            right_deck: Vec<i64>,
        }
        if self.session_id != start.session_id
            || self.initial_hash != start.initial_hash
            || self.simulation_version != start.simulation_version
        {
            return Err(VerifyError::InvalidReplay);
        }
        let initial: InitialDecks = serde_json::from_str(&start.initial_state_json)
            .map_err(|_| VerifyError::InvalidReplay)?;
        let session_type = match initial.session_type.as_str() {
            "PVP" => SessionType::Pvp,
            "Practice" => SessionType::Practice,
            "PVE" => SessionType::Pve,
            _ => return Err(VerifyError::InvalidReplay),
        };
        let mut decks: Vec<StatisticDeck> = Vec::new();
        for (slot, cards) in [initial.left_deck, initial.right_deck]
            .into_iter()
            .enumerate()
        {
            for magic_id in cards {
                let user_id = start.participants[slot];
                if let Some(row) = decks
                    .iter_mut()
                    .find(|row| row.user_id == user_id && row.magic_id == magic_id)
                {
                    row.count += 1;
                } else {
                    decks.push(StatisticDeck {
                        magic_id,
                        user_id,
                        count: 1,
                    });
                }
            }
        }
        let (win_user_id, loss_user_id) = match self.loser {
            Some(VerifiedLoser::LeftPlayer) => {
                (Some(start.participants[1]), Some(start.participants[0]))
            }
            Some(VerifiedLoser::RightPlayer) => {
                (Some(start.participants[0]), Some(start.participants[1]))
            }
            None => (None, None),
        };
        Ok(GameResult {
            session_type,
            outcome: if self.loser.is_some() {
                GameOutcome::Win
            } else {
                GameOutcome::Draw
            },
            win_user_id,
            loss_user_id,
            duration_seconds: i64::try_from(elapsed.as_secs())
                .map_err(|_| VerifyError::InvalidReplay)?,
            decks,
            magics: self
                .magics
                .iter()
                .map(|row| StatisticMagic {
                    user_id: row.user_id,
                    magic_id: row.magic_id,
                    count: row.count as i32,
                })
                .collect(),
            // 재생 프로세스의 CPU 시간을 실제 네트워크 경기의 프레임 지연으로 기록하지 않는다.
            update_times: Vec::new(),
        })
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum VerifyError {
    Busy,
    InvalidReplay,
    Unavailable,
    Timeout,
    Rejected,
}

pub async fn verify(
    verifier_dll: &Path,
    start: &SessionStart,
    frames: &[ConfirmedFrame],
) -> Result<VerifiedBattle, VerifyError> {
    verify_with_checkpoints(verifier_dll, start, frames, &[]).await
}

pub async fn verify_with_checkpoints(
    verifier_dll: &Path,
    start: &SessionStart,
    frames: &[ConfirmedFrame],
    checkpoints: &[crate::lockstep_checkpoint::StateCheckpoint],
) -> Result<VerifiedBattle, VerifyError> {
    if start.state_hash_version.is_some_and(|version| version != 1)
        || (start.state_hash_version.is_some()
            && (checkpoints.len() != frames.len()
                || checkpoints.iter().enumerate().any(|(tick, checkpoint)| {
                    checkpoint.tick as usize != tick
                        || checkpoint.hash.len() != 64
                        || !checkpoint
                            .hash
                            .bytes()
                            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
                })))
        || (start.state_hash_version.is_none() && !checkpoints.is_empty())
    {
        return Err(VerifyError::InvalidReplay);
    }
    if frames.is_empty()
        || frames.len() > 12_000
        || !matches!(
            start.simulation_version.as_str(),
            SIMULATION_VERSION | crate::lockstep_model::SIMULATION_VERSION_MODEL
        )
    {
        return Err(VerifyError::InvalidReplay);
    }
    for (tick, frame) in frames.iter().enumerate() {
        if frame.tick as usize != tick || frame.session_id != start.session_id {
            return Err(VerifyError::InvalidReplay);
        }
    }
    let payload = serde_json::to_vec(
        &serde_json::json!({"start":start,"frames":frames,"checkpoints":checkpoints}),
    )
    .map_err(|_| VerifyError::InvalidReplay)?;
    if payload.len() > 5 * 1024 * 1024 {
        return Err(VerifyError::InvalidReplay);
    }
    let _permit = RUNNING.try_acquire().map_err(|_| VerifyError::Busy)?;
    let mut child = tokio::process::Command::new("dotnet")
        .arg(verifier_dll)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(|_| VerifyError::Unavailable)?;
    let mut stdin = child.stdin.take().ok_or(VerifyError::Unavailable)?;
    let mut stdout = child
        .stdout
        .take()
        .ok_or(VerifyError::Unavailable)?
        .take(8193);
    let run = async {
        let write = async {
            stdin.write_all(&payload).await?;
            drop(stdin);
            Ok::<_, std::io::Error>(())
        };
        let read = async {
            let mut bytes = Vec::new();
            stdout.read_to_end(&mut bytes).await?;
            Ok::<_, std::io::Error>(bytes)
        };
        tokio::try_join!(write, read, child.wait())
    };
    let (_, bytes, status) = tokio::time::timeout(Duration::from_secs(30), run)
        .await
        .map_err(|_| VerifyError::Timeout)?
        .map_err(|_| VerifyError::Unavailable)?;
    if !status.success() || bytes.len() > 8192 {
        return Err(VerifyError::Rejected);
    }
    let mut result: VerifiedBattle =
        serde_json::from_slice(&bytes).map_err(|_| VerifyError::Rejected)?;
    if result.schema_version != 1
        || result.session_id != start.session_id
        || result.simulation_version != start.simulation_version
        || result.initial_hash != start.initial_hash
        || result.frames as usize != frames.len()
    {
        return Err(VerifyError::Rejected);
    }
    let mut magic_keys = HashSet::new();
    for row in &result.magics {
        if !start.participants.contains(&row.user_id)
            || row.magic_id <= 0
            || row.count == 0
            || row.count > 12_000 * 32
            || !magic_keys.insert((row.user_id, row.magic_id))
        {
            return Err(VerifyError::Rejected);
        }
    }
    result.confirmed_input_hash = format!(
        "{:x}",
        Sha256::digest(serde_json::to_vec(frames).map_err(|_| VerifyError::InvalidReplay)?)
    );
    Ok(result)
}
