package p;
import javax.crypto.spec.*;
class Keys2 {
  byte[] fk = new byte[2]; String fs = "field";
  void a(String p) throws Exception {
    String s = "one"; new SecretKeySpec(s.getBytes(), "A"); s = "two"; new SecretKeySpec(s.getBytes(), "A"); s = "three"; new IvParameterSpec(s.getBytes()); s = "four";
    byte[] b = new byte[1]; new SecretKeySpec(b, "A"); b = new byte[2]; new SecretKeySpec(b, "A"); byte[] c; c = new byte[3]; c = "c".getBytes(); new IvParameterSpec(c.clone()); c = new byte[4]; new IvParameterSpec(c.clone());
    new SecretKeySpec(this.fk, "A"); new SecretKeySpec(fk, "A"); fs = "g"; this.fs = "h"; new SecretKeySpec(fs.getBytes(), "A"); fs = p; new SecretKeySpec(this.fs.getBytes(), "A");
    byte[] x = new byte[5]; byte[] y = x; x = y; new IvParameterSpec(y.clone()); new IvParameterSpec(x.clone());
  }
}
