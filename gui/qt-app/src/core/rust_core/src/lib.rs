//! KDE Theme Profile Manager - Rust Core Library
//!
//! Provides the native Rust implementation of the theme management protocol.
//! The GUI talks to it through the CLI binaries in `src/bin/`
//! (`kolira`, `theme-menu`, `wallpaper-*`), which share this library.
//! The former `libkolira_core.so` FFI layer was removed together with the
//! second (library) core — the application has a single core now.

pub mod actions;
pub(crate) mod app_sync;
pub mod appearance;
pub mod automation;
pub mod browser_appearance;
pub mod config_parser;
pub mod constructor;
pub mod custom_components;
mod dependency_audit;
pub mod dependency_jobs;
pub mod dependency_registry;
pub mod deps;
pub mod discord;
pub mod error_log;
pub mod extract;
pub mod extras;
pub mod field;
pub mod gallery;
pub mod konsole;
pub mod kvantum;
pub mod kwin_effects;
pub mod layout;
pub mod lint;
pub mod neovim;
pub mod net;
pub mod oklab;
pub mod palette;
pub mod paths;
pub mod profile;
mod profile_edit;
pub mod quick_switch;
pub mod share;
pub mod spicetify;
pub mod status;
pub mod stores;
pub mod theme;
pub mod tracked_apps;
pub mod types;
pub mod undo;
pub mod wallpaper;
pub mod zen;

#[cfg(test)]
mod tests;

// Re-export main types
pub use types::{AppStatus, Component, ProfileInfo};

pub mod app_themes;
pub mod bundle_view;
pub mod config_edit;
pub mod gui_api;
pub mod inspector_session;
pub mod inspector_view;
pub mod resource_clone;

pub mod obsidian;
pub mod operation;
mod restore_points;
mod retention;

pub mod change_plan;

pub mod preview;

pub mod schedule;

pub mod agent;

pub mod native_appearance;
pub mod terminal_apps;

pub mod structured_appearance;
pub mod third_apps;

pub mod four_apps;
pub mod launcher_apps;
pub mod tmux_runtime;
