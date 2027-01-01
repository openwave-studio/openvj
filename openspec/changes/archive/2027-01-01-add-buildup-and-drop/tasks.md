## 1. Analysis (openvj-audio)
- [x] 1.1 `loudness.rs`: fosfora's BS.1770 momentary and short-term meter, mono
- [x] 1.2 `structure.rs`: fosfora's build-up logistic and drop machine
- [x] 1.3 `detail.rs`: zero-crossing rate, the tracker's inputs (level-normalised loudness and sub bass, raw centroid, onset strength), `Detail.zcr/buildup/drop`, drop held for the frame
- [x] 1.4 Tests: riser into a drop; steady groove; 30 dB quieter; tone against hiss; loudness of a full-scale sine

## 2. Hand-over
- [x] 2.1 `AudioDetail.zcr/buildup/drop` in core, copied in the app
- [x] 2.3 `ModSource` Build-up and Drop (`AudioDetail.impact`), `FIRST_TEMPO`; tests
- [x] 2.2 fosfora host fills `zcr`, `buildup`, `drop`; test

## 3. Wrap up
- [x] 3.1 THIRD_PARTY_NOTICES.md, README, CHANGELOG
- [x] 3.2 Archive the change, `openspec validate --all --strict`
