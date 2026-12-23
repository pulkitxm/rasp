/*! The raw token lexer, ported from the raw mode of `clang/lib/Lex/Lexer.cpp`, with the tables of
`clang/lib/Lex/UnicodeCharSets.h`, of LLVM 23.1.8.
Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
Translated to Rust and changed for rasp. */

use crate::encoding::in_ranges;
use crate::kinds::{Kind, LangOpts};
use crate::numbers::saturate;

static XID_START: [u32; 1408] = [
    0x0041, 0x005a, 0x0061, 0x007a, 0x00aa, 0x00aa, 0x00b5, 0x00b5, 0x00ba, 0x00ba, 0x00c0, 0x00d6,
    0x00d8, 0x00f6, 0x00f8, 0x02c1, 0x02c6, 0x02d1, 0x02e0, 0x02e4, 0x02ec, 0x02ec, 0x02ee, 0x02ee,
    0x0370, 0x0374, 0x0376, 0x0377, 0x037b, 0x037d, 0x037f, 0x037f, 0x0386, 0x0386, 0x0388, 0x038a,
    0x038c, 0x038c, 0x038e, 0x03a1, 0x03a3, 0x03f5, 0x03f7, 0x0481, 0x048a, 0x052f, 0x0531, 0x0556,
    0x0558, 0x0559, 0x0560, 0x0588, 0x058b, 0x058c, 0x05d0, 0x05ea, 0x05ef, 0x05f2, 0x0620, 0x064a,
    0x066e, 0x066f, 0x0671, 0x06d3, 0x06d5, 0x06d5, 0x06e5, 0x06e6, 0x06ee, 0x06ef, 0x06fa, 0x06fc,
    0x06ff, 0x06ff, 0x0710, 0x0710, 0x0712, 0x072f, 0x074d, 0x07a5, 0x07b1, 0x07b1, 0x07ca, 0x07ea,
    0x07f4, 0x07f5, 0x07fa, 0x07fa, 0x0800, 0x0815, 0x081a, 0x081a, 0x0824, 0x0824, 0x0828, 0x0828,
    0x0840, 0x0858, 0x0860, 0x086a, 0x0870, 0x0887, 0x0889, 0x088f, 0x08a0, 0x08c9, 0x0904, 0x0939,
    0x093d, 0x093d, 0x0950, 0x0950, 0x0958, 0x0961, 0x0971, 0x0980, 0x0985, 0x098c, 0x098f, 0x0990,
    0x0993, 0x09a8, 0x09aa, 0x09b0, 0x09b2, 0x09b2, 0x09b6, 0x09b9, 0x09bd, 0x09bd, 0x09ce, 0x09ce,
    0x09dc, 0x09dd, 0x09df, 0x09e1, 0x09f0, 0x09f1, 0x09fc, 0x09fc, 0x0a05, 0x0a0a, 0x0a0f, 0x0a10,
    0x0a13, 0x0a28, 0x0a2a, 0x0a30, 0x0a32, 0x0a33, 0x0a35, 0x0a36, 0x0a38, 0x0a39, 0x0a59, 0x0a5c,
    0x0a5e, 0x0a5e, 0x0a72, 0x0a74, 0x0a85, 0x0a8d, 0x0a8f, 0x0a91, 0x0a93, 0x0aa8, 0x0aaa, 0x0ab0,
    0x0ab2, 0x0ab3, 0x0ab5, 0x0ab9, 0x0abd, 0x0abd, 0x0ad0, 0x0ad0, 0x0ae0, 0x0ae1, 0x0af9, 0x0af9,
    0x0b05, 0x0b0c, 0x0b0f, 0x0b10, 0x0b13, 0x0b28, 0x0b2a, 0x0b30, 0x0b32, 0x0b33, 0x0b35, 0x0b39,
    0x0b3d, 0x0b3d, 0x0b5c, 0x0b5d, 0x0b5f, 0x0b61, 0x0b71, 0x0b71, 0x0b83, 0x0b83, 0x0b85, 0x0b8a,
    0x0b8e, 0x0b90, 0x0b92, 0x0b95, 0x0b99, 0x0b9a, 0x0b9c, 0x0b9c, 0x0b9e, 0x0b9f, 0x0ba3, 0x0ba4,
    0x0ba8, 0x0baa, 0x0bae, 0x0bb9, 0x0bd0, 0x0bd0, 0x0c05, 0x0c0c, 0x0c0e, 0x0c10, 0x0c12, 0x0c28,
    0x0c2a, 0x0c39, 0x0c3d, 0x0c3d, 0x0c58, 0x0c5a, 0x0c5c, 0x0c5d, 0x0c60, 0x0c61, 0x0c80, 0x0c80,
    0x0c85, 0x0c8c, 0x0c8e, 0x0c90, 0x0c92, 0x0ca8, 0x0caa, 0x0cb3, 0x0cb5, 0x0cb9, 0x0cbd, 0x0cbd,
    0x0cdc, 0x0cde, 0x0ce0, 0x0ce1, 0x0cf1, 0x0cf2, 0x0d04, 0x0d0c, 0x0d0e, 0x0d10, 0x0d12, 0x0d3a,
    0x0d3d, 0x0d3d, 0x0d4e, 0x0d4e, 0x0d54, 0x0d56, 0x0d5f, 0x0d61, 0x0d7a, 0x0d7f, 0x0d85, 0x0d96,
    0x0d9a, 0x0db1, 0x0db3, 0x0dbb, 0x0dbd, 0x0dbd, 0x0dc0, 0x0dc6, 0x0e01, 0x0e30, 0x0e32, 0x0e32,
    0x0e40, 0x0e46, 0x0e81, 0x0e82, 0x0e84, 0x0e84, 0x0e86, 0x0e8a, 0x0e8c, 0x0ea3, 0x0ea5, 0x0ea5,
    0x0ea7, 0x0eb0, 0x0eb2, 0x0eb2, 0x0ebd, 0x0ebd, 0x0ec0, 0x0ec4, 0x0ec6, 0x0ec6, 0x0edc, 0x0edf,
    0x0f00, 0x0f00, 0x0f40, 0x0f47, 0x0f49, 0x0f6c, 0x0f88, 0x0f8c, 0x1000, 0x102a, 0x103f, 0x103f,
    0x1050, 0x1055, 0x105a, 0x105d, 0x1061, 0x1061, 0x1065, 0x1066, 0x106e, 0x1070, 0x1075, 0x1081,
    0x108e, 0x108e, 0x10a0, 0x10c5, 0x10c7, 0x10c7, 0x10cd, 0x10cd, 0x10d0, 0x10fa, 0x10fc, 0x1248,
    0x124a, 0x124d, 0x1250, 0x1256, 0x1258, 0x1258, 0x125a, 0x125d, 0x1260, 0x1288, 0x128a, 0x128d,
    0x1290, 0x12b0, 0x12b2, 0x12b5, 0x12b8, 0x12be, 0x12c0, 0x12c0, 0x12c2, 0x12c5, 0x12c8, 0x12d6,
    0x12d8, 0x1310, 0x1312, 0x1315, 0x1318, 0x135a, 0x1380, 0x138f, 0x13a0, 0x13f5, 0x13f8, 0x13fd,
    0x1401, 0x166c, 0x166f, 0x167f, 0x1681, 0x169a, 0x16a0, 0x16ea, 0x16ee, 0x16f8, 0x1700, 0x1711,
    0x171f, 0x1731, 0x1740, 0x1751, 0x1760, 0x176c, 0x176e, 0x1770, 0x1780, 0x17b3, 0x17d7, 0x17d7,
    0x17dc, 0x17dc, 0x1820, 0x1878, 0x1880, 0x18a8, 0x18aa, 0x18aa, 0x18b0, 0x18f5, 0x1900, 0x191e,
    0x1950, 0x196d, 0x1970, 0x1974, 0x1980, 0x19ab, 0x19b0, 0x19c9, 0x1a00, 0x1a16, 0x1a20, 0x1a54,
    0x1aa7, 0x1aa7, 0x1b05, 0x1b33, 0x1b45, 0x1b4c, 0x1b83, 0x1ba0, 0x1bae, 0x1baf, 0x1bba, 0x1be5,
    0x1c00, 0x1c23, 0x1c4d, 0x1c4f, 0x1c5a, 0x1c7d, 0x1c80, 0x1c8a, 0x1c90, 0x1cba, 0x1cbd, 0x1cbf,
    0x1ce9, 0x1cec, 0x1cee, 0x1cf3, 0x1cf5, 0x1cf6, 0x1cfa, 0x1cfa, 0x1d00, 0x1dbf, 0x1e00, 0x1f15,
    0x1f18, 0x1f1d, 0x1f20, 0x1f45, 0x1f48, 0x1f4d, 0x1f50, 0x1f57, 0x1f59, 0x1f59, 0x1f5b, 0x1f5b,
    0x1f5d, 0x1f5d, 0x1f5f, 0x1f7d, 0x1f80, 0x1fb4, 0x1fb6, 0x1fbc, 0x1fbe, 0x1fbe, 0x1fc2, 0x1fc4,
    0x1fc6, 0x1fcc, 0x1fd0, 0x1fd3, 0x1fd6, 0x1fdb, 0x1fe0, 0x1fec, 0x1ff2, 0x1ff4, 0x1ff6, 0x1ffc,
    0x2071, 0x2071, 0x207f, 0x207f, 0x208f, 0x209f, 0x2102, 0x2102, 0x2107, 0x2107, 0x210a, 0x2113,
    0x2115, 0x2115, 0x2118, 0x211d, 0x2124, 0x2124, 0x2126, 0x2126, 0x2128, 0x2128, 0x212a, 0x2139,
    0x213c, 0x213f, 0x2145, 0x2149, 0x214e, 0x214e, 0x2160, 0x2188, 0x2c00, 0x2ce4, 0x2ceb, 0x2cee,
    0x2cf2, 0x2cf3, 0x2d00, 0x2d25, 0x2d27, 0x2d27, 0x2d2d, 0x2d2d, 0x2d30, 0x2d67, 0x2d6f, 0x2d6f,
    0x2d80, 0x2d96, 0x2da0, 0x2da6, 0x2da8, 0x2dae, 0x2db0, 0x2db6, 0x2db8, 0x2dbe, 0x2dc0, 0x2dc6,
    0x2dc8, 0x2dce, 0x2dd0, 0x2dd6, 0x2dd8, 0x2dde, 0x3005, 0x3007, 0x3021, 0x3029, 0x3031, 0x3035,
    0x3038, 0x303c, 0x3041, 0x3096, 0x309d, 0x309f, 0x30a1, 0x30fa, 0x30fc, 0x30ff, 0x3105, 0x312f,
    0x3131, 0x318e, 0x31a0, 0x31bf, 0x31f0, 0x31ff, 0x3400, 0x4dbf, 0x4e00, 0xa48c, 0xa4d0, 0xa4fd,
    0xa500, 0xa60c, 0xa610, 0xa61f, 0xa62a, 0xa62b, 0xa640, 0xa66e, 0xa67f, 0xa69d, 0xa6a0, 0xa6ef,
    0xa717, 0xa71f, 0xa722, 0xa788, 0xa78b, 0xa7dd, 0xa7e2, 0xa7e2, 0xa7f1, 0xa801, 0xa803, 0xa805,
    0xa807, 0xa80a, 0xa80c, 0xa822, 0xa840, 0xa873, 0xa882, 0xa8b3, 0xa8f2, 0xa8f7, 0xa8fb, 0xa8fb,
    0xa8fd, 0xa8fe, 0xa90a, 0xa925, 0xa930, 0xa946, 0xa960, 0xa97c, 0xa984, 0xa9b2, 0xa9cf, 0xa9cf,
    0xa9e0, 0xa9e4, 0xa9e6, 0xa9ef, 0xa9fa, 0xa9fe, 0xaa00, 0xaa28, 0xaa40, 0xaa42, 0xaa44, 0xaa4b,
    0xaa60, 0xaa76, 0xaa7a, 0xaa7a, 0xaa7e, 0xaaaf, 0xaab1, 0xaab1, 0xaab5, 0xaab6, 0xaab9, 0xaabd,
    0xaac0, 0xaac0, 0xaac2, 0xaac2, 0xaadb, 0xaadd, 0xaae0, 0xaaea, 0xaaf2, 0xaaf4, 0xab01, 0xab06,
    0xab09, 0xab0e, 0xab11, 0xab16, 0xab20, 0xab26, 0xab28, 0xab2e, 0xab30, 0xab5a, 0xab5c, 0xab69,
    0xab6c, 0xab6d, 0xab70, 0xabe2, 0xac00, 0xd7a3, 0xd7b0, 0xd7c6, 0xd7cb, 0xd7fb, 0xf900, 0xfa6d,
    0xfa70, 0xfad9, 0xfb00, 0xfb06, 0xfb13, 0xfb17, 0xfb1d, 0xfb1d, 0xfb1f, 0xfb28, 0xfb2a, 0xfb36,
    0xfb38, 0xfb3c, 0xfb3e, 0xfb3e, 0xfb40, 0xfb41, 0xfb43, 0xfb44, 0xfb46, 0xfbb1, 0xfbd3, 0xfc5d,
    0xfc64, 0xfd3d, 0xfd50, 0xfd8f, 0xfd92, 0xfdc7, 0xfdf0, 0xfdf9, 0xfe71, 0xfe71, 0xfe73, 0xfe73,
    0xfe77, 0xfe77, 0xfe79, 0xfe79, 0xfe7b, 0xfe7b, 0xfe7d, 0xfe7d, 0xfe7f, 0xfefc, 0xff21, 0xff3a,
    0xff41, 0xff5a, 0xff66, 0xff9d, 0xffa0, 0xffbe, 0xffc2, 0xffc7, 0xffca, 0xffcf, 0xffd2, 0xffd7,
    0xffda, 0xffdc, 0x10000, 0x1000b, 0x1000d, 0x10026, 0x10028, 0x1003a, 0x1003c, 0x1003d,
    0x1003f, 0x1004d, 0x10050, 0x1005d, 0x10080, 0x100fa, 0x10140, 0x10174, 0x10280, 0x1029c,
    0x102a0, 0x102d0, 0x10300, 0x1031f, 0x1032d, 0x1034a, 0x10350, 0x10375, 0x10380, 0x1039d,
    0x103a0, 0x103c3, 0x103c8, 0x103cf, 0x103d1, 0x103d5, 0x10400, 0x1049d, 0x104b0, 0x104d3,
    0x104d8, 0x104fb, 0x10500, 0x10527, 0x10530, 0x10563, 0x10570, 0x1057a, 0x1057c, 0x1058a,
    0x1058c, 0x10592, 0x10594, 0x10595, 0x10597, 0x105a1, 0x105a3, 0x105b1, 0x105b3, 0x105b9,
    0x105bb, 0x105bc, 0x105c0, 0x105f3, 0x10600, 0x10736, 0x10740, 0x10755, 0x10760, 0x10767,
    0x10780, 0x10785, 0x10787, 0x107b0, 0x107b2, 0x107bf, 0x10800, 0x10805, 0x10808, 0x10808,
    0x1080a, 0x10835, 0x10837, 0x10838, 0x1083c, 0x1083c, 0x1083f, 0x10855, 0x10860, 0x10876,
    0x10880, 0x1089e, 0x108e0, 0x108f2, 0x108f4, 0x108f5, 0x10900, 0x10915, 0x10920, 0x10939,
    0x10940, 0x10959, 0x10980, 0x109b7, 0x109be, 0x109bf, 0x10a00, 0x10a00, 0x10a10, 0x10a13,
    0x10a15, 0x10a17, 0x10a19, 0x10a35, 0x10a60, 0x10a7c, 0x10a80, 0x10a9c, 0x10ac0, 0x10ac7,
    0x10ac9, 0x10ae4, 0x10b00, 0x10b35, 0x10b40, 0x10b55, 0x10b60, 0x10b72, 0x10b80, 0x10b91,
    0x10c00, 0x10c48, 0x10c80, 0x10cb2, 0x10cc0, 0x10cf2, 0x10d00, 0x10d23, 0x10d4a, 0x10d65,
    0x10d6f, 0x10d85, 0x10e80, 0x10ea9, 0x10eb0, 0x10eb1, 0x10ec2, 0x10ec7, 0x10ed9, 0x10eee,
    0x10f00, 0x10f1c, 0x10f27, 0x10f27, 0x10f30, 0x10f45, 0x10f70, 0x10f81, 0x10fb0, 0x10fc4,
    0x10fe0, 0x10ff6, 0x11003, 0x11037, 0x11071, 0x11072, 0x11075, 0x11075, 0x11083, 0x110af,
    0x110d0, 0x110e8, 0x11103, 0x11126, 0x11144, 0x11144, 0x11147, 0x11147, 0x11150, 0x11172,
    0x11176, 0x11176, 0x11183, 0x111b2, 0x111c1, 0x111c4, 0x111da, 0x111da, 0x111dc, 0x111dc,
    0x11200, 0x11211, 0x11213, 0x1122b, 0x1123f, 0x11240, 0x11280, 0x11286, 0x11288, 0x11288,
    0x1128a, 0x1128d, 0x1128f, 0x1129d, 0x1129f, 0x112a8, 0x112b0, 0x112de, 0x11305, 0x1130c,
    0x1130f, 0x11310, 0x11313, 0x11328, 0x1132a, 0x11330, 0x11332, 0x11333, 0x11335, 0x11339,
    0x1133d, 0x1133d, 0x11350, 0x11350, 0x1135d, 0x11361, 0x11380, 0x11389, 0x1138b, 0x1138b,
    0x1138e, 0x1138e, 0x11390, 0x113b5, 0x113b7, 0x113b7, 0x113d1, 0x113d1, 0x113d3, 0x113d3,
    0x11400, 0x11434, 0x11447, 0x1144a, 0x1145f, 0x11461, 0x11480, 0x114af, 0x114c4, 0x114c5,
    0x114c7, 0x114c7, 0x11580, 0x115ae, 0x115d8, 0x115db, 0x11600, 0x1162f, 0x11644, 0x11644,
    0x11680, 0x116aa, 0x116b8, 0x116b8, 0x11700, 0x1171a, 0x11740, 0x11746, 0x11800, 0x1182b,
    0x118a0, 0x118df, 0x118ff, 0x11906, 0x11909, 0x11909, 0x1190c, 0x11913, 0x11915, 0x11916,
    0x11918, 0x1192f, 0x1193f, 0x1193f, 0x11941, 0x11941, 0x119a0, 0x119a7, 0x119aa, 0x119d0,
    0x119e1, 0x119e1, 0x119e3, 0x119e3, 0x11a00, 0x11a00, 0x11a0b, 0x11a32, 0x11a3a, 0x11a3a,
    0x11a50, 0x11a50, 0x11a5c, 0x11a89, 0x11a9d, 0x11a9d, 0x11ab0, 0x11af8, 0x11b0a, 0x11b0a,
    0x11bc0, 0x11be0, 0x11c00, 0x11c08, 0x11c0a, 0x11c2e, 0x11c40, 0x11c40, 0x11c72, 0x11c8f,
    0x11d00, 0x11d06, 0x11d08, 0x11d09, 0x11d0b, 0x11d30, 0x11d46, 0x11d46, 0x11d60, 0x11d65,
    0x11d67, 0x11d68, 0x11d6a, 0x11d89, 0x11d98, 0x11d98, 0x11db0, 0x11ddb, 0x11df1, 0x11df1,
    0x11ee0, 0x11ef2, 0x11f02, 0x11f02, 0x11f04, 0x11f10, 0x11f12, 0x11f33, 0x11fb0, 0x11fb0,
    0x12000, 0x12399, 0x12400, 0x1246f, 0x12475, 0x12543, 0x12550, 0x12686, 0x12f90, 0x12ff0,
    0x13000, 0x1342f, 0x13441, 0x13446, 0x13460, 0x143fa, 0x14400, 0x14646, 0x16100, 0x1611d,
    0x16800, 0x16a38, 0x16a40, 0x16a5e, 0x16a70, 0x16abe, 0x16ad0, 0x16aed, 0x16b00, 0x16b2f,
    0x16b40, 0x16b43, 0x16b63, 0x16b77, 0x16b7d, 0x16b8f, 0x16d40, 0x16d6c, 0x16d80, 0x16d97,
    0x16d99, 0x16d9c, 0x16e40, 0x16e7f, 0x16ea0, 0x16eb8, 0x16ebb, 0x16ed3, 0x16f00, 0x16f4a,
    0x16f50, 0x16f50, 0x16f93, 0x16f9f, 0x16fe0, 0x16fe1, 0x16fe3, 0x16fe3, 0x16ff2, 0x16ff6,
    0x17000, 0x18cda, 0x18cff, 0x18d20, 0x18d80, 0x18df2, 0x18e00, 0x19191, 0x191a0, 0x191d2,
    0x1aff0, 0x1aff3, 0x1aff5, 0x1affb, 0x1affd, 0x1affe, 0x1b000, 0x1b128, 0x1b132, 0x1b132,
    0x1b150, 0x1b152, 0x1b155, 0x1b155, 0x1b164, 0x1b168, 0x1b170, 0x1b2fb, 0x1bc00, 0x1bc6a,
    0x1bc70, 0x1bc7c, 0x1bc80, 0x1bc88, 0x1bc90, 0x1bc99, 0x1d400, 0x1d454, 0x1d456, 0x1d49c,
    0x1d49e, 0x1d49f, 0x1d4a2, 0x1d4a2, 0x1d4a5, 0x1d4a6, 0x1d4a9, 0x1d4ac, 0x1d4ae, 0x1d4b9,
    0x1d4bb, 0x1d4bb, 0x1d4bd, 0x1d4c3, 0x1d4c5, 0x1d505, 0x1d507, 0x1d50a, 0x1d50d, 0x1d514,
    0x1d516, 0x1d51c, 0x1d51e, 0x1d539, 0x1d53b, 0x1d53e, 0x1d540, 0x1d544, 0x1d546, 0x1d546,
    0x1d54a, 0x1d550, 0x1d552, 0x1d6a6, 0x1d6a8, 0x1d6c0, 0x1d6c2, 0x1d6da, 0x1d6dc, 0x1d6fa,
    0x1d6fc, 0x1d714, 0x1d716, 0x1d734, 0x1d736, 0x1d74e, 0x1d750, 0x1d76e, 0x1d770, 0x1d788,
    0x1d78a, 0x1d7a8, 0x1d7aa, 0x1d7c2, 0x1d7c4, 0x1d7cb, 0x1df00, 0x1df81, 0x1df90, 0x1df96,
    0x1dfcd, 0x1dfff, 0x1e030, 0x1e06d, 0x1e100, 0x1e12c, 0x1e137, 0x1e13d, 0x1e14e, 0x1e14e,
    0x1e290, 0x1e2ad, 0x1e2c0, 0x1e2eb, 0x1e4d0, 0x1e4eb, 0x1e5d0, 0x1e5ed, 0x1e5f0, 0x1e5f0,
    0x1e6c0, 0x1e6de, 0x1e6e0, 0x1e6e2, 0x1e6e4, 0x1e6e5, 0x1e6e7, 0x1e6ed, 0x1e6f0, 0x1e6f4,
    0x1e6fe, 0x1e6ff, 0x1e7e0, 0x1e7e6, 0x1e7e8, 0x1e7eb, 0x1e7ed, 0x1e7ee, 0x1e7f0, 0x1e7fe,
    0x1e800, 0x1e8c4, 0x1e900, 0x1e943, 0x1e94b, 0x1e94b, 0x1ee00, 0x1ee03, 0x1ee05, 0x1ee1f,
    0x1ee21, 0x1ee22, 0x1ee24, 0x1ee24, 0x1ee27, 0x1ee27, 0x1ee29, 0x1ee32, 0x1ee34, 0x1ee37,
    0x1ee39, 0x1ee39, 0x1ee3b, 0x1ee3b, 0x1ee42, 0x1ee42, 0x1ee47, 0x1ee47, 0x1ee49, 0x1ee49,
    0x1ee4b, 0x1ee4b, 0x1ee4d, 0x1ee4f, 0x1ee51, 0x1ee52, 0x1ee54, 0x1ee54, 0x1ee57, 0x1ee57,
    0x1ee59, 0x1ee59, 0x1ee5b, 0x1ee5b, 0x1ee5d, 0x1ee5d, 0x1ee5f, 0x1ee5f, 0x1ee61, 0x1ee62,
    0x1ee64, 0x1ee64, 0x1ee67, 0x1ee6a, 0x1ee6c, 0x1ee72, 0x1ee74, 0x1ee77, 0x1ee79, 0x1ee7c,
    0x1ee7e, 0x1ee7e, 0x1ee80, 0x1ee89, 0x1ee8b, 0x1ee9b, 0x1eea1, 0x1eea3, 0x1eea5, 0x1eea9,
    0x1eeab, 0x1eebb, 0x20000, 0x2a6df, 0x2a700, 0x2b81e, 0x2b820, 0x2cead, 0x2ceb0, 0x2ebe0,
    0x2ebf0, 0x2ee5d, 0x2f800, 0x2fa1d, 0x30000, 0x3134a, 0x31350, 0x33479, 0x3d000, 0x3fc3f,
];

