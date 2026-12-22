//no space
//   a very long comment line that goes on past the column limit of most styles so that it has to be wrapped somewhere
int a;//x
int bcd;    //    y
/**
* javadoc with a long line that goes on past the column limit of most styles so that it has to be wrapped
*   indented
*/
void f(int a/*first*/,int b /* second */);
/* short */int g();
// clang-format off
int   untouched  =  1;
// clang-format on
int   touched  =  1;
void h() {
  // inside

  // after an empty line
  call(a, // the first
       b  // the second
  );
  /* block
     comment */ x();
#if 0
  dead   code here
#endif
  // clang-format off
  matrix  =  { 1,0,
               0,1 };
  // clang-format on
}
#define LONG_MACRO(x) /* comment */ \
  first(x);  /* one */ \
    second(x); // two

namespace a {
int x;
int y;
} // namespace wrong
