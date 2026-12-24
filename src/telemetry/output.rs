use std::{
    io::Write,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};
use tokio::sync::{OwnedSemaphorePermit, Semaphore, mpsc, oneshot};

enum Message {
    Line(String, OwnedSemaphorePermit),
    Drain(oneshot::Sender<()>),
}

#[derive(Clone)]
pub(super) struct Output {
    tx: mpsc::Sender<Message>,
    bytes: Arc<Semaphore>,
    failures: Arc<AtomicU64>,
}

impl Output {
    pub(super) fn start(mut writer: impl Write + Send + 'static) -> std::io::Result<Self> {
        let (tx, mut rx) = mpsc::channel(1024);
        let failures = Arc::new(AtomicU64::new(0));
        let errors = failures.clone();
        std::thread::Builder::new()
            .name("json-output".into())
            .spawn(move || {
                let mut repair = false;
                while let Some(message) = rx.blocking_recv() {
                    let result = match message {
                        Message::Line(line, _permit) => {
                            let prefix = if repair {
                                writer.write_all(b"\n")
                            } else {
                                Ok(())
                            };
                            let written = prefix.and_then(|()| writer.write_all(line.as_bytes()));
                            repair = written.is_err();
                            written.and_then(|()| writer.flush())
                        }
                        Message::Drain(done) => {
                            let _ = done.send(());
                            continue;
                        }
                    };
                    if result.is_err() {
                        errors.fetch_add(1, Ordering::Relaxed);
                    }
                }
            })?;
        Ok(Self {
            tx,
            bytes: Arc::new(Semaphore::new(8 * 1024 * 1024)),
            failures,
        })
    }

    pub(super) fn submit(&self, line: String) {
        let queued = u32::try_from(line.capacity())
            .ok()
            .and_then(|size| self.bytes.clone().try_acquire_many_owned(size).ok())
            .is_some_and(|permit| self.tx.try_send(Message::Line(line, permit)).is_ok());
        if !queued {
            self.failures.fetch_add(1, Ordering::Relaxed);
        }
    }

    pub(super) fn failures(&self) -> u64 {
        self.failures.load(Ordering::Relaxed)
    }

    pub(super) async fn drain(&self) {
        let _ = tokio::time::timeout(Duration::from_secs(2), async {
            let (done, completed) = oneshot::channel();
            if self.tx.send(Message::Drain(done)).await.is_ok() {
                let _ = completed.await;
            }
        })
        .await;
    }
}