static XID_CONTINUE: [u32; 820] = [
    0x0030, 0x0039, 0x005f, 0x005f, 0x00b7, 0x00b7, 0x0300, 0x036f, 0x0387, 0x0387, 0x0483, 0x0487,
    0x0591, 0x05bd, 0x05bf, 0x05bf, 0x05c1, 0x05c2, 0x05c4, 0x05c5, 0x05c7, 0x05c9, 0x0610, 0x061a,
    0x064b, 0x0669, 0x0670, 0x0670, 0x06d6, 0x06dc, 0x06df, 0x06e4, 0x06e7, 0x06e8, 0x06ea, 0x06ed,
    0x06f0, 0x06f9, 0x0711, 0x0711, 0x0730, 0x074a, 0x07a6, 0x07b0, 0x07c0, 0x07c9, 0x07eb, 0x07f3,
    0x07fd, 0x07fd, 0x0816, 0x0819, 0x081b, 0x0823, 0x0825, 0x0827, 0x0829, 0x082d, 0x0859, 0x085b,
    0x0897, 0x089f, 0x08ca, 0x08e1, 0x08e3, 0x0903, 0x093a, 0x093c, 0x093e, 0x094f, 0x0951, 0x0957,
    0x0962, 0x0963, 0x0966, 0x096f, 0x0981, 0x0983, 0x09bc, 0x09bc, 0x09be, 0x09c4, 0x09c7, 0x09c8,
    0x09cb, 0x09cd, 0x09d7, 0x09d7, 0x09e2, 0x09e3, 0x09e6, 0x09ef, 0x09fe, 0x09fe, 0x0a01, 0x0a03,
    0x0a3c, 0x0a3c, 0x0a3e, 0x0a42, 0x0a47, 0x0a48, 0x0a4b, 0x0a4d, 0x0a51, 0x0a51, 0x0a66, 0x0a71,
    0x0a75, 0x0a75, 0x0a81, 0x0a83, 0x0abc, 0x0abc, 0x0abe, 0x0ac5, 0x0ac7, 0x0ac9, 0x0acb, 0x0acd,
    0x0ae2, 0x0ae3, 0x0ae6, 0x0aef, 0x0afa, 0x0aff, 0x0b01, 0x0b03, 0x0b3c, 0x0b3c, 0x0b3e, 0x0b44,
    0x0b47, 0x0b48, 0x0b4b, 0x0b4d, 0x0b53, 0x0b57, 0x0b62, 0x0b63, 0x0b66, 0x0b6f, 0x0b82, 0x0b82,
    0x0bbe, 0x0bc2, 0x0bc6, 0x0bc8, 0x0bca, 0x0bcd, 0x0bd7, 0x0bd7, 0x0be6, 0x0bef, 0x0c00, 0x0c04,
    0x0c3c, 0x0c3c, 0x0c3e, 0x0c44, 0x0c46, 0x0c48, 0x0c4a, 0x0c4d, 0x0c55, 0x0c56, 0x0c62, 0x0c63,
    0x0c66, 0x0c6f, 0x0c81, 0x0c83, 0x0cbc, 0x0cbc, 0x0cbe, 0x0cc4, 0x0cc6, 0x0cc8, 0x0cca, 0x0ccd,
    0x0cd5, 0x0cd6, 0x0ce2, 0x0ce3, 0x0ce6, 0x0cef, 0x0cf3, 0x0cf3, 0x0d00, 0x0d03, 0x0d3b, 0x0d3c,
    0x0d3e, 0x0d44, 0x0d46, 0x0d48, 0x0d4a, 0x0d4d, 0x0d57, 0x0d57, 0x0d62, 0x0d63, 0x0d66, 0x0d6f,
    0x0d81, 0x0d83, 0x0dca, 0x0dca, 0x0dcf, 0x0dd4, 0x0dd6, 0x0dd6, 0x0dd8, 0x0ddf, 0x0de6, 0x0def,
    0x0df2, 0x0df3, 0x0e31, 0x0e31, 0x0e33, 0x0e3a, 0x0e47, 0x0e4e, 0x0e50, 0x0e59, 0x0eb1, 0x0eb1,
    0x0eb3, 0x0ebc, 0x0ec8, 0x0ece, 0x0ed0, 0x0ed9, 0x0f18, 0x0f19, 0x0f20, 0x0f29, 0x0f35, 0x0f35,
    0x0f37, 0x0f37, 0x0f39, 0x0f39, 0x0f3e, 0x0f3f, 0x0f71, 0x0f84, 0x0f86, 0x0f87, 0x0f8d, 0x0f97,
    0x0f99, 0x0fbc, 0x0fc6, 0x0fc6, 0x102b, 0x103e, 0x1040, 0x1049, 0x1056, 0x1059, 0x105e, 0x1060,
    0x1062, 0x1064, 0x1067, 0x106d, 0x1071, 0x1074, 0x1082, 0x108d, 0x108f, 0x109d, 0x135d, 0x135f,
    0x1369, 0x1371, 0x1712, 0x1715, 0x1732, 0x1734, 0x1752, 0x1753, 0x1772, 0x1773, 0x17b4, 0x17d3,
    0x17dd, 0x17dd, 0x17e0, 0x17e9, 0x180b, 0x180d, 0x180f, 0x1819, 0x18a9, 0x18a9, 0x1920, 0x192b,
    0x1930, 0x193b, 0x1946, 0x194f, 0x19d0, 0x19da, 0x1a17, 0x1a1b, 0x1a55, 0x1a5e, 0x1a60, 0x1a7c,
    0x1a7f, 0x1a89, 0x1a90, 0x1a99, 0x1ab0, 0x1abd, 0x1abf, 0x1af0, 0x1b00, 0x1b04, 0x1b34, 0x1b44,
    0x1b50, 0x1b59, 0x1b6b, 0x1b73, 0x1b80, 0x1b82, 0x1ba1, 0x1bad, 0x1bb0, 0x1bb9, 0x1be6, 0x1bf3,
    0x1c24, 0x1c37, 0x1c40, 0x1c49, 0x1c50, 0x1c59, 0x1cd0, 0x1cd2, 0x1cd4, 0x1ce8, 0x1ced, 0x1ced,
    0x1cf4, 0x1cf4, 0x1cf7, 0x1cf9, 0x1dc0, 0x1dff, 0x200c, 0x200d, 0x203f, 0x2040, 0x2054, 0x2054,
    0x20d0, 0x20dc, 0x20e1, 0x20e1, 0x20e5, 0x20f0, 0x2cef, 0x2cf1, 0x2d7f, 0x2d7f, 0x2de0, 0x2dff,
    0x302a, 0x302f, 0x3099, 0x309a, 0x30fb, 0x30fb, 0xa620, 0xa629, 0xa66f, 0xa66f, 0xa674, 0xa67d,
    0xa69e, 0xa69f, 0xa6f0, 0xa6f1, 0xa802, 0xa802, 0xa806, 0xa806, 0xa80b, 0xa80b, 0xa823, 0xa827,
    0xa82c, 0xa82c, 0xa880, 0xa881, 0xa8b4, 0xa8c5, 0xa8d0, 0xa8d9, 0xa8e0, 0xa8f1, 0xa8ff, 0xa909,
    0xa926, 0xa92d, 0xa947, 0xa953, 0xa980, 0xa983, 0xa9b3, 0xa9c0, 0xa9d0, 0xa9d9, 0xa9e5, 0xa9e5,
    0xa9f0, 0xa9f9, 0xaa29, 0xaa36, 0xaa43, 0xaa43, 0xaa4c, 0xaa4d, 0xaa50, 0xaa59, 0xaa7b, 0xaa7d,
    0xaab0, 0xaab0, 0xaab2, 0xaab4, 0xaab7, 0xaab8, 0xaabe, 0xaabf, 0xaac1, 0xaac1, 0xaaeb, 0xaaef,
    0xaaf5, 0xaaf6, 0xabe3, 0xabea, 0xabec, 0xabed, 0xabf0, 0xabf9, 0xfb1e, 0xfb1e, 0xfe00, 0xfe0f,
    0xfe20, 0xfe2f, 0xfe33, 0xfe34, 0xfe4d, 0xfe4f, 0xff10, 0xff19, 0xff3f, 0xff3f, 0xff65, 0xff65,
    0xff9e, 0xff9f, 0x101fd, 0x101fd, 0x102e0, 0x102e0, 0x10376, 0x1037a, 0x104a0, 0x104a9,
    0x10a01, 0x10a03, 0x10a05, 0x10a06, 0x10a0c, 0x10a0f, 0x10a38, 0x10a3a, 0x10a3f, 0x10a3f,
    0x10ae5, 0x10ae6, 0x10d24, 0x10d27, 0x10d30, 0x10d39, 0x10d40, 0x10d49, 0x10d69, 0x10d6d,
    0x10eab, 0x10eac, 0x10ecb, 0x10ecf, 0x10ef0, 0x10eff, 0x10f46, 0x10f50, 0x10f82, 0x10f85,
    0x11000, 0x11002, 0x11038, 0x11046, 0x11066, 0x11070, 0x11073, 0x11074, 0x1107f, 0x11082,
    0x110b0, 0x110ba, 0x110c2, 0x110c2, 0x110f0, 0x110f9, 0x11100, 0x11102, 0x11127, 0x11134,
    0x11136, 0x1113f, 0x11145, 0x11146, 0x11173, 0x11173, 0x11180, 0x11182, 0x111b3, 0x111c0,
    0x111c9, 0x111cc, 0x111ce, 0x111d9, 0x1122c, 0x11237, 0x1123e, 0x1123e, 0x11241, 0x11241,
    0x112df, 0x112ea, 0x112f0, 0x112f9, 0x11300, 0x11303, 0x1133b, 0x1133c, 0x1133e, 0x11344,
    0x11347, 0x11348, 0x1134b, 0x1134d, 0x11357, 0x11357, 0x11362, 0x11363, 0x11366, 0x1136c,
    0x11370, 0x11374, 0x113b8, 0x113c0, 0x113c2, 0x113c2, 0x113c5, 0x113c5, 0x113c7, 0x113ca,
    0x113cc, 0x113d0, 0x113d2, 0x113d2, 0x113e1, 0x113e2, 0x11435, 0x11446, 0x11450, 0x11459,
    0x1145e, 0x1145e, 0x114b0, 0x114c3, 0x114d0, 0x114d9, 0x115af, 0x115b5, 0x115b8, 0x115c0,
    0x115dc, 0x115dd, 0x11630, 0x11640, 0x11650, 0x11659, 0x116ab, 0x116b7, 0x116c0, 0x116c9,
    0x116d0, 0x116e3, 0x1171d, 0x1172b, 0x11730, 0x11739, 0x1182c, 0x1183a, 0x118e0, 0x118e9,
    0x11930, 0x11935, 0x11937, 0x11938, 0x1193b, 0x1193e, 0x11940, 0x11940, 0x11942, 0x11943,
    0x11950, 0x11959, 0x119d1, 0x119d7, 0x119da, 0x119e0, 0x119e4, 0x119e4, 0x11a01, 0x11a0a,
    0x11a33, 0x11a39, 0x11a3b, 0x11a3e, 0x11a47, 0x11a47, 0x11a51, 0x11a5b, 0x11a8a, 0x11a99,
    0x11b60, 0x11b67, 0x11bf0, 0x11bf9, 0x11c2f, 0x11c36, 0x11c38, 0x11c3f, 0x11c50, 0x11c59,
    0x11c92, 0x11ca7, 0x11ca9, 0x11cb6, 0x11d31, 0x11d36, 0x11d3a, 0x11d3a, 0x11d3c, 0x11d3d,
    0x11d3f, 0x11d45, 0x11d47, 0x11d47, 0x11d50, 0x11d59, 0x11d8a, 0x11d8e, 0x11d90, 0x11d91,
    0x11d93, 0x11d97, 0x11da0, 0x11da9, 0x11de0, 0x11de9, 0x11df0, 0x11df0, 0x11ef3, 0x11ef6,
    0x11f00, 0x11f01, 0x11f03, 0x11f03, 0x11f34, 0x11f3a, 0x11f3e, 0x11f42, 0x11f50, 0x11f5a,
    0x13440, 0x13440, 0x13447, 0x13455, 0x1611e, 0x16139, 0x16a60, 0x16a69, 0x16ac0, 0x16ac9,
    0x16af0, 0x16af4, 0x16b30, 0x16b36, 0x16b50, 0x16b59, 0x16d70, 0x16d79, 0x16d98, 0x16d98,
    0x16d9d, 0x16d9d, 0x16da0, 0x16da9, 0x16f4f, 0x16f4f, 0x16f51, 0x16f87, 0x16f8f, 0x16f92,
    0x16fe4, 0x16fe4, 0x16ff0, 0x16ff1, 0x1bc9d, 0x1bc9e, 0x1ccf0, 0x1ccf9, 0x1cf00, 0x1cf2d,
    0x1cf30, 0x1cf46, 0x1d127, 0x1d128, 0x1d165, 0x1d169, 0x1d16d, 0x1d172, 0x1d17b, 0x1d182,
    0x1d185, 0x1d18b, 0x1d1aa, 0x1d1ad, 0x1d242, 0x1d244, 0x1d250, 0x1d252, 0x1d25b, 0x1d25c,
    0x1d25f, 0x1d25f, 0x1d280, 0x1d281, 0x1d7ce, 0x1d7ff, 0x1da00, 0x1da36, 0x1da3b, 0x1da6c,
    0x1da75, 0x1da75, 0x1da84, 0x1da84, 0x1da9b, 0x1da9f, 0x1daa1, 0x1daaf, 0x1e000, 0x1e006,
    0x1e008, 0x1e018, 0x1e01b, 0x1e021, 0x1e023, 0x1e024, 0x1e026, 0x1e02a, 0x1e08f, 0x1e08f,
    0x1e130, 0x1e136, 0x1e140, 0x1e149, 0x1e2ae, 0x1e2ae, 0x1e2ec, 0x1e2f9, 0x1e4ec, 0x1e4f9,
    0x1e5ee, 0x1e5ef, 0x1e5f1, 0x1e5fa, 0x1e6e3, 0x1e6e3, 0x1e6e6, 0x1e6e6, 0x1e6ee, 0x1e6ef,
    0x1e6f5, 0x1e6f5, 0x1e8d0, 0x1e8d6, 0x1e944, 0x1e94a, 0x1e950, 0x1e959, 0x1fbf0, 0x1fbf9,
    0xe0100, 0xe01ef,
];

