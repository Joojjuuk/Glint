# limites do Roblox usados pelo Glint
Fonte de cada linha: doc oficial (create.roblox.com, lida em 2026-12-07 por get_roblox_docs) ou medição no Studio (FIDELIDADE.md). O núcleo (src/esquema.rs) guarda os mesmos números com a mesma fonte.

| Objeto | Limite | Fonte |
|---|---|---|
| ParticleEmitter.Rate | até 400 partículas por segundo | docs effects/particle-emitters |
| ParticleEmitter.Lifetime | máximo 20 s | docs effects/particle-emitters |
| ParticleEmitter.Transparency | 0 a 1 | docs effects/particle-emitters |
| ParticleEmitter.FlipbookFramerate | máximo 30 quadros/s | docs ParticleEmitter.FlipbookFramerate |
| ParticleEmitter.LightInfluence | 0 a 1 | docs ParticleEmitter.LightInfluence |
| ParticleEmitter.TimeScale | 0 a 1 | docs ParticleEmitter.TimeScale |
| ParticleEmitter.Size | lado do quad = 2·Size | medido no Studio, 2026-12-08 |
| ParticleEmitter.SpreadAngle | ±X em torno do eixo X; ±Y em torno de direção×X | medido no Studio, 2026-12-08 |
| Beam / Trail LightInfluence, LightEmission | 0 a 1 | docs Beam, Trail (dados/doc_m2.md) |
| Beam / Trail Brightness | 0 a 10000 | docs Beam, Trail (dados/doc_m2.md) |
| Beam | n pontos de Color/Transparency pedem ≥ n−1 Segments | docs Beam (dados/doc_m2.md) |
| Trail.Lifetime | 0.01 a 20 s | docs Trail (dados/doc_m2.md) |
| Trail.WidthScale | 0 a 1 | docs Trail (dados/doc_m2.md) |
| Highlight | 255 simultâneos no cliente (desligado também conta) | docs Highlight (dados/doc_m2.md) |
| Highlight Fill/OutlineTransparency | 0 a 1 | docs Highlight (dados/doc_m2.md) |
| ColorCorrection / Bloom | só funcionam em Lighting ou na câmera | docs (dados/doc_m2.md) |
| BloomEffect.Threshold | 0 a 1 | docs (dados/doc_m2.md) |
| Decal.Transparency | 0 a 1 | docs Decal (dados/doc_m2.md) |
| Qualidade gráfica baixa / celular | corta partículas, sem regra documentada | PLANO §13 (não medido) |
