# Wallpaper Manager v1

Kolira keeps wallpaper collections per theme. Each collection can combine images
and videos from the theme package, existing local files and HTTPS downloads.
The Wallpapers page opens the active theme by default. You can edit other
collections there and apply items from the active theme. Changes to a
collection take effect on the desktop only when you apply an item or its theme.

## Files and downloads

| Location | Contents |
| --- | --- |
| `$XDG_DATA_HOME/wallpapers` | KDE's user wallpaper library and the starting location of Kolira's local file picker |
| `$XDG_CONFIG_HOME/kolira/wallpaper-catalogs` | User additions, hidden bundled entries, and user defaults |
| `$XDG_CONFIG_HOME/kolira/wallpaper-selections` | Last explicit selection and its display settings for each theme |
| `$XDG_DATA_HOME/kolira-wallpapers/downloads` | Shared downloadable media and job state |
| `$XDG_DATA_HOME/kolira-wallpapers/assets` | Stable copies of applied bundle files, used across theme updates and recovery |

Adding or removing a reference leaves the original local file untouched. The
existing picker, previous and next commands still use the configured legacy
wallpaper directory and its usual ordering.

Download starts on request, and the remote photos of the active theme are also
prefetched in the background (GUI and Wallpaper Quick Switch) so they become
ready without an explicit Download; videos are never prefetched. A short-lived
Rust worker reports bytes received and total size when available. It follows a
bounded number of HTTPS redirects to public addresses, caps media at 1 GiB,
checks the format and any declared size and SHA-256, then publishes the file
atomically. Kolira honours `network_enabled` and `KTM_OFFLINE=1` for downloads;
prefetch is best-effort and stays silent when offline. Local media works offline.
Cancel stops the worker after its current network read or timeout. Retry starts
a new transfer. The cache does not evict files automatically. Removing a cached
copy leaves the catalog entry and protects files referenced by Plasma, the
apply journal or retained restoration snapshots.

## Providers and switching

The provider registry maps media types to installed Plasma wallpaper adapters.
Plasma Image exposes crop, fit, stretch, tiling and centring. Smart Video
Wallpaper Reborn exposes crop, fit and stretch. Its additional playback,
hardware decoding and power settings are available in Plasma's wallpaper
configuration. Kolira discovers the optional provider and lists its AUR
package in Dependencies for explicit installation.

