# receita: slash
fonte: vídeo 3 do estudo (slash em camadas, valores reais) · confiança: comunidade
intenção: um corte rápido em arco, lido em menos de 0,3 s.
camadas:
- core: o corte (textura de arco em flipbook OneShot), RotSpeed alto com Lifetime curto, Speed 0.001 para ficar parado, Orientation VelocityPerpendicular.
- shadow (anime) / smoke (realistic): anime = cópia preta do core, LightEmission 0, um pouco maior, ZOffset negativo; realistic = fumaça cinza que fica (Lifetime 0.8 a 1.4).
- wind: arcos finos maiores e mais transparentes atrás do corte.
- sparks: fagulhas para a frente, Speed 25 a 45, Drag 4 a 5.
- flash: PointLight que sobe em 0,04 s e cai em 0,2 s.
linha do tempo: tudo em t = 0 por golpe (per hit).
variações: mude o sweep da textura (meia lua x lua cheia); troque sparks por estrelas (brilho_estrela); dois cortes cruzados com Rotation diferente.
armadilhas: Rate diferente de 0 em camada disparada por emit; tween em Transparency (não anima); textura encostando na borda do quadro.
partida: recipes/slash_anime.glint e recipes/slash_realistic.glint.
