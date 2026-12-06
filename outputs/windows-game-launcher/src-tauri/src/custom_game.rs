use crate::{cover_cache, db, model::Game};
use rusqlite::Transaction;
use serde::Deserialize;
use std::io::{Read, Write};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CustomDetails {
    description: String,
    cover_path: String,
}

pub(crate) struct PreparedDetails {
    description: String,
    cover: Option<(Vec<u8>, &'static str)>,
}

pub(crate) async fn prepare(
    details: Option<CustomDetails>,
) -> Result<Option<PreparedDetails>, String> {
    let Some(details) = details else {
        return Ok(None);
    };
    let source = details.cover_path.trim();
    let cover = if source.is_empty() {
        None
    } else if let Some((scheme, _)) = source.split_once("://") {
        if !scheme.eq_ignore_ascii_case("https") && !scheme.eq_ignore_ascii_case("http") {
            return Err("图片直链仅支持 HTTP 或 HTTPS".into());
        }
        let (bytes, ext) = crate::cover_download::fetch(source, false).await?;
        if !matches!(ext, "png" | "jpg" | "webp") {
            return Err("图片直链须指向 PNG、JPEG 或 WebP 图片".into());
        }
        Some((bytes, ext))
    } else {
        Some(read_cover(source)?)
    };
    Ok(Some(PreparedDetails {
        description: details.description,
        cover,
    }))
}

pub(crate) fn save_game(
    tx: Transaction<'_>,
    cover_directory: impl FnOnce() -> Result<std::path::PathBuf, String>,
    game: &mut Game,
    platform: &str,
    details: Option<PreparedDetails>,
) -> Result<(), String> {
    let mut new_cover = None;
    if let Some(details) = details {
        if platform != "none" || !game.appid.is_empty() {
            return Err("自定义游戏不能同时关联平台资料".into());
        }
        let mut metadata: serde_json::Value =
            serde_json::from_str(&game.metadata_json).map_err(|_| "无法读取已有游戏资料")?;
        if !metadata.is_object() {
            return Err("游戏资料格式无效".into());
        }
        metadata["description"] = details.description.trim().into();
        game.metadata_json = metadata.to_string();
        if let Some((bytes, ext)) = details.cover {
            let root = cover_directory()?;
            std::fs::create_dir_all(&root).map_err(|e| e.to_string())?;
            let name = format!("{}.{}", uuid::Uuid::new_v4(), ext);
            let mut temporary =
                tempfile::NamedTempFile::new_in(&root).map_err(|e| e.to_string())?;
            temporary.write_all(&bytes).map_err(|e| e.to_string())?;
            cover_cache::index_cover(&tx, game, false, &name)?;
            cover_cache::index_cover(&tx, game, true, &name)?;
            new_cover = Some((temporary, root.join(name)));
        }
    }
    db::upsert_game(&tx, game)?;
    let path = if let Some((temporary, target)) = new_cover {
        temporary
            .persist_noclobber(&target)
            .map_err(|e| e.to_string())?;
        Some(target)
    } else {
        None
    };
    tx.commit().map_err(|error| {
        if let Some(path) = path {
            let _ = std::fs::remove_file(path);
        }
        error.to_string()
    })
}

fn read_cover(path: &str) -> Result<(Vec<u8>, &'static str), String> {
    const LIMIT: u64 = 20 * 1024 * 1024;
    let file = std::fs::File::open(path).map_err(|e| format!("无法打开封面：{e}"))?;
    let mut data = Vec::new();
    file.take(LIMIT + 1)
        .read_to_end(&mut data)
        .map_err(|e| e.to_string())?;
    if data.len() as u64 > LIMIT {
        return Err("封面图片不能超过 20 MB".into());
    }
    match crate::cover_download::extension(&data) {
        Some(ext @ ("jpg" | "png" | "webp")) => Ok((data, ext)),
        _ => Err("请选择 PNG、JPEG 或 WebP 图片".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn downloads_direct_image_link_without_file_extension() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/art?id=123", listener.local_addr().unwrap());
        let image = include_bytes!("../icons/icon.png");
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0; 4096];
            stream.read(&mut request).unwrap();
            write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", image.len()).unwrap();
            stream.write_all(image).unwrap();
        });
        let details = CustomDetails {
            description: String::new(),
            cover_path: url,
        };
        let (bytes, format) = prepare(Some(details))
            .await
            .unwrap()
            .unwrap()
            .cover
            .unwrap();
        assert_eq!(format, "png");
        assert_eq!(bytes, image);
        server.join().unwrap();
    }

    #[test]
    fn custom_cover_survives_source_removal_and_invalid_edit() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("covers");
        let mut conn = db::open(&dir.path().join("games.sqlite")).unwrap();
        let mut game = Game {
            id: "local-test".into(),
            source: "local".into(),
            title: "测试游戏".into(),
            metadata_json: "{}".into(),
            ..Game::default()
        };
        let source = dir.path().join("source.png");
        let bytes = include_bytes!("../icons/icon.png");
        std::fs::write(&source, bytes).unwrap();
        let mut save = |game: &mut Game, cover: &str, description: &str| {
            let details = tauri::async_runtime::block_on(prepare(Some(CustomDetails {
                description: description.into(),
                cover_path: cover.into(),
            })))?;
            save_game(
                conn.transaction().unwrap(),
                || Ok(root.clone()),
                game,
                "none",
                details,
            )
        };
        save(&mut game, source.to_str().unwrap(), "初始简介").unwrap();
        std::fs::remove_file(&source).unwrap();
        save(&mut game, "", "新简介").unwrap();
        assert!(save(&mut game, source.to_str().unwrap(), "无效修改").is_err());
        let saved = db::game(&conn, &game.id).unwrap().unwrap();
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&saved.metadata_json).unwrap()["description"],
            "新简介"
        );
        for wide in [false, true] {
            let copy = cover_cache::cached_path(&conn, &root, &saved, wide).unwrap();
            assert_eq!(std::fs::read(copy).unwrap(), bytes);
        }
    }
}
