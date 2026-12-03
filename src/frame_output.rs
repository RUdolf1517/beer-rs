use std::io::{self, Write};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::time::Duration;

use crate::renderer::Renderer;

struct OutputRequest {
    buffer: Vec<u8>,
    updates_grid: bool,
}

struct CompletedFrame {
    request: OutputRequest,
    result: io::Result<()>,
    #[cfg(windows)]
    size: Option<(u16, u16)>,
}

pub struct FrameWriter {
    pending: Option<Sender<OutputRequest>>,
    completed: Receiver<CompletedFrame>,
    finished: Receiver<()>,
    buffer: Option<Vec<u8>>,
    #[cfg(windows)]
    size: Option<(u16, u16)>,
}

impl FrameWriter {
    pub fn new(closing: &'static [u8]) -> io::Result<Self> {
        let (pending, frames) = mpsc::channel::<OutputRequest>();
        let (replies, completed) = mpsc::channel();
        let (done, finished) = mpsc::channel();

        std::thread::Builder::new()
            .name("beer-output".into())
            .spawn(move || {
                let mut output = io::stdout().lock();
                while let Ok(request) = frames.recv() {
                    let result = output
                        .write_all(&request.buffer)
                        .and_then(|()| output.flush());
                    let failed = result.is_err();
                    let completed = CompletedFrame {
                        request,
                        result,
                        // ConPTY can block size queries while a window is being moved.
                        #[cfg(windows)]
                        size: if failed {
                            None
                        } else {
                            crossterm::terminal::size().ok()
                        },
                    };
                    if replies.send(completed).is_err() || failed {
                        break;
                    }
                }
                let _ = output.write_all(closing).and_then(|()| output.flush());
                let _ = done.send(());
            })?;

        Ok(Self {
            pending: Some(pending),
            completed,
            finished,
            buffer: Some(Vec::new()),
            #[cfg(windows)]
            size: None,
        })
    }

    pub fn ready(&mut self, renderer: &mut Renderer) -> io::Result<bool> {
        if self.buffer.is_some() {
            return Ok(true);
        }
        match self.completed.try_recv() {
            Ok(frame) => {
                frame.result?;
                if frame.request.updates_grid {
                    renderer.frame_presented();
                }
                self.buffer = Some(frame.request.buffer);
                #[cfg(windows)]
                if let Some(size) = frame.size {
                    self.size = Some(size);
                }
                Ok(true)
            }
            Err(TryRecvError::Empty) => Ok(false),
            Err(TryRecvError::Disconnected) => Err(writer_closed()),
        }
    }

    #[cfg(windows)]
    pub fn size(&self) -> Option<(u16, u16)> {
        self.size
    }

    pub fn present(&mut self, frame: Option<&[u8]>, query_position: bool) -> io::Result<()> {
        // The buffer stays with the writer until the terminal accepts this frame.
        let mut buffer = self.buffer.take().expect("frame writer is ready");
        buffer.clear();
        if let Some(frame) = frame {
            buffer.extend_from_slice(frame);
        }
        if query_position {
            buffer.extend_from_slice(b"\x1b[13t");
        }
        self.pending
            .as_ref()
            .unwrap()
            .send(OutputRequest {
                buffer,
                updates_grid: frame.is_some(),
            })
            .map_err(|_| writer_closed())
    }
}

impl Drop for FrameWriter {
    fn drop(&mut self) {
        drop(self.pending.take());
        // A terminal that stopped reading can also block the final escape sequences.
        let _ = self.finished.recv_timeout(Duration::from_millis(150));
    }
}

fn writer_closed() -> io::Error {
    io::Error::new(
        io::ErrorKind::BrokenPipe,
        "terminal frame writer disconnected",
    )
}
