# VocalFlow

VocalFlow is a menu bar and system tray app for macOS, Windows and Linux. Hold **Right Control** to dictate into an editor, or tap once to start and again to finish. Speech recognition runs locally with Fluid Speech Pro. The app uses Rust and GPUI.

Tap **Option** or **Alt** while recording to turn your dictation into a project prompt. VocalFlow gives your selected command-line agent the transcript and the project’s `.vocalflow/Idea.md`. It saves the updated idea alongside your work and leaves the prompt in your editor for review.

<img src="Docs/Dictation.png" width="288" alt="Local dictation with a live transcript and microphone levels"> <img src="Docs/Project.png" width="288" alt="The same recording switched to the Trail Maps project">

[Download](#download) · [Build from source](#build) · [First recording](#first-recording) · [User guide](Docs/Guide.md) · [Privacy and insertion](#automatic-insertion)

## Download

Choose a [release](https://github.com/rm2kdev/VocalFlow/releases/latest) for your computer. No compiler or GitHub account is required.

| Platform | Download | Install |
| --- | --- | --- |
| macOS 15+, Apple silicon or Intel | [Universal ZIP](https://github.com/rm2kdev/VocalFlow/releases/latest/download/VocalFlow-macOS-universal.zip) | Unzip, move VocalFlow to Applications and open it. |
| Windows x64 | [Windows app](https://github.com/rm2kdev/VocalFlow/releases/latest/download/VocalFlow-Windows-x64.exe) | Save the executable in a permanent folder and run it. |
| Ubuntu 24.04 x64 | [Debian package](https://github.com/rm2kdev/VocalFlow/releases/latest/download/VocalFlow-Linux-x64.deb) | Open in your package installer or run `sudo apt install ./VocalFlow-Linux-x64.deb` in the download folder. |
| Linux x64 with compatible libraries | [Tarball](https://github.com/rm2kdev/VocalFlow/releases/latest/download/VocalFlow-Linux-x64.tar.gz) | Extract and run `./vocalflow`. See [Linux requirements](#linux). |

Public Mac builds use an ad hoc signature and are not notarized. See [Apple’s guidance on opening downloaded apps](https://support.apple.com/en-us/102445) if macOS blocks launch. The Windows build is unsigned and may show a publisher warning. [SHA-256 checksums](https://github.com/rm2kdev/VocalFlow/releases/latest/download/SHA256SUMS.txt) are included with each release.

Allow microphone access. On macOS, grant Input Monitoring and Accessibility as well, then reopen VocalFlow. Choose **Capture → Speech → Get model…** to download the local speech model (about 650 MB on Mac or 800 MB on Windows and Linux). [Make your first recording](#first-recording).

## Upgrading from the Mac app

Quit earlier copies before launching VocalFlow. The app reads existing project folders. If you connected a folder inside an old `.build` directory, keep the folder and its hidden `.vocalflow` files when cleaning up the old build. On macOS it imports the original app’s connected folders, remembered project, activation key and project switching preference if no Rust settings exist. Existing preferences and shared model files stay in place. Review CLI settings and grant permissions for the new app. Users of the Rust preview keep the same settings directory and bundle identifier.

## Speech model

**macOS** uses the original [Fluid Speech Pro 1.0.0 Core ML archive](https://models.fluidvoice.com/parakeet/fluid-pro/1.0.0/fluid-parakeet-pro-coreml.tar) and runs the four compiled networks through Core ML. At launch it checks the following folders under `~/Library/Application Support` in order. The last two locations are read-only to VocalFlow.

- `VocalFlowRust/Models/fluid-parakeet-pro-coreml`
- `VocalFlow/Models/fluid-parakeet-pro-coreml`
- `FluidAudio/Models/fluid-parakeet-pro-coreml`

The [Core ML loader](src/speech/coreml.rs) verifies the 652,482,560-byte download against SHA-256 `f7af24d8352757b088dd18d150dfbbd2adf37f1d5013ebb036674f507a794333`. It checks a pinned manifest and the hash and size of each model file before loading an existing or imported folder.

**Windows and Linux** run [FluidVoice Labs’ official int8 ONNX export](https://huggingface.co/FluidVoice-Labs/fluid-speech-pro-onnx/tree/fa588e9f87f1b9ad0ca2e2d8f7eaf84dc3803581) with sherpa-onnx. The [ONNX loader](src/speech/onnx.rs) pins the revision, sizes and hashes of seven files totaling about 801 MB. The model lives in `VocalFlowRust/Models/fluid-speech-pro-onnx`. Differences in precision and decoding can affect individual transcripts. Building with `--features portable` selects this backend for testing on macOS.

## Build

Run the platform instructions from the repository root with current stable Rust installed through [rustup](https://rustup.rs). The first Cargo build downloads the dependencies in Cargo.lock. The ONNX build also fetches the native sherpa-onnx libraries. No speech model is bundled.

```sh
git clone https://github.com/rm2kdev/VocalFlow.git
cd VocalFlow
```

### macOS

Use macOS 15 or later on Apple silicon or Intel with Xcode and its command line tools. For repeat local builds, save the name or SHA-1 identifier of an installed Apple Development signing identity in the ignored file `.macos-sign-identity` at this folder’s root. You can also set `SIGN_IDENTITY` to override it. If neither is configured, the build script uses an ad hoc signature. It uses runtime Metal shader compilation for GPUI.

```sh
source "$HOME/.cargo/env"
packaging/macos/build.sh
open "dist/VocalFlow.app"
```

Open Capture and grant Microphone and Input Monitoring. Accessibility enables automatic insertion. Reopen the app after granting access. The keyboard check requires a working listen-only listener for modifier changes and key presses and releases. Refresh retries this check. A switched-on permission with a missing listener requires a relaunch. On macOS 27, look for Accessibility in Device Control and Data Access.

When changing signatures or updating an ad hoc build, macOS can retain the old entry. In the app’s permission guide use **Show in Finder** or **Copy app path**. After a restart, if the entry is still stale, remove only **VocalFlow** from the affected Input Monitoring or Accessibility list and add the exact new bundle again. The original Swift app has a separate identifier.

### Windows

Use the stable MSVC Rust toolchain, Visual Studio Build Tools with Desktop development with C++, a Windows SDK, CMake and LLVM with libclang. Run in a Developer PowerShell. Set LIBCLANG_PATH to the directory containing libclang.dll if LLVM was installed elsewhere.

```powershell
$env:LIBCLANG_PATH = "C:\Program Files\LLVM\bin"
cargo build --release --locked
.\target\release\vocalflow.exe
```

Enable microphone access for desktop apps. Select a native .exe for an agent. If the command on PATH is an npm .cmd launcher, browse to the actual executable.

### Linux

On Ubuntu 24.04, review and run the dependency script. Use a desktop with Vulkan support, a working default ALSA input and an XDG file chooser portal. The tray needs AppIndicator support.

```sh
bash packaging/linux/dependencies.sh
cargo build --release --locked
./target/release/vocalflow
```

For a per-user desktop entry, place the binary on PATH and copy [the desktop file](packaging/linux/dev.rm2k.VocalFlowRust.desktop) into ~/.local/share/applications. Under X11 the app uses your current keyboard mapping. On Wayland, use **Enable shortcuts** each launch to connect to the desktop’s GlobalShortcuts portal. The desktop controls which shortcuts can be registered. If unsupported, use the recording window and tray controls. Window positioning and focus are compositor-dependent.

## Menu bar and system tray

Open the waveform menu to see your activation key. **Projects…** opens the folder list and **Settings…** opens Capture. When project switching is enabled and you have connected folders, **Option opens** (or **Alt opens**) lets you choose the first shortcut target. A checkmark shows the remembered folder. Projects with identical names include their parent paths. Each recording still starts in Dictation.

The icon turns red while recording. Choose **Finish recording** to process your audio or **Cancel** to stop. While processing, a folder icon indicates project mode. Project selection in the menu is disabled during recording and processing. Use the recording panel or shortcut to change the current recording’s destination.

## First recording

1. Check **Capture → Speech**. If the status says **Verified**, the model is ready. Otherwise open **Get model…** to confirm the download or import a complete model folder. The command-line equivalent is `vocalflow --import-model /path/to/model-directory`. New copies are staged and verified before installation.
2. Place the caret in an editable field. Hold **Right Ctrl** for at least 320 ms and release to finish. A quick tap locks recording until the next tap. Choose another activation key if this conflicts with your keyboard layout. On Wayland use the shortcuts approved by the desktop. The tray command and the **Start dictation** button on Windows and Linux work without a global shortcut and return the result for copying.
3. Tap **Option / Alt** during a recording to cycle through the remembered project, other connected folders and Dictation. You can also click the mode to select a project. Only the selection at finish matters. Every capture begins in Dictation. Use **Esc** or × to cancel. The app never presses Return.

On macOS, the bar opens on the screen containing the pointer when you start dictating. The bar stays on that display as the live transcript and project picker expand. Move the pointer to the desired screen before pressing the shortcut.

Audio stays in memory for at most 30 minutes of recording at 16 kHz mono. Previews use a rolling ten seconds. The final pass uses the full clip. The optional English filler filter can change deliberate hesitations. **Needs attention** fades after two idle seconds. Choose **Review last result** in the tray menu or Capture settings to recover it for up to five minutes or until you start another recording. Retry resumes at the failed stage and returns text for manual copying. Cancellation cannot recall a request already sent or reverse an update already committed.

### Automatic insertion

VocalFlow checks the focused field, selection and original value before insertion and reads back the result. Password fields and unsupported editors fall back to **Copy**. Focus changes between checks can be missed. If verification fails, inspect the destination before pasting. An explicit **Copy** replaces clipboard contents.

On macOS, VocalFlow chooses how to insert from the focused control’s accessibility attributes. Native fields with writable `AXSelectedText` receive a direct selection replacement. For web editors and fields that only expose a writable `AXValue`, VocalFlow uses the enabled **Edit → Paste** command or a targeted Command-V when that command is unavailable. It never sends Return or repeats an unconfirmed edit.

If the editor temporarily exposes its container, VocalFlow waits up to half a second for the field before insertion. A recreated web field must have the same nonempty DOM identifier, parent and role in the same window. The draft and selection must still match. After a paste, VocalFlow checks that the change persists through clipboard restoration, with up to 1.8 seconds for verification. Check the draft before using **Copy** if verification fails.

For either paste method, VocalFlow temporarily puts the transcript on the local clipboard. It restores the previous items once the editor responds or after approximately 1.2 seconds, provided there has been no newer copy. Clipboard utilities may see the temporary text. If VocalFlow detects concealed data, unavailable formats or more than 32 MiB of clipboard data, it offers manual copying instead.

Windows supports classic Win32 Edit controls. Linux supports AT-SPI editable text and entry controls with an unselected caret.

### Project mode

**Projects → Connect folder** creates or reconnects a local .vocalflow directory containing project.json, Idea.md and .gitignore. Disconnect leaves the files intact. Keep the original folder path. Project identity, redirects and intervening edits are checked before replacement. There is no revision history. Review changes and back up important files.

Select a trusted Codex, Claude Code, OpenCode or custom executable in **Agent**. Authenticate in the CLI first. Plain Dictation never runs an agent. Project mode sends [the editing instructions](src/instructions.txt) and one JSON object with currentDictation and existingIdea over stdin in a temporary directory. There is no folder scan or audio upload. Your CLI can still use its own credentials, network, settings and logs. OpenCode must confirm memory-only storage. Custom arguments are a literal JSON string array stored in preferences. Keep secrets out of arguments.

An adapter must print a single JSON response within 180 seconds and 8 MiB.

```json
{"prompt":"Use blue for the settings button.","idea":"# Settings\nThe settings button is blue.","questions":[]}
```

The app writes the complete replacement idea atomically and offers the focused prompt for insertion. An invalid response keeps the previous file. On retry, the selected CLI can change, while the captured project stays fixed.

### Storage and verification

The app keeps `settings.json` and any private model installation in `VocalFlowRust` under the system local data directory. An invalid model folder that needs replacing is preserved under `Models/previous-<uuid>`. This is ~/Library/Application Support on macOS, %LOCALAPPDATA% on Windows and $XDG_DATA_HOME or ~/.local/share on Linux. The project folder holds its own files. No recording history is written by the app.

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --release --locked
```

The real speech test is opt-in. On macOS with a verified model in one of the locations above, generate the synthetic 16 kHz mono PCM fixture and run the test as follows.

```sh
mkdir -p target/fixture
say --file-format=WAVE --data-format=LEI16@16000 -o target/fixture/speech.wav \
  "Please add a blue button to the project settings and keep the existing keyboard shortcuts."
cargo test --release --locked real_speech -- --ignored
```

To run the same test through ONNX, put the seven required files in `target/fluid-onnx/` and run `cargo test --release --locked --features portable real_speech -- --ignored` with the same WAV file.

The test checks dictation, silence and, on Unix, project refinement with a local fixture CLI. No signed-in account is used. [Native CI](.github/workflows/build.yml) builds and tests each target on its own runner. Before distributing builds, verify microphone permission, tap and hold, project switching, cancellation, changed-focus recovery and draft insertion on each target desktop.

### Publishing releases

The [build workflow](.github/workflows/build.yml) runs tests and packages the apps on every branch push and pull request. The Intel Mac runner tests the Intel build and cross-compiles the Apple silicon slice. It checks both architectures and verifies the signed app after unpacking the ZIP.

To publish, increase the stable `X.Y.Z` version in Cargo.toml, update Cargo.lock and the macOS Info.plist version and build number, then merge to `main`. Once all three jobs pass, GitHub creates `vX.Y.Z` at the tested commit with the four downloads and SHA-256 checksums. Existing releases are left alone. Run the workflow manually on `main` to retry a failed build. Changes to other branches and pull requests never publish.

VocalFlow is [MIT licensed](LICENSE). [Fluid Speech Pro by FluidVoice Labs](https://fluidvoice.com/fluid/blog/fluidspeech-pro) is based on NVIDIA Parakeet TDT 0.6B v3 and Moondream Parakeet Ultra. VocalFlow uses the published weights unchanged under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/).
