# recipe: projectile
source: own composition from the principles (sub-effects, dominant-color) · confidence: hypothesis (no video measurement yet)
intent: a shot leaves the hand, crosses the space, and ends in an impact on the target.
layers:
- core: a bright particle (texture star_glint) flying forward (EmissionDirection Front, Speed 40, Drag 0, SpreadAngle 0); Lifetime = distance / Speed.
- trail: Trail on a Part that flies along with it (Trail preview arrives in m2-06). Particles emitted together do NOT form a trail: they all move together.
- muzzle: small burst at the hand at t = 0.
- impact: impact recipe on the target at t = distance / Speed.
timeline: core and muzzle at 0; impact at distance / Speed.
variations: higher Drag for a shot that loses force.
pitfalls: Speed and Lifetime that do not match the distance (the shot vanishes before the target or passes it); a trail made of loose particles emitted at the same instant.
starting point: recipes/projectile_anime.glint.
