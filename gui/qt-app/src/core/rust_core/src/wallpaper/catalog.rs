//! Portable wallpaper collections and local additions keyed by theme name.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Component, Path, PathBuf};

use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};

use crate::{dependency_registry, operation::MutationGuard, paths, profile, theme};

const RESOURCE_ROOT: &str = "wallpaper-collection";
pub(crate) const LEGACY_ID: &str = "legacy-wallpaper";
const USER_PREFIX: &str = "user-";
pub(crate) const DOWNLOAD_LIMIT: u64 = 1024 * 1024 * 1024;

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Image,
    Video,
}

impl Kind {
    fn accepts(self, path: &Path) -> bool {
        let extension = path.extension().and_then(|s| s.to_str()).unwrap_or("");
        let extensions: &[&str] = match self {
            Self::Image => &["jpg", "jpeg", "png", "webp", "bmp"],
            Self::Video => &["mp4", "webm", "mkv", "mov"],
        };
        extensions
            .iter()
            .any(|ext| ext.eq_ignore_ascii_case(extension))
    }
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Source {
    Bundled {
        path: String,
    },
    Remote {
        url: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        size: Option<u64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sha256: Option<String>,
    },
    Local {
        path: PathBuf,
    },
}

#[derive(Debug, Default, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct Metadata {
    pub author: Option<String>,
    pub license: Option<String>,
    pub original_url: Option<String>,
    pub attribution: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub duration_ms: Option<u64>,
    pub redistributable: bool,
    pub preview_redistributable: bool,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub id: String,
    pub title: String,
    #[serde(rename = "type")]
    pub kind: Kind,
    pub source: Source,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview: Option<String>,
    #[serde(default)]
    pub metadata: Metadata,
}

#[derive(Debug, Default, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Collection {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_id: Option<String>,
    #[serde(default)]
    pub items: Vec<Entry>,
}

pub(crate) fn source_url(value: &str) -> Result<url::Url> {
    ensure!(
        value.len() <= 4096 && !value.chars().any(char::is_control),
        "Invalid wallpaper URL"
    );
    let url = url::Url::parse(value).context("Invalid wallpaper URL")?;
    ensure!(
        url.scheme() == "https"
            && url.host().is_some()
            && url.username().is_empty()
            && url.password().is_none()
            && url.fragment().is_none(),
        "Wallpaper URL must use HTTPS without credentials or a fragment"
    );
    Ok(url)
}

fn validate_resource(path: &str, kind: Kind) -> Result<()> {
    let relative = Path::new(path);
    ensure!(
        !path.contains('\\')
            && !path.chars().any(char::is_control)
            && relative.strip_prefix(RESOURCE_ROOT).is_ok()
            && relative
                .components()
                .all(|part| matches!(part, Component::Normal(_)))
            && path.split('/').all(|part| !matches!(part, "" | "." | ".."))
            && kind.accepts(relative),
        "Invalid wallpaper collection resource: {path}"
    );
    Ok(())
}

impl Entry {
    fn validate(&self, portable: bool) -> Result<()> {
        paths::validate_profile_name(&self.id).context("Invalid wallpaper ID")?;
        ensure!(
            if portable {
                self.id != LEGACY_ID && !self.id.starts_with(USER_PREFIX)
            } else {
                self.id.starts_with(USER_PREFIX)
            },
            "Reserved wallpaper ID: {}",
            self.id
        );
        ensure!(
            !self.title.trim().is_empty()
                && self.title.len() <= 512
                && !self.title.chars().any(char::is_control),
            "Invalid wallpaper title"
        );
        match &self.source {
            Source::Bundled { path } if portable => validate_resource(path, self.kind)?,
            Source::Remote { url, size, sha256 } => {
                source_url(url)?;
                ensure!(
                    size.is_none_or(|bytes| (1..=DOWNLOAD_LIMIT).contains(&bytes)),
                    "Invalid wallpaper size"
                );
                ensure!(
                    sha256.as_ref().is_none_or(
                        |sum| sum.len() == 64 && sum.bytes().all(|b| b.is_ascii_hexdigit())
                    ),
                    "Invalid wallpaper SHA-256"
                );
            }
            Source::Local { path } if !portable => {
                ensure!(
                    path.is_absolute() && self.kind.accepts(path),
                    "Invalid local wallpaper path"
                );
            }
            _ => anyhow::bail!("Invalid source for wallpaper {}", self.id),
        }
        if let Some(preview) = &self.preview {
            ensure!(
                portable,
                "User wallpaper collection cannot name a package preview"
            );
            validate_resource(preview, Kind::Image)?;
        }
        if let Some(url) = &self.metadata.original_url {
            source_url(url)?;
        }
        Ok(())
    }
}

