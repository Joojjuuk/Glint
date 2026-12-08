# estilo pixel
fonte: PLANO §4 (estudo de 5 vídeos + council); ResampleMode da doc de Decal · confiança: comunidade
texturas: grade baixa (tex 64 ou 128, grid 4x4), sem desfoque (nada de blur), posterize(levels = 2 a 4).
tempo: passos inteiros: FlipbookMode OneShot sem blend; Size em degraus (pontos repetidos: [0:2, 0.49:2, 0.5:4, 1:4]).
cor: paleta indexada de 3 a 5 cores; sem degradê na ColorSequence (troque a cor em degrau).
padrões: FlipbookBlendFrames = false, LightEmission 0, LightInfluence 0. Decal.ResampleMode = Pixelated existe na doc oficial, mas não no banco de reflexão do Glint (roblox-741): ainda não dá para usar no .glint.
avisos do check: FlipbookBlendFrames = true.