static MATH_START: [u32; 26] = [
    0x02202, 0x02202, 0x02207, 0x02207, 0x0221e, 0x0221e, 0x1d6c1, 0x1d6c1, 0x1d6db, 0x1d6db,
    0x1d6fb, 0x1d6fb, 0x1d715, 0x1d715, 0x1d735, 0x1d735, 0x1d74f, 0x1d74f, 0x1d76f, 0x1d76f,
    0x1d789, 0x1d789, 0x1d7a9, 0x1d7a9, 0x1d7c3, 0x1d7c3,
];

static MATH_CONTINUE: [u32; 10] = [
    0x000b2, 0x000b3, 0x000b9, 0x000b9, 0x02070, 0x02070, 0x02074, 0x0207e, 0x02080, 0x0208e,
];

const NAMED_CODE_POINT: u32 = 0xaa;

static IDENTIFIER_CONTINUE: [bool; 256] = {
    let mut table = [false; 256];
    let mut rest: &mut [bool] = &mut table;
    let mut byte = 0u8;
    while let Some((place, after)) = rest.split_first_mut() {
        *place = byte.is_ascii_alphanumeric() || byte == b'_';
        rest = after;
        byte = byte.wrapping_add(1);
    }
    table
};

pub(crate) const fn is_horizontal_whitespace(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | 0x0b | 0x0c)
}

