# Kolira

**A theme manager for KDE Plasma that helps you change your desktop without losing the look you had before.**

[**English**](README.md) · [Русский](README_RU.md)

Kolira brings your desktop appearance into one place. Save the setup you like, build a new theme from installed components or a colour palette, preview what will change, and switch between themes from the desktop app or the command line.

A theme can cover more than Plasma colours: window decorations, icons, cursors, GTK/Qt settings, wallpaper, terminals and supported applications. You decide which parts belong to a theme.

> **What makes switching different?** If Theme A doesn't specify a cursor, Theme B changes it, and you switch back to A, Kolira can restore the cursor from before B. It tracks changes made during theme application instead of simply stacking settings on top of each other. See [theme restoration](docs/THEMES.md) for the details and limitations.

## What you can do

- **Save your current desktop** as a reusable theme. The installer can also save your original look on first setup.
- **Explore and apply themes** in a native Qt/QML + Kirigami app for Plasma 6.
- **Build a theme** from installed Plasma components or a Base16 palette, including palettes derived from your wallpaper.
- **Preview changes before applying**, including missing dependencies and possible resets.
- **Switch back safely.** Kolira makes backups, keeps an operation history and provides recovery tools.
- **Theme supported apps**, including editor integrations, terminals and other application-specific settings.
- **Manage wallpapers per theme** — image and video collections that download on demand; the active theme's photos prefetch in the background.
- **Switch from the desktop** with Quick Switch overlays for themes and wallpapers.
- **Automate switches** on a schedule, even when the app window is closed.
- **Use the CLI** for scripts, keyboard shortcuts and other workflows.

Kolira uses a Rust core for system operations. The graphical app talks to that same core, so CLI and GUI use the same theme logic.

## Installation

Kolira targets **KDE Plasma 6 on Linux**. Some features require additional tools or installed applications; see [dependencies](docs/DEPENDENCIES.md).

```bash
git clone https://github.com/cbr18/Kolira.git
cd Kolira
./scripts/install-kolira.sh
```

The installer installs the CLI and GUI and backs up files it replaces. On first installation, it normally saves your current appearance as `my-original-look` (unless you opt out).

For installation options:

```bash
./scripts/install-kolira.sh --help
```

To update an existing checkout:

```bash
./scripts/update-kolira.sh
```

**Before uninstalling:** the uninstall script can remove Kolira's saved themes, backups and preferences. Back up `~/.config/kolira/` if you want to keep them. See [uninstallation and recovery](docs/ROLLBACK.md).

## Getting started

Open **Kolira** from your application launcher, or try the CLI:

```bash
kolira list                         # Show available themes
kolira save my-desktop              # Save your current appearance
kolira preview Paper --json         # Inspect an apply preview
kolira apply Paper                  # Apply a theme
kolira apply my-desktop             # Return to your saved theme
kolira check Paper                  # Check missing resources
```

The repository includes ready-to-use themes; see [`themes/README.md`](themes/README.md) for the collection and any additional requirements.

### Make something of your own

```bash
kolira new forest --from=neutral-dark
kolira palette gallery gruv
kolira palette from-wallpaper
```

You can also build a theme in the graphical interface, using installed components, colours and supported app integrations. For the full workflow, see [themes](docs/THEMES.md) and [palettes](docs/PALETTE.md).

## Wallpapers

Open **Wallpapers** to browse the active theme's images and videos, add a file or an HTTPS link, hide bundled entries and choose a default. Photos of the active theme download in the background, so they become ready on their own; videos download on request and use the optional [Smart Video Wallpaper Reborn](https://aur.archlinux.org/packages/plasma6-wallpapers-smart-video-wallpaper-reborn) plugin.

```bash
kolira wallpaper list
kolira wallpaper providers
kolira wallpaper prefetch            # background-download the active theme's photos
kolira wallpaper download everforest clouds-transformation
kolira wallpaper apply everforest clouds-transformation
```

Wallpaper Quick Switch (`Meta+Shift+K` when the shortcut is free) lists only items that are ready to apply right now. See [Wallpaper Manager](docs/WALLPAPER_MANAGER.md) for storage, the theme authoring format and the full CLI.

## Quick Switch

A full-screen overlay for everyday switching that runs as its own process, so the main Kolira window stays closed.

```bash
kolira-quick-switch                # theme overlay
kolira-quick-switch --preview      # same interface without applying
kolira-quick-switch --wallpapers   # wallpaper overlay
```

The installer enables Quick Switch and assigns `Meta+K` on first setup when the shortcut is free; change it under **Settings → Quick Switch**. Use `←`/`→` to choose, `Enter` to apply, `Esc` to close, and type to filter by name. Quick Switch checks resources and dependencies first, and it does not open while another theme is applying.

## How safe is applying a theme?

Kolira prepares a preview and a backup before changing supported settings. Its apply journal helps restore settings that a previous theme changed, including settings absent from the theme you switch back to. It also aims to preserve later personal edits to supported INI/JSONC appearance settings.

This is not a substitute for a system backup, and restoration has documented limits. Read [apply protection](docs/APPLY_PROTECTION.md), [apply preview](docs/APPLY_PREVIEW.md) and [recovery](docs/ROLLBACK.md) before relying on it for important setups.

## Documentation

| Topic | Guide |
|---|---|
| Theme format, partial themes and restoration | [THEMES.md](docs/THEMES.md) |
| GUI and development | [GUI README](gui/qt-app/README.md) |
| Application integrations | [APPLICATIONS.md](docs/APPLICATIONS.md) |
| Dependencies | [DEPENDENCIES.md](docs/DEPENDENCIES.md) |
| Palette generation | [PALETTE.md](docs/PALETTE.md) |
| Wallpaper collections and providers | [WALLPAPER_MANAGER.md](docs/WALLPAPER_MANAGER.md) |
| Apply previews and protection | [APPLY_PREVIEW.md](docs/APPLY_PREVIEW.md) · [APPLY_PROTECTION.md](docs/APPLY_PROTECTION.md) |
| Recovery | [ROLLBACK.md](docs/ROLLBACK.md) |
| Scheduling | [SCHEDULING.md](docs/SCHEDULING.md) |
| Rust/GUI JSON API | [CORE_API.md](docs/CORE_API.md) |
| AI-agent MCP integration | [MCP.md](docs/MCP.md) |

## Contributing

Bug reports, ideas and pull requests are welcome. If you're changing how themes are applied or restored, please check the existing contracts and tests first: preserving a user's current desktop matters more than a clever shortcut.

## License

Kolira is released under the [MIT License](LICENSE).
