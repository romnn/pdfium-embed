# Changelog

## Unreleased

- **Breaking: `DocumentError` is `#[non_exhaustive]`.** A `match` on it needs a wildcard arm.
- **Encrypted documents.** A PDF that needs a password fails with `DocumentError::Encrypted`,
  `Pdfium::with_document_password` opens it, and `Document::is_encrypted` reports encryption.
- **Bounded page text.** `Document::page_text_limited` fails with `DocumentError::PageTextTooLong`
  before copying more text out of pdfium than the caller allows.
- **A corrupted pdfium download is retried.** The build retries a download whose SHA-256 does not
  match, like a failed one, instead of failing at once.

## v0.1.1

- **First release.** Safe, serialized access to pdfium, with the library embedded at build time.
