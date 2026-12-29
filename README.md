# VocalFlow

VocalFlow is a macOS menu bar app that turns speech into text or a prompt for the project you’re working on. Hold **Right Control** to dictate. Tap **Option** while recording to bring in your project’s goals, decisions and open questions.

<img src="Docs/Dictation.png" width="288" alt="Local dictation with a live transcript and microphone levels"> <img src="Docs/Project.png" width="288" alt="The same recording switched to the Trail Maps project">

## Why use projects?

[Wispr Flow](https://wisprflow.ai/) and [FluidVoice](https://fluidvoice.com/) help you turn speech into polished text in the app you’re using. VocalFlow also handles everyday dictation. Its project mode is for the moment you want to say *“Actually, let’s change how that works”* without explaining the whole project again.

Each project has its own **`.vocalflow/Idea.md`**. This plain Markdown file is the source of truth for what you want to build. You can open it from **Projects**, read it and edit it yourself. It stays with the project when you switch chats or AI tools.

When you finish speaking, your chosen agent uses the current dictation and that one file to produce two separate results.

- **A focused prompt** for the change you just described. VocalFlow inserts it in your original text field and leaves it there for you to review and send.
- **An updated `Idea.md`** for the next conversation. The agent is asked to keep earlier decisions, apply explicit corrections and flag anything you haven’t decided.

### An example

Imagine you’re building a hiking app. Your project file says that trail maps work offline and can only be downloaded over Wi-Fi.

**You say**

> Actually, let people use mobile data if they ask. I’m still deciding whether we should remember that choice.

**A possible prompt in your editor**

> Keep Wi-Fi as the default for trail map downloads. Let hikers choose to use mobile data for a download. Maps must still work offline. One question remains open. Should the app remember that choice for future downloads?

**What carries forward**

The project file now describes Wi-Fi as the default, records the mobile data option and keeps the question about remembering it open. The next time you talk about downloads, you can pick up there. Switch to another project and it uses its own decisions.

## Get started

You’ll need an Apple silicon Mac running macOS 15 or later, Xcode with Swift 6 and about 1.5 GB free for speech model setup.

```sh
git clone https://github.com/rm2kdev/VocalFlow.git
cd VocalFlow
Scripts/build.sh
open dist/VocalFlow.app
```

1. Open **Capture** in the menu bar app. Enable **Microphone**, **Input Monitoring** and **Accessibility**. Choose **Quit & Reopen** if prompted. The build is ad hoc signed, so macOS may ask again after a rebuild. See the [permission guide](Docs/Guide.md#start-here) if a switch looks enabled but the shortcut doesn’t work.
2. Under **Speech**, choose **Get model…** and confirm the 652 MB download, or use a verified copy already on your Mac. FluidVoice is optional.
3. Click a text field, hold **Right Control**, speak and release. For hands-free recording, tap once to start and again to finish. **Esc** cancels.
4. For project prompts, sign in to [a supported command-line agent](Docs/Guide.md#agent-setup-and-data-boundary) and select it in **Agent**. Choose **Projects → Connect folder** for each project. VocalFlow supports Codex, Claude Code, OpenCode and custom adapters.

### Switch projects or return to Dictation

Every recording starts in **Dictation**. Tap **Option (Alt)** to recall your last project. Keep tapping to visit the other projects and return to **Dictation**. With one project, a second tap takes you straight back. You can also click any row in the recording window.

<img src="Docs/NextDictation.png" width="288" alt="Studio selected with Option pointing to Dictation"> <img src="Docs/BackToDictation.png" width="288" alt="After one more Option tap, Dictation is selected and processing stays local">

The final choice applies to the **whole recording**. Finish in Dictation and VocalFlow inserts your words locally without calling an agent or changing any project.

## What stays on your Mac?

Speech recognition runs locally. Plain dictation never calls an agent. VocalFlow saves no recording history or raw transcripts. If something fails, you have up to five minutes to copy or retry the result held in memory.

In project mode, VocalFlow sends the selected agent your latest dictation and the full contents of that project’s `Idea.md`, along with the [editing instructions](Sources/FlowCore/Translator.swift). It doesn’t send audio or scan your project folder. Your agent may use a cloud provider. Review its settings and check the generated prompt and project file for mistakes.

[Shortcuts and recovery](Docs/Guide.md#recording-and-switching-projects) · [Project files](Docs/Guide.md#projects-and-privacy) · [Speech model setup](Docs/Guide.md#speech-model-setup) · [Development and tests](Docs/Guide.md#development-and-verification)

## License

VocalFlow is released under the [MIT License](LICENSE). FluidVoice Labs’ Fluid Speech Pro model is available separately under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). See [model credits and verification](Docs/Guide.md#speech-model-investigation-and-attribution).
