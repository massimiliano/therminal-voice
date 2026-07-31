# Therminal Voice

Therminal Voice is a Tauri desktop app for fast voice-to-text input.
Hold a key, speak, release: the audio is transcribed with Groq Whisper and pasted, verbatim, into whatever app you were already typing in.

> **This branch is a macOS port.** It does not currently build on Windows.
> See [Platform support](#platform-support) below before merging.

## How it works

The dictation lifecycle lives in a single Rust thread. Every input, key press, cancellation, pipeline completion, arrives as a command on a channel and is served in order. The UI does not take part: it receives state frames and draws them.

That is the whole architectural idea, and everything else follows from it. Recording, transcription and pasting all run in the native process, so nothing on the critical path depends on a webview that macOS is free to suspend.

`docs/ANALISI-E-PIANO.md` explains why the previous shape did not work, with the evidence that led to the rewrite. It is in Italian, as are the code comments.

## Features

- Hold `fn` to dictate, release to insert the text
- A floating pill that stays out of the way, shows the live waveform, and says whether the app is ready
- Drag the pill anywhere on screen; it remembers where you left it
- `Ctrl+Cmd+V` re-pastes the last dictation wherever the cursor is now, for when the text landed in the wrong place
- Groq API key setup and connection test
- Whisper model and transcription language selection
- Local transcription history with search, favorites, copy, and delete
- Usage stats and visual analytics
- Italian and English interface
- Menu bar icon, no Dock clutter, single-instance behavior

## Usage

1. Open the settings window from the menu bar icon.
2. Add your Groq API key and test the connection.
3. Grant the three macOS permissions the app asks for (see below).
4. Hold `fn`, speak, release. The text lands where your cursor is.

The pill sits at the bottom of the screen. A dim white dot means ready, an amber dot breathing slowly means something is missing, amber means it is listening.

If the text lands somewhere you did not intend, press `Ctrl+Cmd+V` to paste it again at the current cursor, or pick "Incolla l'ultima dettatura" from the menu bar icon. The clipboard is deliberately restored to whatever you had before, so the dictation is not sitting there waiting for a plain `Cmd+V`.

## macOS permissions

Three separate grants are needed, and they are easy to confuse:

| Permission | What breaks without it |
| --- | --- |
| **Input Monitoring** | the `fn` gesture is never seen |
| **Accessibility** | the transcribed text cannot be pasted |
| **Microphone** | nothing is recorded |

The app requests all three on first launch and tells you which one is missing.

**Code signing matters here.** macOS ties a permission grant to the app's code signature, so an ad-hoc signature that changes on every build makes the permissions reset each time, and in the worst case macOS denies silently without showing any dialog. A stable self-signed certificate for development is enough:

```bash
openssl req -x509 -newkey rsa:2048 -days 3650 -keyout dev.key -out dev.crt -nodes \
  -subj "/CN=Therminal Voice Dev" \
  -addext "keyUsage=critical,digitalSignature" -addext "extendedKeyUsage=codeSigning"
openssl pkcs12 -export -legacy -in dev.crt -inkey dev.key -out dev.p12 -password pass:dev
security import dev.p12 -k ~/Library/Keychains/login.keychain-db -P dev -T /usr/bin/codesign
rm dev.key dev.crt dev.p12
```

Then set it to **Always Trust** for code signing in Keychain Access. The identity name must match `bundle.macOS.signingIdentity` in `src-tauri/tauri.conf.json`.

If a grant ends up in an inconsistent state, `tccutil reset Accessibility com.therminal.voice` (or `ListenEvent`, or `Microphone`) clears it.

## Requirements

- macOS 14 or later
- Node.js and npm
- Rust toolchain
- A Groq API key

## Development

```bash
npm install
npm run tauri:dev     # development
npm run tauri:build   # signed .app and .dmg
```

If the build fails asking you to accept the Xcode licence, point it at the Command Line Tools toolchain, which does not require it:

```bash
export DEVELOPER_DIR=/Library/Developer/CommandLineTools
export SDKROOT=/Library/Developer/CommandLineTools/SDKs/MacOSX.sdk
npm run tauri:build
```

Note that `tauri dev` does not produce a signed bundle, so the macOS permissions behave differently there. Test permission-related behaviour on a built app.

## Testing

`tools/` contains a harness that drives the app the way a person would, with synthetic key events and real audio played through the speakers, and checks what a person would see: the text arriving in a real target application, the pill actually listed among on-screen windows, the user's clipboard left intact.

```bash
cd tools && python3 prove.py
```

See `tools/README.md` for setup and for the scenarios it covers.

## Platform support

This branch removes the Windows code path. The dictation gesture, the audio capture, the overlay and the text insertion are all implemented against macOS APIs, and `src-tauri/src/coordinator.rs` calls into them without conditional compilation, so the crate does not build on Windows as it stands.

Restoring Windows means giving the coordinator a platform trait with a Windows implementation behind it, which is a clean piece of work but a separate one. The bundle targets have been narrowed to `app` and `dmg` so the configuration does not claim support that is not there.
