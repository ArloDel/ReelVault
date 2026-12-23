use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};

use reqwest::Client;
use sqlx::SqlitePool;

use crate::{
    error::{AppError, AppResult},
    library::text,
    tmdb::{failed, send},
};

const MAX_SIZE: u64 = 10 * 1024 * 1024;

/// Posters and backdrops on disk. `cache` can be downloaded again, `custom` came from the user.
#[derive(Debug, Clone)]
pub struct Artwork {
    dir: PathBuf,
}

impl Artwork {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    /// Path of the image, downloaded once. `None` when there is no usable image at `url`.
    pub async fn download(&self, client: &Client, url: &str) -> AppResult<Option<String>> {
        let Some(name) = cache_name(url) else {
            return Ok(None);
        };
        let path = self.dir.join("cache").join(name);
        if !path.is_file() {
            let mut response = match send(client.get(url)).await {
                Err(error) if error.code() == "TMDB_NOT_FOUND" => return Ok(None),
                response => response?,
            };
            let mut content = Vec::new();
            while let Some(chunk) = response.chunk().await.map_err(failed)? {
                content.extend_from_slice(&chunk);
                if content.len() as u64 > MAX_SIZE {
                    return Ok(None);
                }
            }
            if extension(&content).is_none() {
                return Ok(None);
            }
            write(&path, &content)?;
        }
        Ok(Some(text(&path)?.to_owned()))
    }

    /// Copies the user's own image. The original is only read.
    pub fn add_custom(&self, source: &Path) -> AppResult<String> {
        let mut content = Vec::new();
        fs::File::open(source)?
            .take(MAX_SIZE + 1)
            .read_to_end(&mut content)?;
        if content.len() as u64 > MAX_SIZE {
            return Err(AppError::Known {
                code: "ARTWORK_TOO_LARGE",
                message: "The image is larger than 10 MB".into(),
            });
        }
        let extension = extension(&content).ok_or_else(|| AppError::Known {
            code: "ARTWORK_FORMAT",
            message: "The image is not a JPG, PNG, or WebP file".into(),
        })?;
        // A new name each time, so the window does not keep showing the old picture.
        let name = format!("{}.{extension}", uuid::Uuid::new_v4());
        let path = self.dir.join("custom").join(name);
        write(&path, &content)?;
        Ok(text(&path)?.to_owned())
    }

    /// Deletes an image of the user that no film shows any more. Leaves every other path alone.
    pub fn remove_custom(&self, path: &str) {
        let path = Path::new(path);
        if path.parent() == Some(&*self.dir.join("custom")) {
            let _ = fs::remove_file(path);
        }
    }

    /// Deletes all downloaded images. The user's own stay.
    pub async fn clear_cache(&self, pool: &SqlitePool) -> AppResult<()> {
        let cache = self.dir.join("cache");
        sqlx::query(
            "UPDATE movie SET
                poster_path = iif(substr(poster_path, 1, length(?1)) = ?1, NULL, poster_path),
                backdrop_path = iif(substr(backdrop_path, 1, length(?1)) = ?1, NULL, backdrop_path)",
        )
        .bind(text(&cache)?)
        .execute(pool)
        .await?;
        match fs::remove_dir_all(&cache) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error.into()),
            _ => Ok(()),
        }
    }
}

/// `w342-abc.jpg` for `https://.../w342/abc.jpg`. `None` for a name that is not safe as a file.
fn cache_name(url: &str) -> Option<String> {
    let mut parts = url.rsplit('/');
    let (name, size) = (parts.next()?, parts.next()?);
    let safe = |part: &str| {
        part.starts_with(|c: char| c.is_ascii_alphanumeric())
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
    };
    (safe(name) && safe(size)).then(|| format!("{size}-{name}"))
}

/// What kind of picture this is, by its first bytes. `None` for anything the app does not take.
fn extension(content: &[u8]) -> Option<&'static str> {
    match content {
        [0xFF, 0xD8, 0xFF, ..] => Some("jpg"),
        [0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1A, b'\n', ..] => Some("png"),
        [
            b'R',
            b'I',
            b'F',
            b'F',
            _,
            _,
            _,
            _,
            b'W',
            b'E',
            b'B',
            b'P',
            ..,
        ] => Some("webp"),
        _ => None,
    }
}

/// Writes next to `path` first, so a crash never leaves half a picture under the real name.
fn write(path: &Path, content: &[u8]) -> AppResult<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let part = path.with_extension(format!("{}.part", uuid::Uuid::new_v4()));
    let written = fs::write(&part, content).and_then(|()| fs::rename(&part, path));
    if written.is_err() {
        let _ = fs::remove_file(&part);
    }
    Ok(written?)
}

