module a {
  requires a;
  exports b;
  requires c;

  exports d;

  opens e;
  uses f;
  opens g;
  // comment

  uses k;

  // comment
  uses l;
  /* a

   b */ uses m;
  provides x with y,

     z;
}