pub(crate) const fn is_vertical_whitespace(byte: u8) -> bool {
    matches!(byte, b'\n' | b'\r')
}

pub(crate) const fn is_whitespace(byte: u8) -> bool {
    is_horizontal_whitespace(byte) || is_vertical_whitespace(byte)
}

fn is_identifier_continue(byte: u8) -> bool {
    IDENTIFIER_CONTINUE.get(usize::from(byte)) == Some(&true)
}

fn is_identifier_or_dollar(byte: u8) -> bool {
    is_identifier_continue(byte) || byte == b'$'
}

const fn is_raw_string_delimiter(byte: u8) -> bool {
    byte.is_ascii_graphic() && !matches!(byte, b'(' | b')' | b'\\')
}

fn may_start_identifier(code_point: u32) -> bool {
    in_ranges(&XID_START, code_point) || in_ranges(&MATH_START, code_point)
}

fn may_continue_identifier(code_point: u32) -> bool {
    code_point == u32::from(b'$')
        || code_point == u32::from(b'_')
        || may_start_identifier(code_point)
        || in_ranges(&XID_CONTINUE, code_point)
        || in_ranges(&MATH_CONTINUE, code_point)
}

fn is_plausible_character_name(name: &[u8]) -> bool {
    name.contains(&b' ')
        && name
            .iter()
            .all(|byte| matches!(byte, b'A'..=b'Z' | b'0'..=b'9' | b' ' | b'-'))
}

