from reportlab.platypus import SimpleDocTemplate, Paragraph, Spacer, Table, TableStyle, PageBreak
from reportlab.lib.styles import getSampleStyleSheet
from reportlab.lib.pagesizes import A4
from reportlab.lib import colors
from docx import Document

# --------- Rebuild a more complete Architecture Diagram PDF ---------
styles = getSampleStyleSheet()
pdf_path = "/Users/Tarang/Documents/GitHub/tileserver/architecture_diagram_overview_v2.pdf"
doc = SimpleDocTemplate(pdf_path, pagesize=A4)
story = []

story.append(Paragraph("WebGPU + Rust/WASM + Arrow/GeoArrow Mapping Engine — Architecture Blueprint", styles["Title"]))
story.append(Spacer(1, 14))

# Section: Layered Architecture
story.append(Paragraph("<b>Layered Architecture</b>", styles["Heading2"]))
story.append(Spacer(1, 6))
story.append(Paragraph("""
<pre>
┌───────────────────────────────────────────────┐
│                   User UI                     │
│  (map controls, style panel, dataset manager) │
└───────────────────────────────────────────────┘
                 │
                 ▼
┌───────────────────────────────────────────────┐
│            Rust + WASM Runtime                │
│  • ingestion + converters                     │
│  • spatial indexing (R-tree)                  │
│  • projection + math utilities                │
│  • query + interaction logic                  │
└───────────────────────────────────────────────┘
                 │
                 ▼
┌───────────────────────────────────────────────┐
│              Data Storage Layer               │
│  • Arrow / GeoArrow tables                    │
│  • per-tile datasets                          │
│  • OPFS local persistence                      │
│  • optional DB metadata (libSQL)              │
└───────────────────────────────────────────────┘
                 │
                 ▼
┌───────────────────────────────────────────────┐
│               WebGPU Renderer                 │
│  • geometry pipelines (points/lines/polygons) │
│  • text / label pipeline                      │
│  • style + filter buffers                     │
│  • compute utilities (masking / reprojection) │
└───────────────────────────────────────────────┘
</pre>
""", styles["BodyText"]))
story.append(Spacer(1, 12))

# Section: Data Flow Diagram
story.append(Paragraph("<b>End-to-End Data Flow</b>", styles["Heading2"]))
story.append(Spacer(1, 6))
story.append(Paragraph("""
<pre>
Source Data (GeoJSON / Shapefile / FlatGeobuf / CSV)
        │
        ▼
Ingestion (Rust+WASM)
 • parse → normalize → project (4326→3857)
 • build Arrow/GeoArrow columns
 • build per-tile R-tree
        │
        ▼
Persist to OPFS
 • attributes.arrow
 • geometry.arrow
 • rtree.arrow
        │
        ▼
Runtime (pan / zoom / filter)
 • compute visible bbox
 • query R-tree → feature ids
 • slice Arrow columns (zero-copy)
        │
        ▼
WebGPU Upload
 • geometry buffer
 • attribute buffer
 • style buffer
        │
        ▼
Render Pipelines
 • styling in shaders
 • labels in text pipeline
 • optional compute masks
</pre>
""", styles["BodyText"]))
story.append(Spacer(1, 12))

# Section: Projection Modes
story.append(Paragraph("<b>Projection & View Modes</b>", styles["Heading2"]))
story.append(Spacer(1, 6))
story.append(Paragraph("""
<pre>
[2D Map Mode — EPSG:3857]
  (lon,lat) → mercator → screen
  camera: pan + zoom + optional rotate

[Globe Mode — EPSG:4326]
  (lon,lat) → unit sphere (x,y,z)
  camera: orbit + zoom + pitch
  same buffers, different transform
</pre>
""", styles["BodyText"]))
story.append(Spacer(1, 12))

# Section: Styling & Labeling
story.append(Paragraph("<b>Styling & Labeling Architecture</b>", styles["Heading2"]))
story.append(Spacer(1, 6))
story.append(Paragraph("""
<pre>
Attributes  ──►  Style Params Buffer  ──►  GPU Shader
 • radius / width / opacity / color
 • per-feature overrides (Arrow columns)
 • filters + masks on GPU

Labels Pipeline
 • label text column (Arrow)
 • glyph atlas texture
 • glyph quads buffer
 • optional GPU collision
</pre>
""", styles["BodyText"]))
story.append(Spacer(1, 12))

