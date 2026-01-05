# Architecture Overview

Links
- [Architecture Diagram (PDF)](architecture_diagram_overview_v2.pdf)
- [Project Wiki Structure (DOCX)](wiki_structure_v2.docx)

## Layered Architecture
UI drives interactions; Runtime manages data, projection, and queries; Storage holds Arrow/GeoArrow and tiles; Renderer draws via WebGPU.

```mermaid
flowchart TD
  subgraph UI["User UI"]
    A[Map Controls · Style Panel · Dataset Manager]
  end

  subgraph RUNTIME["Rust + WASM Runtime"]
    B1[Ingestion + Converters]
    B2[Spatial Indexing (R-tree)]
    B3[Projection + Math]
    B4[Query + Interaction Logic]
  end

  subgraph STORAGE["Data Storage"]
    C1[Arrow / GeoArrow Tables]
    C2[Per-Tile Datasets]
    C3[OPFS Local Persistence]
    C4[Optional DB Metadata (libSQL)]
  end

  subgraph RENDERER["WebGPU Renderer"]
    D1[Geometry Pipelines (points/lines/polygons)]
    D2[Text / Label Pipeline]
    D3[Style + Filter Buffers]
    D4[Compute Utilities (masking / reprojection)]
  end

  A --> B1
  B1 --> C1
  B2 --> C2
  B4 --> D1
  C1 --> B4
  C2 --> B4
  B3 --> D1
  D3 --> D1
  D2 --> D1
```

## End-to-End Data Flow
Source data → Ingestion → Arrow/GeoArrow + R-tree → Persist → Runtime query → GPU upload → Render.

```mermaid
flowchart TD
  S[Source Data (GeoJSON/Shapefile/FlatGeobuf/CSV)]
  I[Ingestion (Rust+WASM)]
  A1[Build Arrow/GeoArrow Columns]
  A2[Per-tile R-tree]
  P[Persist to OPFS\nattributes.arrow · geometry.arrow · rtree.arrow]
  R[Runtime (pan/zoom/filter)]
  Q[Compute visible bbox · Query R-tree · Slice Arrow columns (zero-copy)]
  U[WebGPU Upload\ngeometry buffer · attribute buffer · style buffer]
  RP[Render Pipelines\nstyling in shaders · labels · optional compute masks]

  S --> I --> A1 --> A2 --> P --> R --> Q --> U --> RP
```

## Projection & View Modes
Map Mode (EPSG:3857): (lon, lat) → mercator → screen; camera: pan + zoom (rotate optional).
Globe Mode (EPSG:4326): (lon, lat) → unit sphere (x, y, z); camera: orbit + zoom + pitch; same buffers, different transform.

```mermaid
flowchart LR
  M[Map Mode · EPSG:3857] --> T1[(lon,lat) → mercator → screen]
  G[Globe Mode · EPSG:4326] --> T2[(lon,lat) → unit sphere → screen]
  T1 -. same buffers, different transform .- T2
```

## Styling & Labeling Architecture
Attributes → Style Params Buffer → GPU Shader. Label pipeline: text column → glyph atlas → glyph quads → optional GPU collision.

```mermaid
flowchart LR
  Attr[Attributes (Arrow columns)]
  SP[Style Params Buffer]
  SH[GPU Shader]
  LTXT[Label Text Column (Arrow)]
  ATLAS[Glyph Atlas Texture]
  QUADS[Glyph Quads Buffer]
  COLLIDE[Optional GPU Collision]
  REND[Renderer]

  Attr --> SP --> SH --> REND
  LTXT --> ATLAS --> QUADS --> COLLIDE --> REND
```

## Dataset / Tile Layout
Per layer structure with metadata and per-tile Arrow chunks.

```
/datasets/<layer>/
 ├─ metadata.json
 ├─ attributes.arrow
 ├─ geometry.arrow
 ├─ rtree.arrow
 └─ tiles/
     └─ z/x/y/
         ├─ attributes.arrow
         ├─ geometry.arrow
         └─ rtree.arrow
```

## Runtime Components
Clear delineation of responsibilities for ingestion, indexing, rendering, and interaction.

| Component | Responsibility |
|---|---|
| Ingestion Worker | Parse formats → Arrow/GeoArrow → R-tree → OPFS |
| Dataset Manager | Track tiles, metadata, cache & load policy |
| Index Engine | R-tree queries for visible features |
| Attribute Manager | Slice Arrow columns (zero-copy) |
| Renderer | WebGPU pipelines + style buffers |
| Interaction | Hit detection / hover / selection |
| Projection Engine | Map mode ↔ Globe mode transforms |