# recipe: shockwave
source: own composition from the principles (leading-edge, peak-in-first-quarter) · confidence: hypothesis (the lying orientation comes from the ParticleOrientation doc: VelocityPerpendicular stays perpendicular to the motion; the visual result is to be checked in Studio)
intent: a ring that runs across the ground from the character; shows the reach.
layers:
- core: ring (texture ring) lying on the ground: EmissionDirection Top with Speed 0.001 and Orientation VelocityPerpendicular; Size goes from small to large in 0.35 s; the edge fades last.
- dust (realistic) / ring2 (anime): anime = a second, thinner ring, delayed 0.06 s and larger; realistic = low smoke that spreads out (Speed 8 to 14, SpreadAngle (180, 5), Drag 3).
- flash: short PointLight at the center.
timeline: core at 0; second ring at 0.06.
variations: a standing ring (Orientation FacingCamera) becomes an energy explosion; a vertical ring at the hand becomes a charge.
pitfalls: a ring touching the ground vanishes from z-fighting (raise it 0.1 to 0.2); a final Size that is too big goes past the edge of the real reach.
starting point: recipes/shockwave_anime.glint.
