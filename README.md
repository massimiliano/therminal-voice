# Therminal Voice

Therminal Voice is a Tauri desktop app for fast voice-to-text input.
It records from your microphone, transcribes audio with Groq Whisper, can optionally rewrite the text, and pastes the final result into the active app.

## Features

- Global shortcuts to start and stop recording
- Hold-to-record mode or separate start/stop shortcuts
- Groq API key setup and connection test
- Whisper model and transcription language selection
- Optional rewrite step with custom template support
- Microphone selection
- Startup on Windows option
- Local transcription history with search, favorites, copy, and delete
- Usage stats and visual analytics
- Italian and English interface
- System tray support and single-instance behavior

## Usage

1. Open the app settings window.
2. Add your Groq API key and test the connection.
3. Choose microphone, transcription language, and models.
4. Configure the recording shortcuts.
5. Use the shortcut or the live debug controls to start recording.
6. Stop recording to transcribe the audio.
7. The app can optionally rewrite the text before pasting it.
8. Review history, stats, and analytics in the settings window.

## Requirements

- Node.js and npm
- Rust toolchain
- Tauri prerequisites for your platform
- A Groq API key

## Development

Install dependencies:

```bash
npm install
```

Run the app in development:

```bash
npm run tauri:dev
```

Build the frontend:

```bash
npm run build
```

Build the desktop app:

```bash
npm run tauri:build
```
