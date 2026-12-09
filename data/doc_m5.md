# Official docs facts for milestone 5 (read on 2026-12-08)

Open Cloud Assets — https://create.roblox.com/docs/cloud/guides/usage-assets
- Create: POST https://apis.roblox.com/assets/v1/assets ("Creates an asset with provided content and metadata", Beta).
- "All endpoints require the x-api-key request header."
- multipart: field `request` (JSON as text) and `fileContent` (the file); PNG with content type `image/png`.
- JSON: `assetType` ("Image"), `displayName`, `description`, `creationContext.creator.userId` (or `groupId` for a group).
- Response: operation `{ "path": "operations/${operationId}" }`.
- Query: GET https://apis.roblox.com/assets/v1/operations/{operationId} with x-api-key; ready = `"done": true` and `response.assetId` (e.g.: "2205400862"), `response.moderationResult.moderationState`.
- "you can only create or update one asset with the file size up to 20 MB"; Decal/Image: .png, .jpeg, .bmp, .tga; "Must be smaller than 8000x8000 pixels".
- "Upload as Image to use the asset ID in texture properties"; a Decal creates a separate Image, and texture properties need the Image's id ("The Properties window converts a decal ID for you, but scripts don't").
- Key permission: "Add assets to Access Permissions", with Read and Write.
Not found in the docs read: error format of the operation, rate limit for images.

Model format
- rbx_binary (.rbxm) depends on the zstd crate (C code); this machine has no C compiler. rbx_xml 3.0.1 (.rbxmx, XML) is pure Rust and uses rbx_reflection 7 and rbx_reflection_database 3.0.1, the same ones Glint uses. Studio opens .rbxmx the same way it opens .rbxm (Insert from File).
