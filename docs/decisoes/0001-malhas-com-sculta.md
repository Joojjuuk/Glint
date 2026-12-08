# 0001 — Gerar malhas com o Sculta

Status: aceita (a forma de integração será confirmada por um teste de compilação)

## Contexto
Efeito feito só de partículas fica plano: não tem volume visto de cima nem de lado. Efeito sólido precisa de
malhas 3D (anéis, lâminas curvas, cones de onda de choque, esferas, espirais) que o Glint consiga gerar, texturizar
e animar. A Open Cloud do Roblox aceita malha própria enviada como asset `Model` em `.fbx`, `.gltf` ou `.glb`, até
20 MB por chamada (fonte: create.roblox.com/docs/cloud/guides/usage-assets).

O [Sculta](https://github.com/wrong-nebula/sculta) é um motor de modelagem 3D em Rust feito para IA. Exporta
`.glb` (glTF 2.0) com UV gerado. Licença: GPL-3.0-or-later.

## Decisão
Usar o Sculta para gerar as malhas. O Glint será publicado com licença compatível com a GPL-3.0.

## Alternativas consideradas
- Um escritor de `.glb` próprio para formas simples: sem dependência; fica como plano B se o Sculta não compilar
  em todos os toolchains suportados.
- Chamar a CLI do Sculta como programa externo: não afeta a licença, mas é mais uma ferramenta para instalar.
- `EditableMesh` (malha criada no jogo): sem upload, mas exige ligar "Allow Mesh / Image APIs" na experiência e
  tem orçamento de memória estrito no cliente.

## Consequências
- O código do Glint passa a ser distribuído sob os termos da GPL.
- O tempo de compilação aumenta com os crates a mais.
