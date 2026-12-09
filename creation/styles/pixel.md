# pixel style
source: internal plan §4 (study of 5 videos + council); ResampleMode from the Decal docs · confidence: community
textures: low grid (tex 64 or 128, grid 4x4), no blur (no blur at all), posterize(levels = 2 to 4).
timing: whole steps: FlipbookMode OneShot without blend; Size in steps (repeated points: [0:2, 0.49:2, 0.5:4, 1:4]).
color: indexed palette of 3 to 5 colors; no gradient in the ColorSequence (change the color in a step).
defaults: FlipbookBlendFrames = false, LightEmission 0, LightInfluence 0. Decal.ResampleMode = Pixelated exists in the official docs, but not in Glint's reflection database (roblox-741): it can't be used in .glint yet.
check warnings: FlipbookBlendFrames = true.
