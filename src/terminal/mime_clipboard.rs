//! Kitty multi-format clipboard framing and bounded write assembly.

use std::time::{Duration, Instant};

use base64::{Engine, engine::general_purpose::STANDARD};

pub const MAX_MIME_CLIPBOARD_BYTES: usize = 1024 * 1024;
const MAX_ENCODED: usize = MAX_MIME_CLIPBOARD_BYTES.div_ceil(3) * 4;
const WRITE_TIMEOUT: Duration = Duration::from_secs(20);
const FORMATS: [&str; 2] = ["text/plain", "text/html"];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MimeClipboardRead {
    pub plain: bool,
    pub html: bool,
    pub discover: bool,
}

impl MimeClipboardRead {
    pub fn response(self, plain: Option<String>, html: Option<String>) -> Vec<u8> {
        let mut reply = mime_clipboard_status("read", "OK").into_bytes();
        let present: Vec<_> = FORMATS
            .into_iter()
            .zip([plain, html])
            .filter_map(|(mime, content)| Some((mime, content?)))
            .collect();
        if self.discover {
            let types = present
                .iter()
                .map(|(mime, _)| *mime)
                .collect::<Vec<_>>()
                .join(" ");
            append_data(&mut reply, ".", types.as_bytes());
        } else {
            for (mime, content) in present {
                if !content.is_empty() {
                    for chunk in content.as_bytes().chunks(4096) {
                        append_data(&mut reply, mime, chunk);
                    }
                } else {
                    append_data(&mut reply, mime, b"");
                }
            }
        }
        reply.extend(mime_clipboard_status("read", "DONE").bytes());
        reply
    }
}

fn append_data(reply: &mut Vec<u8>, mime: &str, data: &[u8]) {
    reply.extend(
        format!(
            "\x1b]5522;type=read:status=DATA:mime={};{}\x1b\\",
            STANDARD.encode(mime),
            STANDARD.encode(data)
        )
        .bytes(),
    );
}

pub fn mime_clipboard_status(kind: &str, status: &str) -> String {
    format!("\x1b]5522;type={kind}:status={status}\x1b\\")
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct MimeClipboardWrite {
    pub plain: Option<String>,
    pub html: Option<String>,
}

pub enum MimeClipboardEffect {
    Read(MimeClipboardRead),
    Write(MimeClipboardWrite),
}

#[derive(Default)]
pub(super) struct MimeClipboard {
    write: Option<Write>,
    pub(super) pending: Option<MimeClipboardEffect>,
}

struct Write {
    started: Instant,
    plain: Option<Vec<u8>>,
    html: Option<Vec<u8>>,
    bytes: usize,
}

impl MimeClipboard {
    pub(super) fn dispatch(&mut self, fields: &[&[u8]], enabled: bool) -> Option<String> {
        let (metadata, data) = match fields {
            [metadata] => (*metadata, None),
            [metadata, data] => (*metadata, Some(*data)),
            _ => return None,
        };
        let mut kind = "";
        let mut mime = None;
        let mut primary = false;
        let mut status_packet = false;
        for field in std::str::from_utf8(metadata).ok()?.split(':') {
            match field.split_once('=') {
                Some(("type", value)) => kind = value,
                Some(("mime", value)) => mime = Some(value),
                Some(("loc", "primary")) => primary = true,
                Some(("status", _)) => status_packet = true,
                _ => {}
            }
        }
        if status_packet {
            return None;
        }
        let status = |status| Some(mime_clipboard_status(kind, status));
        if matches!(kind, "read" | "write") {
            if !enabled {
                return status("EPERM");
            }
            if primary {
                return status("ENOSYS");
            }
            if self.pending.is_some() {
                return status("EBUSY");
            }
        }
        match (kind, mime, data) {
            ("read", None, Some(data)) if data.len() <= 1024 => {
                let types = String::from_utf8(STANDARD.decode(data).ok()?).ok()?;
                let mut request = MimeClipboardRead {
                    discover: types == ".",
                    ..Default::default()
                };
                for mime in types.split_ascii_whitespace() {
                    request.plain |= mime == FORMATS[0];
                    request.html |= mime == FORMATS[1];
                }
                self.pending = Some(MimeClipboardEffect::Read(request));
                None
            }
            ("write", None, None) => {
                self.write = Some(Write {
                    started: Instant::now(),
                    plain: None,
                    html: None,
                    bytes: 0,
                });
                None
            }
            ("wdata", mime, data) => self.write_data(mime, data),
            _ => None,
        }
    }

    fn write_data(&mut self, mime: Option<&str>, data: Option<&[u8]>) -> Option<String> {
        let mut write = self.write.take()?;
        let error = |status| Some(mime_clipboard_status("write", status));
        if write.started.elapsed() >= WRITE_TIMEOUT {
            return error("EBUSY");
        }
        match (mime, data) {
            (Some(mime), Some(data)) => {
                let Some(mime) = (mime.len() <= 128)
                    .then(|| STANDARD.decode(mime).ok())
                    .flatten()
                else {
                    return error("EINVAL");
                };
                let destination = match mime.as_slice() {
                    b"text/plain" => &mut write.plain,
                    b"text/html" => &mut write.html,
                    _ => return error("ENOSYS"),
                };
                write.bytes += data.len();
                if write.bytes > MAX_ENCODED {
                    return error("EFBIG");
                }
                destination
                    .get_or_insert_with(Vec::new)
                    .extend_from_slice(data);
                self.write = Some(write);
                None
            }
            (None, None) if write.plain.is_some() || write.html.is_some() => {
                let decode = |encoded: Option<Vec<u8>>| match encoded {
                    Some(value) => {
                        Some(Some(String::from_utf8(STANDARD.decode(value).ok()?).ok()?))
                    }
                    None => Some(None),
                };
                let (Some(plain), Some(html)) = (decode(write.plain), decode(write.html)) else {
                    return error("EINVAL");
                };
                if plain.as_ref().map_or(0, String::len) + html.as_ref().map_or(0, String::len)
                    > MAX_MIME_CLIPBOARD_BYTES
                {
                    return error("EFBIG");
                }
                if self.pending.is_some() {
                    return error("EBUSY");
                }
                self.pending = Some(MimeClipboardEffect::Write(MimeClipboardWrite {
                    plain,
                    html,
                }));
                None
            }
            _ => error("EINVAL"),
        }
    }
}
