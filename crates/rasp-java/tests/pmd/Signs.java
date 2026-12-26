package cases;

class Signs {
  long signs(int a) {
    int b = - -1;
    int c = ~(-1);
    int d = ~+1;
    int e = -1;
    double f = -(-1.0);
    return b + c + d + e + (long) f + ~-1L + -(~a) + ~(- -1);
  }
}
