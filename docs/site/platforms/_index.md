---
title: "Platforms"
weight: 50
description: "Release for the web, iPhone, iPad, Mac, Android, Linux and Windows, and what each platform supports."
engine_version: "%%ENGINE_VERSION%%"
---

Release for the web, iPhone, iPad, Mac, Android, Linux and Windows, and what each platform supports.

- [Release on every platform](releasing.md): One command, cargo xtask release, builds a game for the web, iPhone and iPad, the Mac, Android, Linux and Windows at one version and build number, all or nothing. Covers versions, what each platform needs and writing your own platform builder.
- [Run in the browser](web.md): Build a Linterna game for the browser, serve it locally, register your own game with the web player, and what the browser build supports and does not.
- [Linterna on iPhone and iPad](ios.md): How to make an Xcode project for a Linterna game, run it on an iPhone or iPad, and what the engine does and does not do there.
- [Linterna on Android](android.md): Preview: build a Linterna game as an Android APK or Google Play bundle with cargo xtask android, run it on a device or emulator, and what is untested.
- [Set up the stores](store-setup.md): What the owner of a game must make in App Store Connect and Play Console before purchases, leaderboards and achievements work, step by step, and what each step unlocks.
- [Black and white handhelds](one-bit-handhelds.md): Make a game for a small handheld with a one-bit screen and a crank, such as the Playdate: how to set one up, play and test it on a computer, what the portable runner does, and what has not run on a device.
- [Mattel Intellivision](intellivision.md): Build a `#![no_std]`, float-free Linterna game as a Mattel Intellivision `.rom` and `.bin`/`.cfg` cartridge: STIC 16-color graphics, 8 hardware MOBs, 3-channel AY-3-8914 sound, `IntellivisionPad` controls, and CP1610 AOT compilation.
- [Platform ports](porting.md): The first part of platform ports: a system implements a whole-frame Renderer or a triangle Canvas, and games draw through it with no window or graphics library. There is no way to plug a port into the window loop yet.
