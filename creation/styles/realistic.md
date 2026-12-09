# realistic style
source: internal plan §4 · confidence: community
textures: soft gradient (no posterize), noise, smoke; wide glow.
timing: soft rise and fall; FlipbookBlendFrames = true; longer lives for smoke (1 to 2 s).
color: desaturated, warm light; lower LightEmission (0 to 0.5) on smoke.
defaults: FlipbookBlendFrames = true.
check warnings: FlipbookBlendFrames = false on a ParticleEmitter with a flipbook (realistic wants blended frames).
