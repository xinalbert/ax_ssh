use std::collections::{HashMap, HashSet};

use eframe::egui::{self, Color32, Rect, pos2, vec2};
use tokio::{runtime::Handle, sync::oneshot};

use crate::egui_preview::detached::Repaint;
use crate::file_icons::{
    FileIcon, FileIconKey, ICON_CACHE_CAPACITY, PREWARM_KEY_LIMIT, global_provider, prewarm_async,
};

use super::directory::Entry;

// Leave room for the provider's three permanently cached icon types.
const VISIBLE_KEY_LIMIT: usize = ICON_CACHE_CAPACITY - 3;

#[derive(Default)]
pub(super) struct Icons {
    visible: HashSet<FileIconKey>,
    requested: HashSet<FileIconKey>,
    requested_revisions: [u64; 2],
    pending: Option<oneshot::Receiver<()>>,
    textures: HashMap<FileIconKey, (FileIcon, egui::TextureHandle)>,
}

impl Icons {
    pub(super) fn paint(&mut self, ui: &egui::Ui, center: egui::Pos2, entry: &Entry) {
        let mut key = entry.icon_key();
        if self.visible.len() >= VISIBLE_KEY_LIMIT && !self.visible.contains(&key) {
            key = match key {
                FileIconKey::Extension(_) => FileIconKey::GenericFile,
                key => key,
            };
        }
        self.visible.insert(key.clone());

        let icon = global_provider().cached_icon(&key);
        if self.textures.len() == ICON_CACHE_CAPACITY && !self.textures.contains_key(&key) {
            self.textures.retain(|key, _| self.visible.contains(key));
        }
        let (_, texture) = match self.textures.get(&key) {
            Some(cached) if cached.0.shares_pixels(&icon) => cached,
            _ => {
                let image = egui::ColorImage::from_rgba_unmultiplied(
                    [icon.width() as usize, icon.height() as usize],
                    icon.rgba(),
                );
                let texture =
                    ui.ctx()
                        .load_texture("sftp-file-icon", image, egui::TextureOptions::LINEAR);
                self.textures
                    .entry(key)
                    .insert_entry((icon, texture))
                    .into_mut()
            }
        };
        ui.painter().image(
            texture.id(),
            Rect::from_center_size(center, vec2(18.0, 18.0)),
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            Color32::WHITE,
        );
    }

    pub(super) fn prewarm_visible(
        &mut self,
        runtime: &Handle,
        repaint: &Repaint,
        revisions: [u64; 2],
    ) {
        let visible = std::mem::take(&mut self.visible);
        if let Some(pending) = &mut self.pending {
            match pending.try_recv() {
                Ok(()) => self.pending = None,
                Err(oneshot::error::TryRecvError::Empty) => return,
                Err(oneshot::error::TryRecvError::Closed) => self.pending = None,
            }
        }
        if visible.is_empty()
            || (revisions == self.requested_revisions && visible == self.requested)
        {
            return;
        }
        let keys: Vec<_> = visible.iter().cloned().collect();
        self.requested = visible;
        self.requested_revisions = revisions;
        let (done, pending) = oneshot::channel();
        self.pending = Some(pending);
        let wake = repaint.clone();
        let runtime = runtime.clone();
        drop(runtime.clone().spawn(async move {
            for batch in keys.chunks(PREWARM_KEY_LIMIT) {
                if done.is_closed() {
                    return;
                }
                if let Err(error) = prewarm_async(&runtime, batch.to_vec()).await {
                    tracing::debug!(%error, "SFTP file icon prewarm stopped");
                    break;
                }
            }
            if done.send(()).is_ok() {
                wake.request();
            }
        }));
    }
}
