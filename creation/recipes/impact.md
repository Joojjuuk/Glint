# recipe: impact
source: own composition from the principles (peak-in-first-quarter, hard-cut-flash, sub-effects) · confidence: hypothesis (no video measurement yet; milestone 3 checks it)
intent: the blow landed; it reads in 0.1 s and is gone by 0.5 s.
layers:
- core: star-shaped burst on the target's face toward the attacker (inside the Part it would vanish behind it) (texture burst, flipbook OneShot) on the target, still (Speed 0.001), short Lifetime 0.18 to 0.22, Size grows fast in the first quarter.
- shadow (anime) / smoke (realistic): anime = black copy of the core, a bit larger, with negative ZOffset; realistic = smoke (texture smoke) that lingers 0.6 to 1.0 s.
- sparks: sparks in every direction (SpreadAngle 180), Speed 30 to 60, Drag 5, Lifetime 0.2 to 0.5.
- flash: PointLight that rises in 0.03 s and falls in 0.15 s.
timeline: everything at t = 0 per hit.
variations: swap the burst for a small ring for a "clean" impact; increase the sparks for a heavy hit; drop the flash for weak hits in a sequence.
pitfalls: a Size that is too big covers the target and hides the read; a core Lifetime above 0.3 s makes the blow feel soft.
starting point: recipes/impact_anime.glint.
