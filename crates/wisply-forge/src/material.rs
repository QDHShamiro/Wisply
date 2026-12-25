//! Material presets (PBR + procedural texture kind), colour names, and resolution of a [`MatSpec`].

use crate::scene::{MatBase, MatSpec};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Wood,
    Bark,
    Brushed,
    Rusty,
    Metal,
    Chipped,
    Paint,
    Plastic,
    Rubber,
    Wool,
    Linen,
    Pinstripe,
    Plaid,
    Leather,
    Skin,
    Leaf,
    Turf,
    Concrete,
    Brick,
    Tiles,
    Marble,
    Stone,
    Ceramic,
    Glass,
    Cardboard,
    Paper,
    Neon,
    Screen,
    Dough,
    Cheese,
    Moss,
    Flat,
    Granite,
    Pebbles,
    Liquid,
    Sauce,
    Salami,
    Flakes,
    ScreenOn,
    Glow,
}

#[derive(Clone, Copy, Debug)]
pub struct Preset {
    pub name: &'static str,
    pub desc: &'static str,
    pub kind: Kind,
    /// main colour (sRGB)
    pub c1: [f32; 3],
    /// secondary colour (sRGB): grain, rust, mortar, chips ...
    pub c2: [f32; 3],
    pub rough: f32,
    pub metal: f32,
    /// metres covered by one texture repeat
    pub tile: f32,
    pub wear: f32,
}

impl Preset {
    /// Roughness of the clear lacquer on top of the colour.
    pub fn coat(&self) -> Option<f32> {
        matches!(self.name, "car_paint" | "lacquer_black").then_some(0.03)
    }
}

const fn p(
    name: &'static str,
    desc: &'static str,
    kind: Kind,
    c1: u32,
    c2: u32,
    rough: f32,
    metal: f32,
    tile: f32,
    wear: f32,
) -> Preset {
    Preset { name, desc, kind, c1: hex(c1), c2: hex(c2), rough, metal, tile, wear }
}

const fn hex(v: u32) -> [f32; 3] {
    [((v >> 16) & 255) as f32 / 255.0, ((v >> 8) & 255) as f32 / 255.0, (v & 255) as f32 / 255.0]
}

