// ignore_for_file: prefer_const_declarations
/// Strings of many kinds.
library;

var first = "a";
var triple = """a""";
var apostrophe = "it's";
var nested = "${"a"} $first";
var inner = '${"b"}';
var escaped = 'it\'s';
var escapedDouble = "say \"a\"";
var both = 'it\'s "a"';
var pretty = '日本 it\'s 😀', next = "é";
var raw = r'plain';
var rawDollar = r'a$b';
var rawBackslash = r'a\b';
var rawQuote = r"it's";
var needsRaw = 'a\\b';
var needsRawDollar = '\$b \\';
var stays = '\$b $raw';
var multiline = """first
second""";
var multilineRight = """
first
second""";
var multilineSpace = '''  first
second''';
var words = 'one two'
    'three';
var spaced = 'one two '
    'three';
var glued = 'a.b' 'c d' 'e';
var list = ['a' 'b', 'c'];
var strings = {'a' 'b'};
var single = ['a' 'b'];
var known = 'a' + first;
var three = 'a' + first + 'b' + raw;
var numbers = 1 + 2;
var same = 'a' 'b' + 'c';
String compose(String x, int y) => x + ' is ' + y.toString() + '!';
String kept(String x) => x + x;

var big = 9007199254740993;
var exact = 9007199254740992;
var hex = 0x20000000000001;
var negative = -9007199254740993;
var largest = 9223372036854775807;
var separated = 9_007_199_254_740_993;