impl Collection {
    pub(crate) fn validate(&self) -> Result<()> {
        ensure!(self.items.len() <= 1024, "Too many bundled wallpapers");
        let mut ids = BTreeSet::new();
        for entry in &self.items {
            entry.validate(true)?;
            ensure!(
                ids.insert(entry.id.as_str()),
                "Duplicate wallpaper ID: {}",
                entry.id
            );
        }
        if let Some(id) = &self.default_id {
            ensure!(ids.contains(id.as_str()), "Unknown default wallpaper: {id}");
        }
        Ok(())
    }

    pub(crate) fn resources(&self) -> impl Iterator<Item = &str> {
        self.items.iter().flat_map(|entry| {
            let media = match &entry.source {
                Source::Bundled { path } => Some(path.as_str()),
                _ => None,
            };
            media.into_iter().chain(entry.preview.as_deref())
        })
    }

    pub(crate) fn for_public_export(&self) -> Self {
        let mut collection = self.clone();
        collection.items.retain_mut(|entry| {
            if !entry.metadata.preview_redistributable {
                entry.preview = None;
            }
            !matches!(entry.source, Source::Bundled { .. }) || entry.metadata.redistributable
        });
        if collection
            .default_id
            .as_ref()
            .is_some_and(|id| !collection.items.iter().any(|entry| &entry.id == id))
        {
            collection.default_id = None;
        }
        collection
    }
}

/// Resolve a package asset without following links inside the package.
pub(crate) fn bundled_file(root: &Path, relative: &str) -> Result<PathBuf> {
    let mut path = root.to_path_buf();
    for part in Path::new(relative).components() {
        let Component::Normal(name) = part else {
            anyhow::bail!("Invalid wallpaper path")
        };
        path.push(name);
        ensure!(
            !fs::symlink_metadata(&path)?.is_symlink(),
            "Linked wallpaper resource: {relative}"
        );
    }
    ensure!(path.is_file(), "Missing wallpaper resource: {relative}");
    Ok(path)
}

#[derive(Default, Deserialize, Serialize)]
#[serde(default)]
struct Additions {
    items: Vec<Entry>,
    hidden: BTreeSet<String>,
    default_id: Option<String>,
}

#[derive(Serialize)]
pub struct Catalog {
    pub theme: String,
    pub default_id: Option<String>,
    pub user_default_id: Option<String>,
    pub items: Vec<Card>,
}

#[derive(Serialize)]
pub struct Card {
    #[serde(flatten)]
    pub entry: Entry,
    pub user: bool,
    pub hidden: bool,
    pub local_path: Option<PathBuf>,
    pub poster_path: Option<PathBuf>,
    pub download: Option<super::download::Job>,
}

pub fn library_dir() -> PathBuf {
    paths::data_home().join("wallpapers")
}

fn additions_path(name: &str) -> PathBuf {
    paths::theme_root()
        .join("wallpaper-catalogs")
        .join(format!("{name}.json"))
}

fn additions(name: &str) -> Result<Additions> {
    let bytes = match fs::read(additions_path(name)) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(Additions::default())
        }
        Err(error) => return Err(error.into()),
    };
    let data: Additions =
        serde_json::from_slice(&bytes).context("Invalid local wallpaper collection")?;
    for entry in &data.items {
        entry.validate(false)?;
    }
    Ok(data)
}

fn open(name: Option<&str>) -> Result<(String, PathBuf, Collection)> {
    let name = match name {
        Some(name) => name.to_owned(),
        None => profile::get_active_profile()?,
    };
    let root = paths::profile_dir(&name)?;
    ensure!(
        root.is_dir() && !root.is_symlink(),
        "Theme not found: {name}"
    );
    let mut collection = Collection::default();
    if theme::is_package(&root) {
        let package = theme::load(&root)?;
        collection = package.wallpaper_collection.unwrap_or_default();
        if let Some(path) = package.wallpaper {
            let title = Path::new(&path)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("Wallpaper")
                .to_owned();
            collection.items.push(Entry {
                id: LEGACY_ID.into(),
                title,
                kind: Kind::Image,
                source: Source::Bundled { path },
                preview: None,
                metadata: Metadata::default(),
            });
            if collection.default_id.is_none() {
                collection.default_id = Some(LEGACY_ID.into());
            }
        }
    }
    Ok((name, root, collection))
}

