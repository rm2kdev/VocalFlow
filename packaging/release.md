Download the file for your computer under **Assets**. No Rust installation is needed.

- **macOS 15 or newer, Apple silicon or Intel** — Unzip `VocalFlow-macOS-universal.zip`, move VocalFlow to Applications and open it. This build is ad hoc signed and has not been notarized. See [Apple’s first-launch guidance](https://support.apple.com/en-us/102445) if macOS blocks it. Grant Microphone, Input Monitoring and Accessibility in System Settings and reopen VocalFlow.
- **Windows x64** — Save `VocalFlow-Windows-x64.exe` to a permanent folder and run it. The executable is unsigned, so Windows may show a publisher warning. Allow microphone access for desktop apps.
- **Ubuntu 24.04 x64** — Open `VocalFlow-Linux-x64.deb` in your package installer, or run `sudo apt install ./VocalFlow-Linux-x64.deb` from the download folder. The tarball is for systems that already have compatible libraries. Use a Vulkan-capable desktop.

On first launch, open **Capture → Speech → Get model…** to download Fluid Speech Pro (about 650 MB on Mac or 800 MB on Windows and Linux). Place the cursor in a text field and hold **Right Control** to dictate. On Wayland, enable shortcuts first.

[User guide](https://github.com/rm2kdev/VocalFlow/blob/main/Docs/Guide.md) · [Setup and permissions](https://github.com/rm2kdev/VocalFlow#download)
