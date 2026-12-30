//! Opt-in screenshot endpoint for Unix development builds.

use std::{
    fs::Permissions,
    os::unix::fs::PermissionsExt,
    sync::{Arc, Weak},
    time::Duration,
};

use anyhow::Context as _;
use eframe::egui::{self, ColorImage, ScreenshotCallback, ViewportCommand, ViewportId};
use image::{ExtendedColorType, ImageEncoder, codecs::png::PngEncoder};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{UnixListener, UnixStream},
    runtime::Handle,
    sync::{mpsc, oneshot},
    task::JoinHandle,
    time::timeout,
};

const IO_TIMEOUT: Duration = Duration::from_secs(5);
const FRAME_TIMEOUT: Duration = Duration::from_secs(5);
const MAX_HEADER_BYTES: usize = 4096;
const MAX_PIXELS: usize = 32 * 1024 * 1024;

type Capture = Result<Arc<ColorImage>, HttpError>;

pub(super) struct Endpoint {
    worker: JoinHandle<()>,
    requests: mpsc::Receiver<Request>,
    in_flight: Weak<()>,
}

struct Request {
    window: usize,
    reply: oneshot::Sender<Capture>,
}

impl Endpoint {
    pub(super) fn from_env(ctx: &egui::Context, runtime: &Handle) -> Option<Self> {
        if std::env::var("AXSSH_DEV_SCREENSHOT").as_deref() != Ok("1") {
            return None;
        }
        let (sender, requests) = mpsc::channel(1);
        let ctx = ctx.clone();
        let worker = runtime.spawn(async move {
            if let Err(error) = serve(ctx, sender).await {
                tracing::warn!(%error, "AxSSH development screenshot endpoint stopped");
            }
        });
        Some(Self {
            worker,
            requests,
            in_flight: Weak::new(),
        })
    }

    pub(super) fn capture(
        &mut self,
        ctx: &egui::Context,
        mut detached: impl Iterator<Item = ViewportId>,
    ) {
        let Ok(request) = self.requests.try_recv() else {
            return;
        };
        if request.reply.is_closed() {
            return;
        }
        let viewport = match request.window {
            0 => Some(ViewportId::ROOT),
            index => detached.nth(index - 1),
        };
        let Some(viewport) = viewport else {
            let _ = request.reply.send(Err(HttpError::NotFound));
            return;
        };
        if self.in_flight.strong_count() != 0
            || !ctx.input(|input| {
                input
                    .raw
                    .viewports
                    .get(&viewport)
                    .is_some_and(|info| info.minimized != Some(true) && !info.close_requested())
            })
        {
            let _ = request.reply.send(Err(HttpError::Unavailable));
            return;
        }
        // Keep one readback pending even if its client times out. The marker is
        // released when eframe completes or discards the screenshot command.
        let active = Arc::new(());
        self.in_flight = Arc::downgrade(&active);
        ctx.send_viewport_cmd_to(viewport, ViewportCommand::RequestPaintWhileHidden);
        ctx.send_viewport_cmd_to(
            viewport,
            ViewportCommand::Screenshot(ScreenshotCallback::new(move |image| {
                let _active = active;
                let _ = request.reply.send(Ok(image));
            })),
        );
    }
}

impl Drop for Endpoint {
    fn drop(&mut self) {
        self.worker.abort();
    }
}

async fn serve(ctx: egui::Context, requests: mpsc::Sender<Request>) -> anyhow::Result<()> {
    let directory = tempfile::Builder::new()
        .prefix("axssh-dev-")
        .permissions(Permissions::from_mode(0o700))
        .tempdir()
        .context("creating the private screenshot socket directory")?;
    let path = directory.path().join("capture.sock");
    let listener = UnixListener::bind(&path).context("binding the screenshot socket")?;
    eprintln!("AxSSH development screenshot socket: {}", path.display());
    loop {
        let (stream, _) = listener
            .accept()
            .await
            .context("accepting screenshot client")?;
        respond(stream, &ctx, &requests).await;
    }
}

