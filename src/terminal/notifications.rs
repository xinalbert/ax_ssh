//! Bounded text notifications carried in terminal output.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use base64::{
    Engine,
    engine::general_purpose::{STANDARD, STANDARD_NO_PAD},
};

const MAX_TEXT_BYTES: usize = 2048;
const MAX_ENCODED_CHUNK: usize = 4096;
const MAX_PARTIALS: usize = 8;
const PARTIAL_TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Debug, Default, PartialEq, Eq)]
pub struct TerminalNotification {
    pub title: String,
    pub body: String,
}

#[derive(Default)]
pub(super) struct Notifications {
    pending: Option<TerminalNotification>,
    partials: HashMap<String, (Instant, KittyNotice)>,
}

#[derive(Default)]
struct KittyNotice {
    title: ChunkedText,
    body: ChunkedText,
}

#[derive(Default)]
struct ChunkedText {
    bytes: Vec<u8>,
    tail: Vec<u8>,
}

impl ChunkedText {
    fn append(&mut self, payload: Vec<u8>, encoded: bool) -> Option<()> {
        if encoded {
            self.tail.extend(payload);
            let boundary = self.tail.len() / 4 * 4;
            self.bytes
                .extend(STANDARD.decode(&self.tail[..boundary]).ok()?);
            self.tail.drain(..boundary);
        } else {
            if !self.tail.is_empty() {
                return None;
            }
            self.bytes.extend(payload);
        }
        (self.bytes.len() <= MAX_TEXT_BYTES).then_some(())
    }

    fn finish(mut self) -> Option<String> {
        if !self.tail.is_empty() {
            self.bytes.extend(STANDARD_NO_PAD.decode(self.tail).ok()?);
        }
        checked_text(self.bytes)
    }
}

impl Notifications {
    pub(super) fn take(&mut self) -> Option<TerminalNotification> {
        self.pending.take()
    }

    pub(super) fn dispatch(&mut self, params: &[&[u8]]) -> Option<String> {
        match params {
            [b"9", subcommand, _, ..] if is_conemu_command(subcommand) => {}
            [b"9", payload @ ..] => {
                if let Some(body) = text(payload) {
                    self.complete(TerminalNotification {
                        body,
                        ..Default::default()
                    });
                }
            }
            [b"777", b"notify", title, body @ ..] => {
                if let (Some(title), Some(body)) = (text(&[title]), text(body)) {
                    self.complete(TerminalNotification { title, body });
                }
            }
            [b"99", metadata, payload @ ..] => return self.kitty(metadata, payload),
            _ => {}
        }
        None
    }

    fn kitty(&mut self, metadata: &[u8], payload: &[&[u8]]) -> Option<String> {
        if metadata.len() > 1024 {
            return None;
        }
        let metadata = std::str::from_utf8(metadata).ok()?;
        let mut id = "0";
        let mut field = "title";
        let mut encoded = false;
        let mut done = true;
        for entry in metadata.split(':').filter(|entry| !entry.is_empty()) {
            match entry.split_once('=')? {
                ("i", value)
                    if !value.is_empty()
                        && value.len() <= 64
                        && value
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b"_-+.".contains(&b)) =>
                {
                    id = value;
                }
                ("p", value @ ("title" | "body" | "?")) => field = value,
                ("e", "1") => encoded = true,
                ("e", "0") => encoded = false,
                ("d", "0") => done = false,
                ("d", "1") => done = true,
                ("o", "always") | ("f" | "t", _) => {}
                ("i" | "p" | "e" | "d" | "o", _) => return None,
                _ => {}
            }
        }
        if field == "?" {
            return (payload.iter().all(|part| part.is_empty()))
                .then(|| format!("\x1b]99;i={id}:p=?;p=title,body:o=always\x1b\\"));
        }
        let now = Instant::now();
        self.partials
            .retain(|_, (start, _)| now.duration_since(*start) < PARTIAL_TIMEOUT);
        let (start, mut notice) = self
            .partials
            .remove(id)
            .unwrap_or_else(|| (now, KittyNotice::default()));
        let target = if field == "body" {
            &mut notice.body
        } else {
            &mut notice.title
        };
        let limit = if encoded {
            MAX_ENCODED_CHUNK
        } else {
            MAX_TEXT_BYTES
        };
        target.append(join(payload, limit)?, encoded)?;
        if done {
            self.complete(TerminalNotification {
                title: notice.title.finish()?,
                body: notice.body.finish()?,
            });
        } else if self.partials.len() < MAX_PARTIALS {
            self.partials.insert(id.to_owned(), (start, notice));
        }
        None
    }

    fn complete(&mut self, notification: TerminalNotification) {
        if !notification.title.trim().is_empty() || !notification.body.trim().is_empty() {
            self.pending = Some(notification);
        }
    }
}

fn is_conemu_command(subcommand: &[u8]) -> bool {
    matches!(subcommand, [b'1'..=b'9'] | b"10" | b"11" | b"12")
}

fn join(parts: &[&[u8]], limit: usize) -> Option<Vec<u8>> {
    let length = parts.iter().map(|part| part.len()).sum::<usize>() + parts.len().saturating_sub(1);
    (length <= limit).then(|| parts.join(&b';'))
}

fn text(parts: &[&[u8]]) -> Option<String> {
    checked_text(join(parts, MAX_TEXT_BYTES)?)
}

fn checked_text(bytes: Vec<u8>) -> Option<String> {
    let text = String::from_utf8(bytes).ok()?;
    (text.len() <= MAX_TEXT_BYTES && !text.chars().any(char::is_control)).then_some(text)
}