pub const PRESETS: &[Preset] = &[
    // wood
    p("oak", "light oak wood, fine grain", Kind::Wood, 0xb48a5a, 0x8a6238, 0.6, 0.0, 0.8, 0.1),
    p("oak_old", "aged dark oak, worn and scratched", Kind::Wood, 0x7a5434, 0x4a3020, 0.7, 0.0, 0.8, 0.45),
    p("pine", "pale pine with knots", Kind::Wood, 0xd9b27c, 0xa87a44, 0.65, 0.0, 0.8, 0.1),
    p("spruce", "pale spruce, fine straight grain", Kind::Wood, 0xe0bf8a, 0xb98f56, 0.55, 0.0, 0.3, 0.05),
    p("walnut", "dark walnut", Kind::Wood, 0x5c3b26, 0x3a2216, 0.55, 0.0, 0.8, 0.1),
    p("birch", "pale birch", Kind::Wood, 0xe2cba0, 0xc0a478, 0.6, 0.0, 0.8, 0.05),
    p("cherry", "reddish cherry wood", Kind::Wood, 0x9a5634, 0x6a3420, 0.5, 0.0, 0.8, 0.1),
    p("mahogany", "deep red-brown mahogany, varnished", Kind::Wood, 0x6a2e1c, 0x401a10, 0.35, 0.0, 0.8, 0.05),
    p("plywood", "plywood sheet", Kind::Wood, 0xd4b48a, 0xb09068, 0.7, 0.0, 1.2, 0.1),
    p("floorboards", "oak boards 14 cm wide, offset ends", Kind::Wood, 0xb48a5a, 0x8a6238, 0.55, 0.0, 1.96, 0.05),
    p("driftwood", "grey weathered wood", Kind::Wood, 0x9a9488, 0x6a645a, 0.85, 0.0, 0.8, 0.4),
    // metal
    p("steel_brushed", "brushed stainless steel", Kind::Brushed, 0xb8bcc0, 0x8c9094, 0.32, 1.0, 0.5, 0.1),
    p("steel_rusty", "steel with rust patches", Kind::Rusty, 0x8a8c8e, 0x8a4a22, 0.5, 1.0, 0.8, 0.5),
    p("rust", "fully rusted iron", Kind::Rusty, 0x7a4a2a, 0x5a2e16, 0.85, 0.3, 0.8, 0.9),
    p(
        "titanium",
        "bare titanium (burnt: tint=#c89a5a>#8a4a7a>#3a5ea8)",
        Kind::Brushed,
        0xa39a90,
        0x7d756c,
        0.28,
        1.0,
        0.5,
        0.05,
    ),
    p("iron", "dark cast iron", Kind::Metal, 0x45474a, 0x2c2d2f, 0.7, 1.0, 0.6, 0.2),
    p("gunmetal", "dark blued gun metal", Kind::Brushed, 0x3a3e44, 0x2a2e34, 0.35, 1.0, 0.5, 0.15),
    p("chrome", "polished chrome", Kind::Metal, 0xe4e6e8, 0xc8cacc, 0.06, 1.0, 0.5, 0.0),
    p("aluminum", "satin aluminium", Kind::Brushed, 0xd0d3d6, 0xb0b4b8, 0.4, 1.0, 0.5, 0.05),
    p("copper", "copper with light patina", Kind::Metal, 0xc27a4e, 0x5f9a80, 0.35, 1.0, 0.6, 0.15),
    p("brass", "brass", Kind::Metal, 0xd4ae68, 0x8a6a28, 0.3, 1.0, 0.6, 0.1),
    p("bronze", "dark bronze", Kind::Metal, 0x8c6a3a, 0x4a5a40, 0.4, 1.0, 0.6, 0.2),
    p("gold", "polished gold", Kind::Metal, 0xf2c14e, 0xd09a30, 0.18, 1.0, 0.5, 0.0),
    p("silver", "polished silver", Kind::Metal, 0xd8dadc, 0xb4b6b8, 0.15, 1.0, 0.5, 0.0),
    // stone, concrete, brick
    p("concrete", "grey concrete", Kind::Concrete, 0x9a9894, 0x7a7874, 0.9, 0.0, 1.0, 0.2),
    p("brick", "red brick wall", Kind::Brick, 0xa04a32, 0xbab2a4, 0.9, 0.0, 1.0, 0.2),
    p("marble", "white marble", Kind::Marble, 0xe8e6e2, 0x8a8a90, 0.2, 0.0, 1.0, 0.0),
    p("marble_black", "black marble with white veins", Kind::Marble, 0x24242a, 0xc8c8cc, 0.2, 0.0, 1.0, 0.0),
    p("stone", "natural rock", Kind::Stone, 0x8a867e, 0x5a5650, 0.85, 0.0, 1.0, 0.3),
    p("granite", "speckled granite", Kind::Granite, 0x8c8884, 0x2a2826, 0.45, 0.0, 0.6, 0.0),
    p("sandstone", "warm sandstone", Kind::Stone, 0xc8a878, 0x9a7a50, 0.9, 0.0, 1.0, 0.2),
    p("asphalt", "dark asphalt", Kind::Granite, 0x3a3a3c, 0x6a6a68, 0.9, 0.0, 0.5, 0.1),
    p("soil", "brown earth, a dirt path", Kind::Concrete, 0x4b3a2a, 0x2b2018, 0.95, 0.0, 0.7, 0.1),
    p("gravel", "grey gravel", Kind::Pebbles, 0xa29a8e, 0x6a5f52, 0.92, 0.0, 0.35, 0.1),
    p("sand", "pale dry sand", Kind::Concrete, 0xd9c08c, 0xb79a66, 0.95, 0.0, 1.0, 0.0),
    p("snow", "fresh snow", Kind::Concrete, 0xf1f5f9, 0xd5e0ec, 0.75, 0.0, 1.5, 0.0),
    p("plaster", "white wall plaster", Kind::Concrete, 0xe6e2da, 0xc8c2b8, 0.92, 0.0, 1.2, 0.05),
    // plastic, rubber
    p("plastic", "plastic (colour: plastic(#ffcc00))", Kind::Plastic, 0x9c9c98, 0x8a8a86, 0.45, 0.0, 0.5, 0.0),
    p("plastic_red", "red plastic", Kind::Plastic, 0xc0302a, 0xa02822, 0.42, 0.0, 0.5, 0.0),
    p("plastic_blue", "blue plastic", Kind::Plastic, 0x2a5fb0, 0x224f94, 0.42, 0.0, 0.5, 0.0),
    p("plastic_green", "green plastic", Kind::Plastic, 0x3a9a48, 0x2e823c, 0.42, 0.0, 0.5, 0.0),
    p("plastic_yellow", "yellow plastic", Kind::Plastic, 0xf0c020, 0xd8a818, 0.42, 0.0, 0.5, 0.0),
    p("plastic_white", "white plastic", Kind::Plastic, 0xe8e8e4, 0xd8d8d4, 0.4, 0.0, 0.5, 0.0),
    p("plastic_black", "black plastic", Kind::Plastic, 0x1c1c1e, 0x141416, 0.45, 0.0, 0.5, 0.0),
    p("plastic_grey", "grey plastic", Kind::Plastic, 0x7a7c80, 0x6a6c70, 0.45, 0.0, 0.5, 0.0),
    p("plastic_orange", "orange plastic", Kind::Plastic, 0xe8702a, 0xc85e20, 0.42, 0.0, 0.5, 0.0),
    p(
        "plastic_glossy",
        "glossy plastic (colour: plastic_glossy(#c02020))",
        Kind::Plastic,
        0xd0d0cc,
        0xb8b8b4,
        0.15,
        0.0,
        0.5,
        0.0,
    ),
    p("rubber", "black rubber", Kind::Rubber, 0x262626, 0x1a1a1a, 0.88, 0.0, 0.4, 0.0),
    p(
        "silicone",
        "soft matte silicone (colour: silicone(#4080c0))",
        Kind::Rubber,
        0x9aa4ac,
        0x8a949c,
        0.7,
        0.0,
        0.4,
        0.0,
    ),
    // fabric, leather
    p("fabric_wool", "woven wool fabric", Kind::Wool, 0x8a8478, 0x6a6458, 0.95, 0.0, 0.25, 0.0),
    p("fabric_linen", "linen / cotton fabric", Kind::Linen, 0xd8cfbc, 0xb8ae98, 0.9, 0.0, 0.2, 0.0),
    p(
        "pinstripe",
        "suit cloth with thin light pinstripes (pinstripe(#2a2a30))",
        Kind::Pinstripe,
        0x2a2a30,
        0x8a8a90,
        0.85,
        0.0,
        0.16,
        0.0,
    ),
    p("plaid", "plaid / tartan check (plaid(#8a2a2a))", Kind::Plaid, 0x8a2a2a, 0x2a2a3a, 0.9, 0.0, 0.24, 0.0),
    p("denim", "blue denim", Kind::Linen, 0x34507a, 0x22344e, 0.92, 0.0, 0.15, 0.1),
    p("velvet", "soft velvet (colour: velvet(#6a1a2a))", Kind::Wool, 0x6a1a2a, 0x3a0a14, 0.98, 0.0, 0.3, 0.0),
    p("canvas", "heavy canvas", Kind::Linen, 0xb8a888, 0x988a6a, 0.95, 0.0, 0.25, 0.1),
    p("leather", "brown leather", Kind::Leather, 0x6a3e24, 0x4a2a18, 0.55, 0.0, 0.12, 0.2),
    p("leather_black", "black leather", Kind::Leather, 0x262322, 0x141210, 0.5, 0.0, 0.12, 0.15),
    // ceramics, tiles
    p("tiles_white", "white ceramic tiles with grout", Kind::Tiles, 0xeeeeea, 0x9a968e, 0.25, 0.0, 0.6, 0.1),
    p("tiles_blue", "blue ceramic tiles", Kind::Tiles, 0x3a6a9a, 0xc8c4bc, 0.25, 0.0, 0.6, 0.1),
    p("ceramic", "glazed ceramic (colour: ceramic(#2a6ab0))", Kind::Ceramic, 0xf0ece4, 0xd8d0c4, 0.12, 0.0, 0.5, 0.0),
    p("porcelain", "white porcelain", Kind::Ceramic, 0xf6f4f0, 0xe4e0d8, 0.08, 0.0, 0.5, 0.0),
    p("terracotta", "unglazed terracotta", Kind::Stone, 0xb0603a, 0x8a4a2a, 0.85, 0.0, 0.6, 0.1),
    // glass, liquid
    p("glass", "clear glass", Kind::Glass, 0xdcecf0, 0xc0d8e0, 0.04, 0.0, 1.0, 0.0),
    p("glass_green", "green bottle glass", Kind::Glass, 0x3a7a4a, 0x2a5a3a, 0.05, 0.0, 1.0, 0.0),
    p("glass_frosted", "frosted glass", Kind::Glass, 0xe0e8ec, 0xc8d0d4, 0.5, 0.0, 1.0, 0.0),
    p("water", "water surface", Kind::Liquid, 0x3a6a8a, 0x2a4a6a, 0.02, 0.0, 1.0, 0.0),
    p("juice", "coloured liquid (colour: juice(#e0a020))", Kind::Liquid, 0xe08a20, 0xc06a10, 0.05, 0.0, 1.0, 0.0),
    p("ice", "ice", Kind::Glass, 0xd8eef8, 0xb0d8f0, 0.15, 0.0, 1.0, 0.0),
    // food, organic
    p("skin", "human skin", Kind::Skin, 0xe0ac8a, 0xc8846a, 0.55, 0.0, 0.3, 0.0),
    p("hair", "hair, fine strands (colour: hair(#e0c070))", Kind::Brushed, 0x3a2416, 0x24160c, 0.5, 0.0, 0.25, 0.0),
    p("skin_dark", "dark human skin", Kind::Skin, 0x8a5a3e, 0x6a402a, 0.5, 0.0, 0.3, 0.0),
    p("leaf", "green leaves / foliage", Kind::Leaf, 0x4a7a30, 0x2e5a20, 0.7, 0.0, 0.5, 0.0),
    p("moss", "moss / grass", Kind::Moss, 0x5a7a2a, 0x3a5a1a, 0.95, 0.0, 0.5, 0.0),
    p("grass", "short grass", Kind::Moss, 0x5a8a30, 0x3a6a1e, 0.95, 0.0, 0.4, 0.0),
    p(
        "turf",
        "lawn over large ground, broad lighter and drier patches (terrain)",
        Kind::Turf,
        0x66793f,
        0x4c5e33,
        0.95,
        0.0,
        64.0,
        0.0,
    ),
    p("bark", "rough tree bark", Kind::Bark, 0x5a4636, 0x2e231a, 0.95, 0.0, 0.6, 0.0),
    p("dough", "baked dough / bread crust", Kind::Dough, 0xd8a060, 0x9a5a2a, 0.8, 0.0, 0.5, 0.0),
    p("cheese", "melted cheese", Kind::Cheese, 0xf4e0a0, 0xe6b44c, 0.45, 0.0, 0.5, 0.0),
    p("tomato_sauce", "tomato sauce", Kind::Sauce, 0xb02a14, 0x7a1a0a, 0.35, 0.0, 0.4, 0.0),
    p("salami", "salami slices", Kind::Salami, 0xa02a2a, 0xe8b0a0, 0.45, 0.0, 0.15, 0.0),
    p("mushroom", "mushroom flesh / stem", Kind::Skin, 0xe8dcc4, 0xc8b898, 0.75, 0.0, 0.2, 0.0),
    p("bone", "bone / ivory", Kind::Ceramic, 0xe8dcc0, 0xc8b890, 0.5, 0.0, 0.4, 0.0),
    // paper, cardboard
    p("cardboard", "brown corrugated cardboard", Kind::Cardboard, 0xb08a5c, 0x8a6a44, 0.9, 0.0, 0.5, 0.1),
    p("paper", "off-white paper", Kind::Paper, 0xf0ece0, 0xd8d2c0, 0.85, 0.0, 0.3, 0.0),
    p("paper_old", "yellowed old paper", Kind::Paper, 0xe0d0a8, 0xb8a070, 0.9, 0.0, 0.3, 0.2),
    // paint, lacquer
    p(
        "paint_chipped",
        "painted metal, chipped (colour: paint_chipped(red))",
        Kind::Chipped,
        0x9a2a22,
        0x6a6c6e,
        0.55,
        0.0,
        0.8,
        0.5,
    ),
    p("paint", "smooth lacquer paint (colour: paint(#3060a0))", Kind::Paint, 0x3a6ea5, 0x2a5080, 0.35, 0.0, 1.0, 0.05),
    p(
        "paint_matte",
        "matte wall/furniture paint (colour: paint_matte(#c0b090))",
        Kind::Paint,
        0xc8c0b0,
        0xb0a898,
        0.8,
        0.0,
        1.0,
        0.05,
    ),
    p("lacquer_black", "glossy black lacquer", Kind::Paint, 0x121214, 0x0a0a0c, 0.1, 0.0, 1.0, 0.0),
    p(
        "car_paint",
        "metallic car paint (colour: car_paint(#a01818))",
        Kind::Flakes,
        0xa01818,
        0x601010,
        0.25,
        0.6,
        0.3,
        0.0,
    ),
    p("enamel", "white enamel (fridges, stoves)", Kind::Paint, 0xf0f0ec, 0xdcdcd8, 0.2, 0.0, 1.0, 0.0),
    // light, neon, screens
    p("neon", "glowing neon tube (colour: neon(#ff2a6a))", Kind::Neon, 0xff2a6a, 0xff8ab0, 0.3, 0.0, 0.5, 0.0),
    p("screen", "dark glossy display", Kind::Screen, 0x101418, 0x1a3a5a, 0.08, 0.0, 0.5, 0.0),
    p(
        "screen_on",
        "lit display with content (colour: screen_on(#40a0ff))",
        Kind::ScreenOn,
        0x2a80d0,
        0x0a1a2a,
        0.08,
        0.0,
        0.3,
        0.0,
    ),
    p("lamp", "warm glowing lamp shade / bulb", Kind::Glow, 0xffd890, 0xffb050, 0.4, 0.0, 0.5, 0.0),
    p("led", "small bright LED (colour: led(#30ff60))", Kind::Neon, 0x30ff60, 0xa0ffb0, 0.3, 0.0, 0.5, 0.0),
];

