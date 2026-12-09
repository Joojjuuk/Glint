# Roblox limits used by Glint
Source of each line: official docs (create.roblox.com, read on 2026-12-07 by get_roblox_docs) or measurement in Studio (FIDELITY.md). The core (src/schema.rs) stores the same numbers with the same source.

| Object | Limit | Source |
|---|---|---|
| ParticleEmitter.Rate | up to 400 particles per second | docs effects/particle-emitters |
| ParticleEmitter.Lifetime | maximum 20 s | docs effects/particle-emitters |
| ParticleEmitter.Transparency | 0 to 1 | docs effects/particle-emitters |
| ParticleEmitter.FlipbookFramerate | maximum 30 frames/s | docs ParticleEmitter.FlipbookFramerate |
| ParticleEmitter.LightInfluence | 0 to 1 | docs ParticleEmitter.LightInfluence |
| ParticleEmitter.TimeScale | 0 to 1 | docs ParticleEmitter.TimeScale |
| ParticleEmitter.Size | quad side = 2·Size | measured in Studio, 2026-12-08 |
| ParticleEmitter.SpreadAngle | ±X around the X axis; ±Y around direction×X | measured in Studio, 2026-12-08 |
| Beam / Trail LightInfluence, LightEmission | 0 to 1 | docs Beam, Trail (data/doc_m2.md) |
| Beam / Trail Brightness | 0 to 10000 | docs Beam, Trail (data/doc_m2.md) |
| Beam | n points of Color/Transparency require ≥ n−1 Segments | docs Beam (data/doc_m2.md) |
| Trail.Lifetime | 0.01 to 20 s | docs Trail (data/doc_m2.md) |
| Trail.WidthScale | 0 to 1 | docs Trail (data/doc_m2.md) |
| Highlight | 255 simultaneous on the client (disabled ones count too) | docs Highlight (data/doc_m2.md) |
| Highlight Fill/OutlineTransparency | 0 to 1 | docs Highlight (data/doc_m2.md) |
| ColorCorrection / Bloom | only work in Lighting or on the camera | docs (data/doc_m2.md) |
| BloomEffect.Threshold | 0 to 1 | docs (data/doc_m2.md) |
| Decal.Transparency | 0 to 1 | docs Decal (data/doc_m2.md) |
| Low graphics quality / mobile | cuts particles, no documented rule | internal plan §13 (not measured) |
