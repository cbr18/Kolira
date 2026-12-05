//! Wallpaper selections, theme ownership and portable catalog data.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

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

    fn command(&self) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_kolira"));
        command
            .env("HOME", self.0.path())
            .env("XDG_CONFIG_HOME", self.path(".config"))
            .env("XDG_DATA_HOME", self.path(".local/share"))
            .env("XDG_CACHE_HOME", self.path(".cache"))
            .env("KTM_THEME_NO_APPLY", "1")
            .env("KTM_OFFLINE", "1");
        command
    }

    fn run(&self, args: &[&str]) -> Output {
        self.command().args(args).output().unwrap()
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

    fn core(&self, method: &str, args: Value) -> Value {
        let mut command = self
            .command()
            .args(["core", method])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        serde_json::to_writer(command.stdin.take().unwrap(), &args).unwrap();
        let output = command.wait_with_output().unwrap();
        let reply: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(reply["ok"], true, "{method}: {reply}");
        reply["data"].clone()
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
    let imported = session.path(".local/share/wallpapers/Kolira/A/my chosen.png");
    assert!(imported.is_file());
    session.success(&["wallpaper", "apply", "A", id, "--scaling=fit"]);
    let current = session.json(&["wallpaper", "current", "--json"]);
    assert_eq!(current.as_array().unwrap().len(), 2);
    assert!(current
        .as_array()
        .unwrap()
        .iter()
        .all(|target| target["path"] == imported.to_str().unwrap() && target["fill_mode"] == 1));

    session.success(&["apply", "B", "--without-dependencies", "--json"]);
    let current = session.json(&["wallpaper", "current", "--json"]);
    assert_eq!(current[0]["path"], "/baseline-a.png");
    assert_eq!(current[1]["path"], "/baseline-b.png");
    session.success(&["apply", "A", "--without-dependencies", "--json"]);
    let current = session.json(&["wallpaper", "current", "--json"]);
    assert_eq!(current[0]["path"], imported.to_str().unwrap());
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
fn prefetch_ignores_hidden_wallpaper_jobs() {
    use sha2::{Digest, Sha256};

    let session = Session::new();
    let sum = "a".repeat(64);
    let job = format!("{:x}", Sha256::digest(format!("Image:sha256:{sum}")));
    let process_stat = fs::read_to_string("/proc/self/stat").unwrap();
    let start = process_stat
        .rsplit_once(") ")
        .unwrap()
        .1
        .split_whitespace()
        .nth(19)
        .unwrap();
    session.write(
        &format!(".local/share/kolira-wallpapers/downloads/{job}/job.json"),
        json!({"id":job,"status":"running","received":0,"total":null,"error":null,
               "pid":std::process::id(),"process_start":start})
        .to_string(),
    );
    session.manifest(
        "A",
        json!({"items":[{
            "id":"remote","type":"image","title":"Remote",
            "source":{"kind":"remote","url":"https://example.org/wallpaper.png","sha256":sum}
        }]}),
    );
    assert_eq!(
        session.json(&["wallpaper", "prefetch", "A"])["running"],
        json!(["remote"])
    );
    session.success(&["wallpaper", "hide", "A", "remote"]);
    assert_eq!(
        session.json(&["wallpaper", "prefetch", "A"])["running"],
        json!([])
    );
}

#[test]
fn video_poster_is_generated_cached_and_replaced_when_the_clip_changes() {
    let Ok(ffmpeg) = which::which("ffmpeg") else {
        return;
    };
    let session = Session::new();
    let video = session.path("short clip.mp4");
    let make_clip = |path: &Path, color| {
        assert!(Command::new(&ffmpeg)
            .args(["-nostdin", "-v", "error", "-y", "-f", "lavfi", "-i", color])
            .args(["-frames:v", "3", "-c:v", "mpeg4", "-threads", "1"])
            .arg(path)
            .status()
            .unwrap()
            .success());
    };
    make_clip(&video, "color=red:s=960x540:r=10");
    let add = session.json(&[
        "wallpaper",
        "add",
        "B",
        "video",
        "Clip",
        video.to_str().unwrap(),
    ]);
    let id = add["id"].as_str().unwrap();
    let video = session.path(".local/share/wallpapers/Kolira/B/video/short clip.mp4");

    // B is inactive, so the model does not query the running Plasma session.
    let model = || {
        let mut process = session
            .command()
            .args(["core", "wallpaper.model"])
            .env_remove("KTM_THEME_NO_APPLY")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        process
            .stdin
            .take()
            .unwrap()
            .write_all(br#"{"theme":"B"}"#)
            .unwrap();
        let output = process.wait_with_output().unwrap();
        assert!(output.status.success(), "{:?}", output);
        let response: Value = serde_json::from_slice(&output.stdout).unwrap();
        let card = response["data"]["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["id"] == id)
            .unwrap();
        (
            card["poster_path"].clone(),
            response["data"]["posters_pending"] == true,
        )
    };
    let wait_for_poster = || {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let (poster, pending) = model();
            if !pending {
                break poster;
            }
            assert!(Instant::now() < deadline, "poster worker did not complete");
            std::thread::sleep(Duration::from_millis(30));
        }
    };
    assert_eq!(model(), (Value::Null, true));
    let first = wait_for_poster();
    let first_path = Path::new(first.as_str().unwrap());
    assert!(first_path.starts_with(session.path(".cache/kolira/video-posters")));
    let img = image::open(first_path).unwrap();
    assert_eq!((img.width(), img.height()), (720, 405));
    let mtime = fs::metadata(first_path).unwrap().modified().unwrap();
    assert_eq!(model(), (first.clone(), false));
    assert_eq!(fs::metadata(first_path).unwrap().modified().unwrap(), mtime);

    make_clip(&video, "color=blue:s=320x240:r=10");
    let updated = wait_for_poster();
    assert_ne!(updated, first);
    assert!(image::open(updated.as_str().unwrap()).is_ok());
    fs::write(video, "broken clip").unwrap();
    assert!(wait_for_poster().is_null());
}

#[test]
fn library_deduplicates_files_and_application_preserves_the_theme_selection() {
    let session = Session::new();
    let theme_image = session.path("selected.png");
    make_image(&theme_image);
    let selected = session.json(&[
        "wallpaper",
        "add",
        "A",
        "image",
        "Selected",
        theme_image.to_str().unwrap(),
    ]);
    let id = selected["id"].as_str().unwrap();
    session.success(&["wallpaper", "default", "A", id]);
    let stored = session.path(".local/share/wallpapers/Kolira/A/default/selected.png");
    assert!(stored.is_file());
    session.success(&["wallpaper", "apply", "A", id]);

    session.write(".local/share/wallpapers/Kolira/album/New.png", []);
    let image = session.path(".local/share/wallpapers/Kolira/album/New.png");
    image::RgbImage::from_pixel(3, 3, image::Rgb([75, 55, 25]))
        .save(&image)
        .unwrap();
    let result = session.json(&["wallpaper", "library"]);
    let cards = result["items"].as_array().unwrap();
    assert_eq!(cards.len(), 2);
    let card = cards.iter().find(|card| card["title"] == "New").unwrap();
    let apply = ["wallpaper", "apply-library", card["id"].as_str().unwrap()];
    let change = session.json(&apply);
    let current = session.json(&["wallpaper", "current", "--json"]);
    assert_eq!(current[0]["path"], image.to_str().unwrap());
    let selection = fs::read(session.path(".config/kolira/wallpaper-selections/A.json")).unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(&selection).unwrap()["id"],
        id
    );
    session.success(&[
        "operations",
        "restore",
        change["operation_id"].as_str().unwrap(),
        "--confirm",
    ]);
    let current = session.json(&["wallpaper", "current", "--json"]);
    assert_eq!(current[0]["path"], stored.to_str().unwrap());
    session.success(&apply);
    session.success(&["apply", "A", "--without-dependencies", "--json"]);
    let current = session.json(&["wallpaper", "current", "--json"]);
    assert_eq!(current[0]["path"], stored.to_str().unwrap());
}

#[test]
fn next_and_previous_walk_only_the_active_themes_ready_visible_images() {
    let session = Session::new();
    session.write(".local/share/wallpapers/Kolira/a.png", []);
    make_image(&session.path(".local/share/wallpapers/Kolira/a.png"));
    session.manifest(
        "A",
        json!({"items": [
            {"id":"hidden","title":"Hidden","type":"image",
             "source":{"kind":"bundled","path":"wallpaper-collection/hidden.png"}},
            {"id":"remote","title":"Remote","type":"image",
             "source":{"kind":"remote","url":"https://example.org/remote.png"}}
        ]}),
    );
    let hidden = ".config/kolira/themes/A/wallpaper-collection/hidden.png";
    session.write(hidden, []);
    make_image(&session.path(hidden));
    session.success(&["wallpaper", "hide", "A", "hidden"]);
    let first = session.path("z-first.png");
    make_image(&first);
    let second = session.path("a-second.png");
    image::RgbImage::from_pixel(3, 3, image::Rgb([35, 90, 25]))
        .save(&second)
        .unwrap();
    for path in [&first, &second] {
        session.success(&[
            "wallpaper",
            "add",
            "A",
            "image",
            "Theme image",
            path.to_str().unwrap(),
        ]);
    }
    session.success(&[
        "wallpaper",
        "add",
        "B",
        "image",
        "Other theme",
        first.to_str().unwrap(),
    ]);
    for (binary, path) in [
        (
            env!("CARGO_BIN_EXE_wallpaper-next"),
            session.path(".local/share/wallpapers/Kolira/A/a-second.png"),
        ),
        (
            env!("CARGO_BIN_EXE_wallpaper-prev"),
            session.path(".local/share/wallpapers/Kolira/A/z-first.png"),
        ),
    ] {
        let output = session
            .command()
            .get_envs()
            .fold(Command::new(binary), |mut command, (key, value)| {
                if let Some(value) = value {
                    command.env(key, value);
                }
                command
            })
            .env_remove("WALLPAPER_DIR")
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        assert_eq!(
            String::from_utf8_lossy(&output.stdout).trim(),
            path.to_str().unwrap()
        );
    }
}

#[test]
fn migrate_copies_files_to_the_library_and_reuses_an_existing_move() {
    let session = Session::new();
    session.write(
        ".config/user-dirs.dirs",
        "XDG_PICTURES_DIR=\"$HOME/Images\"\n",
    );
    session.write("Images/Wallpaper/pastel.png", []);
    let old = session.path("Images/Wallpaper/pastel.png");
    make_image(&old);
    session.write(
        ".local/share/wallpapers/Kolira/Paper/moved.png",
        fs::read(&old).unwrap(),
    );
    let target = session.path(".local/share/wallpapers/Kolira/Paper/moved.png");
    session.write(
        ".config/kolira/wallpaper-catalogs/A.json",
        json!({"items":[{
            "id":"user-pastel","title":"Pastel","type":"image","source":{"kind":"local","path": old}
        }]})
        .to_string(),
    );
    session.success(&["wallpaper", "apply", "A", "user-pastel"]);
    let planned = session.json(&["wallpaper", "migrate"]);
    assert_eq!(planned["files"][0]["to"], target.to_str().unwrap());
    let applied = session.json(&["wallpaper", "migrate", "--apply"]);
    assert_eq!(applied["screens"], 2);
    assert!(old.is_file());
    let current = session.json(&["wallpaper", "current", "--json"]);
    assert_eq!(current[0]["path"], target.to_str().unwrap());
    let repeated = session.json(&["wallpaper", "migrate", "--apply"]);
    assert_eq!(repeated["screens"], 0);
    assert!(repeated["state_files"].as_array().unwrap().is_empty());
}

#[test]
fn migrate_library_preserves_theme_folders_and_updates_active_references() {
    let session = Session::new();
    let old = session.path(".local/share/wallpaper/Kolira/A/video/download/frame.png");
    session.write(
        ".local/share/wallpaper/Kolira/A/video/download/frame.png",
        [],
    );
    make_image(&old);
    session.write(".config/kolira/wallpaper-catalogs/A.json", json!({
        "items":[{"id":"user-frame","title":"Frame","type":"image","source":{"kind":"local","path":old}}]
    }).to_string());
    let record = format!(
        ".local/share/kolira-wallpapers/downloads/{}/published.json",
        "a".repeat(64)
    );
    session.write(&record, json!(old).to_string());
    session.write(PLASMA, format!(
        "[Containments][1]\nlastScreen=0\nwallpaperplugin=org.kde.image\n[Containments][1][Wallpaper][org.kde.image][General]\nImage=file://{}\n",
        old.display()
    ));
    let target = session.path(".local/share/wallpapers/Kolira/A/video/download/frame.png");
    let dry = session.json(&["wallpaper", "migrate-library"]);
    assert_eq!(dry["files"].as_array().unwrap().len(), 1);
    assert!(!target.exists());
    let report = session.json(&["wallpaper", "migrate-library", "--apply"]);
    assert_eq!(report["screens"], 1);
    assert_eq!(fs::read(&target).unwrap(), fs::read(&old).unwrap());
    assert!(!session
        .path(".local/share/wallpapers/Kolira/A/frame.png")
        .exists());
    let current = session.json(&["wallpaper", "current", "--json"]);
    assert_eq!(current[0]["path"], target.to_str().unwrap());
    let cards = session.json(&["wallpaper", "list", "A"]);
    assert_eq!(
        cards["items"][0]["source"]["path"],
        target.to_str().unwrap()
    );
    assert_eq!(
        fs::read_to_string(session.path(&record)).unwrap().trim(),
        json!(target).to_string()
    );
    let repeated = session.json(&["wallpaper", "migrate-library", "--apply"]);
    assert_eq!(repeated["screens"], 0);
    assert!(repeated["state_files"].as_array().unwrap().is_empty());
}

#[test]
fn sync_places_bundled_and_cached_media_in_themes_and_discovers_subfolders() {
    use sha2::{Digest, Sha256};

    let session = Session::new();
    let cover = ".config/kolira/themes/A/wallpaper-collection/wall.png";
    session.write(cover, []);
    make_image(&session.path(cover));
    let video = b"\x1a\x45\xdf\xa3webm";
    let sum = format!("{:x}", Sha256::digest(video));
    let old_id = format!("{:x}", Sha256::digest(format!("Video:sha256:{sum}")));
    session.write(
        &format!(".local/share/kolira-wallpapers/downloads/{old_id}/media.webm"),
        video,
    );
    session.manifest("A", json!({"default_id": "cover", "items": [
        {"id":"cover","title":"Cover","type":"image",
         "source":{"kind":"bundled","path":"wallpaper-collection/wall.png"}},
        {"id":"clip","title":"A nice clip.webm","type":"video",
         "source":{"kind":"remote","url":"https://example.org/clip.webm","size":video.len(),"sha256":sum}}
    ]}));
    session.write(".local/share/wallpapers/Kolira/A/special/handmade.png", []);
    let handmade = session.path(".local/share/wallpapers/Kolira/A/special/handmade.png");
    image::RgbImage::from_pixel(3, 3, image::Rgb([9, 90, 21]))
        .save(&handmade)
        .unwrap();

    session.success(&["wallpaper", "sync-library", "A"]);
    session.success(&["wallpaper", "sync-library", "A"]);
    let theme = session.path(".local/share/wallpapers/Kolira/A");
    assert!(theme.join("default/wall.png").is_file());
    let downloaded = theme.join("video/download/A nice clip.webm");
    assert_eq!(fs::read(&downloaded).unwrap(), video);
    let model = session.json(&["wallpaper", "list", "A"]);
    let items = model["items"].as_array().unwrap();
    assert_eq!(items.len(), 3);
    assert!(items
        .iter()
        .any(|item| item["local_path"] == handmade.to_str().unwrap()));
    assert_eq!(items[1]["download"]["status"], "ready");
    session.success(&["wallpaper", "default", "A", "clip"]);
    assert_eq!(
        fs::read(theme.join("default/A nice clip.webm")).unwrap(),
        video
    );
    assert!(!downloaded.exists());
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
    let list = session.json(&["wallpaper", "list", "unsafe"]);
    assert_eq!(list["items"], json!([]));
    assert_eq!(list["errors"][0]["id"], "bad");
    assert!(!session.run(&["check", "unsafe"]).status.success());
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

#[test]
fn broken_wallpaper_sources_are_listed_as_errors_without_hiding_other_media() {
    use sha2::{Digest, Sha256};
    let session = Session::new();
    let sum = "c".repeat(64);
    session.manifest(
        "B",
        json!({"items":[
            {"id":"bad-url","type":"image","title":"Bad URL",
             "source":{"kind":"remote","url":"http://example.org/bad.png"}},
            {"id":"missing","type":"image","title":"Missing",
             "source":{"kind":"bundled","path":"wallpaper-collection/missing.png"}},
            {"id":"dead","type":"image","title":"HTTP 404",
             "source":{"kind":"remote","url":"https://example.org/bad.png","sha256":sum}},
            {"id":"pending","type":"video","title":"Pending",
             "source":{"kind":"remote","url":"https://example.org/pending.mp4"}}
        ]}),
    );
    let job = format!("{:x}", Sha256::digest(format!("Image:sha256:{sum}")));
    let base = format!(".local/share/kolira-wallpapers/downloads/{job}");
    session.write(
        &format!("{base}/job.json"),
        json!({
            "id":job,"status":"unavailable","received":0,"total":null,
            "error":"Wallpaper source returned HTTP 404","pid":0,"process_start":""
        })
        .to_string(),
    );
    let folder = session.core("wallpaper.theme_directory", json!({"theme":"B"}));
    assert_eq!(
        session.path(".local/share/wallpapers/Kolira/B").to_str(),
        folder.as_str()
    );
    make_image(&Path::new(folder.as_str().unwrap()).join("Ready.png"));
    let load = || session.core("wallpaper.model", json!({"theme":"B"}));
    let model = load();
    let items = model["items"].as_array().unwrap();
    assert!(items.iter().any(|item| item["title"] == "Ready"));
    assert!(items.iter().any(|item| item["id"] == "pending"));
    assert_eq!(items.len(), 2);
    let errors = model["errors"].as_array().unwrap();
    assert_eq!(errors.len(), 3);
    assert!(errors
        .iter()
        .any(|error| error["id"] == "dead" && error["retry"] == true));
    assert!(errors
        .iter()
        .any(|error| error["id"] == "missing" && error["retry"] == false));
    make_image(&session.path(&format!("{base}/media.png")));
    let model = load();
    assert_eq!(model["errors"].as_array().unwrap().len(), 2);
    assert!(model["items"]
        .as_array()
        .unwrap()
        .iter()
        .any(|item| item["id"] == "dead"));
}

#[test]
fn export_preview_and_zip_share_the_personal_wallpaper_selection() {
    let sender = Session::new();
    sender.manifest(
        "A",
        json!({"items":[{
            "id":"remote","title":"Remote","type":"video",
            "source":{"kind":"remote","url":"https://example.org/remote.mp4"}
        }]}),
    );
    let folder = sender.core("wallpaper.theme_directory", json!({"theme":"A"}));
    make_image(&Path::new(folder.as_str().unwrap()).join("My photo.png"));
    let linked = sender.core(
        "wallpaper.catalog.add",
        json!({
            "theme":"A","type":"image","title":"",
            "source":{"kind":"remote","url":"https://example.org/My%20image.png"}
        }),
    );
    assert_eq!(linked["title"], "My image.png");
    let choices = sender.core("theme.export_preview", json!({"name":"A"}));
    let rows = choices.as_array().unwrap();
    assert!(rows
        .iter()
        .any(|row| row["id"] == "remote" && row["disposition"] == "link"));
    let personal = rows.iter().find(|row| row["personal"] == true).unwrap();
    assert_eq!(personal["disposition"], "omitted");
    for (name, include_wallpaper, public, expected) in [
        ("personal", true, false, "file"),
        ("public", true, true, "omitted"),
        ("without", false, false, "omitted"),
    ] {
        let archive = sender.path(&format!("{name}.zip"));
        let mut options = json!({
            "name":"A", "include_wallpaper":include_wallpaper, "public":public,
            "personal_wallpapers":[personal["id"]]
        });
        let preview = sender.core("theme.export_preview", options.clone());
        assert!(preview
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["id"] == personal["id"] && row["disposition"] == expected));
        options["file"] = json!(archive);
        sender.core("theme.export_zip", options);
        let receiver = Session::new();
        receiver.success(&["import", archive.to_str().unwrap(), "--name=Imported"]);
        let catalog = receiver.json(&["wallpaper", "list", "Imported"]);
        assert_eq!(
            catalog["items"]
                .as_array()
                .unwrap()
                .iter()
                .any(|row| row["title"] == "My photo" && row["local_path"].is_string()),
            expected == "file"
        );
    }
}

#[test]
fn published_themes_survive_wallpaper_library_io_errors() {
    use std::os::unix::fs::symlink;

    let session = Session::new();
    session.manifest(
        "A",
        json!({"items":[{
            "id":"image", "title":"Image", "type":"image",
            "source":{"kind":"bundled","path":"wallpaper-collection/photo.png"}
        }]}),
    );
    let path = ".config/kolira/themes/A/wallpaper-collection/photo.png";
    session.write(path, []);
    make_image(&session.path(path));
    let archives = session.path("a.zip");
    session.success(&["export", "A", &format!("--out={}", archives.display())]);
    let library = session.path(".local/share/wallpapers/Kolira");
    fs::create_dir_all(&library).unwrap();
    for name in ["Saved", "Captured", "Cloned", "Imported"] {
        symlink(session.path("unavailable"), library.join(name)).unwrap();
    }
    for (name, args) in [
        ("Saved", vec!["save", "Saved", "--no-wallpaper"]),
        ("Cloned", vec!["clone", "A", "Cloned"]),
        (
            "Imported",
            vec!["import", archives.to_str().unwrap(), "--name=Imported"],
        ),
    ] {
        let result = session.success(&args);
        assert!(
            String::from_utf8_lossy(&result.stderr).contains("wallpaper sync-library"),
            "{name}: {result:?}"
        );
        assert!(session
            .path(&format!(".config/kolira/themes/{name}/theme.json"))
            .is_file());
        assert!(!session
            .run(&["wallpaper", "sync-library", name])
            .status
            .success());
    }
    session.core(
        "profile.capture_live",
        json!({"name": "Captured", "include_wallpaper": false}),
    );
    assert!(session
        .path(".config/kolira/themes/Captured/theme.json")
        .is_file());

    fs::remove_file(library.join("Imported")).unwrap();
    session.success(&["wallpaper", "sync-library", "Imported"]);
    assert!(library.join("Imported/photo.png").is_file());
}

#[test]
fn catalog_keeps_initial_manifest_error_when_wallpaper_recovery_cannot_succeed() {
    let session = Session::new();
    session.write(
        ".config/kolira/themes/B/theme.json",
        json!({
            "schema":"unsupported", "name":"B", "wallpaper_collection":{"items":[false]}
        })
        .to_string(),
    );
    let strict = session.run(&["check", "B"]);
    assert!(!strict.status.success());
    let mut command = session
        .command()
        .args(["core", "wallpaper.model"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    command
        .stdin
        .take()
        .unwrap()
        .write_all(br#"{"theme":"B"}"#)
        .unwrap();
    let output = command.wait_with_output().unwrap();
    let reply: Value = serde_json::from_slice(&output.stdout).unwrap();
    let error = reply["error"].as_str().unwrap();
    assert!(error.contains("invalid theme.json"), "{error}");
    assert!(!error.contains("unsupported theme schema"), "{error}");
}

#[test]
fn unreadable_file_does_not_prevent_deduplication_of_later_files_of_the_same_size() {
    use std::os::unix::fs::PermissionsExt;

    let session = Session::new();
    let root = ".local/share/wallpapers/Kolira";
    for (name, bytes) in [
        ("a-unreadable.png", b"different content"),
        ("b-readable.png", b"duplicate content"),
        ("c-duplicate.png", b"duplicate content"),
    ] {
        session.write(&format!("{root}/{name}"), bytes);
    }
    fs::set_permissions(
        session.path(&format!("{root}/a-unreadable.png")),
        fs::Permissions::from_mode(0o000),
    )
    .unwrap();
    let result = session.core("wallpaper.model", json!({"scope":"all"}));
    let titles: Vec<_> = result["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|item| item["title"].as_str())
        .collect();
    assert_eq!(titles, ["a-unreadable", "b-readable"]);
}