#[derive(Debug, Clone, Copy, Default)]
pub struct RawToken {
    pub kind: Kind,
    pub start: u32,
    pub len: u32,
}

#[derive(Debug, Clone)]
pub struct RawLexer<'a> {
    pub text: &'a str,
    pub lang: LangOpts,
    pub pos: usize,
    keep_comments: bool,
    keep_whitespace: bool,
}

impl<'a> RawLexer<'a> {
    #[must_use]
    pub fn new(text: &'a str, lang: LangOpts) -> Self {
        Self {
            text,
            lang,
            pos: if text.starts_with('\u{feff}') { 3 } else { 0 },
            keep_comments: false,
            keep_whitespace: false,
        }
    }

    pub const fn set_comment_retention(&mut self, keep: bool) {
        self.keep_comments = keep;
        self.keep_whitespace = false;
    }

    pub const fn set_keep_whitespace(&mut self, keep: bool) {
        self.keep_comments = keep;
        self.keep_whitespace = keep;
    }

    pub fn seek(&mut self, offset: usize) {
        self.pos = offset.min(self.text.len());
    }

    #[must_use]
    pub const fn position(&self) -> usize {
        self.pos
    }

    #[must_use]
    pub const fn at_end(&self) -> bool {
        self.pos >= self.text.len()
    }

    fn at(&self, index: usize) -> u8 {
        self.text.as_bytes().get(index).copied().unwrap_or(0)
    }

    fn form(&mut self, kind: Kind, end: usize) -> RawToken {
        let start = self.pos;
        self.pos = end;
        RawToken {
            kind,
            start: saturate(start),
            len: saturate(end.saturating_sub(start)),
        }
    }

    fn end_of_file(&mut self) -> RawToken {
        self.pos = self.text.len();
        self.form(Kind::Eof, self.pos)
    }

    fn escaped_newline_size(&self, start: usize) -> usize {
        let mut index = start;
        while is_whitespace(self.at(index)) {
            let byte = self.at(index);
            index += 1;
            if !is_vertical_whitespace(byte) {
                continue;
            }
            if is_vertical_whitespace(self.at(index)) && self.at(index) != byte {
                index += 1;
            }
            return index - start;
        }
        0
    }

    fn peek(&self, index: usize) -> (u8, usize) {
        let byte = self.at(index);
        if byte != b'\\' {
            return (byte, 1);
        }
        self.peek_slow(index)
    }

    fn peek_slow(&self, start: usize) -> (u8, usize) {
        let mut index = start;
        while self.at(index) == b'\\' {
            let size = self.escaped_newline_size(index + 1);
            if size == 0 {
                break;
            }
            index += 1 + size;
        }
        (self.at(index), index + 1 - start)
    }

    fn advance(&self, cur: &mut usize) -> u8 {
        let (byte, size) = self.peek(*cur);
        *cur += size;
        byte
    }

