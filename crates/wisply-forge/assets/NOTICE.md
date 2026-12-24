# assets/human.bin

Packed by `tools/human_pack.py` from the MakeHuman data that naver/anny ships in
`src/anny/data/mpfb2`:

| Part | Origin | License |
|---|---|---|
| hm08 base mesh, UVs, eye/hair/tights helper shells | MakeHuman (makehuman.org), via naver/anny | CC0 1.0 |
| macro targets (sex, age, muscle, weight, height, proportions, ethnic mix) and regional targets (face, body measures) | MakeHuman, via naver/anny | CC0 1.0 |
| 53-bone `game_engine` rig: joint vertex groups and skin weights | MPFB2 data assets, via naver/anny | CC0 1.0 |
| naver/anny (the repository the data was taken from) | github.com/naver/anny | Apache 2.0 |

Only data was taken. No code from MPFB2 (GPL) or anny was copied; the packer and the Rust
loader (`src/human.rs`) are our own. No SMPL data and no non-commercial data are used.

Left out on purpose: genital targets and the genital helper group, expression targets, and
asymmetry targets. A person is never exported without clothes: every `human` gets a top and a
bottom (or a dress) as separate meshes over the body.
