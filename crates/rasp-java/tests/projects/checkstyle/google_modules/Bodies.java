class A{}
class B{ }
class C {}
class D/* c */{}
class E{/* c */}
class F{
  // c
}
interface G{}
enum H{}
enum H2{;}
@interface I{}
record J(){}
record K(int a){
  K{}
}
class L
{}
class M{;}
class N {
  static{}
  static {}
  static{/* x */}
  static{ // y
  }
  {}
  N(){}
  void a(){}
  void b(){/* c */}
  void c(){;}
  int d()[]{}
  int d2() []{ }
  void e()/* c */{}
  void e2()throws A{}
  void e3()
{}
  void e4()	{}
  Object o = new Object(){};
  Object p = new Object(){/* c */};
  Object p2 = new Object() {};
  int[] q = new int[]{};
  int[] q1 = new int[0];
  int[] r ={};
  Object w = new A[]{};
  Runnable s = () ->{};
  Runnable s1 = ()->{/* c */};
  Runnable s2 = () -> {};
  Runnable s3 = () -> {return;};
  void f(int x) {
    if (x > 0){} else{}
    if (x > 0){/* c */} else{/* c */}
    if (x > 0){} else if (x > 1){} else {}
    if (x > 0){return;} else{}
    for (;;){}
    for (int i : q){}
    for (;;){ // c
    }
    while (x > 0){}
    while (x > 0);
    do{} while (x > 0);
    do {} while(x > 0);
    try{} catch (Exception e){} finally{}
    try{/* c */} catch (Exception e){/* c */} finally{/* c */}
    try (A a = b){}
    synchronized (this){}
    switch (x){}
    switch (x){/* c */}
    switch (x){ case 1: }
    switch (x) { case 1:{} case 2: {} }
    switch (x) { case 1 ->{} default ->{} }
    int y = switch (x){ default -> 1; };
    {}
    x++;{}
    lab:{}
    class Loc{}
    record Rec(){}
    enum En{}
    new Object(){};
    foo(new Object(){});
    new A.B<C>(){};
    foo(()->{});
  }
  enum X { A1{}, A2(){}, A3{ }, A4(1) {}; }
}
