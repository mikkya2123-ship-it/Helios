# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

## Stack

Rust + Tauri 2 (WebView2) + vanilla HTML/CSS/ES-modules. No frontend framework or bundler: the launcher must start quickly and stay light.

## Users

[Inferred from brief] Russian-speaking Minecraft: Java Edition players on Windows who want a single fast desktop launcher instead of the official launcher plus a pile of utilities: many isolated instances, any game version, any major mod loader, and a built-in mod catalog. They may not know the difference between Fabric, Forge and NeoForge, so the launcher must explain choices in plain language.

## Product Purpose

Helios starts Minecraft: Java Edition in the exact configuration the player wants and keeps everything else out of the way. It resolves every official game version from Mojang metadata, installs vanilla, Fabric, Quilt, Forge and NeoForge instances, downloads only missing files, lets the player install mods, shaders, resource packs and modpacks from SolsticeMods, and launches the game with tuned JVM settings.

## Positioning

A monochrome solar-observatory instrument for launching Minecraft: official Mojang metadata, on-demand verified downloads, isolated instances, and a live Modrinth-backed catalog (SolsticeMods) inside one quiet, fast Rust desktop app.

## Operating Context

The player opens the launcher before a game session, picks an instance, optionally adds a few mods from SolsticeMods, and presses Play. First launch of a version downloads the client, libraries, assets and the correct Java runtime; later launches reuse the verified cache. The launcher stays open while the game runs and reports its state and logs.

## Capabilities and Constraints

- All game versions and sub-versions come from the official Mojang manifest; files are downloaded on demand from official CDNs and verified by SHA1.
- Supported loaders: Vanilla, Fabric, Quilt, Forge, NeoForge.
- Microsoft sign-in uses OAuth device-code flow with a user-supplied Azure client ID (public client, `XboxLive.signin offline_access`); game ownership is checked through Minecraft Services before online launch.
- A local offline profile exists for owners of a licensed copy and is clearly labelled as offline-only.
- SolsticeMods is a live catalog over Modrinth (mods, modpacks, shaders, resource packs, datapacks) with compatibility filtered by the active instance.
- Piracy, pre-bundled game files and bypassing Mojang services are out of scope.
- Windows desktop is the primary target.

## Brand Commitments

- Product name: Helios. Mod catalog name: SolsticeMods.
- Visual direction: monochrome with a slight cosmic note; rounded surfaces, generous pill-shaped controls and restrained Liquid Glass on the Play button and SolsticeMods search field (clear centre, rim refraction calculated from a rounded-box SDF and Snell's law, lit and shaded rim, subtle chromatic split and elastic pointer response; the Play button rim can be grabbed and pulled like soft jelly with spring-back). A second built-in Minecraft style switches the whole interface to a pixel font, square bevelled controls, dirt and stone textures and a play menu button; the launch screen omits the hero illustration and uses a single-column layout. The style is chosen in Settings through a compact button with a same-width drawer sliding out from under it, listing only the two style names. No thin separating lines, neon, star fields or decorative card grids. Original design inspired by references, never copied from them.
- The interface language is Russian; product names and technical identifiers stay in their original form.

## Evidence on Hand

- `References/` contains three screenshots used as loose inspiration only: a launcher rail with detail panel, a dark quiet workspace with a central mark, and a frosted overlay.
- No Helios logo, fonts, icon set or copy exist yet; they are authored in this build.

## Product Principles

1. Press Play and nothing else should be required.
2. Every download is official, verified, resumable by reuse, and visible in progress.
3. One instance equals one isolated world of mods, saves and settings.
4. Explain a choice at the moment the player faces it; never hide a technical decision that changes the game.
5. Chrome recedes; the ANSI black hole and the active instance carry the identity.

## Accessibility & Inclusion

- Full keyboard operation for navigation, dialogs and primary actions; visible focus rings.
- Text contrast at least 4.5:1 for body copy and 3:1 for large text.
- `prefers-reduced-motion` and an in-app toggle disable progress transitions, the ANSI art glow sweep, tilt and launch shift as well as Liquid Glass pointer movement.
- Liquid Glass is progressive enhancement: the in-app switch turns off SVG filters and backdrop blur, leaving matte rounded controls readable on weak GPUs.
