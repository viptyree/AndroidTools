# AGENTS.md

## Project

AndroidTools is a native macOS utility for managing Android devices through ADB and related command-line tools. The app is written in Swift 6 with SwiftUI and targets macOS 13 or newer.

## Product source of truth

- Product requirements: `docs/AndroidTools-产品需求.md`
- Implementation plan and progress: `TASKS.md`

## Architecture rules

- Keep UI in `Sources/AndroidTools/Views` and reusable controls in `Sources/AndroidTools/Components`.
- Keep command execution and external-tool integration in `Sources/AndroidTools/Services`.
- Keep shared state and domain types in `Sources/AndroidTools/Models` and `Sources/AndroidTools/AppState.swift`.
- Never execute user input through `/bin/sh -c`. Use `Process.executableURL` plus an argument array.
- Treat device serials, remote paths, local paths, pairing addresses, and pairing codes as untrusted input.
- UI state changes must run on the main actor. Long-running processes must not block the main thread.
- A single connected device should be selected automatically. Multiple devices require explicit selection.
- Persist manually configured tool paths with `UserDefaults`; do not store secrets.
- Surface command output and actionable errors to the user rather than silently failing.

## External tools

- `adb`: device discovery, pairing, connection, transfer, install, and screenshots.
- `jadx`: APK decompilation.
- `apktool`: rebuilding decoded APK projects.
- Homebrew may be used as an installation mechanism when available; manual paths must always remain supported.

## Build and validation

```bash
swift build
swift test
```

Use `swift run AndroidTools` only from a logged-in macOS desktop session. Full `.app` archive validation requires Xcode, while command-line builds only require the Swift toolchain.

## Coding style

- Prefer small value types and protocol-backed services.
- Use structured concurrency (`async`/`await`) for external processes.
- Avoid force unwraps and force casts.
- Keep command construction testable independently from execution.
- Add unit tests for parsing, device-selection behavior, and command argument construction.

## Completion policy

A task is complete only when its implementation is present and the relevant `swift build`/`swift test` checks pass. Update `TASKS.md` as work is completed or deferred.
