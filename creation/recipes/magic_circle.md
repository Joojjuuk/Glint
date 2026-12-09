# recipe: magic_circle
source: own composition; texture from the Glint language (rays, ring, star, max) · confidence: hypothesis
intent: a conjuration mark on the ground that appears, spins, and vanishes; it announces where something will land.
layers:
- core: magic_circle texture lying on the ground (Speed 0.001, EmissionDirection Top, Orientation VelocityPerpendicular), long Lifetime (1 to 2 s), low RotSpeed (30 to 60) to spin slowly, Size that opens fast at the start.
- inner: a smaller copy spinning the other way (negative RotSpeed).
- motes: points of light rising from the circle (low Rate, Speed 1 to 3).
- glow: PointLight at the center, slightly above the ground.
timeline: core and inner at 0; motes on from 0 to 1; the light rises in 0.2 s and falls at the end.
variations: a Part with a Decal (Face Top) instead of the particle when the circle must stay still and sharp; color by school of magic.
pitfalls: a circle touching the ground vanishes (raise it 0.1 to 0.2); a high RotSpeed looks like a saw, not magic.
starting point: recipes/magic_circle_anime.glint.
