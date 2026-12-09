# recipe: explosion
source: own composition from the principles (peak-in-first-quarter, hard-cut-flash, sub-effects) · confidence: hypothesis
intent: a big burst with a fireball, a shockwave, and smoke that lingers.
layers:
- flash: huge, very short burst (texture burst) (0.1 to 0.15 s), white.
- core: orange ball (texture cloud) that grows fast and darkens (ColorSequence from yellow to dark red), Lifetime 0.4 to 0.6.
- ring: shockwave lying on the ground (see the shockwave recipe).
- debris: sparks and chunks (texture spark) with Speed 30 to 60, Acceleration (0, -40, 0), Drag 2.
- smoke: gray smoke that rises slowly and lasts 1 to 2 s.
- light: strong PointLight that fades in 0.3 s.
timeline: flash, core, ring, debris, and light at 0; smoke at 0.05.
variations: magic explosion (swap the smoke for sparkles and the orange for the power's color); air explosion (no ring).
pitfalls: smoke with LightEmission 1 turns into a white ball; chunks without Acceleration float; a long flash tires the eye.
starting point: recipes/explosion_realistic.glint.
