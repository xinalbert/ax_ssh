use std::collections::VecDeque;
use std::path::Path;
use std::sync::Arc;
use std::time::UNIX_EPOCH;

use anyhow::{Context, Result, ensure};

const MAX_HISTORY: usize = 32;
pub(super) const MAX_ENTRIES: usize = 2_000;
pub(super) const MAX_PATH: usize = 4_096;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Side {
    Local,
    Remote,
}

pub(super) enum Navigate {
    Open(String),
    Back,
    Forward,
    Up,
    Refresh,
    More,
}

#[derive(Clone)]
pub(super) struct Entry {
    pub(super) name: String,
    pub(super) path: String,
    pub(super) directory: bool,
    pub(super) symlink: bool,
    pub(super) regular_file: bool,
    pub(super) size: u64,
    pub(super) modified: String,
}

impl Entry {
    pub(super) fn icon_key(&self) -> crate::file_icons::FileIconKey {
        crate::file_icons::FileIconKey::for_entry(&self.name, self.directory, self.symlink)
    }

    pub(super) fn transferable(&self) -> bool {
        self.regular_file || self.directory
    }
}

#[derive(Clone, Default)]
pub(super) struct Listing {
    pub(super) path: String,
    pub(super) entries: Arc<Vec<Entry>>,
    pub(super) has_more: bool,
    pub(super) truncated: bool,
}

#[derive(Clone, Default)]
pub(super) struct Directory {
    pub(super) listing: Listing,
    pub(super) revision: u64,
    pub(super) available: bool,
    pub(super) error: Option<String>,
    pub(super) pending: Option<Request>,
    back: VecDeque<String>,
    forward: VecDeque<String>,
}

#[derive(Clone)]
pub(super) struct Request {
    pub(super) id: u64,
    pub(super) path: Arc<str>,
    movement: Movement,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Movement {
    Open,
    Back,
    Forward,
    Refresh,
    More,
}

impl Directory {
    pub(super) fn transfer_ready(&self) -> bool {
        self.available && self.pending.is_none() && !self.listing.path.is_empty()
    }

    pub(super) fn begin_initial_read(&mut self) {
        self.available = true;
        self.pending = Some(Request {
            id: 0,
            path: Arc::default(),
            movement: Movement::Refresh,
        });
    }

    pub(super) fn can_go_back(&self) -> bool {
        !self.back.is_empty()
    }

    pub(super) fn can_go_forward(&self) -> bool {
        !self.forward.is_empty()
    }

    pub(super) fn request(
        &mut self,
        side: Side,
        action: Navigate,
        id: u64,
    ) -> Option<(String, bool)> {
        if self.pending.is_some() || !self.available {
            return None;
        }
        let current = &self.listing.path;
        let (movement, path) = match action {
            Navigate::Open(path) => (Movement::Open, path),
            Navigate::Back => (Movement::Back, self.back.back()?.clone()),
            Navigate::Forward => (Movement::Forward, self.forward.back()?.clone()),
            Navigate::Up => (Movement::Open, parent(side, current)?),
            Navigate::Refresh => (Movement::Refresh, current.clone()),
            Navigate::More if self.listing.has_more => (Movement::More, current.clone()),
            Navigate::More => return None,
        };
        if let Err(error) = validate_path(&path) {
            self.error = Some(error.to_string());
            return None;
        }
        self.pending = Some(Request {
            id,
            path: Arc::from(path.as_str()),
            movement,
        });
        self.error = None;
        Some((path, movement == Movement::More))
    }

    pub(super) fn fail(&mut self, message: String) {
        self.pending = None;
        self.error = Some(message);
        self.revision = self.revision.wrapping_add(1);
    }

    pub(super) fn complete(&mut self, listing: Listing) {
        let previous = &self.listing.path;
        if let Some(request) = self.pending.take()
            && !previous.is_empty()
        {
            match request.movement {
                Movement::Open if previous != &listing.path => {
                    push_history(&mut self.back, previous);
                    self.forward.clear();
                }
                Movement::Back => {
                    self.back.pop_back();
                    push_history(&mut self.forward, previous);
                }
                Movement::Forward => {
                    self.forward.pop_back();
                    push_history(&mut self.back, previous);
                }
                _ => {}
            }
        }
        self.available = true;
        self.error = None;
        self.listing = listing;
        self.revision = self.revision.wrapping_add(1);
    }

