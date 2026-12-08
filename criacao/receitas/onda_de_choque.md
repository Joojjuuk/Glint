# receita: onda_de_choque
fonte: composição própria a partir dos princípios (borda-de-ataque, pico-primeiro-quarto) · confiança: hipótese (orientação deitada vem da doc de ParticleOrientation: VelocityPerpendicular fica perpendicular ao movimento; resultado visual a conferir no Studio)
intenção: anel que corre pelo chão a partir do personagem; mostra alcance.
camadas:
- core: anel (textura anel) deitado no chão: EmissionDirection Top com Speed 0.001 e Orientation VelocityPerpendicular; Size vai de pequeno a grande em 0,35 s; borda some por último.
- dust (realista) / ring2 (anime): anime = segundo anel mais fino, atrasado 0,06 s e maior; realista = fumaça baixa que se espalha (Speed 8 a 14, SpreadAngle (180, 5), Drag 3).
- flash: PointLight curta no centro.
linha do tempo: core em 0; segundo anel em 0,06.
variações: anel em pé (Orientation FacingCamera) vira explosão de energia; anel vertical na mão vira carga.
armadilhas: anel encostado no chão some por z-fighting (suba 0,1 a 0,2); Size final grande demais passa a borda do alcance real.
partida: receitas/onda_de_choque_anime.glint.
