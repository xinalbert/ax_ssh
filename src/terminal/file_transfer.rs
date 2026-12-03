//! Single-file receive sessions for Kitty's OSC 5113 transport.

use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use base64::{Engine, engine::general_purpose::STANDARD};

pub const FILE_TRANSFER_TIMEOUT: Duration = Duration::from_secs(90);
const MAX_FILE_BYTES: usize = 4 * 1024 * 1024;
const MAX_ACTIVE_RECEIVES: usize = 4;
static NEXT_OFFER: AtomicU64 = AtomicU64::new(1);
static ACTIVE_RECEIVES: AtomicUsize = AtomicUsize::new(0);

#[derive(Default)]
pub(super) struct FileTransfer {
    session: Option<Session>,
    pending: Option<FileTransferSave>,
    last_offer: Option<Instant>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileTransferKey {
    started: Instant,
    nonce: u64,
}

impl FileTransferKey {
    pub fn nonce(self) -> u64 {
        self.nonce
    }
}

pub struct FileTransferSave {
    pub key: FileTransferKey,
    pub file_name: String,
    pub contents: Vec<u8>,
}

struct Session {
    key: FileTransferKey,
    id: String,
    state: State,
}

enum State {
    Offered,
    Approved { _slot: ReceiveSlot },
    Receiving { slot: ReceiveSlot, file: File },
    Saving { _slot: ReceiveSlot, file_id: String },
    Saved,
}

struct ReceiveSlot;

impl ReceiveSlot {
    fn acquire() -> Option<Self> {
        if ACTIVE_RECEIVES.fetch_add(1, Ordering::AcqRel) >= MAX_ACTIVE_RECEIVES {
            ACTIVE_RECEIVES.fetch_sub(1, Ordering::AcqRel);
            return None;
        }
        Some(Self)
    }
}

impl Drop for ReceiveSlot {
    fn drop(&mut self) {
        ACTIVE_RECEIVES.fetch_sub(1, Ordering::AcqRel);
    }
}

struct File {
    id: String,
    name: String,
    expected: Option<usize>,
    contents: Vec<u8>,
}

impl FileTransfer {
    pub(super) fn reset(&mut self) {
        self.pending = None;
        self.session = None;
    }

    pub(super) fn offer(&self) -> Option<FileTransferKey> {
        let session = self.session.as_ref()?;
        matches!(session.state, State::Offered).then_some(session.key)
    }

    pub(super) fn decide(&mut self, key: FileTransferKey, allow: bool) -> Option<Vec<u8>> {
        if self.offer() != Some(key) {
            return None;
        }
        let mut session = self.session.take()?;
        if !allow || key.started.elapsed() >= FILE_TRANSFER_TIMEOUT {
            return Some(reply(&session.id, "", "EPERM", None));
        }
        let Some(slot) = ReceiveSlot::acquire() else {
            return Some(reply(&session.id, "", "EBUSY", None));
        };
        session.state = State::Approved { _slot: slot };
        let response = reply(&session.id, "", "OK", None);
        self.session = Some(session);
        Some(response)
    }

    pub(super) fn take_save(&mut self) -> Option<FileTransferSave> {
        self.pending.take()
    }

    pub(super) fn is_saving(&self, key: FileTransferKey) -> bool {
        self.session.as_ref().is_some_and(|session| {
            session.key == key
                && key.started.elapsed() < FILE_TRANSFER_TIMEOUT
                && matches!(session.state, State::Saving { .. })
        })
    }

    pub(super) fn complete(
        &mut self,
        key: FileTransferKey,
        status: &str,
        bytes: usize,
    ) -> Option<Vec<u8>> {
        if !self.is_saving(key) {
            return None;
        }
        let mut session = self.session.take()?;
        let State::Saving { file_id, .. } = session.state else {
            return None;
        };
        let response = reply(
            &session.id,
            &file_id,
            status,
            (status == "OK").then_some(bytes),
        );
        if status == "OK" {
            session.state = State::Saved;
            self.session = Some(session);
        }
        Some(response)
    }

    pub(super) fn expire(&mut self, key: FileTransferKey) -> Option<Vec<u8>> {
        let session = self.session.as_ref()?;
        if session.key != key || key.started.elapsed() < FILE_TRANSFER_TIMEOUT {
            return None;
        }
        let response = reply(&session.id, "", "ETIMEDOUT", None);
        self.session = None;
        self.pending = None;
        Some(response)
    }

