# Tasks

## 1. Core
- [x] 1.1 `Effect::duplicate` (fresh GPU uid) and `Effect::apply_settings` (same type: values, mappings, mix, bypass)
- [x] 1.2 `effect_preset.rs`: `.ovjfx` file format (version, effects), save (replace by name), list by effect type and chains, load; tests

## 2. App
- [x] 2.1 Effect clipboard and selected effect in `App`; copy, paste after, paste settings, duplicate, reset, chain copy/paste
- [x] 2.2 Preset menu actions: list presets per type, apply, save with a name, chain presets save and append
- [x] 2.3 `⋯` menu on effect cards and chain header, name entry popup, selection border (`properties.slint`)
- [x] 2.4 Cmd+C / Cmd+V / Cmd+D while an effect is selected (`main.slint`)

## 3. Finish
- [x] 3.1 README "What works" list, CHANGELOG
- [x] 3.2 Screenshot of the menu for the PR
- [x] 3.3 Archive the change and `openspec validate --all --strict`
