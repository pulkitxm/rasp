@A class C1 { @A() int a; @A(1) int b; @A(value = 1) int c; @A({1}) int d; @A({1, 2}) int e; @A({1,}) int f; @A({1, 2,}) int g; @A({}) int h; @A({,}) int i; }
class C2 { @A(value = {1}) int a; @A(value = {1, 2}) int b; @A(value = {1,}) int c; @A(value = {}) int d; @A(x = 1) int e; @A(x = {1}) int f; @A(x = {1, 2,}) int g; @A(x = {}) int h; @A(x = 1, y = 2) int i; }
class C3 { @A(value = 1, y = 2) int a; @A(value = {1}, y = {2}) int b; @A(value = {1,}, y = {2,}) int c; @A(@B) int d; @A(@B()) int e; @A(@B(value = 1)) int f; @A({@B, @B()}) int g; @A({@B}) int h; @A(value = @B) int i; }
class C4 { @A(value = {@B}) int a; @A(x = @B(value = {1})) int b; @A(x = {@B(value = {1,}), @B({2})}) int c; @a.b.A(value = 1) int d; @a.A() int e; @A( ) int f; @A(/* c */) int g; @A(value = "a" + "b") int h; @A("a") int i; }
@A() interface I { @A() void m(@A() int a); @A({1}) enum E { @A() X, @A(value = 1) Y { @A() int b; } } @A() @interface N { @A({1}) int a() default 1; } @A() record R(@A({1}) int a, @A(value = 1) int b) { @A() R { } @A() R(int c) { } } }
class C5<@A() T> { @A() int[] a; int @A() [] b; java.util.@A() List<@A({1}) X> c; void m(@A() C5 this, @A({1}) int... d) throws @A() E { @A() int e = (@A() int) 1; for (@A() int f : g) { } try (@A() X h = i) { } catch (@A() E j) { } Object k = new @A() X(); k = (@A() X l) -> 1; if (k instanceof @A() X n) { } @A() class Q { } switch (k) { case @A() X o -> { } default -> { } } } }
class C6 { @A(value = {1, 2, 3}, x = 1) int a; @A({
 1,
 2
 }) int c; @A({
 1,
 2,
 }) int d; @A(value = {
 1
 }) int e; @A(a ? 1 : 2) int f; @A((1)) int g; @A(value = (1)) int h; @SuppressWarnings({"a"}) int i; @A(x = {1}, value = 1) int j; }
