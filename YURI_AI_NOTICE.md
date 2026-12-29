# Yuri AI notice

Yuri AI is a renamed build of Aureo (https://github.com/mukeshjena/Aureo), compiled from the real upstream source at the owner's request.

- Upstream author and copyright holders keep all rights under GPL-3.0-or-later (see `LICENSE`).
- Third-party notices are preserved in `THIRD_PARTY_NOTICES.md`.
- The rename changes only the visible app name/branding, the Android application identifier (`com.yuri.ai`, in `Dioxus.toml`), user-facing strings, and the Documents folder names (`YuriAI-Projects`, `YuriAI-Backups`). Internal identifiers kept on purpose: the Cargo crate name (`aureo`, so the native library stays `libmain.so`), `aureo.toml` storage names (`aureo.db`, owner salt), the JavaScript bridges (`window.aureo*`), the agent tool protocol tags (`<aureo:*>`), the backup file format strings, and Android resource/class names (`ic_stat_aureo`, `AureoVoice*`). The launcher icon artwork is the unchanged upstream artwork.
- No provider API key, account or credit is embedded. Provider, model and key are configured only on the device, by an adult.