    pub(super) fn dispatch(&mut self, fields: &[&[u8]]) -> Option<Vec<u8>> {
        let packet = Packet::parse(fields)?;
        if let Some(key) = self.session.as_ref().map(|session| session.key) {
            self.expire(key);
        }
        let invalid = |status| Some(reply(packet.id, packet.file_id, status, None));
        match packet.action {
            "status" => return None,
            "receive" => return invalid("ENOSYS"),
            "send" => {
                if self.session.is_some()
                    || self
                        .last_offer
                        .is_some_and(|time| time.elapsed() < Duration::from_secs(3))
                {
                    return invalid("EBUSY");
                }
                if !packet.permitted() {
                    return invalid("ENOSYS");
                }
                self.last_offer = Some(Instant::now());
                self.session = Some(Session {
                    key: FileTransferKey {
                        started: Instant::now(),
                        nonce: NEXT_OFFER.fetch_add(1, Ordering::Relaxed),
                    },
                    id: packet.id.to_owned(),
                    state: State::Offered,
                });
                return None;
            }
            _ => {}
        }
        if self.session.as_ref()?.id != packet.id {
            return None;
        }
        let mut session = self.session.take()?;
        if packet.action == "cancel" {
            self.pending = None;
            return invalid("CANCELED");
        }
        if matches!(session.state, State::Offered) {
            return invalid("EPERM");
        }
        let response = match (packet.action, session.state) {
            ("file", State::Approved { _slot: slot }) => {
                let Some(file) = packet.file() else {
                    return invalid("EINVAL");
                };
                session.state = State::Receiving { slot, file };
                invalid("STARTED")
            }
            ("data" | "end_data", State::Receiving { slot, mut file })
                if file.id == packet.file_id =>
            {
                let Some(data) = packet.decode_chunk() else {
                    return invalid("EINVAL");
                };
                let length = file.contents.len() + data.len();
                if length > file.expected.unwrap_or(MAX_FILE_BYTES) {
                    return invalid("EFBIG");
                }
                file.contents.extend_from_slice(&data);
                if packet.action == "end_data" {
                    if file.expected.is_some_and(|size| size != length) {
                        return invalid("EINVAL");
                    }
                    self.pending = Some(FileTransferSave {
                        key: session.key,
                        file_name: file.name,
                        contents: file.contents,
                    });
                    session.state = State::Saving {
                        _slot: slot,
                        file_id: file.id,
                    };
                    None
                } else {
                    session.state = State::Receiving { slot, file };
                    Some(reply(packet.id, packet.file_id, "PROGRESS", Some(length)))
                }
            }
            ("finish", State::Saved) => return None,
            (_, state @ State::Saving { .. }) => {
                session.state = state;
                self.session = Some(session);
                return invalid("EBUSY");
            }
            _ => return invalid("EINVAL"),
        };
        self.session = Some(session);
        response
    }
}

#[derive(Default)]
struct Packet<'a> {
    action: &'a str,
    id: &'a str,
    file_id: &'a str,
    name: &'a str,
    data: &'a str,
    size: Option<&'a str>,
    unsupported: bool,
}

impl<'a> Packet<'a> {
    fn parse(fields: &[&'a [u8]]) -> Option<Self> {
        let mut packet = Self::default();
        for field in fields {
            let (key, value) = std::str::from_utf8(field).ok()?.split_once('=')?;
            match key {
                "ac" => packet.action = value,
                "id" => packet.id = value,
                "fid" => packet.file_id = value,
                "n" => packet.name = value,
                "d" => packet.data = value,
                "sz" => packet.size = Some(value),
                "ft" if value != "regular" => packet.unsupported = true,
                "tt" if value != "simple" => packet.unsupported = true,
                "zip" if value != "none" => packet.unsupported = true,
                "q" if value != "0" => packet.unsupported = true,
                "pw" | "pr" if !value.is_empty() => packet.unsupported = true,
                _ => {}
            }
        }
        (safe_id(packet.id) && (packet.file_id.is_empty() || safe_id(packet.file_id)))
            .then_some(packet)
    }

    fn permitted(&self) -> bool {
        !self.unsupported
    }

    fn file(&self) -> Option<File> {
        if !self.permitted() || self.file_id.is_empty() || self.name.len() > 4096 {
            return None;
        }
        let path = String::from_utf8(STANDARD.decode(self.name).ok()?).ok()?;
        let name = file_basename(&path)?;
        let expected = match self.size {
            None | Some("-1") => None,
            Some(size) => Some(
                size.parse::<usize>()
                    .ok()
                    .filter(|&size| size <= MAX_FILE_BYTES)?,
            ),
        };
        Some(File {
            id: self.file_id.to_owned(),
            name: name.to_owned(),
            expected,
            contents: Vec::new(),
        })
    }

    fn decode_chunk(&self) -> Option<Vec<u8>> {
        if self.data.len() > 4096_usize.div_ceil(3) * 4 || self.unsupported {
            return None;
        }
        let bytes = STANDARD.decode(self.data).ok()?;
        (bytes.len() <= 4096).then_some(bytes)
    }
}

fn safe_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_:./@-".contains(&b))
}

fn file_basename(path: &str) -> Option<&str> {
    let name = path.rsplit(['/', '\\']).next()?;
    let stem = name.split('.').next()?.trim_end().to_ascii_uppercase();
    let device = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ["COM", "LPT"].iter().any(|prefix| {
            stem.strip_prefix(prefix)
                .is_some_and(|suffix| suffix.len() == 1 && suffix.as_bytes()[0].is_ascii_digit())
        });
    (!device
        && !name.is_empty()
        && name.len() <= 128
        && name.trim() == name
        && !name.starts_with('.')
        && !name.ends_with('.')
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b" ._-+".contains(&b)))
    .then_some(name)
}

fn reply(id: &str, file_id: &str, status: &str, bytes: Option<usize>) -> Vec<u8> {
    use std::fmt::Write;
    let mut message = format!("\x1b]5113;ac=status;id={id};st={}", STANDARD.encode(status));
    if !file_id.is_empty() {
        let _ = write!(message, ";fid={file_id}");
    }
    if let Some(bytes) = bytes {
        let _ = write!(message, ";sz={bytes}");
    }
    message.push_str("\x1b\\");
    message.into_bytes()
}
