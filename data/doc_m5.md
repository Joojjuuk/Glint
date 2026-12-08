# Fatos da doc oficial para o marco 5 (lidos em 2026-12-08)

Open Cloud Assets — https://create.roblox.com/docs/cloud/guides/usage-assets
- Criar: POST https://apis.roblox.com/assets/v1/assets ("Creates an asset with provided content and metadata", Beta).
- "All endpoints require the x-api-key request header."
- multipart: campo `request` (JSON em texto) e `fileContent` (o arquivo); PNG com content type `image/png`.
- JSON: `assetType` ("Image"), `displayName`, `description`, `creationContext.creator.userId` (ou `groupId` para grupo).
- Resposta: operação `{ "path": "operations/${operationId}" }`.
- Consultar: GET https://apis.roblox.com/assets/v1/operations/{operationId} com x-api-key; pronto = `"done": true` e `response.assetId` (ex.: "2205400862"), `response.moderationResult.moderationState`.
- "you can only create or update one asset with the file size up to 20 MB"; Decal/Image: .png, .jpeg, .bmp, .tga; "Must be smaller than 8000x8000 pixels".
- "Upload as Image to use the asset ID in texture properties"; um Decal cria um Image separado e propriedades de textura precisam do id do Image ("The Properties window converts a decal ID for you, but scripts don't").
- Permissão da chave: "Add assets to Access Permissions", com Read e Write.
Não achado na doc lida: formato de erro da operação, limite de taxa para imagens.

Formato de modelo
- rbx_binary (.rbxm) depende do crate zstd (código C); esta máquina não tem compilador C. rbx_xml 3.0.1 (.rbxmx, XML) é Rust puro e usa rbx_reflection 7 e rbx_reflection_database 3.0.1, as mesmas do Glint. O Studio abre .rbxmx como abre .rbxm (Inserir do arquivo).
