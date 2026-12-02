//! Resolves catalog selections and applies them under the appearance operation lock.

use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use anyhow::{ensure, Context, Result};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use super::catalog::{self, Card, Entry, Kind, Source};
use super::{provider, DesktopWallpapers, APPLETSRC_REL};
use crate::{dependency_registry, operation, paths, profile};

pub(crate) fn remembered_path(theme: &str) -> PathBuf {
    paths::theme_root()
        .join("wallpaper-selections")
        .join(format!("{theme}.json"))
}

fn remembered(theme: &str) -> Result<Value> {
    match fs::read(remembered_path(theme)) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Value::Null),
        Err(error) => Err(error.into()),
    }
}

#[derive(Default)]
pub(crate) struct ThemeSelection {
    pub(crate) keep_current: bool,
    pub(crate) suppress_legacy: bool,
    pub(crate) picked: Option<Card>,
    pub(crate) reason: Option<&'static str>,
    scaling: Option<String>,
    skipped_id: Option<String>,
}

impl ThemeSelection {
    pub(crate) fn report(&self) -> Value {
        let selected = self.picked.as_ref().map(|card| {
            let metadata = card.local_path.as_ref().and_then(|path| fs::metadata(path).ok());
            let size = metadata.as_ref().map(fs::Metadata::len);
            let modified = metadata.and_then(|meta| meta.modified().ok());
            json!({"id": card.entry.id, "title": card.entry.title, "type": card.entry.kind,
                "path": card.local_path, "scaling": self.scaling, "size": size, "modified": modified})
        });
        json!({"selected": selected, "keep_current": self.keep_current, "suppress_legacy": self.suppress_legacy,
            "reason": self.reason, "skipped_id": self.skipped_id})
    }

    pub(crate) fn apply(&self, theme: &str, prepared: &Path) -> Result<()> {
        if let Some(card) = &self.picked {
            let path = apply_to_desktops(
                card,
                self.scaling.as_deref(),
                &observations()?,
                Some(prepared),
            )?;
            record_selection(theme, &card.entry, self.scaling.as_deref(), &path, false)?;
        }
        Ok(())
    }
}

fn record_selection(
    theme: &str,
    entry: &Entry,
    scaling: Option<&str>,
    path: &Path,
    explicit: bool,
) -> Result<()> {
    let mut state = remembered(theme)?;
    state["displayed"] = json!({"id": entry.id, "path": path});
    if explicit {
        state["id"] = json!(entry.id);
        state["identity"] = json!(selection_identity(entry)?);
        state["scaling"] = json!(scaling);
    }
    dependency_registry::atomic_json(&remembered_path(theme), &state)
}

fn selection_identity(entry: &Entry) -> Result<String> {
    Ok(crate::share::sha256_hex(&serde_json::to_vec(&(
        entry.kind,
        &entry.source,
    ))?))
}