    fn char_at(&self, index: usize) -> Option<char> {
        self.text.get(index..)?.chars().next()
    }

    pub fn lex(&mut self) -> RawToken {
        loop {
            if let Some(token) = self.lex_step() {
                return token;
            }
        }
    }

    fn lex_step(&mut self) -> Option<RawToken> {
        let mut cur = self.pos;
        if is_horizontal_whitespace(self.at(cur)) {
            while is_horizontal_whitespace(self.at(cur)) {
                cur += 1;
            }
            if self.keep_whitespace {
                return Some(self.form(Kind::Unknown, cur));
            }
            self.pos = cur;
        }
        let byte = self.advance(&mut cur);
        let kind = match byte {
            0 => {
                if cur > self.text.len() {
                    return Some(self.end_of_file());
                }
                return self.skip_whitespace(cur);
            }
            0x1a => return Some(self.end_of_file()),
            b'\r' | b'\n' | b' ' | b'\t' | 0x0b | 0x0c => return self.skip_whitespace(cur),
            b'0'..=b'9' => return Some(self.numeric_constant(cur)),
            b'u' => return Some(self.lex_lower_u(cur)),
            b'U' => return Some(self.lex_upper_u(cur)),
            b'R' => {
                let (next, size) = self.peek(cur);
                return Some(if next == b'"' {
                    self.raw_string_literal(cur + size, Kind::StringLiteral)
                } else {
                    self.identifier(cur)
                });
            }
            b'L' => return Some(self.lex_wide(cur)),
            b'a'..=b'z' | b'A'..=b'Z' | b'_' | b'$' => return Some(self.identifier(cur)),
            b'\'' => return Some(self.char_constant(cur, Kind::CharConstant)),
            b'"' => return Some(self.string_literal(cur, Kind::StringLiteral)),
            b'/' => {
                let (next, size) = self.peek(cur);
                match next {
                    b'/' => return self.line_comment(cur + size),
                    b'*' => return self.block_comment(cur + size),
                    b'=' => {
                        cur += size;
                        Kind::Slashequal
                    }
                    _ => Kind::Slash,
                }
            }
            b'.' => {
                let (next, size) = self.peek(cur);
                if next.is_ascii_digit() {
                    return Some(self.numeric_constant(cur + size));
                }
                self.period(&mut cur)
            }
            b'\\' => {
                let code_point = self.read_ucn(&mut cur, true);
                if code_point != 0 {
                    return Some(self.unicode_identifier_start(code_point, cur));
                }
                Kind::Unknown
            }
            _ if byte.is_ascii() => self.punctuator(byte, &mut cur),
            _ => {
                cur -= 1;
                let Some(c) = self.char_at(cur) else {
                    return Some(self.form(Kind::Unknown, cur + 1));
                };
                return Some(self.unicode_identifier_start(u32::from(c), cur + c.len_utf8()));
            }
        };
        Some(self.form(kind, cur))
    }

    fn period(&self, cur: &mut usize) -> Kind {
        let (next, size) = self.peek(*cur);
        if self.lang.cplusplus && next == b'*' {
            *cur += size;
            return Kind::Periodstar;
        }
        if next == b'.' {
            let (after, after_size) = self.peek(*cur + size);
            if after == b'.' {
                *cur += size + after_size;
                return Kind::Ellipsis;
            }
        }
        Kind::Period
    }

    fn punctuator(&self, byte: u8, cur: &mut usize) -> Kind {
        let (next, size) = self.peek(*cur);
        let (kind, extra) = match (byte, next) {
            (b'?', _) => (Kind::Question, 0),
            (b'[', _) => (Kind::LSquare, 0),
            (b']', _) => (Kind::RSquare, 0),
            (b'(', _) => (Kind::LParen, 0),
            (b')', _) => (Kind::RParen, 0),
            (b'{', _) => (Kind::LBrace, 0),
            (b'}', _) => (Kind::RBrace, 0),
            (b';', _) => (Kind::Semi, 0),
            (b',', _) => (Kind::Comma, 0),
            (b'~', _) => (Kind::Tilde, 0),
            (b'@', _) => (Kind::At, 0),
            (b'&', b'&') => (Kind::Ampamp, size),
            (b'&', b'=') => (Kind::Ampequal, size),
            (b'&', _) => (Kind::Amp, 0),
            (b'*', b'=') => (Kind::Starequal, size),
            (b'*', _) => (Kind::Star, 0),
            (b'+', b'+') => (Kind::Plusplus, size),
            (b'+', b'=') => (Kind::Plusequal, size),
            (b'+', _) => (Kind::Plus, 0),
            (b'-', b'-') => (Kind::Minusminus, size),
            (b'-', b'>') => {
                let (after, after_size) = self.peek(*cur + size);
                if self.lang.cplusplus && after == b'*' {
                    (Kind::Arrowstar, size + after_size)
                } else {
                    (Kind::Arrow, size)
                }
            }
            (b'-', b'=') => (Kind::Minusequal, size),
            (b'-', _) => (Kind::Minus, 0),
            (b'!', b'=') => (Kind::Exclaimequal, size),
            (b'!', _) => (Kind::Exclaim, 0),
            (b'%', b'=') => (Kind::Percentequal, size),
            (b'%', b'>') if self.lang.digraphs => (Kind::RBrace, size),
            (b'%', b':') if self.lang.digraphs => self.hash_digraph(*cur, size),
            (b'%', _) => (Kind::Percent, 0),
            (b'<', _) => self.less(*cur),
            (b'>', b'=') => (Kind::Greaterequal, size),
            (b'>', b'>') => {
                let (after, after_size) = self.peek(*cur + size);
                if after == b'=' {
                    (Kind::Greatergreaterequal, size + after_size)
                } else {
                    (Kind::Greatergreater, size)
                }
            }
            (b'>', _) => (Kind::Greater, 0),
            (b'^', b'=') => (Kind::Caretequal, size),
            (b'^', _) => (Kind::Caret, 0),
            (b'|', b'=') => (Kind::Pipeequal, size),
            (b'|', b'|') => (Kind::Pipepipe, size),
            (b'|', _) => (Kind::Pipe, 0),
            (b':', b'>') if self.lang.digraphs => (Kind::RSquare, size),
            (b':', b':') => (Kind::Coloncolon, size),
            (b':', _) => (Kind::Colon, 0),
            (b'=', b'=') => (Kind::Equalequal, size),
            (b'=', _) => (Kind::Equal, 0),
            (b'#', b'#') => (Kind::Hashhash, size),
            (b'#', b'@') => (Kind::Hashat, size),
            (b'#', _) => (Kind::Hash, 0),
            _ => (Kind::Unknown, 0),
        };
        *cur += extra;
        kind
    }

    fn hash_digraph(&self, cur: usize, size: usize) -> (Kind, usize) {
        let (next, next_size) = self.peek(cur + size);
        if next == b'%' {
            let (after, after_size) = self.peek(cur + size + next_size);
            if after == b':' {
                return (Kind::Hashhash, size + next_size + after_size);
            }
        }
        if next == b'@' {
            return (Kind::Hashat, size + next_size);
        }
        (Kind::Hash, size)
    }

    fn less(&self, cur: usize) -> (Kind, usize) {
        let (next, size) = self.peek(cur);
        match next {
            b'<' => {
                let (after, after_size) = self.peek(cur + size);
                if after == b'=' {
                    (Kind::Lesslessequal, size + after_size)
                } else {
                    (Kind::Lessless, size)
                }
            }
            b'=' => {
                let (after, after_size) = self.peek(cur + size);
                if after == b'>' && self.lang.cplusplus20 {
                    (Kind::Spaceship, size + after_size)
                } else {
                    (Kind::Lessequal, size)
                }
            }
            b':' if self.lang.digraphs => {
                let (after, after_size) = self.peek(cur + size);
                if self.lang.cplusplus11 && after == b':' {
                    let (last, _) = self.peek(cur + size + after_size);
                    if last != b':' && last != b'>' {
                        return (Kind::Less, 0);
                    }
                }
                (Kind::LSquare, size)
            }
            b'%' if self.lang.digraphs => (Kind::LBrace, size),
            _ => (Kind::Less, 0),
        }
    }

