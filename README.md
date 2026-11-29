# Therminal Voice

Therminal Voice is a Tauri desktop app for fast voice-to-text input.
Hold a key, speak, release: the audio is streamed to ElevenLabs Scribe while you are still speaking, and the text is pasted, verbatim, into whatever app you were already typing in about two tenths of a second after you let go.

> **This branch is a macOS port.** It does not currently build on Windows.
> See [Platform support](#platform-support) below before merging.

## How it works

The dictation lifecycle lives in a single Rust thread. Every input, key press, cancellation, pipeline completion, arrives as a command on a channel and is served in order. The UI does not take part: it receives state frames and draws them.

That is the whole architectural idea, and everything else follows from it. Recording, transcription and pasting all run in the native process, so nothing on the critical path depends on a webview that macOS is free to suspend.

`docs/ANALISI-E-PIANO.md` explains why the previous shape did not work, with the evidence that led to the rewrite. It is in Italian, as are the code comments.

## Transcription engines

There are two, chosen in the settings.

**ElevenLabs Scribe v3 Live** is the default once an ElevenLabs key is present. The app opens a WebSocket when you press `fn` and sends the microphone audio every 80 ms, so by the time you release the key almost everything has already been heard. What is left is the last confirmation, which takes about 200 ms whatever the length of the dictation. Proper nouns and product names can be listed as key terms, and filler sounds are dropped by the model itself, without rewriting what you said.

**Groq Whisper** is the engine the app was born with. The whole recording is uploaded on release, so the wait grows with the length of the sentence: about half a second for six seconds of speech, more than one second for thirty.

With ElevenLabs there are two fallbacks, tried in order, so that a dictation is never lost to a network hiccup:

1. the same recording is transcribed in one go by Scribe v3, when the realtime session did not start, dropped, or the dictation ran past 26 seconds without a sentence-ending pause;
2. if ElevenLabs does not answer at all and a Groq key is configured, Groq transcribes it.

Someone upgrading with only a Groq key stays on Groq until they add an ElevenLabs key.

`docs/TEMPO-REALE.md` has the measurements behind these choices, the three undocumented behaviours of the realtime service that shaped the code, and what has not been verified yet.

## A dictation is never thrown away

The recording is kept until its text has actually been inserted. If the network drops, the app retries once on its own; if that fails too, the pill says why and `Ctrl+Cmd+V` transcribes the same recording again whenever you want, for the next thirty minutes. A dictation cancelled by an accidental key press after a couple of seconds of speech can be recovered the same way, for ninety seconds.

Two more things came out of four months of usage logs. Brushing `Shift` or `Cmd` in the middle of a sentence used to cancel the dictation and lose everything said so far; now a modifier on its own is ignored once you are dictating, and only cancels when it arrives together with `fn`, as a real key combination does. And a faint sound in the room, too quiet to be someone dictating, is no longer sent to the model, which would answer with an invented sentence.

`docs/AFFIDABILITA.md` has the numbers.

## Features

- Hold `fn` to dictate, release to insert the text
- A floating pill that stays out of the way, shows your voice while you speak, and says whether the app is ready
- Drag the pill anywhere on screen; it remembers where you left it, stays fully on screen, and never takes a click meant for what is underneath
- `Ctrl+Cmd+V` brings back the last dictation wherever the cursor is now: it pastes the text again if it landed in the wrong place, or transcribes the recording again if it never became text
- Realtime transcription with ElevenLabs Scribe v3 Live, with Groq Whisper as an alternative engine and as a last-resort fallback
- Key terms for names and jargon the model should recognise, with suggestions drawn from your own history, and optional removal of filler sounds
- The last words recognised shown in the pill while you speak
- The recording is kept until the text is inserted: automatic retry, and `Ctrl+Cmd+V` to transcribe it again after a failure or an accidental cancel
- Audio low-pass filtered before downsampling to 16 kHz, so nothing above the speech band folds back into it
- API key setup and connection test for both engines
- Transcription language selection
- Local transcription history grouped by day, with search, favorites, copy, and delete
- Usage totals and an eight-week table
- Italian and English interface, light and dark appearance following the system
- Menu bar icon whose menu says whether the app is ready, no Dock clutter, single-instance behavior

## Usage

1. Open the window from the menu bar icon ("Cronologia e impostazioni…").
2. Under **Motore**, add your ElevenLabs API key (or a Groq one) and test the connection.
3. Under **Generale**, grant the three macOS permissions (see below).
4. Hold `fn`, speak, release. The text lands where your cursor is.

While something is missing, a band at the top of the window says what, what it prevents, and takes you to the place where it is fixed. It is the only thing in the window that uses pink.

The pill sits at the bottom of the screen until you drag it somewhere else. At rest it is a small capsule with a row of seven dots. When you speak the dots become your voice, and the time and the last words recognised unroll beside it: to the right, or to the left when the pill sits near the right edge of the screen. The part with the dots never moves.

A pink dot means something needs you. Breathing slowly, the app cannot dictate: click the pill and the window opens on what is missing. Steady, next to `⌃⌘V`, a dictation did not become text and its recording is still there: click the pill or press `Ctrl+Cmd+V` to transcribe it again. When nothing is asking for attention, a double click opens the window.

`docs/PILL.md` explains what was wrong with the previous pill and what was measured.

If the text lands somewhere you did not intend, press `Ctrl+Cmd+V` to paste it again at the current cursor, or pick "Incolla l'ultima dettatura" from the menu bar icon. The clipboard is deliberately restored to whatever you had before, so the dictation is not sitting there waiting for a plain `Cmd+V`.

## The window

The window is the printed copy of what you said, not a control centre. It has five views:

| View | What it is for |
| --- | --- |
| **Cronologia** | every dictation, by day, with its time, length and word count; search with `Cmd+F`, favorites, copy, delete |
| **Parole** | the names and terms the model should recognise, with suggestions taken from your own history, and the removal of filler sounds |
| **Motore** | which engine transcribes, the API keys with a connection test, the language |
| **Generale** | the three permissions with their state, the gesture, the microphone in use, the live text in the pill, start at login, interface language |
| **Statistiche** | totals and the last eight weeks |

Every control in it does something. Controls that the macOS side never honoured (recording a custom shortcut, alternative gestures, choosing a microphone) were removed rather than left as decoration: the app listens to `fn` and to the system's default microphone, and says so.

`PRODUCT.md` describes who the app is for and what it must never do; `DESIGN.md` is the design system of the window (colours, type, the named rules). Both are in Italian.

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
- An ElevenLabs API key for realtime transcription, or a Groq API key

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

`tools/leggi` reads what the installed window and the menu bar menu actually show, through the macOS accessibility API. It answers "does the installed app show the interface I saw in the dev browser?" without taking a screenshot, which on a Mac in use would raise a system prompt.

The realtime client can also be exercised on its own, with a WAV file in place of the microphone, which needs no speakers and no system permissions:

```bash
cd src-tauri
ELEVENLABS_API_KEY=... SCRIBE_WAV=/path/to/sentence.wav \
  cargo test --lib scribe::tests::dal_vivo -- --ignored --nocapture
```

`cargo test --lib` runs the unit tests, which need neither a key nor a network.

## Platform support

This branch removes the Windows code path. The dictation gesture, the audio capture, the overlay and the text insertion are all implemented against macOS APIs, and `src-tauri/src/coordinator.rs` calls into them without conditional compilation, so the crate does not build on Windows as it stands.

Restoring Windows means giving the coordinator a platform trait with a Windows implementation behind it, which is a clean piece of work but a separate one. The bundle targets have been narrowed to `app` and `dmg` so the configuration does not claim support that is not there.
