# Preview fidelity (PLAN §7)

🟢 measured in Studio · 🟡 approximate (to calibrate) · 🔴 not simulated

| Property | Status | Measurement |
|---|---|---|
| ParticleEmitter.Drag | 🟢 | 2026-12-08, Studio, empty place. Speed 20 and Drag 2, emitting toward +X: the particle stopped at ~14.4 studs, the same as the preview formula `v·2^(−Drag·t)` gives (distance v0/(Drag·ln2)). The other reading of the docs, Drag as a half-life in seconds, would give 57.7 studs and was discarded. |
| SpreadAngle | 🟢 | 2026-12-08, Studio, empty place, camera same as the preview's. ±value (not ±half); the X component rotates around the emitter's X axis and Y around direction × X. Measured in Top and Front; Right/Left still 🟡. |
| Size (width in studs) | 🟢 | 2026-12-08, Studio, empty place, camera same as the preview's. Size 4 measured 8 studs per side: side = 2·Size. |
| Orientation (4 modes) | 🟡 | 2026-12-08, Studio, empty place, camera same as the preview's. VelocityPerpendicular with Top lies flat 🟢; the other modes not measured. |
| LightEmission (blend) | 🟡 | 2026-12-08, Studio, empty place, camera same as the preview's. Gray 0.5 over the sky: LE0 B1 128, LE1 B1 218, LE1 B3 241, LE0.5 B1 188, LE0 B3 207 (out of 255). The preview lerps between normal and additive. |
| Brightness | 🟢 | 2026-12-08, Studio, empty place, camera same as the preview's. Multiplies the color in linear space with any LightEmission (LE0 B3: 207/255 = srgb(linear(0.5)·3)). |
| Beam (curve) | 🟢 | 2026-12-08, Studio, empty place, camera same as the preview's. Bezier with CurveSize in the attachment's +X direction matches. |
| Trail | 🟡 | 2026-12-08, Studio, empty place, camera same as the preview's. Only the shape matches; color and fade not measured. |
| PointLight on the ground | 🟡 | 2026-12-08, Studio, empty place, camera same as the preview's. 1 point: the preview was ~2.6× stronger; factor 0.15 → 0.06. Linear falloff up to Range not yet measured. |
| MeshPart in the preview | 🟡 | Not measured in Studio yet. Drawn from the Glint mesh (`mesh::shape`), stretched per axis so its box is Size, turned by Orientation. No texture (TextureID not read): Color only. Neon is additive (LightEmission 1), Plastic is shaded. Drawn in the same list and order as Parts (opaque first, translucent back to front by centre); triangles inside one MeshPart are not sorted. |
| Low graphics quality / mobile | 🔴 | |
