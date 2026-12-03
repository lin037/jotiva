use reqwest::{StatusCode, blocking::Client};
use semver::Version;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs::File,
    io::{self, Read, Write},
    path::Path,
    time::Duration,
};

const FILES: [&str; 8] = [
    "lex.bin",
    "prefix.bin",
    "ids.bin",
    "center.bin",
    "whiten.bin",
    "policy.json",
    "LICENSE-model2vec.txt",
    "THIRD_PARTY_NOTICES.md",
];
const FORMAT: u32 = 1;
const MAX_DOWNLOAD: u64 = 64 * 1024 * 1024;
const MAX_UNPACKED: u64 = 96 * 1024 * 1024;
const MAX_METADATA: u64 = 256 * 1024;

#[derive(Clone)]
pub(super) struct Release {
    pub version: Version,
    pub bytes: u64,
    pub url: String,
    sha256: String,
}

#[derive(Deserialize)]
struct GitHubRelease {
    tag_name: String,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    size: u64,
    digest: Option<String>,
}

#[derive(Deserialize)]
struct Manifest {
    format_version: u32,
    model_version: Version,
    files: HashMap<String, Entry>,
}

#[derive(Deserialize)]
struct Entry {
    bytes: u64,
    sha256: String,
}

pub(super) fn repository() -> Option<&'static str> {
    option_env!("JOTIVA_FILING_MODEL_REPOSITORY")
        .filter(|repository| !repository.is_empty())
        .or(Some("lin037/jotiva-cascade"))
        .filter(|repository| {
            repository.split_once('/').is_some_and(|(owner, repo)| {
                [owner, repo].into_iter().all(|part| {
                    !part.is_empty()
                        && part != "."
                        && part != ".."
                        && part
                            .bytes()
                            .all(|byte| byte.is_ascii_alphanumeric() || b"-_.".contains(&byte))
                })
            })
        })
}

pub(super) fn client(timeout: Duration) -> io::Result<Client> {
    Client::builder()
        .https_only(true)
        .user_agent(concat!("Jotiva/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(10))
        .timeout(timeout)
        .build()
        .map_err(io::Error::other)
}

pub(super) fn latest(repository: &str) -> io::Result<Release> {
    let client = client(Duration::from_secs(20))?;
    let response = client
        .get(format!(
            "https://api.github.com/repos/{repository}/releases/latest"
        ))
        .header("Accept", "application/vnd.github+json")
        .send()
        .map_err(io::Error::other)?;
    let response = match response.status() {
        StatusCode::FORBIDDEN | StatusCode::TOO_MANY_REQUESTS => client
            .get(format!(
                "https://github.com/{repository}/releases/latest/download/jotiva-cascade-release.json"
            ))
            .send()
            .map_err(io::Error::other)?,
        _ => response,
    }
    .error_for_status()
    .map_err(io::Error::other)?;
    release_from_json(repository, response)
}

pub(super) fn release_from_json(repository: &str, json: impl Read) -> io::Result<Release> {
    let mut bytes = Vec::new();
    json.take(MAX_METADATA + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_METADATA {
        return Err(invalid("oversized release metadata"));
    }
    let release: GitHubRelease = serde_json::from_slice(&bytes)?;
    let version: Version = release
        .tag_name
        .strip_prefix('v')
        .unwrap_or(&release.tag_name)
        .parse()
        .map_err(io::Error::other)?;
    if !version.pre.is_empty() || !version.build.is_empty() {
        return Err(invalid("expected a stable model release"));
    }
    let name = format!("jotiva-cascade-model-{version}.zip");
    let asset = release
        .assets
        .into_iter()
        .find(|asset| asset.name == name)
        .ok_or_else(|| invalid("model archive missing from release"))?;
    let digest = asset
        .digest
        .as_deref()
        .and_then(|value| value.strip_prefix("sha256:"))
        .filter(|value| value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .ok_or_else(|| invalid("model archive has no trusted SHA-256"))?;
    if !(1..=MAX_DOWNLOAD).contains(&asset.size) {
        return Err(invalid("invalid model archive size"));
    }
    Ok(Release {
        version,
        bytes: asset.size,
        url: format!(
            "https://github.com/{repository}/releases/download/{}/{name}",
            release.tag_name
        ),
        sha256: digest.to_ascii_lowercase(),
    })
}

pub(super) fn download(
    release: &Release,
    path: &Path,
    progress: impl FnMut(u64) -> io::Result<()>,
) -> io::Result<()> {
    let response = client(Duration::from_secs(30))?
        .get(&release.url)
        .send()
        .and_then(reqwest::blocking::Response::error_for_status)
        .map_err(io::Error::other)?;
    verify_download(response, path, release, progress)
}

pub(super) fn verify_download(
    reader: impl Read,
    path: &Path,
    release: &Release,
    progress: impl FnMut(u64) -> io::Result<()>,
) -> io::Result<()> {
    copy_verified(reader, path, release.bytes, &release.sha256, progress)
}

pub(super) fn unpack(archive: &Path, directory: &Path, version: &Version) -> io::Result<u64> {
    let mut archive = zip::ZipArchive::new(File::open(archive)?)?;
    if archive.len() != FILES.len() + 1 {
        return Err(invalid("unexpected files in model archive"));
    }
    let manifest: Manifest = {
        let manifest = archive.by_name("manifest.json")?;
        if !manifest.is_file() || manifest.size() > MAX_METADATA {
            return Err(invalid("invalid model manifest"));
        }
        serde_json::from_reader(manifest.take(MAX_METADATA + 1))?
    };
    if manifest.format_version != FORMAT
        || &manifest.model_version != version
        || manifest.files.len() != FILES.len()
    {
        return Err(invalid("incompatible model manifest"));
    }
    let mut total = 0_u64;
    for name in FILES {
        let entry = manifest
            .files
            .get(name)
            .ok_or_else(|| invalid("missing model file"))?;
        let file = archive.by_name(name)?;
        if !file.is_file() || file.size() != entry.bytes || entry.bytes > MAX_UNPACKED - total {
            return Err(invalid("invalid size or type for model file"));
        }
        copy_verified(
            file,
            &directory.join(name),
            entry.bytes,
            &entry.sha256,
            |_| Ok(()),
        )?;
        total += entry.bytes;
    }
    Ok(total)
}

fn copy_verified(
    reader: impl Read,
    path: &Path,
    bytes: u64,
    sha256: &str,
    mut progress: impl FnMut(u64) -> io::Result<()>,
) -> io::Result<()> {
    let mut output = File::create_new(path)?;
    let mut reader = reader.take(bytes + 1);
    let mut hasher = Sha256::new();
    let mut written = 0;
    let mut buffer = [0; 32 * 1024];
    loop {
        progress(written)?;
        let n = reader.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        written += n as u64;
        if written > bytes {
            return Err(invalid("file exceeds its declared size"));
        }
        hasher.update(&buffer[..n]);
        output.write_all(&buffer[..n])?;
    }
    if written != bytes || hex::encode(hasher.finalize()) != sha256 {
        return Err(invalid("model file failed integrity check"));
    }
    output.sync_all()
}

pub(super) fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}
