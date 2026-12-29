package cases;

/** Comments that end where the next one starts. */
class CommentsOneBelowTheOther {
  void joined() {
    one();
/*
    two();
    three(a*/
/*, b*//*
);
*/
  }

  void behindOther() {
    one();
    /* one
a *//* three
    four */
    two();
  }

/*
  void gone() {
    one(a*/
/* + b*//*
);
  }
*/

  void apart() {
    one();
      // one
      /* two *//* three */
      /* four */
    two();
  }
}
