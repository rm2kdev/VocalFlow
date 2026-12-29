# VocalFlow guide

[Back to the README](../README.md)

## Start here

1. Build with Xcode and Swift 6 from the repository root. Keep the resulting app in a stable location for macOS privacy grants.

   ```sh
   Scripts/build.sh
   open dist/VocalFlow.app
   ```

   To create a versioned ZIP without replacing a working app, use `Scripts/build.sh --archive`. The build uses system frameworks and has no Swift package downloads. It uses ad hoc signing by default, so contributors can build without an Apple developer account. This development bundle is not notarized. Launch the app bundle so macOS can associate microphone access with VocalFlow.

2. In **Capture**, check **Microphone**, **Accessibility** and **Input Monitoring** separately. Choose **Allow** for any missing access. On macOS 27, Accessibility appears as **Device Control and Data Access**. It enables automatic insertion. Without it you can manually copy text.
   - If Right Control does nothing, open **System Settings → Privacy & Security → Input Monitoring**. Turn on **VocalFlow** here even if Device Control is already on. Choose **Quit & Reopen**. If macOS gives no prompt, quit from VocalFlow’s menu bar and reopen the app.
   - If the app is missing from Input Monitoring or Accessibility, choose **Show in Finder**. Use the **+** button in System Settings and select the exact app you just built. Avoid cached copies with the same name. Use **Help** next to Input Monitoring to revisit the [in-app guide](InputMonitoring.png). Test with a tap of Right Control in a text field. Look for the waveform and red lock, then press Escape to cancel.
   - macOS can register a keyboard listener with only some events. VocalFlow checks for modifier changes and key presses and releases before declaring the shortcut ready. It does not keep a keystroke history.
   - The standard source build uses ad hoc signing. macOS can treat a changed build as a different app even at the same path. If a permission appears enabled but still fails after restarting, remove just the old VocalFlow entry from that list and add the current bundle again. Do not reset the whole privacy database.
3. Under **Capture → Speech**, choose **Get model… → Download…** if no verified model is found. Review the size and source, then choose **Download 652 MB**. After verification, speech runs entirely on the Mac. If a verified shared copy is already available, skip the download or choose **Manage… → Download separate copy…** to keep an independent copy.
4. Close Settings and place the caret in TextEdit. Hold **Right Control** and speak when the red recording indicator appears. Release to finish. Every recording starts in Dictation. Check the text before pressing Return yourself.
5. To use projects, choose a trusted CLI in **Agent** and connect a folder under **Projects**. Start recording with Right Control and tap **Option (Alt)** to switch to your last project. The pop-up shows the selected project. The project choice, CLI and activation key persist across launches. Dictation always remains the starting mode.

## Live preview and input level

Both modes show the latest words as you speak. The local recognizer revisits a rolling ten seconds of audio after roughly 650 ms between passes. Only a couple of lines are visible. Partial words can change when more speech arrives. The scrolling waveform shows measured sound levels from the same in-memory audio stream, with each bar showing the peak of two consecutive 32 ms readings. Flat dots mean quiet input. Check the default input in System Settings → Sound if they stay flat as you speak.

Stopping clears the waveform and partial text. The final pass transcribes the entire recording from memory. The local preview may change while you speak. Only the final transcription can go to the selected project agent. Recording continues if preview inference fails.

If no audio arrives or the recognizer returns no words, VocalFlow discards the capture and shows **No speech detected** for two seconds, then fades out. Tap or hold **Right Control** (or your configured key) at any point, even during the fade, to start a fresh dictation immediately. Escape dismisses the notice. An empty recording never inserts text, calls an agent or changes a project.

**Remove filler sounds** is on by default in Capture. A local English text filter removes standalone hesitations such as “uh”, “um”, “mmm”, “eh”, “hmm” and “erm” from both live text and final dictation. It tidies nearby punctuation before insertion or project refinement. For example, “Um, please, uh, add a blue button.” becomes “Please add a blue button.” A recording containing only these sounds closes without inserting text, contacting an agent or updating a project.

This filter keeps real words such as “like” and “so”, and recognisable acknowledgements such as “uh-huh”. It works on spellings from the speech model and can misinterpret an abbreviation, a deliberate hesitation or words in other languages. Turn it off to keep the recognizer’s wording.

## Recording and switching projects

<img src="Listening.png" width="288" alt="Recording bar with elapsed time and live waveform">

<img src="Dictation.png" width="288" alt="Live preview above the recording controls">

<img src="Recording.png" width="288" alt="Project list with Trail Maps selected">

The red dot shows hold-to-talk. A red lock means recording continues until you tap again. The bar grows upward as words arrive. In project mode the selected name turns mint green. The list opens briefly when you tap Option. Move the pointer into the list to keep it open or click the mode to open it manually.