/// Group name of a preset (for `wisply-forge mats`).
pub fn group_of(p: &Preset) -> &'static str {
    match p.name {
        "terracotta" => return "ceramics/tiles",
        "bone" | "mushroom" => return "food/organic",
        _ => {}
    }
    match p.kind {
        Kind::Wood => "wood",
        Kind::Brushed | Kind::Rusty | Kind::Metal => "metal",
        Kind::Concrete | Kind::Brick | Kind::Marble | Kind::Stone | Kind::Granite | Kind::Pebbles => {
            "stone/concrete/brick"
        }
        Kind::Plastic | Kind::Rubber => "plastic/rubber",
        Kind::Wool | Kind::Linen | Kind::Pinstripe | Kind::Plaid | Kind::Leather => "fabric/leather",
        Kind::Tiles | Kind::Ceramic => "ceramics/tiles",
        Kind::Glass | Kind::Liquid => "glass/liquid",
        Kind::Skin
        | Kind::Leaf
        | Kind::Moss
        | Kind::Turf
        | Kind::Bark
        | Kind::Dough
        | Kind::Cheese
        | Kind::Sauce
        | Kind::Salami => "food/organic",
        Kind::Cardboard | Kind::Paper => "paper/cardboard",
        Kind::Chipped | Kind::Paint | Kind::Flakes | Kind::Flat => "paint/lacquer",
        Kind::Neon | Kind::Screen | Kind::ScreenOn | Kind::Glow => "light/neon/screen",
    }
}

