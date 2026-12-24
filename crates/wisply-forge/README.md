# Wisply Forge

**DE** · Kleine 3D-Modellier-Engine in Rust. Eine `.forge`-Datei (wenige Zeilen Text) wird in
Millisekunden zu einem geschlossenen, texturierten Modell: GLB, FBX, OBJ, STL, 3MF und eine PNG-Vorschau.
Gebaut für KI-Agenten: kurze Sprache, nachsichtiger Parser, eine Zeile Ausgabe pro Modell.

**EN** · Small 3D modelling engine in Rust. A `.forge` file (a few lines of text) becomes a closed,
textured model in milliseconds: GLB, FBX, OBJ, STL, 3MF and a PNG preview.
Made for AI agents: a short language, a forgiving parser, one line of output per model.

```forge
model mug
part body mat=ceramic(#2a6ab0) round 0.003
  tube 0.045 0.005 0.1 at 0 0.05 0
  cyl 0.045 0.006 at 0 0.003 0
part handle mat=ceramic(#2a6ab0)
  torus 0.03 0.007 at 0.05 0.05 0
```

```sh
wisply-forge build examples/mug.forge -o mug.glb mug.fbx --png mug.png
# ok mug tris=1992 parts=2 mats=1 size=0.13x0.1x0.09 2ms
wisply-forge check file.forge      # parse + mesh only, no files
wisply-forge stdin -o out.glb      # source on stdin
wisply-forge info out.glb          # read back an export
wisply-forge mats                  # 87 material presets
```

| | |
|--|--|
| Sprache / language | [grammar.md](grammar.md) (for AI system prompts, ≤145 lines; chapters for people, animals, films ... in [grammar/](grammar)) |
| Einheiten / units | metres, Y up, front faces +Z; FBX in cm |
| Geometrie / geometry | exact shells, SDF (dual contouring) only for blends and curved booleans |
| Materialien / materials | 87 PBR presets, `tint= scale= wear= dirt= age=` |
| Beispiele / examples | `examples/*.forge` (20 models, about 0.1 s each, watertight) |
| Tests | `cargo test -p wisply-forge` (all exports re-read by our own parsers) |

Spezifikation / specification: [SPEC.md](SPEC.md).
