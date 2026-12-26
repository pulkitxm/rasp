package s;
import java.util.*;
class S extends ArrayList<String> { @Deprecated private int a; private int b; @Ann private int c; @lombok.Getter private int d; @javafx.fxml.FXML private int e; @s.Ann2 private int f;
 int m() { a = 1; b = 2; c = 3; d = 4; e = 5; f = 6; return a + b + c + d + e + f; }
 @Override public int size() { return super.size(); } @Deprecated public void clear() { super.clear(); } @SuppressWarnings("a") public boolean add(String s) { return super.add(s); } @Override @Ann public String get(int i) { return super.get(i); } @SafeVarargs public final int hashCode() { return super.hashCode(); } @Ann protected void removeRange(int a, int b) { super.removeRange(a, b); } @Ann public String remove(int i) { return super.remove(i + 1); } }
@interface Ann {} @interface Ann2 {}
