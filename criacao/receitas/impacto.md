# receita: impacto
fonte: composição própria a partir dos princípios (pico-primeiro-quarto, clarao-corte-seco, subefeitos) · confiança: hipótese (sem medição em vídeo ainda; marco 3 confere)
intenção: o golpe chegou; leitura em 0,1 s e some até 0,5 s.
camadas:
- core: estouro estrelado na face do alvo voltada para quem ataca (dentro da Part ele some atrás dela), (textura estouro, flipbook OneShot) no alvo, parado (Speed 0.001), Lifetime curto 0.18 a 0.22, Size cresce rápido no primeiro quarto.
- shadow (anime) / smoke (realista): anime = cópia preta do core um pouco maior com ZOffset negativo; realista = fumaça (textura fumaca) que fica 0.6 a 1.0 s.
- sparks: fagulhas em todas as direções (SpreadAngle 180), Speed 30 a 60, Drag 5, Lifetime 0.2 a 0.5.
- flash: PointLight que sobe em 0,03 s e cai em 0,15 s.
linha do tempo: tudo em t = 0 por golpe.
variações: troque o estouro por anel pequeno para impacto "limpo"; aumente sparks para golpe pesado; tire o flash para golpes fracos em sequência.
armadilhas: Size grande demais cobre o alvo e esconde a leitura; Lifetime do core acima de 0,3 s deixa o golpe mole.
partida: receitas/impacto_anime.glint.
