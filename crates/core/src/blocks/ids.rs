//! Номера блоков и плиток. Файл сделан скриптом golden/gen-ids.mjs из таблиц игры на JavaScript — руками не править.
//! Порядок менять нельзя: номера лежат в сообщениях сети, новое — только в конец.

use super::Id;

pub const AIR: Id = 0;
pub const GRASS: Id = 1;
pub const DIRT: Id = 2;
pub const STONE: Id = 3;
pub const SAND: Id = 4;
pub const GRAVEL: Id = 5;
pub const CACTUS: Id = 6;
pub const LOG: Id = 7;
pub const LEAVES: Id = 8;
pub const PLANKS: Id = 9;
pub const GLASS: Id = 10;
pub const WATER: Id = 11;
pub const BEDROCK: Id = 12;
pub const WOOL: Id = 13;
pub const SPRING_WATER: Id = 14;
pub const CAMPFIRE: Id = 15;
pub const CAMPFIRE_LIT: Id = 16;
pub const COAL_ORE: Id = 17;
pub const MOSSY_STONE: Id = 18;
pub const WATER_FLOW_1: Id = 19;
pub const WATER_FLOW_2: Id = 20;
pub const WATER_FLOW_3: Id = 21;
pub const WATER_FLOW_4: Id = 22;
pub const WATER_FLOW_5: Id = 23;
pub const WATER_FLOW_6: Id = 24;
pub const WATER_FLOW_7: Id = 25;
pub const CAMPFIRE_WET: Id = 26;
pub const WORKBENCH: Id = 27;
pub const FURNACE: Id = 28;
pub const CHEST: Id = 29;
pub const DOOR: Id = 30;
pub const DOOR_1_0: Id = 31;
pub const DOOR_2_0: Id = 32;
pub const DOOR_3_0: Id = 33;
pub const DOOR_4_0: Id = 34;
pub const DOOR_5_0: Id = 35;
pub const DOOR_6_0: Id = 36;
pub const DOOR_7_0: Id = 37;
pub const BED: Id = 38;
pub const BED_1_0: Id = 39;
pub const GATE: Id = 40;
pub const GATE_1_0: Id = 41;
pub const GATE_2_0: Id = 42;
pub const WOOD_SLAB: Id = 43;
pub const WOOD_SLAB_2_0: Id = 44;
pub const WOOD_SLAB_4_0: Id = 45;
pub const WOOD_STAIRS: Id = 46;
pub const WOOD_STAIRS_2_0: Id = 47;
pub const WOOD_STAIRS_4_0: Id = 48;
pub const WOOD_STAIRS_6_0: Id = 49;
pub const WOOD_STAIRS_8_0: Id = 50;
pub const WOOD_SLAB_1_0: Id = 51;
pub const WOOD_SLAB_3_0: Id = 52;
pub const WOOD_SLAB_5_0: Id = 53;
pub const WOOD_STAIRS_1_0: Id = 54;
pub const WOOD_STAIRS_3_0: Id = 55;
pub const WOOD_STAIRS_5_0: Id = 56;
pub const WOOD_STAIRS_7_0: Id = 57;
pub const WOOD_STAIRS_9_0: Id = 58;
pub const STONE_SLAB: Id = 59;
pub const STONE_SLAB_2_0: Id = 60;
pub const STONE_SLAB_4_0: Id = 61;
pub const STONE_STAIRS: Id = 62;
pub const STONE_STAIRS_2_0: Id = 63;
pub const STONE_STAIRS_4_0: Id = 64;
pub const STONE_STAIRS_6_0: Id = 65;
pub const STONE_STAIRS_8_0: Id = 66;
pub const STONE_SLAB_1_0: Id = 67;
pub const STONE_SLAB_3_0: Id = 68;
pub const STONE_SLAB_5_0: Id = 69;
pub const STONE_STAIRS_1_0: Id = 70;
pub const STONE_STAIRS_3_0: Id = 71;
pub const STONE_STAIRS_5_0: Id = 72;
pub const STONE_STAIRS_7_0: Id = 73;
pub const STONE_STAIRS_9_0: Id = 74;
pub const CHEST_0_1: Id = 75;
pub const DOOR_0_1: Id = 76;
pub const DOOR_1_1: Id = 77;
pub const DOOR_2_1: Id = 78;
pub const DOOR_3_1: Id = 79;
pub const DOOR_4_1: Id = 80;
pub const DOOR_5_1: Id = 81;
pub const DOOR_6_1: Id = 82;
pub const DOOR_7_1: Id = 83;
pub const BED_0_1: Id = 84;
pub const BED_1_1: Id = 85;
pub const GATE_0_1: Id = 86;
pub const GATE_1_1: Id = 87;
pub const GATE_2_1: Id = 88;
pub const WOOD_STAIRS_0_1: Id = 89;
pub const WOOD_STAIRS_2_1: Id = 90;
pub const WOOD_STAIRS_4_1: Id = 91;
pub const WOOD_STAIRS_6_1: Id = 92;
pub const WOOD_STAIRS_8_1: Id = 93;
pub const WOOD_STAIRS_1_1: Id = 94;
pub const WOOD_STAIRS_3_1: Id = 95;
pub const WOOD_STAIRS_5_1: Id = 96;
pub const WOOD_STAIRS_7_1: Id = 97;
pub const WOOD_STAIRS_9_1: Id = 98;
pub const STONE_STAIRS_0_1: Id = 99;
pub const STONE_STAIRS_2_1: Id = 100;
pub const STONE_STAIRS_4_1: Id = 101;
pub const STONE_STAIRS_6_1: Id = 102;
pub const STONE_STAIRS_8_1: Id = 103;
pub const STONE_STAIRS_1_1: Id = 104;
pub const STONE_STAIRS_3_1: Id = 105;
pub const STONE_STAIRS_5_1: Id = 106;
pub const STONE_STAIRS_7_1: Id = 107;
pub const STONE_STAIRS_9_1: Id = 108;
pub const CHEST_0_2: Id = 109;
pub const DOOR_0_2: Id = 110;
pub const DOOR_1_2: Id = 111;
pub const DOOR_2_2: Id = 112;
pub const DOOR_3_2: Id = 113;
pub const DOOR_4_2: Id = 114;
pub const DOOR_5_2: Id = 115;
pub const DOOR_6_2: Id = 116;
pub const DOOR_7_2: Id = 117;
pub const BED_0_2: Id = 118;
pub const BED_1_2: Id = 119;
pub const GATE_0_2: Id = 120;
pub const GATE_1_2: Id = 121;
pub const GATE_2_2: Id = 122;
pub const WOOD_STAIRS_0_2: Id = 123;
pub const WOOD_STAIRS_2_2: Id = 124;
pub const WOOD_STAIRS_4_2: Id = 125;
pub const WOOD_STAIRS_6_2: Id = 126;
pub const WOOD_STAIRS_8_2: Id = 127;
pub const WOOD_STAIRS_1_2: Id = 128;
pub const WOOD_STAIRS_3_2: Id = 129;
pub const WOOD_STAIRS_5_2: Id = 130;
pub const WOOD_STAIRS_7_2: Id = 131;
pub const WOOD_STAIRS_9_2: Id = 132;
pub const STONE_STAIRS_0_2: Id = 133;
pub const STONE_STAIRS_2_2: Id = 134;
pub const STONE_STAIRS_4_2: Id = 135;
pub const STONE_STAIRS_6_2: Id = 136;
pub const STONE_STAIRS_8_2: Id = 137;
pub const STONE_STAIRS_1_2: Id = 138;
pub const STONE_STAIRS_3_2: Id = 139;
pub const STONE_STAIRS_5_2: Id = 140;
pub const STONE_STAIRS_7_2: Id = 141;
pub const STONE_STAIRS_9_2: Id = 142;
pub const CHEST_0_3: Id = 143;
pub const DOOR_0_3: Id = 144;
pub const DOOR_1_3: Id = 145;
pub const DOOR_2_3: Id = 146;
pub const DOOR_3_3: Id = 147;
pub const DOOR_4_3: Id = 148;
pub const DOOR_5_3: Id = 149;
pub const DOOR_6_3: Id = 150;
pub const DOOR_7_3: Id = 151;
pub const BED_0_3: Id = 152;
pub const BED_1_3: Id = 153;
pub const GATE_0_3: Id = 154;
pub const GATE_1_3: Id = 155;
pub const GATE_2_3: Id = 156;
pub const WOOD_STAIRS_0_3: Id = 157;
pub const WOOD_STAIRS_2_3: Id = 158;
pub const WOOD_STAIRS_4_3: Id = 159;
pub const WOOD_STAIRS_6_3: Id = 160;
pub const WOOD_STAIRS_8_3: Id = 161;
pub const WOOD_STAIRS_1_3: Id = 162;
pub const WOOD_STAIRS_3_3: Id = 163;
pub const WOOD_STAIRS_5_3: Id = 164;
pub const WOOD_STAIRS_7_3: Id = 165;
pub const WOOD_STAIRS_9_3: Id = 166;
pub const STONE_STAIRS_0_3: Id = 167;
pub const STONE_STAIRS_2_3: Id = 168;
pub const STONE_STAIRS_4_3: Id = 169;
pub const STONE_STAIRS_6_3: Id = 170;
pub const STONE_STAIRS_8_3: Id = 171;
pub const STONE_STAIRS_1_3: Id = 172;
pub const STONE_STAIRS_3_3: Id = 173;
pub const STONE_STAIRS_5_3: Id = 174;
pub const STONE_STAIRS_7_3: Id = 175;
pub const STONE_STAIRS_9_3: Id = 176;
pub const FENCE: Id = 177;
pub const FENCE_1_0: Id = 178;
pub const FENCE_2_0: Id = 179;
pub const FENCE_3_0: Id = 180;
pub const FENCE_4_0: Id = 181;
pub const FENCE_5_0: Id = 182;
pub const FENCE_6_0: Id = 183;
pub const FENCE_7_0: Id = 184;
pub const FENCE_8_0: Id = 185;
pub const FENCE_9_0: Id = 186;
pub const FENCE_10_0: Id = 187;
pub const FENCE_11_0: Id = 188;
pub const FENCE_12_0: Id = 189;
pub const FENCE_13_0: Id = 190;
pub const FENCE_14_0: Id = 191;
pub const FENCE_15_0: Id = 192;
pub const TORCH: Id = 193;
pub const TORCH_1_0: Id = 194;
pub const TORCH_1_1: Id = 195;
pub const TORCH_1_2: Id = 196;
pub const TORCH_1_3: Id = 197;
pub const SOIL: Id = 198;
pub const SOIL_1: Id = 199;
pub const CROP_WHEAT: Id = 200;
pub const CROP_WHEAT_1: Id = 201;
pub const CROP_WHEAT_2: Id = 202;
pub const CROP_WHEAT_3: Id = 203;
pub const CROP_WHEAT_4: Id = 204;
pub const CROP_WHEAT_5: Id = 205;
pub const CROP_WHEAT_6: Id = 206;
pub const CROP_CARROT: Id = 207;
pub const CROP_CARROT_1: Id = 208;
pub const CROP_CARROT_2: Id = 209;
pub const CROP_CARROT_3: Id = 210;
pub const CROP_CARROT_4: Id = 211;
pub const CROP_POTATO: Id = 212;
pub const CROP_POTATO_1: Id = 213;
pub const CROP_POTATO_2: Id = 214;
pub const CROP_POTATO_3: Id = 215;
pub const CROP_POTATO_4: Id = 216;
pub const CROP_TOMATO: Id = 217;
pub const CROP_TOMATO_1: Id = 218;
pub const CROP_TOMATO_2: Id = 219;
pub const CROP_TOMATO_3: Id = 220;
pub const CROP_TOMATO_4: Id = 221;
pub const CROP_TOMATO_5: Id = 222;
pub const DAISY: Id = 223;
pub const POPPY: Id = 224;
pub const CORNFLOWER: Id = 225;
pub const SUNFLOWER: Id = 226;
pub const TALL_GRASS: Id = 227;
pub const FERN: Id = 228;
pub const BUSH: Id = 229;
pub const HAY: Id = 230;
pub const BARREL: Id = 231;
pub const COMPOSTER: Id = 232;
pub const COMPOSTER_1: Id = 233;
pub const COMPOSTER_2: Id = 234;
pub const COMPOSTER_3: Id = 235;
pub const COMPOSTER_4: Id = 236;
pub const TROUGH: Id = 237;
pub const TROUGH_1: Id = 238;
pub const TROUGH_2: Id = 239;
pub const TROUGH_3: Id = 240;
pub const TROUGH_4: Id = 241;
pub const POT: Id = 242;
pub const POT_1: Id = 243;
pub const POT_2: Id = 244;
pub const POT_3: Id = 245;
pub const POT_4: Id = 246;
pub const SCARECROW: Id = 247;
pub const SCARECROW_1: Id = 248;
pub const SCARECROW_2: Id = 249;
pub const SCARECROW_3: Id = 250;
pub const WATER_FALLING: Id = 251;
pub const LIMESTONE: Id = 252;
pub const GRANITE: Id = 253;
pub const SLATE: Id = 254;
pub const BASALT: Id = 255;
pub const CLAY: Id = 256;
pub const COPPER_ORE: Id = 257;
pub const IRON_ORE: Id = 258;
pub const GOLD_ORE: Id = 259;
pub const ABYSS_ORE: Id = 260;
pub const MAGMA: Id = 261;
pub const LAVA: Id = 262;
pub const LAVA_RUN: Id = 263;
pub const LAVA_THIN: Id = 264;
pub const FREE_1: Id = 265;
pub const FREE_2: Id = 266;
pub const ROOTS: Id = 267;
pub const RAIL: Id = 268;
pub const LANTERN: Id = 269;
pub const RAIL_X: Id = 270;
pub const WEB: Id = 271;
pub const PICK: Id = 272;
pub const LAVA_EDGE: Id = 273;
pub const LAVA_FALLING: Id = 274;
pub const OBSIDIAN: Id = 275;
pub const COBBLESTONE: Id = 276;
pub const ROOTS_UP: Id = 277;
pub const ROOTS_NORTH: Id = 278;
pub const ROOTS_EAST: Id = 279;
pub const ROOTS_SOUTH: Id = 280;
pub const ROOTS_WEST: Id = 281;
pub const ROOTED_DIRT: Id = 282;
pub const SNOWY_GRASS: Id = 283;
pub const SNOW: Id = 284;
pub const ICE: Id = 285;
pub const PODZOL: Id = 286;
pub const DRY_GRASS: Id = 287;
pub const BOG_GRASS: Id = 288;
pub const MUD: Id = 289;
pub const RED_SAND: Id = 290;
pub const CLAY_RED: Id = 291;
pub const CLAY_ORANGE: Id = 292;
pub const CLAY_PALE: Id = 293;
pub const BIRCH_LOG: Id = 294;
pub const SPRUCE_LOG: Id = 295;
pub const ACACIA_LOG: Id = 296;
pub const BIRCH_LEAVES: Id = 297;
pub const SPRUCE_LEAVES: Id = 298;
pub const SNOWY_LEAVES: Id = 299;
pub const ACACIA_LEAVES: Id = 300;
pub const WILLOW_LEAVES: Id = 301;
pub const STEPPE_GRASS: Id = 302;
pub const DEAD_BUSH: Id = 303;
pub const REEDS: Id = 304;
pub const LAVENDER: Id = 305;
pub const TULIP: Id = 306;
pub const FLY_AGARIC: Id = 307;
pub const LILY_PAD: Id = 308;
pub const POT_5: Id = 309;
pub const POT_6: Id = 310;
pub const DIAMOND_ORE: Id = 311;
pub const LOG_X: Id = 312;
pub const LOG_Z: Id = 313;
pub const BIRCH_LOG_X: Id = 314;
pub const BIRCH_LOG_Z: Id = 315;
pub const SPRUCE_LOG_X: Id = 316;
pub const SPRUCE_LOG_Z: Id = 317;
pub const ACACIA_LOG_X: Id = 318;
pub const ACACIA_LOG_Z: Id = 319;
pub const OAK_SAPLING: Id = 320;
pub const BIRCH_SAPLING: Id = 321;
pub const SPRUCE_SAPLING: Id = 322;
pub const ACACIA_SAPLING: Id = 323;
pub const WILLOW_SAPLING: Id = 324;
pub const BEAR_RUG: Id = 325;
pub const BEAR_RUG_1_0: Id = 326;
pub const BEAR_RUG_2_0: Id = 327;
pub const BEAR_RUG_3_0: Id = 328;
pub const BEAR_RUG_0_1: Id = 329;
pub const BEAR_RUG_1_1: Id = 330;
pub const BEAR_RUG_2_1: Id = 331;
pub const BEAR_RUG_3_1: Id = 332;
pub const BEAR_RUG_0_2: Id = 333;
pub const BEAR_RUG_1_2: Id = 334;
pub const BEAR_RUG_2_2: Id = 335;
pub const BEAR_RUG_3_2: Id = 336;
pub const BEAR_RUG_0_3: Id = 337;
pub const BEAR_RUG_1_3: Id = 338;
pub const BEAR_RUG_2_3: Id = 339;
pub const BEAR_RUG_3_3: Id = 340;

