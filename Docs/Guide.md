# VocalFlow guide

[Build and install](../README.md#build) · [Speech models](../README.md#speech-model) · [Troubleshooting insertion](../README.md#automatic-insertion)

## Start here

1. Run the [build instructions for your operating system](../README.md#build). On macOS, open `dist/VocalFlow.app`. Quit any other copy using the same shortcut.
2. Open **Capture** and check the microphone. On macOS, grant Input Monitoring for shortcuts and Accessibility for insertion. Quit and reopen the app after changing access. Use **Refresh** to recheck the listener. If a grant still appears stale, use **Show in Finder** and add that specific app in System Settings.
3. Under **Speech**, confirm the model is verified. Choose **Get model…** to download the model or import a complete model folder.
4. Click an editable text field. Hold **Right Control**, speak and release. For hands-free recording, tap once to start and again to finish. **Esc** cancels. On Wayland, register your shortcuts through the desktop portal first.

## Recording and switching projects

Every recording begins in Dictation. On macOS the bar appears on the display under the pointer. The microphone trace shows recent input, and the live preview shows the end of your current thought. Final transcription uses the full recording.

**The selection at finish applies to the entire recording**, including the words spoken before switching. No project is contacted or updated as you cycle. Picking Dictation before finishing keeps the recording local. The next recording starts in Dictation. The most recent project selection is remembered even if you switch back to Dictation or cancel. If there are no projects, Option has no effect.

The order stays fixed while you speak. For example, if Trail Maps was your last project, successive taps might go **Dictation → Trail Maps → Field Notes → Studio → Dictation**. Another tap in that recording starts the same cycle again. If you finish in Dictation after visiting Studio, the first tap in your next recording recalls Studio.

Tap **Option** on macOS or **Alt** on Windows and Linux to cycle through projects. You can also click a row in the picker. Choose the checkmark to finish immediately.

<img src="NextDictation.png" width="288" alt="Studio selected with Option pointing to Dictation"> <img src="BackToDictation.png" width="288" alt="After one more Option tap, Dictation is selected and processing stays local">

## Text insertion

Start with the caret in the intended field and keep the same selection until the bar closes. In a chat client, click inside the message box first. A focused conversation page alone does not identify a safe destination. If you see **Ready to copy**, choose **Copy**, click the destination and paste manually. If verification failed, check the draft before pasting to avoid duplicates.

See [automatic insertion](../README.md#automatic-insertion) for platform support and clipboard handling.

### One-time recovery

VocalFlow has no saved capture history. VocalFlow keeps audio, the waveform, preview text, transcript and focused prompt in memory. The 30-minute limit corresponds to about 115 MB of mono float samples before allocation overhead.

**Needs attention** fades after two seconds of inactivity. Moving the pointer over the warning, clicking or scrolling restarts the two seconds. Choose **Review last result** from the tray menu or Capture settings to reopen it. A reopened result and **Ready to copy** stay visible until resolved or expired.

The last failed recording stays in memory for up to five minutes from the original warning. Starting another recording after the warning fades clears that result.

- An interrupted microphone with captured audio or a failed transcription leaves the audio in memory for Retry. A completed transcription releases the audio, including when the recognizer found no speech.
- Failed refinement leaves text to copy or retry. A failed project write can retain a refined candidate. Retry uses the same project and the agent currently shown on the Retry button. If the idea changed, review it before restating the correction.
- If the target changed, insertion failed or verification was uncertain, check the field and use Copy. The agent never runs again just because insertion failed. A successful retry returns the result for manual copying to avoid targeting a different field.
- Successful insertion, successful Copy, Discard, Escape or expiry clears the pending item. Quitting or a crash loses uncommitted work. A suspended app can finish handling expiry only when it resumes. This is ordinary memory release, with no secure-erasure guarantee. Explicit Copy leaves the result on the system clipboard. The destination app, clipboard managers, CLI logs, service providers and system backups have independent retention.

## Projects and privacy

Connect as many folders as needed with **Projects → Connect folder**. Search by name or path. Use **Open** beside Idea.md to open the active project’s brief in your default editor. On macOS, **Reveal** selects the file in Finder so you can choose another editor. The **•••** menu opens the chosen folder in Finder or your file manager. If a folder is unavailable, check the path in the error and reconnect the drive. Selecting a folder there or in the menu bar’s **Option opens** submenu sets the first Option destination. Disconnect keeps files on disk. If you disconnect the remembered project, the first remaining project takes its place. Reconnect at the original path. Moving or duplicating a registered directory requires reviewing its project identity.

A new folder gets a hidden `.vocalflow` directory with `project.json` for identity, a `.gitignore`, and **Idea.md** as the only generated project content. Open the Markdown file from Projects. The app leaves legacy notes, transcript directories and revision folders untouched and excludes them from requests. Older releases may also have a separate `~/Library/Application Support/VocalFlow/Captures` directory. This build never creates or reads it. Users upgrading from an older version can remove that directory after quitting the old build if its history is no longer wanted.

The agent integrates additions and explicit corrections, keeps unrelated requirements and marks uncertainty in the vision and focused prompt. Review its output. Model errors are possible. There are no automatic revisions. The app checks for changes before atomic replacement, though a simultaneous external write between the check and replacement remains possible. Use a private folder with appropriate sharing and backup settings.

## Agent setup and data boundary

Sign in to Codex, Claude Code or OpenCode using the CLI. Select the executable in **Agent**. For a custom adapter, see the [stdin and JSON response contract](../README.md#project-mode). Review the [editing instructions](../src/instructions.txt) before sharing project information. Your CLI may send the transcript and project idea to a cloud provider.

### An example

Imagine you’re building a hiking app. Your project file says that trail maps work offline and can only be downloaded over Wi-Fi.

**You say**

> Actually, let people use mobile data if they ask. I’m still deciding whether we should remember that choice.

**A possible prompt in your editor**

> Keep Wi-Fi as the default for trail map downloads. Let hikers choose to use mobile data for a download. Maps must still work offline. One question remains open. Should the app remember that choice for future downloads?

**What carries forward**

The project file now describes Wi-Fi as the default, records the mobile data option and keeps the question about remembering it open. The next time you talk about downloads, you can pick up there. Switch to another project and it uses its own decisions.

## Development and verification

The [verification instructions](../README.md#storage-and-verification) cover formatting, Clippy, tests and the optional speech fixture. The [build workflow](../.github/workflows/build.yml) tests and packages the app on each platform.