| Gesture | What happens |
| --- | --- |
| Hold the activation key for at least 320 ms | Release to finish. |
| Release sooner | Recording stays on. Tap the key again to finish. |
| Click the name at the bottom of the pop-up | Choose Dictation or a connected project. A checkmark identifies the current choice. |
| Tap Option (Alt) once while recording | Open the last selected project. Press Control first. You can tap Option while holding Control or after tapping and releasing Control. |
| Tap Option again | Follow the list down through the remaining projects and back to Dictation. With one project, Option switches between that project and Dictation. The hint above the list shows the next choice. Tap for less than half a second. If Right Option is your activation key, use Left Option to cycle. Disable cycling in Capture if it conflicts. |
| Click Dictation in the list | Return to local dictation while keeping the last project available on Option. |
| Checkmark | Finish immediately. |
| Escape or × | Cancel capture or processing. Escape or Discard clears a pending result. An in-progress paste must finish. Cancellation cannot recall a sent request or undo a committed Idea.md update. |

**The selection at finish applies to the entire recording**, including the words spoken before switching. No project is contacted or updated as you cycle. Picking Dictation before finishing keeps the recording local. The next recording starts in Dictation. The most recent project selection is remembered even if you switch back to Dictation or cancel. If there are no projects, Option has no effect.

The order stays fixed while you speak. For example, if Trail Maps was your last project, successive taps might go **Dictation → Trail Maps → Field Notes → Studio → Dictation**. Another tap in that recording starts the same cycle again. If you finish in Dictation after visiting Studio, the first tap in your next recording recalls Studio.

Shortcut choices are Right Control (default), Right Option, Right Command, F18, and F19. Disable or rebind Fluid Voice’s Right Control shortcut before using it here. The listener uses macOS device-side modifier flags and ignores repeats. An ordinary chord aborts a pending hold. A quick modifier chord discards the accidental clip. The listen-only tap does not consume keys, so Escape, modifiers and function keys still reach other apps. Secure input, remapping utilities, remote desktops and keyboards without distinct side flags can interfere. Use another supported key if necessary. One recording or job runs at a time. Recording stops at 30 minutes.

**Insertion** uses one method for supported apps. It checks the foreground process, focused window and editable Accessibility element, selection, and initial field contents. Any observed mismatch invalidates the destination. VocalFlow temporarily stages plain text on the local clipboard, checks the target again, posts Command-V to the original process, then verifies the draft. It never presses Return or sends a second paste after an uncertain result. The app marks temporary text as transient. Clipboard managers may still see it. VocalFlow saves readable formats in memory and restores them after the paste unless the clipboard changed. Protected, unavailable or very large clipboard contents can require manual Copy. The original selection is replaced, or text goes at the caret. The pop-up disappears immediately after verification.

VocalFlow checks for the expected draft immediately after the paste. Once the draft matches, you can press Return and clear the field without invalidating that check. If a chat app clears its composer before macOS reports the text, VocalFlow can't tell whether the message was sent. Check your sent messages and draft before using Copy.

Password fields are excluded from automatic insertion. Some rich text, browser, Electron and terminal controls hide their selection or reject programmatic edits. If no supported target is available, recording and the selected processing mode still run. Use Copy and paste manually. Focus is sampled and checked immediately before writing. macOS does not provide an atomic focus-and-insert operation. Brief changes within the same application between checks may go undetected.

### One-time recovery

VocalFlow has no saved capture history. VocalFlow keeps audio, the waveform, preview text, transcript and focused prompt in memory. The 30-minute limit corresponds to about 115 MB of mono float samples before allocation overhead. One failed recording stays available in memory for five minutes. The countdown starts when recovery appears. Resolve it before recording again.

- An interrupted microphone with captured audio or a failed transcription leaves the audio in memory for Retry. A completed transcription releases the audio, including when the recognizer found no speech.
- Failed refinement leaves text to copy or retry. A failed project write can retain a refined candidate. Retry uses the same project and the agent currently shown on the Retry button. If the vision changed, review it before restating the correction.
- If the target changed, insertion failed or verification was uncertain, check the field and use Copy. The agent never runs again just because insertion failed. A successful retry returns the result for manual copying to avoid targeting a different field.
- Successful paste, successful Copy, Discard, Escape or expiry clears the pending item. Quitting or a crash loses uncommitted work. A suspended app can finish handling expiry only when it resumes. This is ordinary memory release, with no secure-erasure guarantee. Explicit Copy leaves the result on the system clipboard. The destination app, clipboard managers, CLI logs, service providers and system backups have independent retention.

## Projects and privacy

