//! Cache disque des tuiles : une image et un petit fichier d'informations par tuile.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use gisele_core::tile::TileId;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CachedTile {
    pub bytes: Vec<u8>,
    pub etag: Option<String>,
    /// Faux si le délai du serveur est dépassé : affichable, mais à revérifier.
    pub fresh: bool,
}

#[derive(Debug, Clone)]
pub struct TileCache {
    root: PathBuf,
}

impl TileCache {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    fn path(&self, id: TileId, extension: &str) -> PathBuf {
        self.root
            .join(id.z.to_string())
            .join(id.x.to_string())
            .join(format!("{}.{extension}", id.y))
    }

    pub fn read(&self, id: TileId) -> Option<CachedTile> {
        let bytes = fs::read(self.path(id, "png")).ok()?;
        // Informations absentes ou illisibles : la tuile sert, mais sera revérifiée.
        let info = fs::read_to_string(self.path(id, "info")).unwrap_or_default();
        let mut lines = info.lines();
        let expires: u64 = lines.next().and_then(|l| l.parse().ok()).unwrap_or(0);
        let etag = lines.next().filter(|l| !l.is_empty()).map(str::to_owned);
        Some(CachedTile {
            bytes,
            etag,
            fresh: now() < expires,
        })
    }

    pub fn write(
        &self,
        id: TileId,
        bytes: &[u8],
        etag: Option<&str>,
        max_age: Duration,
    ) -> io::Result<()> {
        replace(&self.path(id, "png"), bytes)?;
        self.touch(id, etag, max_age)
    }

    /// Prolonge une tuile que le serveur dit inchangée.
    pub fn touch(&self, id: TileId, etag: Option<&str>, max_age: Duration) -> io::Result<()> {
        let expires = now() + max_age.as_secs();
        let info = format!("{expires}\n{}\n", etag.unwrap_or_default());
        replace(&self.path(id, "info"), info.as_bytes())
    }

    /// Ramène le cache sous `max_bytes` en supprimant les tuiles les plus anciennes.
    pub fn prune(&self, max_bytes: u64) {
        let mut tiles = Vec::new();
        collect(&self.root, 0, &mut tiles);
        lighten(tiles, max_bytes);
    }

    /// La même chose pour tous les caches d'un dossier à la fois.
    pub fn prune_all(folder: &Path, max_bytes: u64) {
        let mut tiles = Vec::new();
        for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
            collect(&entry.path(), 0, &mut tiles);
        }
        lighten(tiles, max_bytes);
    }
}

/// Supprime les tuiles les plus anciennes, jusqu'à passer sous `max_bytes`.
fn lighten(mut tiles: Vec<(SystemTime, u64, PathBuf)>, max_bytes: u64) {
    let mut total: u64 = tiles.iter().map(|(_, size, _)| size).sum();
    tiles.sort_by_key(|(modified, _, _)| *modified);
    for (_, size, path) in tiles {
        if total <= max_bytes {
            break;
        }
        if fs::remove_file(&path).is_ok() {
            let _ = fs::remove_file(path.with_extension("info"));
            total -= size;
        }
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Écrit à côté puis renomme : une coupure ne laisse jamais une image à moitié écrite.
fn replace(path: &Path, bytes: &[u8]) -> io::Result<()> {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
    let temporary = path.with_extension(format!("{}-{unique}.tmp", std::process::id()));
    fs::write(&temporary, bytes)?;
    fs::rename(&temporary, path).inspect_err(|_| {
        let _ = fs::remove_file(&temporary);
    })
}

/// Images de l'arborescence z/x/y, avec leur date et leur taille.
fn collect(folder: &Path, depth: u8, tiles: &mut Vec<(SystemTime, u64, PathBuf)>) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if depth < 2 {
            collect(&path, depth + 1, tiles);
        } else if path.extension().is_some_and(|e| e == "png")
            && let Ok(meta) = entry.metadata()
        {
            tiles.push((meta.modified().unwrap_or(UNIX_EPOCH), meta.len(), path));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: TileId = TileId::new(5, 16, 11);
    const HOUR: Duration = Duration::from_secs(3600);

    #[test]
    fn reads_back_what_was_written() {
        let folder = tempfile::tempdir().unwrap();
        let cache = TileCache::new(folder.path());
        assert_eq!(cache.read(ID), None);
        cache.write(ID, b"image", Some("\"v1\""), HOUR).unwrap();
        let tile = cache.read(ID).unwrap();
        assert_eq!(tile.bytes, b"image");
        assert_eq!(tile.etag.as_deref(), Some("\"v1\""));
        assert!(tile.fresh);
    }

    #[test]
    fn expired_tiles_stay_readable() {
        let folder = tempfile::tempdir().unwrap();
        let cache = TileCache::new(folder.path());
        cache.write(ID, b"image", None, Duration::ZERO).unwrap();
        assert!(!cache.read(ID).unwrap().fresh);
        cache.touch(ID, None, HOUR).unwrap();
        assert!(cache.read(ID).unwrap().fresh);
    }

    #[test]
    fn prune_removes_the_oldest_first() {
        let folder = tempfile::tempdir().unwrap();
        let cache = TileCache::new(folder.path());
        for y in 0..4 {
            let id = TileId::new(3, 1, y);
            cache.write(id, &[0; 100], None, HOUR).unwrap();
            let file = fs::File::options()
                .write(true)
                .open(cache.path(id, "png"))
                .unwrap();
            file.set_modified(UNIX_EPOCH + HOUR * (y + 1)).unwrap();
        }
        cache.prune(200);
        let left: Vec<bool> = (0..4)
            .map(|y| cache.read(TileId::new(3, 1, y)).is_some())
            .collect();
        assert_eq!(left, [false, false, true, true]);
    }
}
