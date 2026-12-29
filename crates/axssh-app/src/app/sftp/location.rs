use crate::terminal_targets::{FileTarget, SourcePosition};

use super::{directory::Navigate, valid_link_path, worker::Frame};

pub(super) enum Location {
    Path(FileTarget),
    Entry(String, Option<SourcePosition>),
}

impl Location {
    pub(super) fn next(
        location: &mut Option<Self>,
        frame: &mut Frame,
        id: u64,
        source: &mut Option<(String, SourcePosition)>,
    ) -> Option<Navigate> {
        if !frame.remote.available || frame.remote.pending.is_some() {
            return None;
        }
        match location.take()? {
            Self::Path(FileTarget { path, position }) => {
                frame.located_file = None;
                frame.location_missing = false;
                if !valid_link_path(&path) {
                    frame.location_missing = true;
                    return None;
                }
                if let Some((directory, name)) = path.rsplit_once('/')
                    && !matches!(name, "" | "." | "..")
                {
                    *location = Some(Self::Entry(name.to_owned(), position));
                    Some(Navigate::Open(
                        if directory.is_empty() { "/" } else { directory }.into(),
                    ))
                } else {
                    Some(Navigate::Open(path))
                }
            }
            Self::Entry(name, position) => {
                if frame.remote.error.is_some() {
                    return None;
                }
                let listing = &frame.remote.listing;
                if let Some(entry) = listing.entries.iter().find(|entry| entry.name == name) {
                    if entry.directory {
                        return Some(Navigate::Open(entry.path.clone()));
                    }
                    if entry.regular_file {
                        frame.located_file = Some((id, entry.path.clone()));
                        *source = position.map(|position| (entry.path.clone(), position));
                        return None;
                    }
                } else if listing.has_more {
                    *location = Some(Self::Entry(name, position));
                    return Some(Navigate::More);
                }
                frame.location_missing = true;
                None
            }
        }
    }
}