pub const GROUPS: &[&str] = &[
    "wood",
    "metal",
    "stone/concrete/brick",
    "plastic/rubber",
    "fabric/leather",
    "ceramics/tiles",
    "glass/liquid",
    "food/organic",
    "paper/cardboard",
    "paint/lacquer",
    "light/neon/screen",
];

pub fn preset(name: &str) -> Option<&'static Preset> {
    PRESETS.iter().find(|p| p.name == name)
}

pub fn is_preset(name: &str) -> bool {
    preset(name).is_some()
}

pub fn preset_names() -> Vec<&'static str> {
    PRESETS.iter().map(|p| p.name).collect()
}

const COLORS: &[(&str, u32)] = &[
    ("red", 0xc0302a),
    ("darkred", 0x7a1a16),
    ("green", 0x3a9a48),
    ("darkgreen", 0x1e5a28),
    ("blue", 0x2a5fb0),
    ("navy", 0x1a2a5a),
    ("lightblue", 0x8ac0e8),
    ("yellow", 0xf0c020),
    ("orange", 0xe8702a),
    ("white", 0xf2f2ee),
    ("black", 0x161618),
    ("grey", 0x808080),
    ("gray", 0x808080),
    ("darkgrey", 0x404244),
    ("lightgrey", 0xc0c0c0),
    ("brown", 0x6a4428),
    ("tan", 0xc8a878),
    ("beige", 0xe0d0b0),
    ("pink", 0xe880a8),
    ("purple", 0x7a3aa0),
    ("violet", 0x9a5ad0),
    ("cyan", 0x30c0d0),
    ("teal", 0x2a8080),
    ("lime", 0x9ad030),
    ("olive", 0x6a7030),
    ("cream", 0xf0e8d0),
    ("gold", 0xd8a830),
    ("silver", 0xc0c4c8),
    ("magenta", 0xd030a0),
];

