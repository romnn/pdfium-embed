//! Embeds the prebuilt pdfium library for the target when the `bundled` feature is on.

cfg_select! {
    feature = "bundled" => {
        fn main() -> eyre::Result<()> {
            println!("cargo::rerun-if-changed=build.rs");
            bundled::embed()
        }
    }
    _ => {
        /// Without `bundled`, the program binds a library it provides at run time, so there is
        /// nothing to build.
        fn main() {
            println!("cargo::rerun-if-changed=build.rs");
        }
    }
}

#[cfg(feature = "bundled")]
mod bundled {
    use eyre::WrapErr as _;
    use sha2::Digest as _;
    use std::fmt::Write as _;
    use std::io::Read as _;
    use std::path::{Path, PathBuf};
    use std::sync::Arc;
    use std::time::Duration;

    /// The pdfium-binaries release whose ABI the pinned `pdfium-render` binds.
    ///
    /// It must match the release that `pdfium-render`'s `pdfium_latest` feature names; see the
    /// comment on that dependency in Cargo.toml.
    const TAG: &str = "chromium/8125";

    const DOWNLOAD_ATTEMPTS: u32 = 4;
    const DOWNLOAD_TIMEOUT: Duration = Duration::from_mins(2);
    const RETRY_DELAY: Duration = Duration::from_secs(5);

    /// Bounds the archive download; the largest archive embedded here is about 7 MiB.
    const MAX_ARCHIVE_BYTES: u64 = 64 * 1024 * 1024;

    /// A prebuilt pdfium archive from pdfium-binaries.
    struct Asset {
        name: &'static str,
        /// SHA-256 of the archive, as the release publishes it.
        sha256: &'static str,
        /// Path of the shared library inside the archive.
        member: &'static str,
    }

    /// Writes the pdfium library to embed to `$OUT_DIR/pdfium`, where `src/library.rs` includes it.
    pub fn embed() -> eyre::Result<()> {
        println!("cargo::rerun-if-env-changed=PDFIUM_LIB_DIR");
        println!("cargo::rerun-if-env-changed=DOCS_RS");
        let output =
            PathBuf::from(std::env::var("OUT_DIR").wrap_err("OUT_DIR is not set")?).join("pdfium");

        // docs.rs builds without network access, and documentation does not need the library.
        if std::env::var_os("DOCS_RS").is_some() {
            return std::fs::write(&output, b"").wrap_err("write an empty library for docs.rs");
        }

        let target_os = std::env::var("CARGO_CFG_TARGET_OS")?;
        let target_arch = std::env::var("CARGO_CFG_TARGET_ARCH")?;
        let target_env = std::env::var("CARGO_CFG_TARGET_ENV")?;

        // Offline build: embed a library the user provides instead of downloading one.
        if let Some(lib_dir) = std::env::var_os("PDFIUM_LIB_DIR") {
            let library = Path::new(&lib_dir).join(library_file_name(&target_os));
            println!("cargo::rerun-if-changed={}", library.display());
            std::fs::copy(&library, &output)
                .wrap_err_with(|| format!("copy {} named by PDFIUM_LIB_DIR", library.display()))?;
            return Ok(());
        }

        let Some(asset) = asset(&target_os, &target_arch, &target_env) else {
            eyre::bail!(
                "pdfium-binaries has no prebuilt pdfium for {target_arch}-{target_os}-{target_env}; \
                 turn off the default `bundled` feature of pdfium-embed and bind a pdfium library \
                 at run time with `Pdfium::bind`"
            );
        };
        let url = format!(
            "https://github.com/bblanchon/pdfium-binaries/releases/download/{}/{}",
            TAG.replace('/', "%2F"),
            asset.name
        );
        let archive = download(&url, asset.sha256).wrap_err_with(|| {
            format!(
                "download pdfium from {url}; to build offline, set PDFIUM_LIB_DIR to a directory \
                 that holds {} from that archive",
                asset.member
            )
        })?;

        let library = extract(&archive, asset.member)
            .wrap_err_with(|| format!("extract {} from {}", asset.member, asset.name))?;
        std::fs::write(&output, library).wrap_err("write the pdfium library")
    }