    pub(super) fn append(
        &mut self,
        request_id: u64,
        path: &str,
        entries: Vec<Entry>,
        has_more: bool,
        truncated: bool,
    ) {
        if !self.accepts(Some(request_id), true) || self.listing.path != path {
            return;
        }
        let remaining = MAX_ENTRIES.saturating_sub(self.listing.entries.len());
        let reached_limit = entries.len() > remaining || (entries.len() == remaining && has_more);
        let rows = Arc::make_mut(&mut self.listing.entries);
        rows.extend(entries.into_iter().take(remaining));
        sort_entries(rows);
        self.listing.has_more = has_more && !reached_limit;
        self.listing.truncated = truncated || reached_limit;
        self.pending = None;
        self.error = None;
    }

    pub(super) fn accepts(&self, id: Option<u64>, append: bool) -> bool {
        match (self.pending.as_ref(), id) {
            (Some(pending), Some(id)) => {
                pending.id == id && (pending.movement == Movement::More) == append
            }
            (None, None) => !append,
            _ => false,
        }
    }
}

fn push_history(history: &mut VecDeque<String>, path: &str) {
    if history.len() == MAX_HISTORY {
        history.pop_front();
    }
    history.push_back(path.to_owned());
}

pub(super) fn parent(side: Side, path: &str) -> Option<String> {
    match side {
        Side::Local => Path::new(path)
            .parent()
            .filter(|parent| parent.is_absolute())
            .and_then(Path::to_str)
            .map(str::to_owned),
        Side::Remote if path.starts_with('/') => {
            let (parent, _) = path.trim_end_matches('/').rsplit_once('/')?;
            Some(if parent.is_empty() { "/" } else { parent }.to_owned())
        }
        Side::Remote => None,
    }
}

pub(super) fn validate_path(path: &str) -> Result<()> {
    ensure!(
        !path.is_empty() && path.len() <= MAX_PATH && !path.chars().any(char::is_control),
        "The path must contain 1–{MAX_PATH} bytes and no control characters."
    );
    Ok(())
}

pub(super) fn sort_entries(rows: &mut [Entry]) {
    rows.sort_by_cached_key(|entry| (!entry.directory, entry.name.to_lowercase()));
}

pub(super) fn modified(seconds: Option<i64>) -> String {
    seconds
        .and_then(|seconds| jiff::Timestamp::from_second(seconds).ok())
        .map(|timestamp| timestamp.strftime("%Y-%m-%d %H:%M").to_string())
        .unwrap_or_default()
}

pub(super) fn read_local(path: &str) -> Result<Listing> {
    let path = if path.is_empty() {
        directories::UserDirs::new()
            .map(|dirs| dirs.home_dir().to_owned())
            .map(Ok)
            .unwrap_or_else(std::env::current_dir)
            .context("cannot find the local home directory")?
    } else {
        validate_path(path)?;
        Path::new(path).to_owned()
    };
    let directory = path
        .canonicalize()
        .with_context(|| format!("cannot resolve {}", path.display()))?;
    let path = directory.to_str().context("local directory is not UTF-8")?;
    validate_path(path)?;
    let mut items = std::fs::read_dir(&directory)
        .with_context(|| format!("cannot read {}", directory.display()))?;
    let mut entries = Vec::new();
    for item in items.by_ref().take(MAX_ENTRIES) {
        let Ok(item) = item else { continue };
        let item_path = item.path();
        let Some(path) = item_path.to_str() else {
            continue;
        };
        if validate_path(path).is_err() {
            continue;
        }
        let Ok(metadata) = std::fs::symlink_metadata(&item_path) else {
            continue;
        };
        let Some(name) = item.file_name().into_string().ok() else {
            continue;
        };
        let timestamp = metadata
            .modified()
            .ok()
            .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
            .and_then(|time| i64::try_from(time.as_secs()).ok());
        entries.push(Entry {
            name,
            path: path.to_owned(),
            directory: metadata.is_dir(),
            symlink: metadata.is_symlink(),
            regular_file: metadata.is_file(),
            size: metadata.len(),
            modified: modified(timestamp),
        });
    }
    sort_entries(&mut entries);
    Ok(Listing {
        path: path.to_owned(),
        entries: Arc::new(entries),
        has_more: false,
        truncated: items.next().is_some(),
    })
}
