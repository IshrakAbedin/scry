# scry JSON output schema

`scry --format json` writes one JSON object per input document: to stdout, or to
`<out_dir>/<input_stem>.json`. The text is UTF-8, pretty-printed, and ends with a single `\n`.

Current version: `schema_version`: 1

The version changes when a field is removed or renamed, or its meaning or type changes.
Adding a field does not change it, so readers should ignore keys they do not know.

## Top level

| Key | Type | Meaning |
|---|---|---|
| `schema_version` | integer | Version of this schema (currently 1) |
| `input` | string | The input path as the user gave it, with `/` separators on every platform |
| `run` | object | How the document was produced (see below) |
| `pages` | array | Processed pages in page order; only those selected with `--pages` |

## `run`

| Key | Type | Meaning |
|---|---|---|
| `scry_version` | string | Version of scry that produced the file |
| `models` | array | Models scry is pinned to; each has `name` (directory under the models dir), `repo` (Hugging Face repository) and `revision` (commit hash) |
| `devices` | object | Where each stage ran: `layout` and `recognize`, as `cpu`, `cuda:N` or `metal` |
| `elapsed_ms` | integer | Wall-clock time spent on this input, in milliseconds |

## Pages

| Key | Type | Meaning |
|---|---|---|
| `number` | integer | 1-based page number within the input (for a single image: 1) |
| `width`, `height` | integer | Size of the page image in pixels (PDF pages: rendered at `--dpi`) |
| `regions` | array | Regions in reading order |

Coordinates are page-image pixels, origin at the top left, x to the right, y down.

## Regions

| Key | Type | Meaning |
|---|---|---|
| `id` | integer | Identifier, unique within the page |
| `class` | string | Layout class: one of the 25 PP-DocLayoutV4 labels (`text`, `doc_title`, `paragraph_title`, `table`, `display_formula`, `image`, `header`, `footer`, `number`, …) |
| `bbox` | array of 4 numbers | `[x1, y1, x2, y2]`, with `x1 <= x2` and `y1 <= y2` |
| `polygon` | array of `[x, y]` | Optional finer outline; omitted when the detector gives only a box |
| `score` | number | Detector confidence in `0..1`; `1` for native text |
| `order` | integer | 1-based reading-order position within the page |
| `source` | string | `ocr` (layout model and recognizer) or `native` (the PDF's own text layer) |
| `content` | object | What the region contains, tagged by `kind` (below) |

A `native` page holds one `text` region that covers the whole page.

## Content

`content.kind` decides which other keys are present:

| `kind` | Keys | Produced for |
|---|---|---|
| `text` | `text`: string | Text-like classes, and native text layers |
| `table` | `html`: string, an HTML `<table>` | `table` |
| `formula` | `latex`: string, LaTeX without `$$` | `display_formula`, `inline_formula` |
| `chart` | `text`: string, the model's tabular reading of the chart | `chart` |
| `figure` | `path`: string, optional | `image`, `header_image`, `footer_image`, `seal` (not recognised). `path` is the saved crop with `--save-figures`, relative to the output directory |