    /// Returns the archive for a target, or `None` when pdfium-binaries publishes none.
    fn asset(target_os: &str, target_arch: &str, target_env: &str) -> Option<Asset> {
        let (name, sha256) = match (target_os, target_arch, target_env) {
            ("linux", "x86_64", "gnu") => (
                "pdfium-linux-x64.tgz",
                "e1c3ce6e270cb5e0c20816b379ad9f2c1309972697c505f508de92bf5e7d6659",
            ),
            ("linux", "aarch64", "gnu") => (
                "pdfium-linux-arm64.tgz",
                "8b8818f2ec57d1b213d952ca6d7f0ffeca9d0110487d0e20ad83ba918bc92efa",
            ),
            ("linux", "x86_64", "musl") => (
                "pdfium-linux-musl-x64.tgz",
                "280e965dd262d22e7c34e5eda1052a072553db50fa4e92be3399ac484e43eb39",
            ),
            ("linux", "aarch64", "musl") => (
                "pdfium-linux-musl-arm64.tgz",
                "d13a4e6e7863b9223f80a0cf55421d929e51943a3e39f34b4b7ae5446b1ce764",
            ),
            ("macos", "x86_64", _) => (
                "pdfium-mac-x64.tgz",
                "8a5193535b80c7215d8932f6647ae5097465b6dba2811602c21e120c2af112b0",
            ),
            ("macos", "aarch64", _) => (
                "pdfium-mac-arm64.tgz",
                "4939bd935ac83ddc09a3a4f038bc43a19cea1660316a3667f26cb07a070e139d",
            ),
            ("windows", "x86_64", _) => (
                "pdfium-win-x64.tgz",
                "9a964261760cff52570aabf038ab346d3a5034dd8b30d0d5fe8861235d356b8b",
            ),
            ("windows", "aarch64", _) => (
                "pdfium-win-arm64.tgz",
                "d394ba61991fb53f4d87f70988035f337d9e73f2bd2c3c1b966df8c43fcabb05",
            ),
            _ => return None,
        };
        // Windows archives keep the DLL in `bin/`; `lib/` holds its import library.
        let member = match target_os {
            "windows" => "bin/pdfium.dll",
            "macos" => "lib/libpdfium.dylib",
            _ => "lib/libpdfium.so",
        };
        Some(Asset {
            name,
            sha256,
            member,
        })
    }

    /// Returns the file name of the pdfium library on a target OS.
    fn library_file_name(target_os: &str) -> &'static str {
        match target_os {
            "windows" => "pdfium.dll",
            "macos" => "libpdfium.dylib",
            _ => "libpdfium.so",
        }
    }

    /// Downloads `url` and checks that the archive has the SHA-256 `sha256`, retrying a few times
    /// to ride out brief network failures.
    ///
    /// A download that ends with the wrong digest is retried like a failed one, since a transfer
    /// can be cut short or corrupted without the request failing.
    fn download(url: &str, sha256: &str) -> eyre::Result<Vec<u8>> {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(DOWNLOAD_TIMEOUT))
            .tls_config(
                ureq::tls::TlsConfig::builder()
                    .unversioned_rustls_crypto_provider(Arc::new(crypto_provider()))
                    .build(),
            )
            .build()
            .into();
        let mut attempt = 1;
        loop {
            let result = agent
                .get(url)
                .call()
                .and_then(|mut response| {
                    response
                        .body_mut()
                        .with_config()
                        .limit(MAX_ARCHIVE_BYTES)
                        .read_to_vec()
                })
                .map_err(eyre::Report::from)
                .and_then(|archive| {
                    let mut digest = String::new();
                    for byte in sha2::Sha256::digest(&archive) {
                        write!(digest, "{byte:02x}")?;
                    }
                    if digest == sha256 {
                        Ok(archive)
                    } else {
                        Err(eyre::eyre!(
                            "the archive has SHA-256 {digest}, but {TAG} published {sha256}"
                        ))
                    }
                });
            match result {
                Ok(archive) => return Ok(archive),
                Err(err) if attempt < DOWNLOAD_ATTEMPTS => {
                    println!("cargo::warning=download of {url} failed ({err}), retrying");
                    std::thread::sleep(RETRY_DELAY);
                    attempt += 1;
                }
                Err(err) => return Err(err),
            }
        }
    }

    cfg_select! {
        feature = "aws-lc-rs" => {
            /// Returns aws-lc-rs, which checks the download's TLS connection with the
            /// `aws-lc-rs` feature, whether or not `ring` is enabled too.
            fn crypto_provider() -> rustls::crypto::CryptoProvider {
                rustls::crypto::aws_lc_rs::default_provider()
            }
        }
        feature = "ring" => {
            /// Returns ring, which checks the download's TLS connection with the `ring` feature.
            #[expect(
                deprecated,
                reason = "rustls deprecates ring for lacking post-quantum key exchange, which \
                          protects nothing here: the archive is public and its SHA-256 is pinned"
            )]
            fn crypto_provider() -> rustls::crypto::CryptoProvider {
                rustls::crypto::ring::default_provider()
            }
        }
        _ => {
            compile_error!(
                "the `bundled` feature of pdfium-embed needs a TLS crypto provider: enable its \
                 `ring` or `aws-lc-rs` feature"
            );
        }
    }

    /// Returns the contents of `member` from a gzipped tar archive.
    fn extract(archive: &[u8], member: &str) -> eyre::Result<Vec<u8>> {
        let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(archive));
        for entry in archive.entries()? {
            let mut entry = entry?;
            if entry.path()? == Path::new(member) {
                let mut library = Vec::new();
                entry.read_to_end(&mut library)?;
                return Ok(library);
            }
        }
        eyre::bail!("the archive has no {member}")
    }
}
