package t;

import java.util.function.*;
import org.apache.commons.logging.Log;
import org.apache.commons.logging.LogFactory;

class Floats {
  float field;
  void m(float p, Float q, float[] r) {
    for (float f = 0; f < 1; f += .1f) { }
    for (double f = 0; f < 1; f += .1) { }
    for (int i = 0; i < 1; i++) { }
    for (int i = 0; p < 1; p++) { }
    for (int i = 0; p < 1; i++) { }
    for (float a = 1, b = 2; ; ) { }
    for (p = 0; p < 1; ) { }
    for (p = 0; p < 1; p += 1) { }
    for (; ; field++) { }
    for (; ; this.field++) { }
    for (; ; r[0]++) { }
    for (; ; q++) { }
    for (Float f = 0f; ; ) { }
    for (float[] f = r; ; ) { }
    for (float f[] = r; ; ) { }
    for (float f : r) { }
    for (var f = 1f; ; ) { }
    for (var f = 1; ; f++, m(p, q, r)) { }
    for (Object o = (Consumer<Object>) x -> { float inner = 1; }; ; ) { }
    for (Object o = null; ; o = (Runnable) () -> { float y = p; }) { }
    for (; ; q = 1f + 1) { }
  }
}