async fn respond(mut stream: UnixStream, ctx: &egui::Context, requests: &mpsc::Sender<Request>) {
    let reply = screenshot(&mut stream, ctx, requests).await;
    let (status, content_type, body) = match &reply {
        Ok(png) => ("200 OK", "image/png", png.as_slice()),
        Err(error) => {
            let (status, message) = error.response();
            (status, "text/plain", message.as_bytes())
        }
    };
    let header = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len(),
    );
    // A disconnected or slow client must not close the listener.
    let _ = timeout(IO_TIMEOUT, async {
        stream.write_all(header.as_bytes()).await?;
        stream.write_all(body).await?;
        stream.shutdown().await
    })
    .await;
}

async fn screenshot(
    stream: &mut UnixStream,
    ctx: &egui::Context,
    requests: &mpsc::Sender<Request>,
) -> Result<Vec<u8>, HttpError> {
    let window = timeout(IO_TIMEOUT, read_request(stream))
        .await
        .map_err(|_| HttpError::BadRequest)??;
    let (reply, image) = oneshot::channel();
    requests
        .try_send(Request { window, reply })
        .map_err(|_| HttpError::Unavailable)?;
    ctx.request_repaint_of(ViewportId::ROOT);
    let image = timeout(FRAME_TIMEOUT, image)
        .await
        .map_err(|_| HttpError::TimedOut)?
        .map_err(|_| HttpError::Unavailable)??;
    tokio::task::spawn_blocking(move || encode_png(&image))
        .await
        .map_err(|_| HttpError::Encode)?
}

async fn read_request(stream: &mut UnixStream) -> Result<usize, HttpError> {
    let mut header = [0; MAX_HEADER_BYTES];
    let mut length = 0;
    while length < header.len() {
        let read = stream
            .read(&mut header[length..])
            .await
            .map_err(|_| HttpError::BadRequest)?;
        if read == 0 {
            break;
        }
        length += read;
        if let Some(end) = header[..length]
            .windows(4)
            .position(|bytes| bytes == b"\r\n\r\n")
        {
            let line = header[..end].split(|&byte| byte == b'\n').next();
            let line = line.and_then(|line| std::str::from_utf8(line).ok());
            return window_from_request(line.ok_or(HttpError::BadRequest)?.trim_end_matches('\r'));
        }
    }
    Err(HttpError::BadRequest)
}

fn window_from_request(line: &str) -> Result<usize, HttpError> {
    let mut fields = line.split(' ');
    let (Some("GET"), Some(target), Some("HTTP/1.1" | "HTTP/1.0"), None) =
        (fields.next(), fields.next(), fields.next(), fields.next())
    else {
        return Err(HttpError::BadRequest);
    };
    if target == "/screenshot.png" {
        return Ok(0);
    }
    let index = target
        .strip_prefix("/screenshot.png?window=")
        .ok_or(HttpError::NotFound)?;
    if !index.is_empty() && index.bytes().all(|byte| byte.is_ascii_digit()) {
        return index.parse().map_err(|_| HttpError::BadRequest);
    }
    Err(HttpError::BadRequest)
}

fn encode_png(image: &ColorImage) -> Result<Vec<u8>, HttpError> {
    let [width, height] = image.resolution();
    if width == 0 || height == 0 || width.saturating_mul(height) > MAX_PIXELS {
        return Err(HttpError::Encode);
    }
    let rgba: Vec<u8> = image
        .pixels()
        .iter()
        .flat_map(|pixel| pixel.to_srgba_unmultiplied())
        .collect();
    let mut png = Vec::new();
    PngEncoder::new(&mut png)
        .write_image(&rgba, width as u32, height as u32, ExtendedColorType::Rgba8)
        .map_err(|_| HttpError::Encode)?;
    Ok(png)
}

#[derive(Debug, PartialEq, Eq)]
enum HttpError {
    BadRequest,
    NotFound,
    Unavailable,
    TimedOut,
    Encode,
}

impl HttpError {
    fn response(&self) -> (&'static str, &'static str) {
        match self {
            Self::BadRequest => ("400 Bad Request", "Expected a bounded GET request.\n"),
            Self::NotFound => ("404 Not Found", "Screenshot route or window not found.\n"),
            Self::Unavailable => (
                "503 Service Unavailable",
                "Window or renderer unavailable.\n",
            ),
            Self::TimedOut => (
                "504 Gateway Timeout",
                "Window did not return a frame in time.\n",
            ),
            Self::Encode => (
                "500 Internal Server Error",
                "Could not encode the frame as PNG.\n",
            ),
        }
    }
}

#[cfg(test)]
mod tests;
