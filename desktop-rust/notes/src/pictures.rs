//! The pictures of the notebook. The page encrypts and opens them; here each is one sealed file beside the cache, called
//! `<id>`, or `<id>.new` until the sync server has it. So notes show their pictures without a network, and what was
//! written offline goes up later.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use axum::http::Method;
use axum::response::Response;
use serde_json::json;

use crate::store::save;
use crate::{error, reply, response};

/// One part of the server's file store, which is what a picture travels as.
pub const LARGEST: usize = 4 * 1024 * 1024 + 4096;
pub const ROUTE: &str = "/api/pictures";

pub struct Pictures(PathBuf);

fn is_id(name: &str) -> bool {
    name.len() == 36
        && name.bytes().enumerate().all(|(at, byte)| match at {
            8 | 13 | 18 | 23 => byte == b'-',
            _ => matches!(byte, b'0'..=b'9' | b'a'..=b'f'),
        })
}

fn read(path: &Path) -> io::Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(problem) if problem.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(problem) => Err(problem),
    }
}

impl Pictures {
    pub fn new(data: &Path) -> Self {
        Self(data.join("pictures"))
    }

    /// `GET /api/pictures` names those the server lacks. For one picture, `GET` reads and `PUT` writes it (with
    /// `?sent=1` when it came from the server), and `POST` notes that the server has it now.
    pub fn request(
        &self,
        method: &Method,
        path: &str,
        query: Option<&str>,
        body: &[u8],
    ) -> io::Result<Response> {
        let rest = path.strip_prefix(ROUTE).unwrap_or_default();
        if rest.is_empty() && *method == Method::GET {
            return Ok(reply(200, &json!({"waiting": self.waiting()?})));
        }
        let Some(id) = rest.strip_prefix('/').filter(|id| is_id(id)) else {
            return Ok(error(404, "Not found"));
        };
        let (kept, fresh) = (self.0.join(id), self.0.join(format!("{id}.new")));
        match *method {
            Method::GET => {
                let bytes = match read(&kept)? {
                    None => read(&fresh)?,
                    found => found,
                };
                Ok(match bytes {
                    Some(bytes) => response(200, "application/octet-stream", bytes),
                    None => error(404, "Not found"),
                })
            }
            Method::PUT => {
                if body.is_empty() || body.len() > LARGEST {
                    return Ok(error(413, "图片太大"));
                }
                fs::create_dir_all(&self.0)?;
                save(
                    if query == Some("sent=1") {
                        &kept
                    } else {
                        &fresh
                    },
                    body,
                )?;
                Ok(reply(200, &json!({"saved": true})))
            }
            Method::POST => {
                match fs::rename(&fresh, &kept) {
                    Err(problem) if problem.kind() != io::ErrorKind::NotFound => {
                        return Err(problem)
                    }
                    _ => {}
                }
                Ok(reply(200, &json!({"sent": true})))
            }
            _ => Ok(error(405, "Method not allowed")),
        }
    }

    fn waiting(&self) -> io::Result<Vec<String>> {
        let entries = match self.0.read_dir() {
            Err(problem) if problem.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            entries => entries?,
        };
        let names = entries
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned());
        Ok(names
            .filter_map(|name| {
                name.strip_suffix(".new")
                    .filter(|id| is_id(id))
                    .map(str::to_owned)
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_pictures_and_knows_which_still_have_to_go_up() {
        let folder = tempfile::tempdir().unwrap();
        let pictures = Pictures::new(folder.path());
        let id = "0f8fad5b-d9cb-469f-a165-70867728950e";
        let one = format!("{ROUTE}/{id}");
        let ask = |method: Method, path: &str, query: Option<&str>, body: &[u8]| {
            pictures.request(&method, path, query, body).unwrap()
        };
        assert_eq!(ask(Method::GET, &one, None, b"").status(), 404);
        assert!(pictures.waiting().unwrap().is_empty());

        assert_eq!(ask(Method::PUT, &one, None, b"sealed").status(), 200);
        assert_eq!(pictures.waiting().unwrap(), [id]);
        assert_eq!(ask(Method::GET, &one, None, b"").status(), 200);

        // Noted twice, as after an answer that was lost.
        for _ in 0..2 {
            assert_eq!(ask(Method::POST, &one, None, b"").status(), 200);
        }
        assert!(pictures.waiting().unwrap().is_empty());
        assert_eq!(
            fs::read(folder.path().join("pictures").join(id)).unwrap(),
            b"sealed"
        );

        let other = format!("{ROUTE}/1f8fad5b-d9cb-469f-a165-70867728950e");
        assert_eq!(ask(Method::PUT, &other, Some("sent=1"), b"x").status(), 200);
        assert!(pictures.waiting().unwrap().is_empty());
    }

    #[test]
    fn refuses_other_names_and_sizes() {
        let folder = tempfile::tempdir().unwrap();
        let pictures = Pictures::new(folder.path());
        let put = |path: &str, body: &[u8]| {
            pictures
                .request(&Method::PUT, path, None, body)
                .unwrap()
                .status()
        };
        for name in [
            "",
            "/",
            "/..",
            "/../encrypted-cache.json",
            "/0F8FAD5B-D9CB-469F-A165-70867728950E",
        ] {
            let status = put(&format!("{ROUTE}{name}"), b"x");
            assert_eq!(status, 404, "{name}");
        }
        let one = format!("{ROUTE}/0f8fad5b-d9cb-469f-a165-70867728950e");
        assert_eq!(put(&one, b""), 413);
        assert_eq!(put(&one, &vec![0; LARGEST + 1]), 413);
        assert!(!folder.path().join("pictures").exists());
    }
}
