# recipe: slash
source: study video 3 (layered slash, real values) · confidence: community
intent: a quick arc cut, read in under 0.3 s.
layers:
- core: the cut (arc texture in flipbook OneShot), high RotSpeed with a short Lifetime, Speed 0.001 to stay still, Orientation VelocityPerpendicular.
- shadow (anime) / smoke (realistic): anime = black copy of the core, LightEmission 0, a bit larger, negative ZOffset; realistic = gray smoke that lingers (Lifetime 0.8 to 1.4).
- wind: thin arcs, larger and more transparent, behind the cut.
- sparks: sparks forward, Speed 25 to 45, Drag 4 to 5.
- flash: PointLight that rises in 0.04 s and falls in 0.2 s.
timeline: everything at t = 0 per hit (per hit).
variations: change the sweep of the texture (half moon vs full moon); swap the sparks for stars (star_glint); two crossed cuts with different Rotation.
pitfalls: a Rate other than 0 on a layer fired by emit; a tween on Transparency (it does not animate); a texture touching the edge of the frame.
starting point: recipes/slash_anime.glint and recipes/slash_realistic.glint.
