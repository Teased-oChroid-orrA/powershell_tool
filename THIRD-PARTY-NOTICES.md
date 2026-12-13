# Third-party notices

This file ships next to every release executable (`app-tui.exe`), together with the license texts in `licenses/` and,
on Windows, the WebView2 runtime folder described below.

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
loader is Copyright (C) Microsoft Corporation and is covered by the BSD 3-Clause license of the Microsoft.Web.WebView2
SDK package (<https://www.nuget.org/packages/Microsoft.Web.WebView2>); `licenses/webview2-sdk-LICENSE.txt` is that
package's `LICENSE.txt` (copied from version 1.0.4314.35, 2026-12-06) and must accompany a distributed build. The
package's `NOTICE.txt` covers its own build tooling, not the loader, and is not reproduced.

## WebView2 runtime (Windows release)

The folder `Microsoft.WebView2.FixedVersionRuntime.<version>.x64` beside `app-tui.exe` is the **Microsoft Edge WebView2
Runtime (Fixed Version)**, unmodified, Copyright (C) Microsoft Corporation. It is not covered by this program's own
licences. **It is licensed to you under the Microsoft Software License Terms in
`licenses/webview2-runtime-LICENSE.txt`; by using this program with that folder you agree to those terms**, and anyone
who passes this program on must pass those terms on and require the same agreement. Its third-party components keep the
notices inside the folder. This program switches the runtime's Microsoft Defender SmartScreen off.

The page of the same window animates its numbers with **number-flow 0.6.2** (<https://github.com/barvian/number-flow>,
Copyright (c) 2024 Maxwell Barvian, MIT). Its `dist/` ES modules are vendored unmodified in `app-tui/src/html_kit/ui/vendor/` except
for two edits: its `esm-env` import points at `vendor/esm-env.mjs` (a one-line stand-in for the **esm-env 1.2.2** package,
Copyright 2022 Benjamin McCann, MIT) and two comments that quote web addresses were dropped. `licenses/number-flow-LICENSE-MIT.txt`
and `licenses/esm-env-LICENSE-MIT.txt` retain the upstream notices.