# Section: Tile Layout
story.append(Paragraph("<b>Dataset / Tile Layout</b>", styles["Heading2"]))
story.append(Spacer(1, 6))
story.append(Paragraph("""
<pre>
/datasets/&lt;layer&gt;/
 ├─ metadata.json
 ├─ attributes.arrow
 ├─ geometry.arrow
 ├─ rtree.arrow
 └─ tiles/
     └─ z/x/y/
         ├─ attributes.arrow
         ├─ geometry.arrow
         └─ rtree.arrow
</pre>
""", styles["BodyText"]))

story.append(PageBreak())

# Section: Runtime Components Table
story.append(Paragraph("<b>Runtime Components</b>", styles["Heading2"]))
story.append(Spacer(1, 6))
tbl_data = [
["Component", "Responsibility"],
["Ingestion Worker", "Parse formats → Arrow/GeoArrow → R-tree → OPFS"],
["Dataset Manager", "Track tiles, metadata, cache & load policy"],
["Index Engine", "R-tree queries for visible features"],
["Attribute Manager", "Slice Arrow columns (zero-copy)"],
["Renderer", "WebGPU pipelines + style buffers"],
["Interaction", "Hit detection / hover / selection"],
["Projection Engine", "Map mode ↔ Globe mode transforms"],
]
table = Table(tbl_data, hAlign='LEFT')
table.setStyle(TableStyle([
('BACKGROUND',(0,0),(-1,0),colors.lightgrey),
('GRID',(0,0),(-1,-1),0.5,colors.grey),
('FONTNAME',(0,0),(-1,0),'Helvetica-Bold'),
('VALIGN',(0,0),(-1,-1),'TOP')
]))
story.append(table)

doc.build(story)

# --------- Rebuild a more complete Wiki Structure DOCX ---------
wiki_doc = Document()
wiki_doc.add_heading("Project Wiki — Structure & Sections", 0)

sections = {
"Home / Overview": [
"Project goals & vision",
"Why WebGPU + Arrow/GeoArrow",
"Comparison to existing map engines",
"Demo screenshots & links"
],
"Architecture": [
"High-level system diagram",
"Data flow (ingest → OPFS → GPU)",
"Runtime components & responsibilities",
"Projection and camera models"
],
"Data & Storage": [
"Arrow / GeoArrow schema reference",
"Attributes / Geometry / R-tree tables",
"Tile layout & chunking strategy",
"Compression & storage guidelines",
"Metadata format & versioning"
],
"Ingestion Pipeline": [
"Supported formats (GeoJSON, Shapefile, FlatGeobuf, CSV)",
"Reprojection strategy (4326↔3857)",
"Batching rules & memory limits",
"Export to OPFS (files & tiles)"
],
"Rendering Engine": [
"WebGPU pipelines architecture",
"Point / line / polygon rendering",
"Attribute-driven styling model",
"GPU filters & masks",
"Hit detection & interaction"
],
"Labels & Text": [
"Label attribute schema",
"Glyph atlas format",
"Glyph quad generation",
"Collision strategies (MVP + advanced)"
],
"Projection Modes": [
"Map mode (EPSG:3857)",
"Globe mode (EPSG:4326 sphere)",
"Switching & view transforms"
],
"Performance": [
"Target metrics & benchmarks",
"Memory model & zero-copy rules",
"Tile streaming & cache policy",
"Optimization techniques"
],
"Roadmap": [
"MVP milestones",
"Future features",
"Research ideas"
],
"Contributing": [
"Dev setup",
"Build & run instructions",
"Code style & conventions",
"Issue template & PR process"
]
}

for title, bullets in sections.items():
    wiki_doc.add_heading(title, level=1)
    for b in bullets:
        wiki_doc.add_paragraph(b, style='List Bullet')

wiki_path = "/Users/Tarang/Documents/GitHub/tileserver/wiki_structure_v2.docx"
wiki_doc.save(wiki_path)

(pdf_path, wiki_path)