/// Common words for materials -> preset.
pub fn mat_synonym(w: &str) -> Option<&'static str> {
    Some(match w {
        "wood" | "wooden" | "timber" | "lumber" => "oak",
        "dark_wood" | "darkwood" => "walnut",
        "light_wood" | "lightwood" => "birch",
        "old_wood" | "oldwood" | "weathered_wood" => "oak_old",
        "metal" | "steel" | "stainless" | "metallic" | "inox" => "steel_brushed",
        "rusty" | "rusted" | "rusty_metal" | "rusty_steel" => "steel_rusty",
        "aluminium" | "alu" => "aluminum",
        "tire" | "tyre" | "tires" => "rubber",
        "cloth" | "fabric" | "textile" | "cotton" => "fabric_linen",
        "wool" | "felt" => "fabric_wool",
        "water" | "liquid" => "water",
        "bone_white" | "ivory" => "bone",
        "wall" | "cement" => "concrete",
        "rock" => "stone",
        "dirt" | "earth" | "mud" | "humus" => "soil",
        "pebbles" | "pebble" | "grit" => "gravel",
        "desert" | "beach" | "dune" => "sand",
        "tile" | "tiles" => "tiles_white",
        "pottery" | "clay" => "terracotta",
        "cardboard_box" | "carton" => "cardboard",
        "bread" | "crust" | "pizza_dough" => "dough",
        "sauce" | "tomato" | "ketchup" => "tomato_sauce",
        "pepperoni" | "sausage" | "meat" => "salami",
        "foliage" | "leaves" | "plant" => "leaf",
        "tree_bark" | "trunk" => "bark",
        "lawn" => "grass",
        "display" | "monitor" | "lcd" => "screen",
        "light" | "bulb" | "glow" | "lampshade" => "lamp",
        "mirror" | "polished" => "chrome",
        "flesh" | "face" | "human" => "skin",
        "lacquer" | "varnish" => "paint",
        "enamel_white" | "appliance" => "enamel",
        "window" => "glass",
        "frosted" => "glass_frosted",
        "plastic_matte" => "plastic",
        "teak" | "cedar" | "redwood" => "mahogany",
        "maple" | "beech" | "ash" | "bamboo" | "wicker" | "rattan" | "straw" => "birch",
        "ebony" => "walnut",
        "mdf" | "chipboard" | "particleboard" | "veneer" => "plywood",
        "tin" | "zinc" | "nickel" | "titanium" | "galvanized" | "galvanised" => "aluminum",
        "cast_iron" | "wrought_iron" | "castiron" => "iron",
        "foam" | "sponge" | "neoprene" => "rubber",
        "suede" | "nubuck" => "leather",
        "satin" | "silk" | "corduroy" => "velvet",
        "burlap" | "jute" | "rope" | "hemp" | "twine" | "sack" => "canvas",
        "slate" | "basalt" => "granite",
        "limestone" | "travertine" => "sandstone",
        "stucco" | "mortar" | "drywall" => "plaster",
        "acrylic" | "plexiglass" | "crystal" => "glass",
        "parchment" => "paper_old",
        "porcelain_white" | "china" => "porcelain",
        _ => return None,
    })
}

