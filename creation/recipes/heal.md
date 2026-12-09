# recipe: heal
source: own composition from the principles (dominant-color, sub-effects) · confidence: hypothesis
intent: restore life: it rises, is soft, and green (or gold), and reads as "good" without violence.
layers:
- core: crosses/sparkles (texture heal_cross) rising slowly around the body (Speed 2 to 4, wide SpreadAngle, Lifetime 0.8 to 1.2), growing and fading out.
- ring: ring lying on the ground under the feet, opening slowly (0.6 s).
- glow: Highlight on the character with FillTransparency 0.7 → 1 and a soft PointLight.
timeline: ring and glow at 0; core at 0 and 0.15 (two waves).
variations: area heal (bigger ring, spread-out core); gold for a buff, green for a heal.
pitfalls: a time that is too short looks like a hit; a Highlight without a FillTransparency tween stays on.
starting point: recipes/heal_cartoon.glint.