pub fn list(name: Option<&str>) -> Result<Catalog> {
    let (name, root, collection) = open(name)?;
    let local = additions(&name)?;
    let user_default_id = local.default_id.filter(|id| {
        !local.hidden.contains(id)
            && collection
                .items
                .iter()
                .chain(&local.items)
                .any(|entry| &entry.id == id)
    });
    let default_id = user_default_id.clone().or_else(|| {
        collection
            .default_id
            .filter(|id| !local.hidden.contains(id))
    });
    let items = collection
        .items
        .into_iter()
        .map(|entry| (entry, false))
        .chain(local.items.into_iter().map(|entry| (entry, true)))
        .map(|(entry, user)| {
            let local_path = match &entry.source {
                Source::Bundled { path } => bundled_file(&root, path).ok(),
                Source::Local { path } if path.is_file() => Some(path.clone()),
                Source::Remote { .. } => super::download::cached_file(&entry),
                Source::Local { .. } => None,
            };
            let poster_path = entry
                .preview
                .as_deref()
                .and_then(|relative| bundled_file(&root, relative).ok())
                .or_else(|| {
                    if entry.kind == Kind::Image {
                        local_path.clone()
                    } else {
                        None
                    }
                });
            Card {
                download: super::download::entry_state(&entry),
                hidden: local.hidden.contains(&entry.id),
                entry,
                user,
                local_path,
                poster_path,
            }
        })
        .collect();
    Ok(Catalog {
        theme: name,
        default_id,
        user_default_id,
        items,
    })
}

fn edit<T>(name: &str, update: impl FnOnce(&Collection, &mut Additions) -> Result<T>) -> Result<T> {
    let _guard = MutationGuard::acquire()?;
    let (name, _, collection) = open(Some(name))?;
    let mut local = additions(&name)?;
    let result = update(&collection, &mut local)?;
    dependency_registry::atomic_json(&additions_path(&name), &local)?;
    Ok(result)
}

pub fn add(name: &str, kind: Kind, title: &str, source: Source) -> Result<Entry> {
    edit(name, |_, local| {
        ensure!(local.items.len() < 1024, "Too many user wallpapers");
        let source = match source {
            Source::Local { path } => {
                let path = path
                    .canonicalize()
                    .context("Local wallpaper is unavailable")?;
                ensure!(path.is_file(), "Local wallpaper must be a file");
                Source::Local { path }
            }
            source => source,
        };
        let nonce = tempfile::Builder::new()
            .prefix(USER_PREFIX)
            .rand_bytes(24)
            .tempfile()?;
        let id = nonce
            .path()
            .file_name()
            .and_then(|s| s.to_str())
            .context("Could not generate wallpaper ID")?;
        let entry = Entry {
            id: id.into(),
            title: title.trim().into(),
            kind,
            source,
            preview: None,
            metadata: Metadata::default(),
        };
        entry.validate(false)?;
        local.items.push(entry.clone());
        Ok(entry)
    })
}

pub fn remove(name: &str, id: &str) -> Result<()> {
    edit(name, |_, local| {
        let before = local.items.len();
        local.items.retain(|entry| entry.id != id);
        ensure!(local.items.len() != before, "Unknown user wallpaper: {id}");
        if local.default_id.as_deref() == Some(id) {
            local.default_id = None;
        }
        Ok(())
    })
}

pub fn set_hidden(name: &str, id: &str, hidden: bool) -> Result<()> {
    edit(name, |collection, local| {
        if hidden {
            ensure!(
                collection.items.iter().any(|entry| entry.id == id),
                "Unknown bundled wallpaper: {id}"
            );
            local.hidden.insert(id.into());
        } else {
            local.hidden.remove(id);
        }
        Ok(())
    })
}

pub fn set_default(name: &str, id: Option<&str>) -> Result<()> {
    edit(name, |collection, local| {
        if let Some(id) = id {
            ensure!(
                !local.hidden.contains(id)
                    && collection
                        .items
                        .iter()
                        .chain(&local.items)
                        .any(|entry| entry.id == id),
                "Unknown or hidden wallpaper: {id}"
            );
        }
        local.default_id = id.map(str::to_owned);
        Ok(())
    })
}
