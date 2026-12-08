# receita: projectile
fonte: composição própria a partir dos princípios (sub-effects, dominant-color) · confiança: hipótese (sem medição em vídeo ainda)
intenção: um tiro que sai da mão, cruza o espaço e acaba em impacto no alvo.
camadas:
- core: uma partícula brilhante (textura brilho_estrela) que voa para a frente (EmissionDirection Front, Speed 40, Drag 0, SpreadAngle 0); Lifetime = distância / Speed.
- rastro: Trail numa Part que voa junto (prévia de Trail chega na m2-06). Partículas emitidas juntas NÃO formam rastro: andam todas juntas.
- muzzle: estouro pequeno na mão em t = 0.
- impacto: receita impacto no alvo em t = distância / Speed.
linha do tempo: core e muzzle em 0; impacto em distância / Speed.
variações: Drag maior para tiro que perde força.
armadilhas: Speed e Lifetime sem bater com a distância (o tiro some antes ou passa do alvo); rastro feito com partículas soltas no mesmo instante.
partida: recipes/projectile_anime.glint.
