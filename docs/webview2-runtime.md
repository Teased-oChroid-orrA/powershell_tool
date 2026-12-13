# The WebView2 runtime the Windows release ships

The HTML windows run in Microsoft Edge WebView2. The release ZIP carries a **Fixed Version** runtime beside
`app-tui.exe`, so a PC needs no installed runtime, no internet connection and no administrator rights (ADR-025).

## What ships

```
app-tui.exe
Microsoft.WebView2.FixedVersionRuntime.<version>.x64\
licenses\webview2-runtime-LICENSE.txt   (and the other notices)
THIRD-PARTY-NOTICES.md
```

The pin is `scripts/webview2-runtime.json`: version, architecture, size and SHA-256 of Microsoft's `.cab`.
`scripts/webview2_runtime.py fetch` looks the download up on Microsoft's WebView2 page, refuses anything that does not
match the pin, and expands it with `expand.exe`. `.github/workflows/app-tui-build.yml` also checks that
`msedgewebview2.exe` is signed by Microsoft.

## Size

| Part | Size |
|------|------|
| Downloaded `.cab` (version 159.0.4402.55) | 437,491,712 bytes (417 MiB) |
| Expanded runtime folder | 985,419,707 bytes (940 MiB), 258 files |
| Release ZIP | about 573,762,820 bytes (547 MiB), 268 files |

## What the person running it does

Unzip into a folder they own (Desktop, Documents, a folder on `C:\`), not a network share, and start `app-tui.exe`.

- **Windows 10** needs the app container accounts to have read access to the runtime folder (runtime 120 and newer),
  and a ZIP does not carry that. The program grants it itself at every window start, on the runtime beside it only
  (`icacls`, the two grants in `html_kit/runtime.rs`; no administrator rights on one's own folder). A folder chosen in
  Options is changed only when the person asks there.
- If the folder cannot be changed (read-only, owned by someone else) and lacks the access, the window stays blank or
  fails to start; the start-up message and Options say why. Copy the program to a folder you own.
- Keep the path short: the runtime has deep sub-folders, and Explorer cannot unpack past 260 characters.

## Updating the runtime

Windows does **not** update a Fixed Version runtime. Its security fixes reach users only when a new release ships a new
pin, so update it for every release, and release again when Microsoft fixes a serious WebView2 (Edge) vulnerability.

```bash
python3 scripts/webview2_runtime.py versions
```

```bash
python3 scripts/webview2_runtime.py pin <version>
```

`pin` downloads the `.cab` (about 420 MB) and writes its size and hash into the pin. Commit that change in a pull
request: the release workflow runs on it and self-tests the window on the new runtime. Then update the version and
sizes above.

Microsoft's page offers only recent versions. When it drops the pinned one, the release build stops with the versions
it does offer. A ZIP already released keeps working; keep it if you may need that exact build again.

## Licence: what shipping it commits the publisher to

The terms are `licenses/webview2-runtime-LICENSE.txt` (Microsoft's text for the Fixed Version, saved 2026-12-12).
Downloading or running the runtime, including in CI, accepts them. In short, and not as legal advice:

- The runtime may be distributed as part of an application that adds significant functionality, not on its own.
- Distributors and end users must agree to terms that protect it at least as much (`THIRD-PARTY-NOTICES.md` passes the
  terms on).
- It must be obtained from Microsoft: never from a mirror or an archive, and no download address is given out (the
  repository is public, so the script stores none).
- The publisher indemnifies Microsoft against claims about the distribution.
- A SmartScreen notice to users is required unless SmartScreen is off. The windows switch it off
  (`html_kit/window.rs`, `msSmartScreenProtection`) and no host name resolves.

## Limits

The CI self test runs on hosted Windows Server: it unzips the release into a folder without app container access, runs
the Taper window under a basic user token and checks that the program granted the access (on `msedgewebview2.exe`
and `msedge.dll`) and used the runtime beside it. It has **not** run on Windows 10 itself, on an offline PC or under a real standard account.