Connect as many folders as needed with **Projects → Connect folder**. Search by name or path. Selecting a folder there or in the menu bar’s **Option opens** submenu sets the first Option destination. Disconnect keeps files on disk. If you disconnect the remembered project, the first remaining project takes its place. Reconnect at the original path. Moving or duplicating a registered directory requires reviewing its project identity.

A new folder gets a hidden `.vocalflow` directory with `project.json` for identity, a `.gitignore`, and **Idea.md** as the only generated project content. Open the Markdown file from Projects. The app leaves legacy notes, transcript directories and revision folders untouched and excludes them from requests. Older releases may also have a separate `~/Library/Application Support/VocalFlow/Captures` directory. This build never creates or reads it. Users upgrading from an older version can remove that directory after quitting the old build if its history is no longer wanted.

The agent integrates additions and explicit corrections, keeps unrelated requirements and marks uncertainty in the vision and focused prompt. Review its output. Model errors are possible. There are no automatic revisions. The app checks for changes before atomic replacement, though a simultaneous external write between the check and replacement remains possible. Use a private folder with appropriate sharing and backup settings.

## Speech model setup

![Speech model setup](ModelSetup.png)

The optional installer fetches the exact **Fluid Speech Pro** Core ML release from the [publisher’s macOS model catalog](https://github.com/altic-dev/FluidVoice/blob/v1.6.15/Sources/Fluid/Services/ParakeetSpeechModelCatalog.swift). The public release is 1.0.0 and its internal config identifies Fluid Parakeet Pro 0.1.0. The [publisher describes the model and CC BY 4.0 license](https://fluidvoice.com/fluid/blog/fluidspeech-pro). VocalFlow does not need Fluid Voice installed. The repository and build archives contain no model weights or third-party apps.

Downloads require explicit confirmation. The request contains no audio, dictation or project data. The publisher receives the network request for the 652,482,560-byte archive. Keep about 1.5 GB free during setup. VocalFlow shows progress and offers cancellation. **Done** hides the window while work continues. Reopen Speech to check progress. After cancellation or failure, try again to restart from the beginning.

VocalFlow verifies the archive SHA-256 (`f7af24d8352757b088dd18d150dfbbd2adf37f1d5013ebb036674f507a794333`) before unpacking into private staging. It checks the pinned manifest and files and opens the Core ML models before installing into `~/Library/Application Support/VocalFlow/Models/fluid-parakeet-pro-coreml`. The shared copy is never modified. Startup checks the VocalFlow folder first, then the shared folder for the same verified model. **Manage… → Check again** repeats the local check. Nothing downloads automatically, including when the publisher changes a file. A changed archive requires a reviewed update to the pin.

## Speech model investigation and attribution

For an existing Fluid Voice **1.6.15 (36)** installation, check the speech model separately from the cleanup model. The supported `SelectedSpeechModel` value is `fluid-parakeet-pro`. You can inspect the selection and metadata locally without opening Fluid Voice.

```sh
defaults read com.FluidApp.app SelectedSpeechModel
model="$HOME/Library/Application Support/FluidAudio/Models/fluid-parakeet-pro-coreml"
cat "$model/config.json"
shasum -a 256 "$model/manifest.json"
```

The package identifies **Fluid Parakeet Pro 0.1.0**, a local 16 kHz Core ML model with 15-second windows. Its manifest contains 23 files totaling 652,457,791 bytes. VocalFlow pins the inspected manifest SHA-256 `94651862cdad19f1ba0a2bed8ec205d664fd2ecd5c031098b347fff77fd79f1d` and verifies every listed size and SHA-256 before loading. The hashes detect changes from the verified package. They do not authenticate the publisher.

The installed config declares [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) and identifies a fine-tune of [NVIDIA Parakeet TDT 0.6B v3](https://huggingface.co/nvidia/parakeet-tdt-0.6b-v3) with an extra encoder block and decoder and joint components from [Moondream Parakeet Ultra](https://huggingface.co/moondream/parakeet-ultra). Both upstream cards also declare CC BY 4.0. FluidVoice Labs created the Fluid Speech Pro variant. VocalFlow reads the installed weights unchanged and redistributes none of them. No Fluid Voice executable, library, app asset or proprietary runtime is used.

[Apple’s compiled-model loader](https://developer.apple.com/documentation/coreml/mlmodel/init%28contentsof%3A%29) loads the local Preprocessor, Encoder, Decoder and JointDecision models. VocalFlow supplies its own audio conversion, greedy token-and-duration decoder, and vocabulary lookup. It splits long input near quieter boundaries. Continuous speech may split words or affect punctuation. Results may differ from Fluid Voice’s decoding and post-processing. A shared cache can change when its owner updates or deletes the model. An independent VocalFlow copy avoids that dependency. For another version, review the contract, license, hashes and speech fixture before changing the pin. A separately supplied model can be supported by implementing `Transcribing` and replacing the adapter in Session.

## Agent setup and data boundary

**Agent** selects a CLI and remembers a separate executable path for each one. Detect checks common installation paths. Browse or enter an absolute path if needed. Sign in and configure the intended default model in that CLI first. GUI apps may have a different environment from Terminal. There is no automatic fallback to a different provider.

| Agent | Invocation and requirements |
| --- | --- |
| Codex (default) | Run `codex login status` or `codex login`. Uses `exec --ephemeral`, a JSON schema, read-only sandbox and disabled search, shell, hooks, apps, subagents and memory reads. Tested with 0.180.0-alpha.5.1. |
| Claude Code | Uses print mode with no session persistence, empty tool list, strict MCP configuration and disabled slash commands. Check login with `claude auth status`. Tested 2.1.358 against a local mock provider. |
| OpenCode | Configure an authenticated default model. Requires `opencode debug paths db` to report `:memory:` with `OPENCODE_DB=:memory:`. Runs a private standalone session with tool permissions denied, snapshots and sharing disabled. See [CLI path checks](https://opencode.ai/docs/cli/) and [permissions](https://opencode.ai/docs/permissions/). Tested 2.6.7 against a local mock provider. |
| Custom | Choose a trusted executable or adapter. Enter a JSON string array of literal arguments, for example `["run","--quiet"]`. The default is `[]`. There is no shell interpolation. Never put secrets in arguments, which are saved in preferences. Configure tools and history yourself. |

The [editing instructions](../Sources/FlowCore/Translator.swift) go through stdin followed by one JSON object with only `existingIdea` and `currentDictation`. The CLI runs in a private temporary directory. VocalFlow supplies no audio, editor contents, project path or folder listing. Only the static Codex schema uses a temporary file. Responses are read from stdout. A custom adapter must print one JSON object, for example

```json
{"prompt":"Use a blue button for settings.","idea":"# Settings\nUse a blue button.","questions":[]}
```

The response must have a nonempty focused prompt, complete Markdown idea and an array of questions. Each process has a 180-second timeout and an 8 MiB output cap. Invalid output leaves the previous vision intact. A CLI runs under your account and can use its own credentials, settings, plugins, logs, context and network. These options cannot guarantee what the CLI or provider stores. Plain dictation launches no CLI.

## Development and verification

- `Sources/FlowCore` contains the gesture and focus rules, replaceable speech and refinement adapters, project files and staged pipeline.
- `Sources/VocalFlow` contains the AppKit lifecycle and nonactivating panel, SwiftUI controls, keyboard event tap, Accessibility target, microphone and job controller.
- `swift test` runs offline tests with fake speech and refinement, including an actual local subprocess fixture. Three integration checks are opt-in.

```sh
say -v Samantha -o /tmp/vocalflow-fixture.aiff "Please add a blue button to the project settings and keep the existing keyboard shortcuts."
VOCALFLOW_TEST_AUDIO=/tmp/vocalflow-fixture.aiff swift test --filter ModelTests
# Sends one synthetic project correction to the signed-in Codex account
VOCALFLOW_TEST_CODEX=1 swift test --filter testRealCodexWithSyntheticData
# Uses the local fixture and sends its text only if it matches the test sentence exactly.
# Exercises two distinct project contexts with the signed-in Codex CLI.
VOCALFLOW_TEST_WORKFLOW=1 VOCALFLOW_TEST_AUDIO=/tmp/vocalflow-fixture.aiff swift test --filter WorkflowTests
# Render sample windows to .build without recording
swift run VocalFlow --preview
```

Manual checks after granting macOS permissions

1. In TextEdit, select one word. Hold to dictate and confirm only that selection changes. Tap twice for another capture. Confirm the app stays focused and nothing submits.
2. Start a capture and press Escape. Confirm no insertion and no saved audio.
3. Change focus during processing. Check that neither field is edited and Copy is available. Confirm that Copy closes the panel. Test five-minute expiry separately.
4. Connect two temporary directories. Start in Dictation, speak, tap Option to recall the last project, tap Option again to choose the other project and finish. Check that only the final Idea.md changed and the panel disappeared after insertion. Confirm that the next capture starts in Dictation and the first Option tap recalls the project you just used. Try the same with the clickable list and with Dictation as the last choice.
5. Set a nonexistent agent path. Confirm Dictation still works. In Project mode verify recovery, use Detect, retry in the panel and manually copy the focused result.
6. Finish a silent recording. Check that the notice fades after two seconds. Repeat and press the activation key while the notice is visible. Confirm that the red dot or lock appears immediately and stays up past the original timeout.
7. With two projects connected, tap Option three times while recording. Confirm the checkmark returns to Dictation and both project files stay unchanged when you finish. Repeat with one project and two taps.
