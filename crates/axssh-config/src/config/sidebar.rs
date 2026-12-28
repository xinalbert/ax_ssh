use std::collections::BTreeSet;
use std::fs::File;
use std::io::{ErrorKind, Read};
use std::path::Path;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{ConfigStore, MAX_CONFIG_FILE_BYTES, write_private_file_atomically};

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(default)]
pub struct SidebarState {
    pub compact: bool,
    pub disclosure: SidebarDisclosure,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(default)]
pub struct SidebarDisclosure {
    pub collapsed_groups: BTreeSet<String>,
    pub collapsed_servers: BTreeSet<Uuid>,
}

impl ConfigStore {
    /// Read local sidebar state beside the frontend's automatic checkpoint.
    pub fn load_sidebar_state(&self) -> Result<SidebarState> {
        let path = self.path().with_file_name("sidebar-state.json");
        let Some(bytes) = read_state(&path, MAX_CONFIG_FILE_BYTES)? else {
            let path = self.path().with_file_name("sidebar-state");
            let compact = match read_state(&path, b"expanded\n".len())?.as_deref() {
                Some(b"compact\n") => true,
                Some(b"expanded\n") | None => false,
                Some(_) => anyhow::bail!("invalid sidebar mode in {}", path.display()),
            };
            return Ok(SidebarState {
                compact,
                ..Default::default()
            });
        };
        serde_json::from_slice(&bytes)
            .with_context(|| format!("invalid sidebar state in {}", path.display()))
    }

    pub fn save_sidebar_state(&self, state: &SidebarState) -> Result<()> {
        let bytes = serde_json::to_vec(state).context("failed to encode sidebar state")?;
        if bytes.len() > MAX_CONFIG_FILE_BYTES {
            anyhow::bail!("encoded sidebar state exceeds the {MAX_CONFIG_FILE_BYTES} byte limit");
        }
        write_private_file_atomically(&self.path().with_file_name("sidebar-state.json"), &bytes)
    }
}

fn read_state(path: &Path, limit: usize) -> Result<Option<Vec<u8>>> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(error).with_context(|| format!("failed to open {}", path.display()));
        }
    };
    let mut bytes = Vec::new();
    file.take((limit + 1) as u64)
        .read_to_end(&mut bytes)
        .with_context(|| format!("failed to read {}", path.display()))?;
    if bytes.len() > limit {
        anyhow::bail!(
            "sidebar state {} exceeds the {limit} byte limit",
            path.display()
        );
    }
    Ok(Some(bytes))
}
