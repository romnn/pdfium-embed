# Changelog

## Unreleased

- **Breaking: `DocumentError` is `#[non_exhaustive]`.** A `match` on it needs a wildcard arm.
- **Encrypted documents.** A PDF that needs a password fails with `DocumentError::Encrypted`,
  `Pdfium::with_document_password` opens it, and `Document::is_encrypted` reports encryption.
- **Bounded page text.** `Document::page_text_limited` fails with `DocumentError::PageTextTooLong`
  before copying more text out of pdfium than the caller allows.
- **Breaking: pdfium chromium/8179 with pdfium-render 0.9.7.** `bundled` embeds the newer
  pdfium, which needs macOS 13 or later instead of 12, and a library bound with `bundled` off
  must provide every function of that release.
  chrono, which RUSTSEC-2026-0543 marks unmaintained, leaves the dependency tree.
- **Breaking: `ring` and `aws-lc-rs` pick the TLS provider of the pdfium download.** The default
  `ring` no longer enables AWS-LC's C library, which ureq 3.6 enables by default, and `aws-lc-rs`
  opts into it. A build that enables `bundled` with the default features off must add one of them.
- **Copying pages of an open document.** `Document::copy_page_range` copies from a document that is
  already open, a password-protected one included.
- **A corrupted pdfium download is retried.** The build retries a download whose SHA-256 does not
  match, like a failed one, instead of failing at once.
- **`Library::Path` always opens the file it names.** A bare file name such as `libpdfium.so` is the
  file in the working directory, no longer a name the platform's loader searches the system for.
  A path that starts with a loader's token, such as `@rpath` or `$ORIGIN`, is a plain path now.

## v0.1.1

- **First release.** Safe, serialized access to pdfium, with the library embedded at build time.
