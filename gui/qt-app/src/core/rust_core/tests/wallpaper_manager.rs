//! Wallpaper selections, theme ownership and portable catalog data.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::{json, Value};
use tempfile::TempDir;

const PLASMA: &str = ".config/plasma-org.kde.plasma.desktop-appletsrc";

struct Session(TempDir);

impl Session {
    fn new() -> Self {
        let session = Self(tempfile::tempdir().unwrap());
        session.write(PLASMA,
            "[Containments][1]\nlastScreen=0\nwallpaperplugin=org.kde.image\n[Containments][1][Wallpaper][org.kde.image][General]\nImage=file:///baseline-a.png\n\n[Containments][2]\nlastScreen=1\nwallpaperplugin=org.kde.image\n[Containments][2][Wallpaper][org.kde.image][General]\nImage=file:///baseline-b.png\n");
        session.write(".config/kolira/active-profile", "A\n");
        session.manifest("A", json!({"items": []}));
        session.manifest("B", Value::Null);
        session
    }

    fn path(&self, path: &str) -> PathBuf {
        self.0.path().join(path)
    }

    fn write(&self, path: &str, bytes: impl AsRef<[u8]>) {
        let path = self.path(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }

    fn manifest(&self, theme: &str, collection: Value) {
        self.write(
            &format!(".config/kolira/themes/{theme}/theme.json"),
            json!({"schema":"kolira/theme@2","name":theme,"appearance_only":true,
                "wallpaper_collection":collection})
            .to_string(),
        );
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_kolira"))
            .args(args)
            .env("HOME", self.0.path())
            .env("XDG_CONFIG_HOME", self.path(".config"))
            .env("XDG_DATA_HOME", self.path(".local/share"))
            .env("XDG_CACHE_HOME", self.path(".cache"))
            .env("KTM_THEME_NO_APPLY", "1")
            .env("KTM_OFFLINE", "1")
            .output()
            .unwrap()
    }

    fn success(&self, args: &[&str]) -> Output {
        let output = self.run(args);
        assert!(
            output.status.success(),
            "{args:?}: {}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        output
    }

    fn json(&self, args: &[&str]) -> Value {
        serde_json::from_slice(&self.success(args).stdout).unwrap()
    }
}

fn make_image(path: &Path) {
    image::RgbImage::from_pixel(2, 2, image::Rgb([25, 55, 75]))
        .save(path)
        .unwrap();
}

#[test]
fn wallpaper_only_change_is_reversible_and_remembered_across_partial_themes() {
    let session = Session::new();
    let image = session.path("my chosen.png");
    make_image(&image);
    let add = session.json(&[
        "wallpaper",
        "add",
        "A",
        "image",
        "My wallpaper",
        image.to_str().unwrap(),
    ]);
    let id = add["id"].as_str().unwrap();
    session.success(&["wallpaper", "apply", "A", id, "--scaling=fit"]);
    let current = session.json(&["wallpaper", "current", "--json"]);
    assert_eq!(current.as_array().unwrap().len(), 2);
    assert!(current
        .as_array()
        .unwrap()
        .iter()
        .all(|target| target["path"] == image.to_str().unwrap() && target["fill_mode"] == 1));

    session.success(&["apply", "B", "--without-dependencies", "--json"]);
    let current = session.json(&["wallpaper", "current", "--json"]);
    assert_eq!(current[0]["path"], "/baseline-a.png");
    assert_eq!(current[1]["path"], "/baseline-b.png");
    session.success(&["apply", "A", "--without-dependencies", "--json"]);
    let current = session.json(&["wallpaper", "current", "--json"]);
    assert_eq!(current[0]["path"], image.to_str().unwrap());
    assert_eq!(current[1]["fill_mode"], 1);
    session.success(&["wallpaper", "remove", "A", id]);
    assert!(image.is_file());
}

#[test]
fn prefetch_is_a_noop_when_offline_and_never_fails_the_catalogue() {
    let session = Session::new();
    session.manifest(
        "A",
        json!({"items":[{
            "id":"remote","type":"image","title":"Remote",
            "source":{"kind":"remote","url":"https://example.org/wallpaper.png"}
        }]}),
    );
    // KTM_OFFLINE=1 (set by the harness): nothing starts, but the call succeeds.
    let result = session.json(&["wallpaper", "prefetch", "A"]);
    assert_eq!(result["theme"], "A");
    assert_eq!(result["started"].as_array().unwrap().len(), 0);
    // The catalogue still lists the remote item.
    let list = session.json(&["wallpaper", "list", "A"]);
    assert!(list["items"]
        .as_array()
        .unwrap()
        .iter()
        .any(|item| item["id"] == "remote"));
}

#[test]
fn unavailable_default_is_reported_without_network_and_preserves_current_wallpaper() {
    let session = Session::new();
    session.manifest(
        "A",
        json!({"default_id":"remote","items":[{
            "id":"remote","type":"image","title":"Remote",
            "source":{"kind":"remote","url":"https://example.org/wallpaper.png"}
        }]}),
    );
    let preview = session.json(&["preview", "A", "--json"]);
    assert_eq!(
        preview["wallpaper_selection"]["reason"],
        "media_unavailable"
    );
    let result = session.json(&["apply", "A", "--without-dependencies", "--json"]);
    assert_eq!(result["wallpaper_selection"]["keep_current"], true);
    let current = session.json(&["wallpaper", "current", "--json"]);
    assert_eq!(current[0]["path"], "/baseline-a.png");
    assert_eq!(session.json(&["wallpaper", "jobs"]), json!([]));
}

#[test]
fn portable_collection_filters_media_and_rejects_untrusted_paths() {
    let session = Session::new();
    for (name, redistributable) in [("private", false), ("public", true)] {
        let path = format!("wallpaper-collection/{name}.png");
        session.write(&format!(".config/kolira/themes/{name}/{path}"), []);
        make_image(&session.path(&format!(".config/kolira/themes/{name}/{path}")));
        session.manifest(name, json!({"default_id":"first","items":[{
            "id":"first", "type":"image", "title":"First", "source":{"kind":"bundled","path":path},
            "metadata":{"redistributable":redistributable}
        }]}));
        let output = session.path(&format!("export-{name}"));
        session.success(&[
            "export",
            name,
            &format!("--dir={}", output.display()),
            "--public",
        ]);
        let manifest: Value =
            serde_json::from_slice(&fs::read(output.join("theme.json")).unwrap()).unwrap();
        assert_eq!(
            manifest["wallpaper_collection"]["items"]
                .as_array()
                .unwrap()
                .len(),
            usize::from(redistributable)
        );
        assert_eq!(output.join(path).is_file(), redistributable);
    }
    session.manifest(
        "unsafe",
        json!({"items":[{
            "id":"bad","type":"image","title":"Bad",
            "source":{"kind":"bundled","path":"wallpaper-collection/../secret.png"}
        }]}),
    );
    assert!(!session
        .run(&["wallpaper", "list", "unsafe"])
        .status
        .success());
}

#[test]
fn author_video_requires_consent_and_portable_snapshot_cannot_supply_its_settings() {
    let session = Session::new();
    session.manifest(
        "A",
        json!({"default_id":"clip","items":[{
            "id":"clip","title":"Clip","type":"video",
            "source":{"kind":"bundled","path":"wallpaper-collection/clip.webm"}
        }]}),
    );
    session.write(
        ".config/kolira/themes/A/wallpaper-collection/clip.webm",
        b"\x1a\x45\xdf\xa3webm",
    );
    let provider = "luisbocanegra.smart.video.wallpaper.reborn";
    let installed = format!(".local/share/plasma/wallpapers/{provider}");
    session.write(
        &format!("{installed}/metadata.json"),
        json!({"KPlugin":{"Id":provider}}).to_string(),
    );
    session.write(&format!("{installed}/contents/ui/main.qml"), "fixture");
    session.write(
        &format!(".config/kolira/themes/A/{PLASMA}"),
        format!("[Containments][1]\nlastScreen=0\nwallpaperplugin={provider}\n[Containments][1][Wallpaper][{provider}][General]\nScreenStateCmd=untrusted\n"),
    );
    let report = session.json(&["apply", "A", "--without-dependencies", "--json"]);
    assert_eq!(
        report["wallpaper_selection"]["reason"],
        "video_requires_confirmation"
    );
    let layout = fs::read_to_string(session.path(PLASMA)).unwrap();
    assert!(!layout.contains("ScreenStateCmd"));
    session.success(&["wallpaper", "apply", "A", "clip"]);
    let current = session.json(&["wallpaper", "current", "--json"]);
    assert_eq!(current[0]["plugin"], provider);
    assert!(current[0]["path"]
        .as_str()
        .unwrap()
        .contains("kolira-wallpapers/assets"));
    session.success(&[
        "apply",
        "B",
        "--keep-wallpaper",
        "--without-dependencies",
        "--json",
    ]);
    assert_eq!(
        session.json(&["wallpaper", "current", "--json"])[0]["plugin"],
        provider
    );
    let report = session.json(&["apply", "A", "--without-dependencies", "--json"]);
    assert_eq!(report["wallpaper_selection"]["selected"]["id"], "clip");
}
