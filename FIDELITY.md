# Fidelidade da prévia (PLANO §7)

🟢 medido no Studio · 🟡 aproximado (a calibrar) · 🔴 não simulado

| Propriedade | Estado | Medição |
|---|---|---|
| ParticleEmitter.Drag | 🟢 | 2026-12-08, Studio, place vazio. Speed 20 e Drag 2, emissão para +X: a partícula parou a ~14,4 studs, o mesmo que dá a fórmula da prévia `v·2^(−Drag·t)` (distância v0/(Drag·ln2)). A outra leitura da doc, meia-vida de Drag segundos, daria 57,7 studs e foi descartada. |
| SpreadAngle | 🟢 | 2026-12-08, Studio, place vazio, câmera igual à da prévia. ±valor (não ±metade); a componente X gira em torno do eixo X do emissor e a Y em torno de direção × X. Medido em Top e Front; Right/Left ainda 🟡. |
| Size (largura em studs) | 🟢 | 2026-12-08, Studio, place vazio, câmera igual à da prévia. Size 4 mediu 8 studs de lado: lado = 2·Size. |
| Orientation (4 modos) | 🟡 | 2026-12-08, Studio, place vazio, câmera igual à da prévia. VelocityPerpendicular com Top fica deitado 🟢; os outros modos sem medida. |
| LightEmission (mistura) | 🟡 | 2026-12-08, Studio, place vazio, câmera igual à da prévia. Cinza 0,5 sobre o céu: LE0 B1 128, LE1 B1 218, LE1 B3 241, LE0,5 B1 188, LE0 B3 207 (de 255). A prévia faz lerp entre normal e aditiva. |
| Brightness | 🟢 | 2026-12-08, Studio, place vazio, câmera igual à da prévia. Multiplica a cor em espaço linear com qualquer LightEmission (LE0 B3: 207/255 = srgb(linear(0,5)·3)). |
| Beam (curva) | 🟢 | 2026-12-08, Studio, place vazio, câmera igual à da prévia. Bézier com CurveSize no sentido +X do attachment confere. |
| Trail | 🟡 | 2026-12-08, Studio, place vazio, câmera igual à da prévia. Só a forma confere; cor e fade não medidos. |
| PointLight no chão | 🟡 | 2026-12-08, Studio, place vazio, câmera igual à da prévia. 1 ponto: a prévia ficava ~2,6× mais forte; fator 0,15 → 0,06. Queda linear até Range ainda não medida. |
| Qualidade gráfica baixa / celular | 🔴 | |
