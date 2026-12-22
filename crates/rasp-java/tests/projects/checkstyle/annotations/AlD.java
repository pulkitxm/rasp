class D {
  @A int a;
  @A(1) int b;
  @A @B int c;
  @A
    @B int d;
  @A int e, f;
  @A(1) int g, h;
  @A D() { }
  @A(1) D(int a) { }
 
  void m(@A int a, @A(1) int b) { @A int c; @A(1) int d; @A @B int e; @A(1) class L { } @A(1) enum E { } for (@A(1) int i : j) { } @A(1)
     int z; }
  Object o = new Object() { @A(1) int a; @A(1) void m() { } };
  Object p = y -> { @A(1) int a; };
}
enum E { @A X, @A(1) Y, @A @B Z, @A
  W { @A(1) int a; }; @A(1) int b; }
@A(1) interface I { @A(1) int a = 1; @A(1) void m(); }
@A(1) @interface N { @A(1) int a(); @A @B int b() default 1; @A(1) int c = 1; }
@A(1) record R(@A(1) int a) { @A(1) R { } @A @B static int b; }
@A(1) enum F { }
@A(1) @B(2) final class G { @A(1) final int a = 1; final @A(1) int b = 1; }
class H { @A(1) class I { } @A(1) interface J { } @A(1) record K() { } @A(1) enum L { } @A(1) @interface M { } }
