package a;
import java.util.List;
@Deprecated
interface I {
  public static final int A=1;
  public abstract void f();
  static class N{ private final int x=2; final static private void g(){} }
  public enum E{ X,Y; static int z; private E(){ } }
}
final class C{
  private final void p(int a){ switch(a){ case 1:{a++;}break; case 2: {a=a+1; } case 3: a=3; default:if(a==1){a=2;}else{a=-1;} } }
  int q(final int b){ return switch(b){ case 1->2; case 4 ->{ yield b+1;} default->{yield b-1;} }; }
  static final class D{ final void m(){ for(int i=0;i<3;i++){ } try{ }finally{ } Runnable r=()->{ }; int[] k={1,2}; } }
  void m(){ int mm=1; { switch(1){default:{}} } }
  record R(int a){ public R{ } static final int c=1;  }
}
abstract class G{ G(){ } public G(int a){ } abstract void t(); final static void u(){ while(true){ } } }