    fn lex_lower_u(&mut self, cur: usize) -> RawToken {
        if self.lang.cplusplus11 || self.lang.c11 {
            let (next, size) = self.peek(cur);
            let cur = cur + size;
            match next {
                b'"' => return self.string_literal(cur, Kind::Utf16StringLiteral),
                b'\'' => return self.char_constant(cur, Kind::Utf16CharConstant),
                b'R' => {
                    let (quote, quote_size) = self.peek(cur);
                    if quote == b'"' {
                        return self.raw_string_literal(cur + quote_size, Kind::Utf16StringLiteral);
                    }
                }
                b'8' => {
                    let (after, after_size) = self.peek(cur);
                    let cur = cur + after_size;
                    match after {
                        b'"' => return self.string_literal(cur, Kind::Utf8StringLiteral),
                        b'\'' if self.lang.cplusplus17 || self.lang.c23 => {
                            return self.char_constant(cur, Kind::Utf8CharConstant);
                        }
                        b'R' => {
                            let (quote, quote_size) = self.peek(cur);
                            if quote == b'"' {
                                return self
                                    .raw_string_literal(cur + quote_size, Kind::Utf8StringLiteral);
                            }
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        self.identifier(cur)
    }

    fn lex_upper_u(&mut self, cur: usize) -> RawToken {
        if self.lang.cplusplus11 || self.lang.c11 {
            return self.lex_prefixed(cur, Kind::Utf32StringLiteral, Kind::Utf32CharConstant);
        }
        self.identifier(cur)
    }

    fn lex_wide(&mut self, cur: usize) -> RawToken {
        self.lex_prefixed(cur, Kind::WideStringLiteral, Kind::WideCharConstant)
    }

    fn lex_prefixed(&mut self, cur: usize, string: Kind, character: Kind) -> RawToken {
        let (next, size) = self.peek(cur);
        match next {
            b'"' => return self.string_literal(cur + size, string),
            b'\'' => return self.char_constant(cur + size, character),
            b'R' => {
                let (quote, quote_size) = self.peek(cur + size);
                if quote == b'"' {
                    return self.raw_string_literal(cur + size + quote_size, string);
                }
            }
            _ => {}
        }
        self.identifier(cur)
    }

    fn skip_whitespace(&mut self, start: usize) -> Option<RawToken> {
        let mut cur = start;
        while is_whitespace(self.at(cur)) {
            cur += 1;
        }
        if self.keep_whitespace {
            return Some(self.form(Kind::Unknown, cur));
        }
        self.pos = cur;
        None
    }

    fn line_comment(&mut self, start: usize) -> Option<RawToken> {
        let end = self.text.len();
        let mut cur = start;
        loop {
            cur += self
                .text
                .as_bytes()
                .get(cur..)
                .unwrap_or_default()
                .iter()
                .position(|byte| matches!(byte, 0 | b'\n' | b'\r'))
                .unwrap_or_else(|| end.saturating_sub(cur));
            let next_line = cur;
            if self.at(cur) != 0 {
                let mut escape = cur - 1;
                while is_horizontal_whitespace(self.at(escape)) {
                    escape -= 1;
                }
                if self.at(escape) != b'\\' {
                    break;
                }
                cur = escape;
            }
            let old = cur;
            let byte = self.advance(&mut cur);
            if byte != 0 && cur == old + 1 {
                cur = next_line;
                break;
            }
            if is_vertical_whitespace(byte) || cur > end {
                cur -= 1;
                break;
            }
        }
        if self.keep_comments {
            return Some(self.form(Kind::Comment, cur));
        }
        self.pos = if cur >= end { end } else { cur + 1 };
        None
    }

    fn ends_with_escaped_newline(&self, newline: usize) -> bool {
        let mut cur = newline;
        loop {
            cur = cur.saturating_sub(1);
            if is_vertical_whitespace(self.at(cur)) {
                if self.at(cur) == self.at(cur + 1) {
                    return false;
                }
                cur = cur.saturating_sub(1);
            }
            while cur > 0 && (is_horizontal_whitespace(self.at(cur)) || self.at(cur) == 0) {
                cur -= 1;
            }
            if self.at(cur) != b'\\' {
                return false;
            }
            cur = cur.saturating_sub(1);
            if self.at(cur) == b'*' {
                return true;
            }
            if !is_vertical_whitespace(self.at(cur)) {
                return false;
            }
        }
    }

    fn unterminated_comment(&mut self) -> Option<RawToken> {
        let end = self.text.len();
        if self.keep_whitespace {
            return Some(self.form(Kind::Unknown, end));
        }
        self.pos = end;
        None
    }

    fn block_comment(&mut self, start: usize) -> Option<RawToken> {
        let mut cur = start;
        let byte = self.advance(&mut cur);
        if byte == 0 && cur > self.text.len() {
            return self.unterminated_comment();
        }
        if byte == b'/' {
            cur += 1;
        }
        cur -= 1;
        loop {
            let slash = self
                .text
                .as_bytes()
                .get(cur..)
                .unwrap_or_default()
                .iter()
                .position(|&byte| byte == b'/');
            let Some(slash) = slash else {
                return self.unterminated_comment();
            };
            cur += slash;
            let before = self.at(cur - 1);
            if before == b'*'
                || (is_vertical_whitespace(before) && self.ends_with_escaped_newline(cur - 1))
            {
                cur += 1;
                break;
            }
            cur += 1;
        }
        if self.keep_comments {
            return Some(self.form(Kind::Comment, cur));
        }
        self.pos = cur;
        None
    }

    fn consume_identifier_ucn(&self, cur: &mut usize) -> bool {
        let (_, size) = self.peek(*cur);
        let mut end = *cur + size;
        let code_point = self.read_ucn(&mut end, false);
        if code_point == 0 || !may_continue_identifier(code_point) {
            return false;
        }
        *cur = end;
        true
    }

    fn consume_identifier_char(&self, cur: &mut usize) -> bool {
        let (_, size) = self.peek(*cur);
        let start = *cur + size - 1;
        match self.char_at(start) {
            Some(c) if may_continue_identifier(u32::from(c)) => {
                *cur = start + c.len_utf8();
                true
            }
            _ => false,
        }
    }

    fn consume_extended(&self, byte: u8, cur: &mut usize) -> bool {
        (byte == b'\\' && self.consume_identifier_ucn(cur))
            || (!byte.is_ascii() && self.consume_identifier_char(cur))
    }

    fn unicode_identifier_start(&mut self, code_point: u32, cur: usize) -> RawToken {
        if may_start_identifier(code_point) {
            return self.identifier(cur);
        }
        self.form(Kind::Unknown, cur)
    }

    fn skip_identifier_body(&self, start: usize) -> usize {
        let mut cur = start;
        loop {
            while is_identifier_continue(self.at(cur)) {
                cur += 1;
            }
            let (byte, size) = self.peek(cur);
            if is_identifier_or_dollar(byte) {
                cur += size;
            } else if !self.consume_extended(byte, &mut cur) {
                return cur;
            }
        }
    }

    fn identifier(&mut self, cur: usize) -> RawToken {
        let end = self.skip_identifier_body(cur);
        self.form(Kind::RawIdentifier, end)
    }

    fn is_hex_literal(&self) -> bool {
        let (first, size) = self.peek(self.pos);
        first == b'0' && matches!(self.peek(self.pos + size).0, b'x' | b'X')
    }

    fn numeric_constant(&mut self, start: usize) -> RawToken {
        let mut cur = start;
        loop {
            let (mut byte, mut size) = self.peek(cur);
            let mut previous = 0;
            while is_identifier_continue(byte) || byte == b'.' {
                cur += size;
                previous = byte;
                (byte, size) = self.peek(cur);
            }
            if matches!(byte, b'-' | b'+') {
                if (matches!(previous, b'E' | b'e') && !self.is_hex_literal())
                    || matches!(previous, b'P' | b'p')
                {
                    cur += size;
                    continue;
                }
            }
            if byte == b'\'' && self.lang.allow_literal_digit_separator {
                let (next, next_size) = self.peek(cur + size);
                if is_identifier_continue(next) {
                    cur += size + next_size;
                    continue;
                }
            }
            if byte == b'$' {
                cur += size;
                continue;
            }
            if !self.consume_extended(byte, &mut cur) {
                break;
            }
        }
        self.form(Kind::NumericConstant, cur)
    }

    fn is_valid_string_suffix(&self, suffix: &[u8]) -> bool {
        matches!(
            suffix,
            b"h" | b"min" | b"s" | b"ms" | b"us" | b"ns" | b"il" | b"i" | b"if" | b"sv"
        ) || (self.lang.cplusplus20 && matches!(suffix, b"d" | b"y"))
    }

    fn has_standard_suffix(&self, start: usize) -> bool {
        let mut buffer = [0; 3];
        let mut chars = 0;
        let mut cur = start;
        loop {
            let (byte, size) = self.peek(cur);
            if !is_identifier_or_dollar(byte) {
                let suffix = buffer.get(..chars).unwrap_or_default();
                return self.is_valid_string_suffix(suffix);
            }
            let Some(place) = buffer.get_mut(chars) else {
                return false;
            };
            *place = byte;
            chars += 1;
            cur += size;
        }
    }

    fn ud_suffix(&self, start: usize, is_string: bool) -> usize {
        if !self.lang.cplusplus {
            return start;
        }
        let mut cur = start;
        let (byte, size) = self.peek(cur);
        let mut consumed = false;
        if !is_identifier_or_dollar(byte) || byte.is_ascii_digit() {
            if !self.consume_extended(byte, &mut cur) {
                return cur;
            }
            consumed = true;
        }
        if !self.lang.cplusplus11 {
            return cur;
        }
        if !consumed {
            if byte != b'_'
                && !(is_string && self.lang.cplusplus14 && self.has_standard_suffix(cur))
            {
                return cur;
            }
            cur += size;
        }
        self.skip_identifier_body(cur)
    }

    fn string_literal(&mut self, start: usize, kind: Kind) -> RawToken {
        let mut cur = start;
        let mut byte = self.advance(&mut cur);
        while byte != b'"' {
            if byte == b'\\' {
                byte = self.advance(&mut cur);
            }
            if is_vertical_whitespace(byte) || (byte == 0 && cur > self.text.len()) {
                return self.form(Kind::Unknown, cur - 1);
            }
            byte = self.advance(&mut cur);
        }
        let end = self.ud_suffix(cur, true);
        self.form(kind, end)
    }

    fn char_constant(&mut self, start: usize, kind: Kind) -> RawToken {
        let mut cur = start;
        let mut byte = self.advance(&mut cur);
        if byte == b'\'' {
            return self.form(Kind::Unknown, cur);
        }
        while byte != b'\'' {
            if byte == b'\\' {
                byte = self.advance(&mut cur);
            }
            if is_vertical_whitespace(byte) || (byte == 0 && cur > self.text.len()) {
                return self.form(Kind::Unknown, cur - 1);
            }
            byte = self.advance(&mut cur);
        }
        let end = self.ud_suffix(cur, false);
        self.form(kind, end)
    }

    fn raw_string_literal(&mut self, start: usize, kind: Kind) -> RawToken {
        let bytes = self.text.as_bytes();
        let end = bytes.len();
        let rest = bytes.get(start..).unwrap_or_default();
        let prefix_len = rest
            .iter()
            .take(16)
            .take_while(|&&byte| is_raw_string_delimiter(byte))
            .count();
        if rest.get(prefix_len) != Some(&b'(') {
            let close = rest.iter().position(|&byte| byte == b'"');
            return self.form(Kind::Unknown, close.map_or(end, |index| start + index + 1));
        }
        let (prefix, mut body) = rest.split_at(prefix_len);
        while let Some(paren) = body.iter().position(|&byte| byte == b')') {
            body = body.get(paren + 1..).unwrap_or_default();
            if body.starts_with(prefix) && body.get(prefix_len) == Some(&b'"') {
                let suffix = end - body.len() + prefix_len + 1;
                let end = self.ud_suffix(suffix, true);
                return self.form(kind, end);
            }
        }
        self.form(Kind::Unknown, end)
    }

    fn read_numeric_ucn(&self, start: &mut usize) -> Option<u32> {
        let (kind, size) = self.peek(*start);
        let digits = if kind == b'u' { 4 } else { 8 };
        let mut cur = *start + size;
        let mut delimited = false;
        let mut count = 0;
        let mut code_point: u32 = 0;
        while count != digits || delimited {
            let (byte, size) = self.peek(cur);
            if !delimited && count == 0 && byte == b'{' {
                delimited = true;
                cur += size;
                continue;
            }
            if delimited && byte == b'}' {
                cur += size;
                break;
            }
            let Some(value) = char::from(byte).to_digit(16) else {
                if !delimited {
                    break;
                }
                return None;
            };
            if code_point & 0xf000_0000 != 0 {
                return None;
            }
            code_point = (code_point << 4) | value;
            cur += size;
            count += 1;
        }
        if count == 0 || (delimited && kind == b'U') || (!delimited && count != digits) {
            return None;
        }
        *start = cur;
        Some(code_point)
    }

    fn read_named_ucn(&self, start: &mut usize, advance_on_failure: bool) -> Option<u32> {
        let mut cur = *start;
        self.advance(&mut cur);
        if self.advance(&mut cur) != b'{' {
            return None;
        }
        let mut name = Vec::new();
        loop {
            let byte = self.advance(&mut cur);
            if byte == b'}' {
                break;
            }
            if byte == 0 || is_vertical_whitespace(byte) {
                return None;
            }
            name.push(byte);
        }
        if name.is_empty() {
            return None;
        }
        let known = is_plausible_character_name(&name);
        if known || advance_on_failure {
            *start = cur;
        }
        known.then_some(NAMED_CODE_POINT)
    }

    fn read_ucn(&self, start: &mut usize, advance_on_failure: bool) -> u32 {
        let code_point = match self.peek(*start).0 {
            b'u' | b'U' => self.read_numeric_ucn(start),
            b'N' => self.read_named_ucn(start, advance_on_failure),
            _ => None,
        };
        match code_point {
            Some(code_point) if code_point >= 0xa0 && !(0xd800..=0xdfff).contains(&code_point) => {
                code_point
            }
            _ => 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::style::{FormatStyle, LanguageKind, LanguageStandard};

    fn lex(text: &str, language: LanguageKind, standard: LanguageStandard) -> Vec<(Kind, &str)> {
        let style = FormatStyle {
            language,
            standard,
            ..FormatStyle::default()
        };
        let mut lexer = RawLexer::new(text, LangOpts::new(&style));
        lexer.set_comment_retention(true);
        let mut tokens = Vec::new();
        loop {
            let token = lexer.lex();
            if token.kind == Kind::Eof {
                return tokens;
            }
            let start = token.start as usize;
            tokens.push((
                token.kind,
                text.get(start..start + token.len as usize).unwrap(),
            ));
        }
    }

    fn cpp(text: &str) -> Vec<(Kind, &str)> {
        lex(text, LanguageKind::Cpp, LanguageStandard::Cpp20)
    }

    #[test]
    fn literals() {
        for (text, kind) in [
            ("1'000'000ull", Kind::NumericConstant),
            ("1e+5", Kind::NumericConstant),
            ("0x1p-3", Kind::NumericConstant),
            (".5f", Kind::NumericConstant),
            ("1_\u{e9}x", Kind::NumericConstant),
            ("u8R\"x()\")x\"_s", Kind::Utf8StringLiteral),
            ("LR\"(a\nb)\"", Kind::WideStringLiteral),
            ("\"a\\\n\\\"b\"sv", Kind::StringLiteral),
            ("u8'a'", Kind::Utf8CharConstant),
            ("U'a'_x", Kind::Utf32CharConstant),
            ("\"abc", Kind::Unknown),
            ("''", Kind::Unknown),
            ("R\"a b\"", Kind::Unknown),
        ] {
            assert_eq!(cpp(text), [(kind, text)]);
        }
        assert_eq!(cpp("0x1e+1").len(), 3);
        assert_eq!(cpp("\"a\"foo").len(), 2);
        assert_eq!(cpp("'a's").len(), 2);
    }

    #[test]
    fn identifiers() {
        for text in [
            "a\\\nb",
            "$a$",
            "\u{e9}t\u{e9}",
            "\\u00e9a",
            "a\\u{e9}",
            "x\u{b2}",
        ] {
            assert_eq!(cpp(text), [(Kind::RawIdentifier, text)]);
        }
        assert_eq!(
            cpp("a\u{201c}\\u0041"),
            [
                (Kind::RawIdentifier, "a"),
                (Kind::Unknown, "\u{201c}"),
                (Kind::Unknown, "\\u0041"),
            ]
        );
    }

    #[test]
    fn every_token_ends_between_characters() {
        let pieces = [
            "\u{e9}",
            "\u{4e2d}",
            "\u{1f600}",
            "\u{301}",
            "\\",
            "\\\n",
            "\"",
            "'",
            "1",
            "a",
            "/*",
            "//",
            "\n",
            "R\"",
            "(",
            ")\"",
            "\\u",
            "\\N{",
            "}",
            "'",
        ];
        for first in pieces {
            for second in pieces {
                for third in pieces {
                    for fourth in pieces {
                        let text = [first, second, third, fourth].concat();
                        let length: usize = cpp(&text).iter().map(|token| token.1.len()).sum();
                        assert!(length <= text.len(), "{text:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn comments() {
        assert_eq!(
            cpp("/*/ a *\\\n/b// c \\ \nd\ne"),
            [
                (Kind::Comment, "/*/ a *\\\n/"),
                (Kind::RawIdentifier, "b"),
                (Kind::Comment, "// c \\ \nd"),
                (Kind::RawIdentifier, "e"),
            ]
        );
        assert_eq!(cpp("a /* b"), [(Kind::RawIdentifier, "a")]);
        assert_eq!(cpp("a\u{1a}b"), [(Kind::RawIdentifier, "a")]);
    }

    #[test]
    fn punctuators() {
        let kinds = |tokens: Vec<(Kind, &str)>| -> Vec<Kind> {
            tokens.into_iter().map(|token| token.0).collect()
        };
        assert_eq!(
            kinds(cpp("<:: <::> <% %> <=> <<= ->* .* %:%: #@ ^^ <\\\n<")),
            [
                Kind::Less,
                Kind::Coloncolon,
                Kind::LSquare,
                Kind::RSquare,
                Kind::LBrace,
                Kind::RBrace,
                Kind::Spaceship,
                Kind::Lesslessequal,
                Kind::Arrowstar,
                Kind::Periodstar,
                Kind::Hashhash,
                Kind::Hashat,
                Kind::Caret,
                Kind::Caret,
                Kind::Lessless,
            ]
        );
        assert_eq!(
            kinds(lex(
                "<::a <=> ->*",
                LanguageKind::C,
                LanguageStandard::Latest
            )),
            [
                Kind::LSquare,
                Kind::Colon,
                Kind::RawIdentifier,
                Kind::Lessequal,
                Kind::Greater,
                Kind::Arrow,
                Kind::Star,
            ]
        );
    }
}