pub fn model(name: Option<&str>) -> Result<Value> {
    let active = profile::get_active_profile().unwrap_or_default();
    let names: Vec<_> = profile::list_profiles()?
        .into_iter()
        .map(|profile| profile.name)
        .collect();
    let name = name
        .or((!active.is_empty()).then_some(&active))
        .or_else(|| names.first().map(String::as_str));
    let providers = provider::list();
    let library = catalog::library_dir();
    let Some(name) = name else {
        return Ok(
            json!({"themes": names, "active_theme": active, "providers": providers, "library": library, "items": []}),
        );
    };
    let catalog = catalog::list(Some(name))?;
    let actual = if name == active {
        observations()
            .ok()
            .map(|screens| {
                screens
                    .values()
                    .map(provider::displayed_path)
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    let state = remembered(name)?;
    let legacy_path = fs::read_to_string(paths::profile_dir(name)?.join("wallpaper/source")).ok();
    let mut items = Vec::with_capacity(catalog.items.len());
    for card in &catalog.items {
        let mut value = serde_json::to_value(card)?;
        let path = card.local_path.as_ref().and_then(|path| path.to_str());
        let displayed = &state["displayed"];
        let installed = provider::for_kind(card.entry.kind).is_ok();
        value["provider_available"] = json!(installed);
        value["active"] = json!(
            !actual.is_empty()
                && actual
                    .iter()
                    .all(|current| current.as_deref().is_some_and(|current| {
                        Some(current) == path
                            || (displayed["id"] == card.entry.id && displayed["path"] == current)
                            || (card.entry.id == catalog::LEGACY_ID
                                && legacy_path.as_deref().map(str::trim) == Some(current))
                    }))
        );
        items.push(value);
    }
    Ok(
        json!({"themes": names, "active_theme": active, "theme": name, "providers": providers,
        "library": library, "default_id": catalog.default_id, "items": items}),
    )
}

pub(crate) fn resolve_theme(theme: &str, keep: bool) -> Result<ThemeSelection> {
    if keep {
        return Ok(ThemeSelection {
            keep_current: true,
            ..ThemeSelection::default()
        });
    }
    let catalog = catalog::list(Some(theme))?;
    let remembered = remembered(theme)?;
    let last = remembered["id"].as_str();
    let picked = last
        .and_then(|id| {
            catalog
                .items
                .iter()
                .position(|card| card.entry.id == id && !card.hidden)
        })
        .or_else(|| {
            catalog.default_id.as_ref().and_then(|id| {
                catalog
                    .items
                    .iter()
                    .position(|card| card.entry.id == *id && !card.hidden)
            })
        });
    let Some(picked) = picked else {
        return Ok(ThemeSelection {
            suppress_legacy: catalog
                .items
                .iter()
                .any(|card| card.entry.id == catalog::LEGACY_ID && card.hidden),
            ..ThemeSelection::default()
        });
    };
    let mut items = catalog.items;
    let card = items.remove(picked);
    if card.entry.id == catalog::LEGACY_ID && last != Some(catalog::LEGACY_ID) {
        return Ok(ThemeSelection::default());
    }
    let explicit = last == Some(card.entry.id.as_str())
        && remembered["identity"] == selection_identity(&card.entry)?;
    let reason = if card.entry.kind == Kind::Video && !explicit {
        Some("video_requires_confirmation")
    } else if card.local_path.is_none() {
        Some("media_unavailable")
    } else if provider::for_kind(card.entry.kind).is_err() {
        Some("provider_unavailable")
    } else {
        None
    };
    if let Some(reason) = reason {
        let fallback = items.iter().any(|other| {
            other.entry.id == catalog::LEGACY_ID && !other.hidden && other.local_path.is_some()
        });
        return Ok(ThemeSelection {
            keep_current: !fallback,
            reason: Some(reason),
            skipped_id: Some(card.entry.id),
            ..ThemeSelection::default()
        });
    }
    let scaling = explicit
        .then(|| remembered["scaling"].as_str())
        .flatten()
        .map(str::to_owned);
    Ok(ThemeSelection {
        picked: Some(card),
        scaling,
        ..ThemeSelection::default()
    })
}

pub(crate) fn live_references() -> Result<Vec<PathBuf>> {
    let layout = paths::live_path(APPLETSRC_REL);
    let walls = match fs::read_to_string(layout) {
        Ok(content) => crate::layout::desktop_wallpapers(&content),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error.into()),
    };
    Ok(walls
        .values()
        .flat_map(provider::referenced_paths)
        .map(PathBuf::from)
        .collect())
}

pub(crate) fn live_contains(cache_id: &str) -> Result<bool> {
    let layout = paths::live_path(APPLETSRC_REL);
    match fs::read_to_string(layout) {
        Ok(text) if text.contains(cache_id) => return Ok(true),
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    if !crate::field::no_apply() && std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_some() {
        return Ok(super::observe_draft()?.values().any(|wallpaper| {
            wallpaper
                .settings()
                .iter()
                .any(|(_, value)| value.contains(cache_id))
        }));
    }
    Ok(false)
}

fn observations() -> Result<DesktopWallpapers> {
    let mut actual = super::observe_draft()?;
    actual.retain(|_, screen| screen.screen.is_some());
    ensure!(
        !actual.is_empty(),
        "Plasma has no connected desktop available for wallpaper"
    );
    Ok(actual)
}

/// Start background downloads for every remote image of a theme so the photos
/// become ready without an explicit Download. Videos are never prefetched (too
/// heavy and they require explicit consent). Errors (offline, network disabled)
/// are swallowed: prefetch is best-effort and must never break the catalogue.
pub fn prefetch(theme: Option<&str>) -> Result<Value> {
    let name = match theme {
        Some(name) => name.to_owned(),
        None => profile::get_active_profile()?,
    };
    let catalog = catalog::list(Some(&name))?;
    let mut started = Vec::new();
    let mut running = Vec::new();
    for card in &catalog.items {
        if card.entry.kind != Kind::Image || !matches!(card.entry.source, Source::Remote { .. }) {
            continue;
        }
        if super::download::cached_file(&card.entry).is_some() {
            continue;
        }
        if super::download::is_running(&card.entry) {
            running.push(card.entry.id.clone());
            continue;
        }
        if super::download::start(Some(&name), &card.entry.id).is_ok() {
            started.push(card.entry.id.clone());
        }
    }
    Ok(json!({"theme": name, "started": started, "running": running}))
}

pub fn current() -> Result<Value> {
    let screens = observations()?;
    let current: Vec<_> = screens
        .iter()
        .map(|(id, screen)| {
            json!({
                "containment": id, "screen": screen.screen, "plugin": screen.plugin,
                "path": provider::displayed_path(screen), "fill_mode": screen.fill_mode,
            })
        })
        .collect();
    Ok(json!(current))
}

/// Materialise bundle files outside the updatable theme and pre-apply backups.
fn stable_package_file(path: &Path) -> Result<PathBuf> {
    let directory = super::storage_dir().join("assets");
    fs::create_dir_all(&directory)?;
    let mut temporary = tempfile::NamedTempFile::new_in(&directory)?;
    let mut input = fs::File::open(path)?;
    let mut hash = Sha256::new();
    let mut buffer = [0u8; 65536];
    loop {
        let count = input.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        hash.update(&buffer[..count]);
        temporary.write_all(&buffer[..count])?;
    }
    let extension = path
        .extension()
        .and_then(|s| s.to_str())
        .context("Wallpaper has no file extension")?;
    ensure!(
        extension.bytes().all(|byte| byte.is_ascii_alphanumeric()),
        "Invalid wallpaper extension"
    );
    let target = directory.join(format!("{:x}.{extension}", hash.finalize()));
    if !target.exists() {
        temporary.as_file().sync_all()?;
        temporary
            .persist_noclobber(&target)
            .map_err(|error| error.error)?;
        fs::File::open(directory)?.sync_all()?;
    }
    ensure!(
        target.is_file() && !target.is_symlink(),
        "Invalid bundled wallpaper copy"
    );
    Ok(target)
}

fn apply_to_desktops(
    card: &Card,
    scaling: Option<&str>,
    before: &DesktopWallpapers,
    prepared: Option<&Path>,
) -> Result<PathBuf> {
    let original = card
        .local_path
        .as_deref()
        .context("Wallpaper media is unavailable locally")?;
    let asset = if let Source::Bundled { path } = &card.entry.source {
        let frozen = prepared
            .map(|dir| catalog::bundled_file(dir, path))
            .transpose()?;
        let source = frozen.as_deref().unwrap_or(original);
        super::download::validate_media(source, card.entry.kind)?;
        stable_package_file(source)?
    } else {
        super::download::validate_media(original, card.entry.kind)?;
        original.to_path_buf()
    };
    let selected = provider::for_kind(card.entry.kind)?.selection(&asset, scaling)?;
    let mut expected = DesktopWallpapers::new();
    for (id, old) in before {
        let mut next = selected.clone();
        next.screen = old.screen;
        if next.fill_mode.is_none() {
            next.fill_mode = Some(if old.plugin == next.plugin {
                old.fill_mode.unwrap_or(2)
            } else {
                2
            });
        }
        expected.insert(id.clone(), next);
    }
    let layout = super::draft_layout_path()?;
    if crate::field::no_apply() {
        let updated = crate::layout::with_wallpapers(&fs::read_to_string(&layout)?, &expected);
        crate::gui_api::write_bytes(&layout, updated.as_bytes(), None)?;
    } else {
        for wallpaper in expected.values() {
            provider::set_wallpaper(
                wallpaper.screen.context("Plasma screen disappeared")?,
                wallpaper,
            )?;
        }
    }
    let actual = observations()?;
    ensure!(
        actual.iter().all(|(id, state)| expected
            .get(id)
            .is_some_and(|wanted| state.screen == wanted.screen))
            && super::same_wallpapers(&expected, &actual),
        "Plasma did not apply the expected wallpaper to every screen"
    );
    super::persist_confirmed_wallpaper(&layout, &expected)?;
    super::wait_for_wallpaper_config(&layout, &expected)?;
    Ok(asset)
}

pub fn apply(name: Option<&str>, id: &str, scaling: Option<&str>) -> Result<Value> {
    let _guard = operation::MutationGuard::acquire()?;
    let active = profile::get_active_profile()?;
    let name = name.unwrap_or(&active);
    ensure!(
        name == active,
        "The selected wallpaper collection is no longer active"
    );
    let catalog = catalog::list(Some(name))?;
    let card = catalog
        .items
        .iter()
        .find(|card| card.entry.id == id && !card.hidden)
        .context("Unknown or hidden wallpaper")?;
    provider::for_kind(card.entry.kind)?;
    ensure!(
        card.local_path.is_some(),
        "Wallpaper media is unavailable locally"
    );
    let layout = super::draft_layout_path()?;
    let before = observations()?;
    super::wait_for_wallpaper_config(&layout, &before)?;
    let saved_layout = fs::read_to_string(&layout)?;
    let state = remembered_path(name);
    operation::with_source("wallpaper", || {
        operation::run(name, || {
            let operation_id = operation::current_id().context("Missing wallpaper operation")?;
            let report = json!({
                "kind": "live", "wallpaper": true, "theme": name, "wallpaper_id": id, "operation_id": operation_id,
            });
            operation::note_report(report.clone())?;
            operation::prepare_live(
                &paths::backups_dir().join(&operation_id),
                vec![
                    layout.clone(),
                    paths::live_path(".config/kdeglobals"),
                    state.clone(),
                    paths::theme_root().join("apply-journal"),
                ],
                [],
            )?;
            let file = apply_to_desktops(card, scaling, &before, None)?;
            crate::undo::record_wallpaper(&saved_layout, APPLETSRC_REL)?;
            record_selection(name, &card.entry, scaling, &file, true)?;
            Ok(report)
        })
    })
}