The audited provider version is v2.17.0. Its source package contains GPLv2
and the plugin metadata says GPLv2+. The AUR listing uses GPL3 as its
package label. [Upstream metadata](https://github.com/luisbocanegra/plasma-smart-video-wallpaper-reborn/blob/v2.17.0/package/metadata.json) · [AUR package](https://aur.archlinux.org/packages/plasma6-wallpapers-smart-video-wallpaper-reborn)

The application uses one selection on every connected screen of the current
activity, verifies each resulting Plasma configuration and records the
operation in History. Recovery restores the wallpaper settings from the
operation's preceding state. When Plasma confirms the change live while the
active provider's saved values lag, Kolira synchronizes those values through
KConfig. A display disconnected during a later wallpaper change keeps its
previous wallpaper when it returns. Different selections per screen, playlists and
the future Kolira renderer are separate work.

On theme Apply, Kolira tries the user's last successful visible selection,
then the user's default, then the package default. Video starts automatically
after the user has explicitly applied that same video entry and source.
The legacy `wallpaper` entry can supply a
static fallback. A selection which needs a download, a provider or consent
keeps the current wallpaper when no local fallback is available, and Apply
reports the reason. A partial theme without any wallpaper selection retains
the usual rollback to baseline. `--keep-wallpaper` preserves the current
wallpaper. Preview and Apply use the same selector.

Wallpaper Quick Switch uses the same overlay and accepts `Tab` to change type,
arrows to select, Enter to act and Esc to close. It lists only items that can be
applied right now — the media is available locally and a provider is installed;
not-downloaded or provider-less items stay in the full GUI. The launcher is
`kolira-quick-switch --wallpapers`. `Meta+Shift+K` is assigned on install in
Plasma when available. Kolira checks that KGlobalAccel has activated the action
for physical keyboard input. If another action owns it, Wallpaper Quick Switch
stays unassigned and offers binding in Settings.

## Portable format

`wallpaper_collection` is optional in `kolira/theme@2`. A typical remote entry
looks like this.

```json
{
  "wallpaper_collection": {
    "items": [
      {
        "id": "clouds-transformation",
        "title": "Clouds transformation",
        "type": "video",
        "source": {
          "kind": "remote",
          "url": "https://upload.wikimedia.org/wikipedia/commons/7/73/Clouds_transformation.webm",
          "size": 478343,
          "sha256": "e05df6f8fb46ade2961f88fbb1c105c26c8152513ef3370bf81c91d31dc94bb9"
        },
        "preview": "wallpaper-collection/clouds.jpg",
        "metadata": {
          "author": "Igor da Bari",
          "license": "CC-BY-4.0",
          "original_url": "https://commons.wikimedia.org/wiki/File:Clouds_transformation.webm",
          "attribution": "Resized frame from the original video",
          "width": 1920,
          "height": 1080,
          "duration_ms": 17066,
          "preview_redistributable": true
        }
      }
    ]
  }
}
```

Use distinct, stable IDs and optionally set `default_id`. The reserved IDs
`legacy-wallpaper` and the prefix `user-` are used by Kolira. A bundled
source is `{"kind":"bundled","path":"wallpaper-collection/example.png"}`.
Bundled media and posters are regular files under `wallpaper-collection/`.
Supported file formats are JPG, PNG, WebP, BMP, MP4, WebM, MKV and MOV.
Metadata, declared remote size and SHA-256 are optional. Kolira's bundled
remote entries provide SHA-256. The managed provider accepts typed settings
from the user. Portable snapshots omit raw Smart Video wallpaper settings.

Private export includes declared portable media. Public export includes only
bundled media marked `redistributable` and posters marked
`preview_redistributable`. Set these flags only when the resource's licence
allows redistribution. Both export modes preserve remote sources.
`export --no-wallpaper` omits the collection and its resources. Theme
updates preserve user additions in a separate file. Retain item IDs across
updates so hidden entries and selections keep their meaning.

### Everforest demo

- *Clouds transformation*, Igor da Bari, CC BY 4.0. The poster is a single
  frame extracted at five seconds and resized to 640 pixels wide. [Original and attribution](https://commons.wikimedia.org/wiki/File:Clouds_transformation.webm) · [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/)
- *Rainbow over Murchison Falls*, BMKME, CC0 1.0. The poster is a single
  frame extracted at two seconds and resized to 640 pixels wide. [Original and attribution](https://commons.wikimedia.org/wiki/File:V8.webm) · [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/)

## Bundled collections

Every packaged theme ships a `wallpaper_collection`. Each theme includes three
free-license photos (2K/4K stills from Wikimedia Commons, chosen to match the
theme palette) plus the theme's legacy `wallpaper` fallback. `sakura-dream`
additionally includes a falling-petal video (*Hanafubuki*, CC BY-SA 4.0) with a
bundled poster frame. Photo and video entries are `remote`: the media is not
committed to the repository, downloads start on request (photos of the active
theme are also prefetched in the background), and each entry pins its byte size
and SHA-256. All items are marked `redistributable`; attribution and
`original_url` are recorded per entry.

| Theme | Wallpapers |
|---|---|
| `asuka-eva2` | 3 dark red/black abstracts |
| `dracula` | 3 violet nebulae |
| `everforest` | 3 misty green forests (+ 2 demo videos) |
| `frutiger-aero` | 3 aqua underwater/blue-water stills |
| `frutiger-aero-light` | 3 bright blue-sky/white-cloud stills |
| `glass` | 3 monochrome Saturn/Moon stills |
| `material-you` | 3 soft blue gradient/water stills |
| `minecraft-overworld-dark` | 3 green terraced-field/mossy-stone stills |
| `Paper` | 3 warm watercolour landscapes |
| `sakura-dream` | 3 pink cherry-blossom stills + 1 falling-petal video |

## CLI

```text
kolira wallpaper library-dir
kolira wallpaper list [THEME]
kolira wallpaper providers
kolira wallpaper current --json
kolira wallpaper add THEME <image|video> TITLE FILE_OR_HTTPS_URL
kolira wallpaper <remove|hide|show> THEME ID
kolira wallpaper default THEME [ID]
kolira wallpaper download THEME ID
kolira wallpaper prefetch [THEME]
kolira wallpaper cancel JOB_ID
kolira wallpaper jobs
kolira wallpaper cache list
kolira wallpaper cache remove JOB_ID
kolira wallpaper apply THEME ID [--scaling=MODE]
```

Catalog and job operations use JSON. The existing textual
`kolira wallpaper dir` and `kolira wallpaper current` remain available.
GUI, the overlay and CLI use the same Rust operations via `kolira core`.
