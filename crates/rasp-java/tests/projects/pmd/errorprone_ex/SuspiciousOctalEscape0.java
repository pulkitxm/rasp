class SuspiciousOctalEscapeX { public void foo() {
  // interpreted as octal 12, followed by character '8'
  System.out.println("suspicious: \128");
} }
