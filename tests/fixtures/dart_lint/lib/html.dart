/// <? <b1> ?>
class A1 {}
/// <!X <b1>>
class A2 {}
/// <![CDATA[<b2>]]>
class A3 {}
/** x
 * [a
 * <b1>]
 * <!-- 
 * <b2> -->
 * <p
 * <b3>>
 * <q
 *  x>
 */
class A4 {}
/** x
 ```
 <b1>
 * <b2>
 * ```
 *     x
 *
 *     <b3>
 *  <b4>
 */
class A5 {}
/** <!-- <b1> --> <b2>
<b3>
 * <b4> */
class A6 {}
/// <Br
/// <b1>
class A7 {}
/// <b1> é <b2> 𝒳 <b3>
class A8 {}
enum E {
  /// <b1>
  a,
  /// <b2>
  @x
  b;
  /// <b3>
  const E();
}


extension X on int {
  /// <c1>
  int get a => 1;
}
/// <c2>
typedef F = int Function(
  /// <c3>
  int a);
void f(
  /// <c4>
  int a, {
  /// <c5>
  int b = 1, this.x, 
  /// <c6>
  super.y}) {}
/// <c7>
extension type T(
/// <c8>
int a) {}
/// <c9>
var a = 1;
/// <d1>
mixin M<
/// <d2>
X> {
  /// <d3>
  external static final int x;
  /// <d4>
}
/// <a-b> </a > <a/> <a x='>'> </A> <-b> <B1> \<a> \\\<b1>
class A9 {}
/// `x` <b1> `<c1> ``x`` `<d1>`
class A10 {}
/// <!---> <b1> --> <c1>
class A11 {}
/// <!-->
/// <b1>
/// <!--> <c1> -->
class A12 {}
/// <?xml <b1>>
class A13 {}

/// <br/> <foo/> <input/range> <b/i> <foo / bar>
int slashes = 1;
