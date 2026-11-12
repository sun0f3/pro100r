# Split the repository into the layered workspace

Status: resolved

`pro100r-core` (geometry, document, collision, scene, io, theme),
`pro100r-engine` (command/undo, movement) and `pro100r-ui` (app) with
`apps/pro100r` over them. `EngineConflictReport` moved into the domain because
the scene description consumes it. Imports were rewritten and the domain crates
compile without any UI dependency.