/// Плитки атласа
pub mod tile {
    pub const GRASS_TOP: u16 = 0;
    pub const GRASS_SIDE: u16 = 1;
    pub const DIRT: u16 = 2;
    pub const STONE: u16 = 3;
    pub const SAND: u16 = 4;
    pub const GRAVEL: u16 = 5;
    pub const CACTUS_SIDE: u16 = 6;
    pub const CACTUS_TOP: u16 = 7;
    pub const LOG_SIDE: u16 = 8;
    pub const LOG_TOP: u16 = 9;
    pub const LEAVES: u16 = 10;
    pub const PLANKS: u16 = 11;
    pub const GLASS: u16 = 12;
    pub const WATER: u16 = 13;
    pub const BEDROCK: u16 = 14;
    pub const WOOL: u16 = 15;
    pub const SPRING_WATER: u16 = 16;
    pub const CAMPFIRE_TOP: u16 = 17;
    pub const CAMPFIRE_SIDE: u16 = 18;
    pub const CAMPFIRE_LIT_TOP: u16 = 19;
    pub const CAMPFIRE_LIT_SIDE: u16 = 20;
    pub const COAL_ORE: u16 = 21;
    pub const MOSSY_STONE: u16 = 22;
    pub const CAMPFIRE_WET_TOP: u16 = 23;
    pub const CAMPFIRE_WET_SIDE: u16 = 24;
    pub const WORKBENCH_TOP: u16 = 25;
    pub const WORKBENCH_SIDE: u16 = 26;
    pub const FURNACE_FRONT: u16 = 27;
    pub const OAK: u16 = 28;
    pub const IRON: u16 = 29;
    pub const BRASS: u16 = 30;
    pub const QUILT: u16 = 31;
    pub const EMBER: u16 = 32;
    pub const FLAME: u16 = 33;
    pub const LOAM: u16 = 34;
    pub const MOIST: u16 = 35;
    pub const SOILWALL: u16 = 36;
    pub const WETWALL: u16 = 37;
    pub const HAYSIDE: u16 = 38;
    pub const HAYEND: u16 = 39;
    pub const TWINE: u16 = 40;
    pub const CASK: u16 = 41;
    pub const LID: u16 = 42;
    pub const BAND: u16 = 43;
    pub const TAP: u16 = 44;
    pub const SLATS: u16 = 45;
    pub const CEDAR: u16 = 46;
    pub const COMPOST: u16 = 47;
    pub const FEED: u16 = 48;
    pub const TERRACOTTA: u16 = 49;
    pub const GLAZE: u16 = 50;
    pub const HUMUS: u16 = 51;
    pub const POLE: u16 = 52;
    pub const SMOCK: u16 = 53;
    pub const SCARF: u16 = 54;
    pub const SACKING: u16 = 55;
    pub const STITCH: u16 = 56;
    pub const BRIM: u16 = 57;
    pub const CROWN: u16 = 58;
    pub const GRAIN: u16 = 59;
    pub const STEM: u16 = 60;
    pub const SPROUT: u16 = 61;
    pub const ROOT: u16 = 62;
    pub const TUBER: u16 = 63;
    pub const BERRY: u16 = 64;
    pub const PETAL: u16 = 65;
    pub const POPPYRED: u16 = 66;
    pub const BLUEPETAL: u16 = 67;
    pub const SUN: u16 = 68;
    pub const DISK: u16 = 69;
    pub const FROND: u16 = 70;
    pub const SHRUB: u16 = 71;
    pub const WILD: u16 = 72;
    pub const FRUIT: u16 = 73;
    pub const LIMESTONE: u16 = 74;
    pub const GRANITE: u16 = 75;
    pub const SLATE: u16 = 76;
    pub const BASALT: u16 = 77;
    pub const CLAY: u16 = 78;
    pub const COPPER_ORE: u16 = 79;
    pub const IRON_ORE: u16 = 80;
    pub const GOLD_ORE: u16 = 81;
    pub const ABYSS_ORE: u16 = 82;
    pub const MAGMA: u16 = 83;
    pub const LAVA: u16 = 84;
    pub const LAVA_RUN: u16 = 85;
    pub const LAVA_THIN: u16 = 86;
    pub const FREE_1: u16 = 87;
    pub const FREE_2: u16 = 88;
    pub const ROOTS: u16 = 89;
    pub const RAIL: u16 = 90;
    pub const LANTERN: u16 = 91;
    pub const RAIL_X: u16 = 92;
    pub const WEB: u16 = 93;
    pub const PICK: u16 = 94;
    pub const LAVA_EDGE: u16 = 95;
    pub const LAVA_FALLING: u16 = 96;
    pub const OBSIDIAN: u16 = 97;
    pub const COBBLESTONE: u16 = 98;
    pub const BLOOM_DAISY: u16 = 99;
    pub const POT_DAISY: u16 = 100;
    pub const BLOOM_POPPY: u16 = 101;
    pub const POT_POPPY: u16 = 102;
    pub const BLOOM_CORNFLOWER: u16 = 103;
    pub const POT_CORNFLOWER: u16 = 104;
    pub const BLOOM_SUNFLOWER: u16 = 105;
    pub const POT_SUNFLOWER: u16 = 106;
    pub const WILD_TUFT: u16 = 107;
    pub const WILD_RUSH: u16 = 108;
    pub const WILD_FOXTAIL: u16 = 109;
    pub const WILD_HEATHER: u16 = 110;
    pub const WILD_BUTTERCUP: u16 = 111;
    pub const WILD_FERN: u16 = 112;
    pub const WILD_BUSH: u16 = 113;
    pub const TWIG: u16 = 114;
    pub const MOSS: u16 = 115;
    pub const DOOR_OAK: u16 = 116;
    pub const BED_LINEN: u16 = 117;
    pub const BED_COVER: u16 = 118;
    pub const FENCE_SIDE: u16 = 119;
    pub const FENCE_TOP: u16 = 120;
    pub const CHEST_SIDE: u16 = 121;
    pub const CHEST_TOP: u16 = 122;
    pub const CHEST_TOP_TURNED: u16 = 123;
    pub const CHEST_INNER: u16 = 124;
    pub const CHEST_LOCK: u16 = 125;
    pub const LANTERN_TOP: u16 = 126;
    pub const CAMPFIRE_LOG: u16 = 127;
    pub const CAMPFIRE_END: u16 = 128;
    pub const CAMPFIRE_WET_LOG: u16 = 129;
    pub const CAMPFIRE_WET_END: u16 = 130;
    pub const ROOTED_DIRT: u16 = 131;
    pub const ROOTED_TOP: u16 = 132;
    pub const SNOW: u16 = 133;
    pub const SNOW_SIDE: u16 = 134;
    pub const ICE: u16 = 135;
    pub const PODZOL_TOP: u16 = 136;
    pub const PODZOL_SIDE: u16 = 137;
    pub const DRY_TOP: u16 = 138;
    pub const DRY_SIDE: u16 = 139;
    pub const BOG_TOP: u16 = 140;
    pub const BOG_SIDE: u16 = 141;
    pub const MUD: u16 = 142;
    pub const RED_SAND: u16 = 143;
    pub const CLAY_RED: u16 = 144;
    pub const CLAY_ORANGE: u16 = 145;
    pub const CLAY_PALE: u16 = 146;
    pub const BIRCH_SIDE: u16 = 147;
    pub const BIRCH_TOP: u16 = 148;
    pub const BIRCH_LEAVES: u16 = 149;
    pub const SPRUCE_SIDE: u16 = 150;
    pub const SPRUCE_TOP: u16 = 151;
    pub const SPRUCE_LEAVES: u16 = 152;
    pub const SNOW_LEAVES_TOP: u16 = 153;
    pub const SNOW_LEAVES_SIDE: u16 = 154;
    pub const ACACIA_SIDE: u16 = 155;
    pub const ACACIA_TOP: u16 = 156;
    pub const ACACIA_LEAVES: u16 = 157;
    pub const WILLOW_LEAVES: u16 = 158;
    pub const BLOOM_STEPPE_GRASS: u16 = 159;
    pub const DRY_TUFT: u16 = 160;
    pub const FROST_TUFT: u16 = 161;
    pub const SEDGE: u16 = 162;
    pub const BLOOM_DEAD_BUSH: u16 = 163;
    pub const BLOOM_REEDS: u16 = 164;
    pub const BLOOM_LAVENDER: u16 = 165;
    pub const BLOOM_TULIP: u16 = 166;
    pub const BLOOM_FLY_AGARIC: u16 = 167;
    pub const BLOOM_LILY_PAD: u16 = 168;
    pub const LILY_BLOOM: u16 = 169;
    pub const POT_LAVENDER: u16 = 170;
    pub const POT_TULIP: u16 = 171;
    pub const OAK_SPRAY: u16 = 172;
    pub const BIRCH_SPRAY: u16 = 173;
    pub const ACACIA_SPRAY: u16 = 174;
    pub const SAND_RIM_1_0: u16 = 175;
    pub const SAND_RIM_2_0: u16 = 176;
    pub const SAND_RIM_3_0: u16 = 177;
    pub const SAND_RIM_4_0: u16 = 178;
    pub const SAND_RIM_5_0: u16 = 179;
    pub const SAND_RIM_6_0: u16 = 180;
    pub const SAND_RIM_7_0: u16 = 181;
    pub const SAND_RIM_8_0: u16 = 182;
    pub const SAND_RIM_9_0: u16 = 183;
    pub const SAND_RIM_10_0: u16 = 184;
    pub const SAND_RIM_11_0: u16 = 185;
    pub const SAND_RIM_12_0: u16 = 186;
    pub const SAND_RIM_13_0: u16 = 187;
    pub const SAND_RIM_14_0: u16 = 188;
    pub const SAND_RIM_15_0: u16 = 189;
    pub const GRAVEL_RIM_0_1: u16 = 190;
    pub const GRAVEL_RIM_0_3: u16 = 191;
    pub const GRAVEL_RIM_0_5: u16 = 192;
    pub const GRAVEL_RIM_0_7: u16 = 193;
    pub const GRAVEL_RIM_0_10: u16 = 194;
    pub const GRAVEL_RIM_0_15: u16 = 195;
    pub const GRAVEL_RIM_1_0: u16 = 196;
    pub const GRAVEL_RIM_1_2: u16 = 197;
    pub const GRAVEL_RIM_1_4: u16 = 198;
    pub const GRAVEL_RIM_1_6: u16 = 199;
    pub const GRAVEL_RIM_1_8: u16 = 200;
    pub const GRAVEL_RIM_1_10: u16 = 201;
    pub const GRAVEL_RIM_1_12: u16 = 202;
    pub const GRAVEL_RIM_1_14: u16 = 203;
    pub const GRAVEL_RIM_3_0: u16 = 204;
    pub const GRAVEL_RIM_3_4: u16 = 205;
    pub const GRAVEL_RIM_3_8: u16 = 206;
    pub const GRAVEL_RIM_3_12: u16 = 207;
    pub const GRAVEL_RIM_5_0: u16 = 208;
    pub const GRAVEL_RIM_5_2: u16 = 209;
    pub const GRAVEL_RIM_5_10: u16 = 210;
    pub const GRAVEL_RIM_7_0: u16 = 211;
    pub const GRAVEL_RIM_7_8: u16 = 212;
    pub const GRAVEL_RIM_15_0: u16 = 213;
    pub const DIRT_RIM_1_0: u16 = 214;
    pub const DIRT_RIM_3_0: u16 = 215;
    pub const DIRT_RIM_5_0: u16 = 216;
    pub const DIRT_RIM_7_0: u16 = 217;
    pub const DIRT_RIM_15_0: u16 = 218;
    pub const SAND_CURVE_0_1: u16 = 219;
    pub const SAND_CURVE_0_2: u16 = 220;
    pub const SAND_CURVE_0_3: u16 = 221;
    pub const SAND_CURVE_0_4: u16 = 222;
    pub const SAND_CURVE_0_5: u16 = 223;
    pub const SAND_CURVE_0_6: u16 = 224;
    pub const SAND_CURVE_0_7: u16 = 225;
    pub const SAND_CURVE_0_8: u16 = 226;
    pub const SAND_CURVE_0_9: u16 = 227;
    pub const SAND_CURVE_0_10: u16 = 228;
    pub const SAND_CURVE_0_11: u16 = 229;
    pub const SAND_CURVE_0_12: u16 = 230;
    pub const SAND_CURVE_0_13: u16 = 231;
    pub const SAND_CURVE_0_14: u16 = 232;
    pub const SAND_CURVE_0_15: u16 = 233;
    pub const SAND_CURVE_1_2: u16 = 234;
    pub const SAND_CURVE_1_4: u16 = 235;
    pub const SAND_CURVE_1_6: u16 = 236;
    pub const SAND_CURVE_2_4: u16 = 237;
    pub const SAND_CURVE_2_8: u16 = 238;
    pub const SAND_CURVE_2_12: u16 = 239;
    pub const SAND_CURVE_3_4: u16 = 240;
    pub const SAND_CURVE_4_1: u16 = 241;
    pub const SAND_CURVE_4_8: u16 = 242;
    pub const SAND_CURVE_4_9: u16 = 243;
    pub const SAND_CURVE_6_8: u16 = 244;
    pub const SAND_CURVE_8_1: u16 = 245;
    pub const SAND_CURVE_8_2: u16 = 246;
    pub const SAND_CURVE_8_3: u16 = 247;
    pub const SAND_CURVE_9_2: u16 = 248;
    pub const SAND_CURVE_12_1: u16 = 249;
    pub const GRAVEL_CURVE_1: u16 = 250;
    pub const GRAVEL_CURVE_2: u16 = 251;
    pub const GRAVEL_CURVE_4: u16 = 252;
    pub const GRAVEL_CURVE_8: u16 = 253;
    pub const GRAVEL_CURVE_5: u16 = 254;
    pub const DIAMOND_ORE: u16 = 255;
    pub const BLOOM_OAK_SAPLING: u16 = 256;
    pub const BLOOM_BIRCH_SAPLING: u16 = 257;
    pub const BLOOM_SPRUCE_SAPLING: u16 = 258;
    pub const BLOOM_ACACIA_SAPLING: u16 = 259;
    pub const BLOOM_WILLOW_SAPLING: u16 = 260;
    pub const BEAR_RUG_HEAD: u16 = 261;
    pub const BEAR_RUG_HEAD_1: u16 = 262;
    pub const BEAR_RUG_HEAD_2: u16 = 263;
    pub const BEAR_RUG_HEAD_3: u16 = 264;
    pub const BEAR_RUG_TAIL: u16 = 265;
    pub const BEAR_RUG_TAIL_1: u16 = 266;
    pub const BEAR_RUG_TAIL_2: u16 = 267;
    pub const BEAR_RUG_TAIL_3: u16 = 268;
    pub const BEAR_RUG_FUR: u16 = 269;
    pub const BEAR_RUG_DARK: u16 = 270;
}

