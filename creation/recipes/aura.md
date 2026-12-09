# recipe: aura
source: own composition from the principles (sub-effects, dominant-color) · confidence: hypothesis
intent: continuous energy around the body while a state lasts (charge, buff).
layers:
- core: flames rising (texture cloud or wind) with a continuous Rate of 20 to 40, EmissionDirection Top, Speed 2 to 4, Lifetime 0.5 to 0.9, Size that shrinks, LockedToPart = true so it follows the body.
- sparks: a few sparks rising (Rate 6 to 10, Speed 4 to 8, Acceleration upward).
- glow: weak, constant PointLight in the dominant color.
timeline: `set` Enabled = true at the start and false at the end of the state; no emit.
variations: shape Cylinder on the emitting Part for an aura around the body; change the color per state (charge blue, fury red).
pitfalls: a Rate that is too high turns into fog and hides the character; an aura with LightEmission 1 and high Brightness bursts into white.
starting point: recipes/aura_anime.glint.