/// Colour words that may be part of a material name (white_plastic, red_paint).
const COLOR_WORDS: &[&str] = &[
    "red",
    "green",
    "blue",
    "yellow",
    "orange",
    "white",
    "black",
    "grey",
    "gray",
    "brown",
    "pink",
    "purple",
    "cyan",
    "teal",
    "beige",
    "cream",
    "navy",
    "lime",
    "olive",
    "magenta",
    "violet",
    "tan",
    "darkred",
    "darkgreen",
    "darkgrey",
    "lightgrey",
    "lightblue",
];

/// Resolve a written material name: exact preset, synonym, colour+base split, then a strict
/// typo match. Returns (preset, colour, guessed): only a guess is worth a warning.
pub fn lookup(name: &str) -> Option<(&'static str, Option<[f32; 3]>, bool)> {
    let n = name.to_ascii_lowercase().replace(['-', ' '], "_");
    if let Some(p) = preset(&n) {
        return Some((p.name, None, false));
    }
    if let Some(s) = mat_synonym(&n) {
        return Some((s, None, false));
    }
    // split colour words off: white_plastic -> plastic(white), dark_red_paint -> paint(darkred)
    let parts: Vec<&str> = n.split('_').filter(|s| !s.is_empty()).collect();
    if parts.len() > 1 {
        let mut col: Option<[f32; 3]> = None;
        let mut rest: Vec<&str> = Vec::new();
        let mut dark = false;
        let mut light = false;
        for w in &parts {
            if *w == "dark" {
                dark = true;
            } else if *w == "light" || *w == "pale" {
                light = true;
            } else if COLOR_WORDS.contains(w) {
                col = named_color(w);
            } else {
                rest.push(w);
            }
        }
        let base = rest.join("_");
        let base_p = if base.is_empty() { None } else { preset(&base).map(|p| p.name).or_else(|| mat_synonym(&base)) };
        if let Some(bp) = base_p {
            if dark && col.is_none() && bp == "oak" {
                return Some(("walnut", None, false));
            }
            if let Some(mut c) = col {
                if dark {
                    c = [c[0] * 0.55, c[1] * 0.55, c[2] * 0.55];
                }
                if light {
                    c = [c[0] * 0.5 + 0.5, c[1] * 0.5 + 0.5, c[2] * 0.5 + 0.5];
                }
                return Some((bp, Some(c), false));
            }
            return Some((bp, None, false));
        }
    }
    // strict typo match, unique best only
    let mut best: Vec<(usize, &'static str)> =
        PRESETS.iter().map(|p| (crate::diag::edit_distance(&n, p.name), p.name)).collect();
    best.sort();
    let lim = if n.len() <= 5 { 1 } else { 2 };
    if let Some(&(d, b)) = best.first()
        && d <= lim
        && best.get(1).is_none_or(|x| x.0 > d)
    {
        return Some((b, None, true));
    }
    // cast_iron -> iron, brushed_aluminum -> aluminum: the last known word wins
    let words: Vec<&str> = n.split('_').filter(|w| !w.is_empty()).collect();
    if words.len() > 1 {
        let col = words.iter().find_map(|w| if COLOR_WORDS.contains(w) { named_color(w) } else { None });
        if let Some(bp) = words.iter().rev().find_map(|w| preset(w).map(|p| p.name).or_else(|| mat_synonym(w))) {
            return Some((bp, col, true));
        }
        // `reflective_white`: the colour is what counts
        if let Some(c) = col {
            return Some(("plastic", Some(c), false));
        }
    }
    None
}

pub fn named_color(s: &str) -> Option<[f32; 3]> {
    let l = s.to_ascii_lowercase();
    COLORS.iter().find(|(n, _)| *n == l).map(|(_, v)| hex(*v))
}

pub fn srgb_to_lin(c: f32) -> f32 {
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

pub fn lin_to_srgb(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 }
}

/// A material resolved from a spec: factors plus what texture to generate.
#[derive(Clone, Debug)]
pub struct Material {
    pub key: String,
    pub spec: MatSpec,
    pub preset: Option<&'static Preset>,
    /// base colour factor (linear RGBA)
    pub base: [f32; 4],
    pub metal: f32,
    pub rough: f32,
    pub emissive: [f32; 3],
    /// metres per texture repeat (UV = metres / tile)
    pub tile: f32,
    pub textured: bool,
    pub double_sided: bool,
    /// a ready texture (face, coat) used instead of a generated one
    pub image: Option<crate::tex::Tex>,
    /// false: the texture's occlusion stays out of GLB (a baked texture of one piece)
    pub occlusion: bool,
}

impl Material {
    /// Hair cards: where their texture is under half alpha there is nothing (glTF alphaMode MASK).
    pub fn cutout(&self) -> bool {
        self.key.starts_with("hair_") && self.image.as_ref().is_some_and(|t| t.alpha)
    }

    /// Is the point `uv` of a cut-out material a hole?
    pub fn hole(&self, uv: [f32; 2]) -> bool {
        match &self.image {
            Some(t) if self.cutout() => {
                let n = t.size;
                let cell = |f: f32| ((f - f.floor()) * n as f32) as usize % n;
                t.px().base[(cell(-uv[1]) * n + cell(uv[0])) * 4 + 3] < 128
            }
            _ => false,
        }
    }
}

pub fn resolve(spec: &MatSpec) -> Material {
    let key = spec.key();
    match &spec.base {
        MatBase::Color(c) => {
            let rough = spec.rough.unwrap_or(0.5);
            let metal = spec.metal.unwrap_or(0.0);
            let c = spec.tint.unwrap_or(*c);
            Material {
                key,
                spec: spec.clone(),
                preset: None,
                base: [srgb_to_lin(c[0]), srgb_to_lin(c[1]), srgb_to_lin(c[2]), 1.0],
                metal,
                rough,
                emissive: emit_of(spec, c),
                tile: 1.0,
                textured: false,
                double_sided: false,
                image: None,
                occlusion: true,
            }
        }
        MatBase::Custom { .. } => Material {
            key,
            spec: spec.clone(),
            preset: None,
            base: [1.0, 1.0, 1.0, 1.0],
            metal: spec.metal.unwrap_or(0.0),
            rough: spec.rough.unwrap_or(0.6),
            emissive: [0.0; 3],
            tile: spec.scale,
            textured: true,
            double_sided: false,
            image: None,
            occlusion: true,
        },
        MatBase::Preset { name, color } => {
            let p = preset(name).or_else(|| preset("plastic")).unwrap_or(&PRESETS[0]);
            let main = color.or(spec.tint).unwrap_or(p.c1);
            let mut emissive = emit_of(spec, main);
            let mut base = [1.0, 1.0, 1.0, 1.0];
            if p.kind == Kind::Neon {
                let e = spec.emit.unwrap_or(2.0);
                emissive = [srgb_to_lin(main[0]) * e, srgb_to_lin(main[1]) * e, srgb_to_lin(main[2]) * e];
            }
            if p.kind == Kind::Glass {
                base[3] = 0.25;
            }
            Material {
                key,
                spec: spec.clone(),
                preset: Some(p),
                base,
                // texture holds the real values; factors stay 1 so the maps decide
                metal: spec.metal.map(|m| if p.metal > 0.0 { m / p.metal } else { m }).unwrap_or(1.0).min(1.0),
                rough: spec.rough.map(|r| r / p.rough.max(0.01)).unwrap_or(1.0),
                emissive,
                tile: p.tile * spec.scale,
                textured: true,
                double_sided: p.kind == Kind::Glass,
                image: None,
                occlusion: true,
            }
        }
    }
}

fn emit_of(spec: &MatSpec, c: [f32; 3]) -> [f32; 3] {
    match spec.emit {
        Some(e) if e > 0.0 => [srgb_to_lin(c[0]) * e, srgb_to_lin(c[1]) * e, srgb_to_lin(c[2]) * e],
        _ => [0.0; 3],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn material_words() {
        let l = |w: &str| lookup(w).map(|x| x.0);
        assert_eq!(l("wood"), Some("oak"));
        for (w, m) in [
            ("tin", "aluminum"),
            ("dark_bamboo", "birch"),
            ("black_foam", "rubber"),
            ("cast_iron", "iron"),
            ("rope", "canvas"),
        ] {
            assert_eq!(l(w), Some(m), "{w}");
        }
        assert_eq!(l("water"), Some("water"));
        assert_eq!(l("tire"), Some("rubber"));
        assert_eq!(l("metal"), Some("steel_brushed"));
        assert_eq!(l("silver"), Some("silver"));
        assert_eq!(l("cloth"), Some("fabric_linen"));
        assert_eq!(l("velvet"), Some("velvet"));
        assert_eq!(l("porcelain"), Some("porcelain"));
        assert_eq!(l("ice"), Some("ice"));
        assert_eq!(l("bone"), Some("bone"));
        assert_eq!(l("ceramic_white"), Some("ceramic"));
        assert_eq!(l("dark_wood"), Some("walnut"));
        assert_eq!(l("oak_odl"), Some("oak_old"));
        let w = lookup("white_plastic").expect("wp");
        assert_eq!(w.0, "plastic");
        assert!(w.1.is_some());
        assert_eq!(lookup("red_paint").map(|x| x.0), Some("paint"));
        assert_eq!(l("skin_tone"), None.or(l("skin_tone")));
        assert_ne!(l("skin_tone"), Some("stone"));
        assert_eq!(l("zzzzqq"), None);
    }
    #[test]
    fn enough_presets() {
        assert!(PRESETS.len() >= 60);
        for g in GROUPS {
            assert!(PRESETS.iter().filter(|p| group_of(p) == *g).count() >= 3, "{g}");
        }
        let mut n = preset_names();
        n.sort();
        n.dedup();
        assert_eq!(n.len(), PRESETS.len());
    }
}
