# receita: linhas_de_velocidade (+ impact frame)
fonte: composição própria; ColorCorrectionEffect da doc oficial (dados/doc_m2.md: só funciona em Lighting ou na câmera) · confiança: hipótese
intenção: momento de "golpe decisivo" do anime: linhas radiais em volta do alvo e 2 ou 3 quadros de tela sem cor e contrastada.
camadas:
- lines: textura linhas_velocidade de frente para a câmera, grande (cobre o alvo e arredores), Lifetime 0.2 a 0.3, troca de quadro seca.
- impact frame: ColorCorrectionEffect na câmera: Saturation -1 e Contrast 1 por 0,06 a 0,1 s, depois volta a 0 com set (corte seco, sem tween).
- flash: Highlight preto no alvo (FillColor #000000, FillTransparency 0) durante o impact frame: silhueta escura contra a tela clara.
linha do tempo: impact frame e highlight em 0; lines em 0; tudo volta em 0.08.
variações: Brightness 0.4 em vez de Contrast para frame branco; inverter (TintColor escuro) para frame negativo.
armadilhas: impact frame longo (> 0,15 s) cansa e pode incomodar quem é sensível a flash; ColorCorrection fora da câmera ou de Lighting não funciona.
partida: receitas/linhas_de_velocidade_anime.glint.
