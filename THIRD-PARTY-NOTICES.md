# Third-party notices

This file ships next to every release executable (`app-tui.exe`), together with the license texts in `licenses/`.

## Always

The Rust crates this program is built from keep their own licenses (MIT, Apache-2.0, BSD and similar); `cargo tree` and
`Cargo.lock` list them. Nothing in the default build is under a copyleft license.

## Native chart triangulation

The native CAD path uses **spade 2.15.1**, licensed MIT OR Apache-2.0
(<https://github.com/Stoeoef/spade>). This distribution elects its MIT license;
`licenses/spade-LICENSE-MIT.txt` retains its copyright and permission notice.
This 2D triangulation dependency is not a CAD kernel.

The native diagnostic STEP association path uses **sha2 0.10.9**
(<https://github.com/RustCrypto/hashes>), MIT OR Apache-2.0. This distribution
elects MIT; `licenses/sha2-LICENSE-MIT.txt` retains the upstream notice.

## OCR for scanned PDFs

The OCR fallback uses **ocrs 0.12.2** (<https://github.com/robertknight/ocrs>), MIT OR Apache-2.0, vendored in
`third_party/ocrs/` with one change (per-character recognition confidence; see `third_party/ocrs/NOTICE.md`). This
distribution elects its MIT license; `licenses/ocrs-LICENSE-MIT.txt` retains the upstream copyright and permission notice
(also kept as `third_party/ocrs/LICENSE-MIT`).

## Taper Surface window

The window of the Taper Surface workbench uses **wry 0.58.2** (<https://github.com/tauri-apps/wry>), Apache-2.0 OR MIT,
on Windows and macOS. This distribution elects its MIT license; `licenses/wry-LICENSE-MIT.txt` retains the upstream
copyright and permission notice.

On Windows the program links the **Microsoft Edge WebView2 loader** supplied with the `webview2-com-sys` crate. The
loader is Copyright (C) Microsoft Corporation and is covered by the license of the Microsoft.Web.WebView2 SDK package
(<https://www.nuget.org/packages/Microsoft.Web.WebView2>); that license text is not yet copied into `licenses/` and
should be added before a release is distributed. The WebView2 runtime itself is not part of this program; a Fixed
Version runtime placed beside it keeps Microsoft's own terms.

