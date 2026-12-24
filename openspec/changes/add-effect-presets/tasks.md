# Tasks

## 1. Core
- [ ] 1.1 `Effect::duplicate` (fresh GPU uid) and `Effect::apply_settings` (same type: values, mappings, mix, bypass)
- [ ] 1.2 `effect_preset.rs`: `.ovjfx` file format (version, effects), save (replace by name), list by effect type and chains, load; tests

## 2. App
- [ ] 2.1 Effect clipboard and selected effect in `App`; copy, paste after, paste settings, duplicate, reset, chain copy/paste
- [ ] 2.2 Preset menu actions: list presets per type, apply, save with a name, chain presets save and append
- [ ] 2.3 `⋯` menu on effect cards and chain header, name entry popup, selection border (`properties.slint`)
- [ ] 2.4 Cmd+C / Cmd+V / Cmd+D while an effect is selected (`main.slint`)

## 3. Finish
- [ ] 3.1 README "What works" list, CHANGELOG
- [ ] 3.2 Screenshot of the menu for the PR
- [ ] 3.3 Archive the change and `openspec validate --all --strict`
