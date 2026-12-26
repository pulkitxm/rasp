class CommentPlaces {
  void m0() {
    one();
    // comment
    two(three);
  }

  void m1() {
    one
    // comment
        .two(three);
  }

  void m2() {
    one
    // comment
        .two(this::three);
  }

  void m3() {
    one
    // comment
        .<Two>two(three -> four);
  }

  void m4() {
    return one
        + two;
    // comment
  }

  void m5() {
    return one
        + two; // known
    // comment
  }

  void m6() {
    return one;
    // comment
  }

  void m7() {
    one(two,
        three);
    // comment
  }

  void m8() {
    for (;;) {
      break;
    // comment
    }
  }

  void m9() {
    label:
    one();
    // comment
  }

  void m10() {
    switch (one) {
      case 1:
        two();
    // comment
    }
  }

  void m11() {
    switch (one) {
      default:
        two();
        three();
    // comment
    }
  }

  void m12() {
    switch (one) {
      case 1: {
        two();
      }
    // comment
    }
  }

  void m13() {
    switch (one) {
      case 1:
        two();
    // comment
      case 2:
        three();
    }
  }

  void m14() {
    if (one) {
      two();
    // comment
    } else {
      three();
    }
  }

  void m15() {
    int[] one = {
        1, 2
    // comment
    };
  }

  void m16() {
    one(two
    // comment
    );
  }

  void m17() {
    one();
      // comment
    two(three);
  }

  void m18() {
    one
      // comment
        .two(three);
  }

  void m19() {
    one
      // comment
        .two(this::three);
  }

  void m20() {
    one
      // comment
        .<Two>two(three -> four);
  }

  void m21() {
    return one
        + two;
      // comment
  }

  void m22() {
    return one
        + two; // known
      // comment
  }

  void m23() {
    return one;
      // comment
  }

  void m24() {
    one(two,
        three);
      // comment
  }

  void m25() {
    for (;;) {
      break;
      // comment
    }
  }

  void m26() {
    label:
    one();
      // comment
  }

  void m27() {
    switch (one) {
      case 1:
        two();
      // comment
    }
  }

  void m28() {
    switch (one) {
      default:
        two();
        three();
      // comment
    }
  }

  void m29() {
    switch (one) {
      case 1: {
        two();
      }
      // comment
    }
  }

  void m30() {
    switch (one) {
      case 1:
        two();
      // comment
      case 2:
        three();
    }
  }

  void m31() {
    if (one) {
      two();
      // comment
    } else {
      three();
    }
  }

  void m32() {
    int[] one = {
        1, 2
      // comment
    };
  }

  void m33() {
    one(two
      // comment
    );
  }

  void m34() {
    one();
        // comment
    two(three);
  }

  void m35() {
    one
        // comment
        .two(three);
  }

  void m36() {
    one
        // comment
        .two(this::three);
  }

  void m37() {
    one
        // comment
        .<Two>two(three -> four);
  }

  void m38() {
    return one
        + two;
        // comment
  }

  void m39() {
    return one
        + two; // known
        // comment
  }

  void m40() {
    return one;
        // comment
  }

  void m41() {
    one(two,
        three);
        // comment
  }

  void m42() {
    for (;;) {
      break;
        // comment
    }
  }

  void m43() {
    label:
    one();
        // comment
  }

  void m44() {
    switch (one) {
      case 1:
        two();
        // comment
    }
  }

  void m45() {
    switch (one) {
      default:
        two();
        three();
        // comment
    }
  }

  void m46() {
    switch (one) {
      case 1: {
        two();
      }
        // comment
    }
  }

  void m47() {
    switch (one) {
      case 1:
        two();
        // comment
      case 2:
        three();
    }
  }

  void m48() {
    if (one) {
      two();
        // comment
    } else {
      three();
    }
  }

  void m49() {
    int[] one = {
        1, 2
        // comment
    };
  }

  void m50() {
    one(two
        // comment
    );
  }

  void m51() {
    one();
           // comment
    two(three);
  }

  void m52() {
    one
           // comment
        .two(three);
  }

  void m53() {
    one
           // comment
        .two(this::three);
  }

  void m54() {
    one
           // comment
        .<Two>two(three -> four);
  }

  void m55() {
    return one
        + two;
           // comment
  }

  void m56() {
    return one
        + two; // known
           // comment
  }

  void m57() {
    return one;
           // comment
  }

  void m58() {
    one(two,
        three);
           // comment
  }

  void m59() {
    for (;;) {
      break;
           // comment
    }
  }

  void m60() {
    label:
    one();
           // comment
  }

  void m61() {
    switch (one) {
      case 1:
        two();
           // comment
    }
  }

  void m62() {
    switch (one) {
      default:
        two();
        three();
           // comment
    }
  }

  void m63() {
    switch (one) {
      case 1: {
        two();
      }
           // comment
    }
  }

  void m64() {
    switch (one) {
      case 1:
        two();
           // comment
      case 2:
        three();
    }
  }

  void m65() {
    if (one) {
      two();
           // comment
    } else {
      three();
    }
  }

  void m66() {
    int[] one = {
        1, 2
           // comment
    };
  }

  void m67() {
    one(two
           // comment
    );
  }

  void last() {
  // one
      // two
    one();
  // one
      // two
  // three
    two();
  }

  /* one */ int one;
  /*
   * two
 */ int two;
}
