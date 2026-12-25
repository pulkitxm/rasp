int a;
static int b;
int c(int a) { a = a + 1; a = 1; d(); return b; }
void d() { x(a); x(b); int a = 1; a = a + 1; }
class E { void f() { d(); a = 1; } }
void main() { d(); a = 2; b = 1; new F() { void g() { a = 1; } }; }
