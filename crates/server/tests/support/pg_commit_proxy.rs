//! 로컬 fixture의 COMMIT은 PostgreSQL에 전달하고 성공 응답만 끊는 검사 전용 proxy다.
use std::io;
use std::net::SocketAddr;
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;

pub struct CommitAckProxy {
    pub address: SocketAddr,
    armed: Arc<AtomicBool>,
    dropped: Arc<AtomicUsize>,
    task: JoinHandle<()>,
}
impl CommitAckProxy {
    pub async fn start(target: SocketAddr, marker: Vec<u8>) -> Self {
        assert!(target.ip().is_loopback() && target.port() == 15441);
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let armed = Arc::new(AtomicBool::new(false));
        let dropped = Arc::new(AtomicUsize::new(0));
        let armed_loop = armed.clone();
        let dropped_loop = dropped.clone();
        let task = tokio::spawn(async move {
            while let Ok((client, _)) = listener.accept().await {
                let armed = armed_loop.clone();
                let dropped = dropped_loop.clone();
                let marker = marker.clone();
                tokio::spawn(async move {
                    let _ = relay(client, target, armed, dropped, marker).await;
                });
            }
        });
        Self {
            address,
            armed,
            dropped,
            task,
        }
    }
    pub fn drop_next_matching_commit(&self) {
        self.armed.store(true, Ordering::SeqCst);
    }
    pub fn dropped_commits(&self) -> usize {
        self.dropped.load(Ordering::SeqCst)
    }
}
impl Drop for CommitAckProxy {
    fn drop(&mut self) {
        self.task.abort();
    }
}

async fn packet<R: AsyncRead + Unpin>(reader: &mut R) -> io::Result<(u8, Vec<u8>)> {
    let tag = reader.read_u8().await?;
    let length = reader.read_u32().await?;
    if !(4..=5 * 1024 * 1024).contains(&length) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid fixture packet length",
        ));
    }
    let mut payload = vec![0; length as usize - 4];
    reader.read_exact(&mut payload).await?;
    Ok((tag, payload))
}
async fn send<W: AsyncWrite + Unpin>(writer: &mut W, tag: u8, payload: &[u8]) -> io::Result<()> {
    writer.write_u8(tag).await?;
    writer.write_u32(payload.len() as u32 + 4).await?;
    writer.write_all(payload).await?;
    writer.flush().await
}
async fn relay(
    client: TcpStream,
    target: SocketAddr,
    armed: Arc<AtomicBool>,
    dropped: Arc<AtomicUsize>,
    marker: Vec<u8>,
) -> io::Result<()> {
    let database = TcpStream::connect(target).await?;
    client.set_nodelay(true)?;
    database.set_nodelay(true)?;
    let (mut client_read, mut client_write) = client.into_split();
    let (mut database_read, mut database_write) = database.into_split();
    // TLS disable은 이 loopback fixture의 접속 URL에서만 설정한다. 인증 packet은 출력하지 않는다.
    let startup_length = client_read.read_u32().await?;
    if !(8..=65536).contains(&startup_length) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid fixture startup",
        ));
    }
    let mut startup = vec![0; startup_length as usize - 4];
    client_read.read_exact(&mut startup).await?;
    database_write.write_u32(startup_length).await?;
    database_write.write_all(&startup).await?;
    database_write.flush().await?;
    let cutoff = Arc::new(AtomicBool::new(false));
    let cutoff_read = cutoff.clone();
    let frontend = async {
        let mut matched = false;
        loop {
            let (tag, payload) = packet(&mut client_read).await?;
            if !marker.is_empty() && payload.windows(marker.len()).any(|window| window == marker) {
                matched = true;
            }
            let commit = tag == b'Q'
                && payload
                    .strip_suffix(&[0])
                    .unwrap_or(&payload)
                    .eq_ignore_ascii_case(b"COMMIT");
            if commit
                && matched
                && armed
                    .compare_exchange(true, false, Ordering::SeqCst, Ordering::SeqCst)
                    .is_ok()
            {
                cutoff.store(true, Ordering::SeqCst);
            }
            send(&mut database_write, tag, &payload).await?;
            if commit {
                matched = false;
            }
        }
        #[allow(unreachable_code)]
        Ok::<(), io::Error>(())
    };
    let backend = async {
        loop {
            let (tag, payload) = packet(&mut database_read).await?;
            // CommandComplete(COMMIT)를 받았으므로 DB commit은 끝났다. 이 응답은 client에 주지 않는다.
            if tag == b'C' && payload == b"COMMIT\0" && cutoff_read.load(Ordering::SeqCst) {
                dropped.fetch_add(1, Ordering::SeqCst);
                client_write.shutdown().await?;
                return Ok::<(), io::Error>(());
            }
            send(&mut client_write, tag, &payload).await?;
        }
    };
    tokio::select! { result=frontend=>result, result=backend=>result }
}