/// Имена плиток по порядку номеров
pub const TILE_NAMES: [&str; 271] = [
    "grass_top",
    "grass_side",
    "dirt",
    "stone",
    "sand",
    "gravel",
    "cactus_side",
    "cactus_top",
    "log_side",
    "log_top",
    "leaves",
    "planks",
    "glass",
    "water",
    "bedrock",
    "wool",
    "spring_water",
    "campfire_top",
    "campfire_side",
    "campfire_lit_top",
    "campfire_lit_side",
    "coal_ore",
    "mossy_stone",
    "campfire_wet_top",
    "campfire_wet_side",
    "workbench_top",
    "workbench_side",
    "furnace_front",
    "oak",
    "iron",
    "brass",
    "quilt",
    "ember",
    "flame",
    "loam",
    "moist",
    "soilWall",
    "wetWall",
    "haySide",
    "hayEnd",
    "twine",
    "cask",
    "lid",
    "band",
    "tap",
    "slats",
    "cedar",
    "compost",
    "feed",
    "terracotta",
    "glaze",
    "humus",
    "pole",
    "smock",
    "scarf",
    "sacking",
    "stitch",
    "brim",
    "crown",
    "grain",
    "stem",
    "sprout",
    "root",
    "tuber",
    "berry",
    "petal",
    "poppyRed",
    "bluepetal",
    "sun",
    "disk",
    "frond",
    "shrub",
    "wild",
    "fruit",
    "limestone",
    "granite",
    "slate",
    "basalt",
    "clay",
    "copper_ore",
    "iron_ore",
    "gold_ore",
    "abyss_ore",
    "magma",
    "lava",
    "lava_run",
    "lava_thin",
    "free_1",
    "free_2",
    "roots",
    "rail",
    "lantern",
    "rail_x",
    "web",
    "pick",
    "lava_edge",
    "lava_falling",
    "obsidian",
    "cobblestone",
    "bloom_daisy",
    "pot_daisy",
    "bloom_poppy",
    "pot_poppy",
    "bloom_cornflower",
    "pot_cornflower",
    "bloom_sunflower",
    "pot_sunflower",
    "wild_tuft",
    "wild_rush",
    "wild_foxtail",
    "wild_heather",
    "wild_buttercup",
    "wild_fern",
    "wild_bush",
    "twig",
    "moss",
    "door_oak",
    "bed_linen",
    "bed_cover",
    "fence_side",
    "fence_top",
    "chest_side",
    "chest_top",
    "chest_top_turned",
    "chest_inner",
    "chest_lock",
    "lantern_top",
    "campfire_log",
    "campfire_end",
    "campfire_wet_log",
    "campfire_wet_end",
    "rooted_dirt",
    "rooted_top",
    "snow",
    "snow_side",
    "ice",
    "podzol_top",
    "podzol_side",
    "dry_top",
    "dry_side",
    "bog_top",
    "bog_side",
    "mud",
    "red_sand",
    "clay_red",
    "clay_orange",
    "clay_pale",
    "birch_side",
    "birch_top",
    "birch_leaves",
    "spruce_side",
    "spruce_top",
    "spruce_leaves",
    "snow_leaves_top",
    "snow_leaves_side",
    "acacia_side",
    "acacia_top",
    "acacia_leaves",
    "willow_leaves",
    "bloom_steppe_grass",
    "dry_tuft",
    "frost_tuft",
    "sedge",
    "bloom_dead_bush",
    "bloom_reeds",
    "bloom_lavender",
    "bloom_tulip",
    "bloom_fly_agaric",
    "bloom_lily_pad",
    "lily_bloom",
    "pot_lavender",
    "pot_tulip",
    "oak_spray",
    "birch_spray",
    "acacia_spray",
    "sand_rim_1_0",
    "sand_rim_2_0",
    "sand_rim_3_0",
    "sand_rim_4_0",
    "sand_rim_5_0",
    "sand_rim_6_0",
    "sand_rim_7_0",
    "sand_rim_8_0",
    "sand_rim_9_0",
    "sand_rim_10_0",
    "sand_rim_11_0",
    "sand_rim_12_0",
    "sand_rim_13_0",
    "sand_rim_14_0",
    "sand_rim_15_0",
    "gravel_rim_0_1",
    "gravel_rim_0_3",
    "gravel_rim_0_5",
    "gravel_rim_0_7",
    "gravel_rim_0_10",
    "gravel_rim_0_15",
    "gravel_rim_1_0",
    "gravel_rim_1_2",
    "gravel_rim_1_4",
    "gravel_rim_1_6",
    "gravel_rim_1_8",
    "gravel_rim_1_10",
    "gravel_rim_1_12",
    "gravel_rim_1_14",
    "gravel_rim_3_0",
    "gravel_rim_3_4",
    "gravel_rim_3_8",
    "gravel_rim_3_12",
    "gravel_rim_5_0",
    "gravel_rim_5_2",
    "gravel_rim_5_10",
    "gravel_rim_7_0",
    "gravel_rim_7_8",
    "gravel_rim_15_0",
    "dirt_rim_1_0",
    "dirt_rim_3_0",
    "dirt_rim_5_0",
    "dirt_rim_7_0",
    "dirt_rim_15_0",
    "sand_curve_0_1",
    "sand_curve_0_2",
    "sand_curve_0_3",
    "sand_curve_0_4",
    "sand_curve_0_5",
    "sand_curve_0_6",
    "sand_curve_0_7",
    "sand_curve_0_8",
    "sand_curve_0_9",
    "sand_curve_0_10",
    "sand_curve_0_11",
    "sand_curve_0_12",
    "sand_curve_0_13",
    "sand_curve_0_14",
    "sand_curve_0_15",
    "sand_curve_1_2",
    "sand_curve_1_4",
    "sand_curve_1_6",
    "sand_curve_2_4",
    "sand_curve_2_8",
    "sand_curve_2_12",
    "sand_curve_3_4",
    "sand_curve_4_1",
    "sand_curve_4_8",
    "sand_curve_4_9",
    "sand_curve_6_8",
    "sand_curve_8_1",
    "sand_curve_8_2",
    "sand_curve_8_3",
    "sand_curve_9_2",
    "sand_curve_12_1",
    "gravel_curve_1",
    "gravel_curve_2",
    "gravel_curve_4",
    "gravel_curve_8",
    "gravel_curve_5",
    "diamond_ore",
    "bloom_oak_sapling",
    "bloom_birch_sapling",
    "bloom_spruce_sapling",
    "bloom_acacia_sapling",
    "bloom_willow_sapling",
    "bear_rug_head",
    "bear_rug_head_1",
    "bear_rug_head_2",
    "bear_rug_head_3",
    "bear_rug_tail",
    "bear_rug_tail_1",
    "bear_rug_tail_2",
    "bear_rug_tail_3",
    "bear_rug_fur",
    "bear_rug_dark",
];