#[cfg(test)]
pub const JPG: &[u8] = b"\xFF\xD8\xFF\xE0 not much of a picture";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        db::test_pool,
        tmdb::{client, fake::Server},
    };

    const PNG: &[u8] = b"\x89PNG\r\n\x1A\n rest";
    const WEBP: &[u8] = b"RIFF\x10\0\0\0WEBPVP8 ";

    fn artwork() -> (tempfile::TempDir, Artwork) {
        let dir = tempfile::tempdir().unwrap();
        let artwork = Artwork::new(dir.path().join("artwork"));
        (dir, artwork)
    }

    fn files(dir: &Path) -> usize {
        fs::read_dir(dir).map_or(0, |entries| entries.count())
    }

    #[tokio::test]
    async fn image_is_downloaded_once() {
        let (_dir, artwork) = artwork();
        let server = Server::start(|_| (200, "", JPG.to_vec())).await;
        let url = format!("{}/w342/abc.jpg", server.url);
        let client = client().unwrap();
        let path = artwork.download(&client, &url).await.unwrap().unwrap();
        assert_eq!(fs::read(&path).unwrap(), JPG);
        assert_eq!(artwork.download(&client, &url).await.unwrap(), Some(path));
        assert_eq!(server.requests().len(), 1);
        // No half-written file is left behind.
        assert_eq!(files(&artwork.dir.join("cache")), 1);
    }

    #[tokio::test]
    async fn sizes_of_one_image_do_not_mix() {
        let (_dir, artwork) = artwork();
        let server = Server::start(|_| (200, "", JPG.to_vec())).await;
        let client = client().unwrap();
        let mut paths = Vec::new();
        for size in ["w342", "w1280"] {
            let url = format!("{}/{size}/abc.jpg", server.url);
            paths.push(artwork.download(&client, &url).await.unwrap().unwrap());
        }
        assert_ne!(paths[0], paths[1]);
    }

    #[tokio::test]
    async fn unusable_image_is_none() {
        let (_dir, artwork) = artwork();
        let server = Server::start(|path| match path {
            "/w342/gone.jpg" => (404, "", vec![]),
            "/w342/page.jpg" => (200, "", b"<html>".to_vec()),
            "/w342/huge.jpg" => (200, "", [JPG, &vec![0; MAX_SIZE as usize]].concat()),
            _ => (200, "", JPG.to_vec()),
        })
        .await;
        for name in [
            "gone.jpg",
            "page.jpg",
            "huge.jpg",
            "..",
            "a%5Cb.jpg",
            "a:b.jpg",
            "",
        ] {
            let url = format!("{}/w342/{name}", server.url);
            let path = artwork.download(&client().unwrap(), &url).await.unwrap();
            assert_eq!(path, None, "{name}");
        }
        assert_eq!(files(&artwork.dir.join("cache")), 0);
    }

    #[tokio::test]
    async fn lost_connection_is_an_error() {
        let (_dir, artwork) = artwork();
        let url = "http://127.0.0.1:1/w342/abc.jpg";
        let error = artwork.download(&client().unwrap(), url).await.unwrap_err();
        assert_eq!(error.code(), "TMDB_OFFLINE");
    }

    #[test]
    fn own_image_is_copied_by_its_content() {
        let (dir, artwork) = artwork();
        for (content, extension) in [(JPG, "jpg"), (PNG, "png"), (WEBP, "webp")] {
            let source = dir.path().join("mine.jpg");
            fs::write(&source, content).unwrap();
            let copy = artwork.add_custom(&source).unwrap();
            assert!(copy.ends_with(&format!(".{extension}")), "{copy}");
            assert_eq!(fs::read(&copy).unwrap(), content);
            assert_eq!(fs::read(&source).unwrap(), content);
        }
        assert_eq!(files(&artwork.dir.join("custom")), 3);
    }

    #[test]
    fn own_image_must_be_a_small_picture() {
        let (dir, artwork) = artwork();
        let source = dir.path().join("mine.jpg");
        for (content, code) in [
            (b"GIF89a".to_vec(), "ARTWORK_FORMAT"),
            (vec![], "ARTWORK_FORMAT"),
            (
                [JPG, &vec![0; MAX_SIZE as usize]].concat(),
                "ARTWORK_TOO_LARGE",
            ),
        ] {
            fs::write(&source, content).unwrap();
            assert_eq!(artwork.add_custom(&source).unwrap_err().code(), code);
        }
        assert_eq!(files(&artwork.dir.join("custom")), 0);
    }

    #[test]
    fn only_own_images_are_removed() {
        let (dir, artwork) = artwork();
        let source = dir.path().join("mine.jpg");
        fs::write(&source, JPG).unwrap();
        let copy = artwork.add_custom(&source).unwrap();
        let sneaky = artwork
            .dir
            .join("custom")
            .join("..")
            .join("..")
            .join("mine.jpg");
        artwork.remove_custom(text(&source).unwrap());
        artwork.remove_custom(text(&sneaky).unwrap());
        assert!(source.exists());
        artwork.remove_custom(&copy);
        assert!(!Path::new(&copy).exists());
    }

    #[tokio::test]
    async fn clear_cache_keeps_custom_artwork() {
        let (dir, artwork) = artwork();
        let pool = test_pool().await;
        let server = Server::start(|_| (200, "", JPG.to_vec())).await;
        let url = format!("{}/w1280/abc.jpg", server.url);
        let cached = artwork
            .download(&client().unwrap(), &url)
            .await
            .unwrap()
            .unwrap();
        let source = dir.path().join("mine.jpg");
        fs::write(&source, JPG).unwrap();
        let custom = artwork.add_custom(&source).unwrap();
        sqlx::query("INSERT INTO movie (id, title, poster_path, backdrop_path, created_at, updated_at) VALUES ('m', 'Dune', ?, ?, '', '')")
            .bind(&custom)
            .bind(&cached)
            .execute(&pool)
            .await
            .unwrap();

        artwork.clear_cache(&pool).await.unwrap();

        let paths: (Option<String>, Option<String>) =
            sqlx::query_as("SELECT poster_path, backdrop_path FROM movie")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(paths, (Some(custom.clone()), None));
        assert!(Path::new(&custom).exists());
        assert!(!Path::new(&cached).exists());
        // Nothing there any more is fine too.
        artwork.clear_cache(&pool).await.unwrap();
    }
}
