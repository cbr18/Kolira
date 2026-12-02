"""Qt URL conversion shared by the wallpaper page and Quick Switch."""

from PySide6.QtCore import QUrl


def wallpaper_model_urls(model: dict) -> dict:
    for item in model.get("items", []):
        for path_key, url_key in (("poster_path", "poster"), ("local_path", "media")):
            path = item.get(path_key)
            item[url_key] = QUrl.fromLocalFile(path).toString() if path else ""
    path = model.get("library")
    model["library_url"] = QUrl.fromLocalFile(path).toString() if path else ""
    return model
