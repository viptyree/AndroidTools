# AndroidTools Tasks

## Phase 1 — Foundation

- [x] Move and rename the product requirements into `docs/AndroidTools-产品需求.md`.
- [x] Add project-level contributor guidance in `AGENTS.md`.
- [x] Create a Swift Package executable targeting macOS 13+.
- [x] Add shared app state, domain models, and safe process execution.
- [x] Add unit-test targets and parser/device/command-construction tests.

## Phase 2 — Core device workflows

- [x] Implement ADB tool discovery and persisted manual paths.
- [x] Implement connected-device discovery and automatic single-device selection.
- [x] Implement wireless pairing, direct connection, server start/stop, and disconnect.
- [x] Implement multi-file push, remote browsing, multi-file pull, and APK installation.
- [x] Implement direct screenshots and pulling the latest screenshot files.

## Phase 3 — APK workflows

- [x] Implement APK decompilation with jadx.
- [x] Implement decoded-project rebuilding with apktool.
- [x] Add source/output pickers, progress state, and command logs.

## Phase 4 — Settings and polish

- [x] Implement adb, jadx, and apktool status cards.
- [x] Implement manual path selection and automatic detection.
- [x] Implement Homebrew-backed installation actions when Homebrew is available.
- [x] Add consistent five-tab SwiftUI navigation, empty states, alerts, and operation logs.
- [x] Add README usage and development instructions.
- [x] Add Release `.app` packaging and ad-hoc signing script.

## Phase 5 — Persistence and application identity

- [x] Persist the active tab and selected ADB device.
- [x] Persist ADB addresses, APK paths, transfer paths/file selections, screenshot paths, and screenshot count.
- [x] Keep the one-time wireless pairing code ephemeral.
- [x] Add a generated macOS application icon and package it as `AppIcon.icns`.
- [x] Build version 0.2.0 and install it at `/Applications/AndroidTools.app`.

## Phase 6 — Open-source release

- [x] Add public README, MIT license, privacy policy, contribution guide, and security policy.
- [x] Add macOS GitHub Actions build and test workflow.
- [x] Build and verify a Universal 2 Release application for Intel and Apple Silicon.
- [x] Create the public GitHub repository and push the source.
- [x] Publish GitHub Release v0.2.0 with ZIP and SHA-256 assets.

## Validation

- [x] `swift build`
- [x] `swift test` — 15 tests, 0 failures.
- [x] Release build and strict codesign verification.
- [x] Installed-bundle icon and version verification.
- [x] Launch smoke test from `/Applications` with Xcode 16.2 toolchain.

## Follow-up hardening

- [x] Allow pulling all contents of the open Android directory into the chosen Mac directory.
- [x] Keep long external-tool errors readable in a scrollable, copyable dialog; strip jadx progress output so decompilation errors remain visible.
- [x] Treat jadx partial decompilation (exit code 3) as success with a concise summary instead of a failure.
- [ ] Validate every ADB workflow against one USB device and multiple wireless devices.
- [ ] Add APK signing with apksigner and signing-key management.
- [ ] Add Developer ID signing, notarization, and a distributable DMG.
