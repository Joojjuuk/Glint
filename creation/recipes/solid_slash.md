# recipe: solid_slash
source: Glint decision (F08 plan); the numbers are starting values, not community data · confidence: low until seen in the preview.
intent: a solid anime cut: a 3D blade that opens and fades, a flat shock wave on the ground, a fast sweep with sparks, and a short camera shake. Read in under 0.4 s.
layers:
- blade: MeshPart (Neon) with `mesh blade = blade(radius = 1, width = 0.35, arc = 200)`. Size grows from (6, 0.3, 6) to (30, 1, 30) in 0.35 s, Orientation turns it, Transparency goes 0 to 1. Viewed from above it has volume because it is a band with both faces.
- wave: MeshPart (Neon) with `mesh wave = ring(radius = 1, thickness = 0.2)`, lying on the ground. Size grows from 4 to 40 studs and fades in 0.35 s.
- sweep: an invisible Part pivot (Transparency 1) turns -100 to 100 degrees in 0.18 s with `Linear`. An Attachment `tip` sits 13.5 studs out on the pivot (`Attachment tip in pivot`). A ParticleEmitter in `tip` (Rate 400, Lifetime 0.15 to 0.3, Size 3 to 0.5, Speed 0.001) paints the arc with the cut texture. Rate 400 for 0.18 s is about 72 sparks, enough to read as an arc; `check` warns above 100/s, accepted because the burst is short. Turn it off at 0.18 s with `set sweep_sparks.Enabled = false`.
- flash: PointLight that rises in 0.04 s and falls in 0.2 s.
- shake: `shake 0.2 0.2 0.5` at the hit.
timeline: everything starts at t = 0 per hit (per hit); the sweep and the emitter end at 0.18 s.
variations: a second blade with Orientation rotated 90 degrees for a cross cut; a thinner blade (width 0.2) for a quick slash; swap the wave ring for a cone (`mesh wave = cone(...)`) for a rising burst.
pitfalls: leaving a Rate above 100/s on for longer than a short burst (the `check` warning is there for that); a tween on ParticleEmitter Transparency (it does not animate, use a sequence); forgetting `set ... Enabled = false` leaves the continuous emitter running at the tip; a MeshPart without `Mesh`; a texture touching the edge of the frame.
starting point: recipes/solid_slash_anime.glint.
