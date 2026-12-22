package a;

class Switches {
  int a = switch (s) {
    case A -> b;
  };
  int b = (switch (s) {
    case A -> b;
  });
  int b2 = (switch (s) {
    case A -> b;
  }
  );

  int x() {
    int c = (int) switch (s) {
      case A -> b;
    };
    int d = -switch (s) {
      case A -> b;
    };
    int e = 1 + switch (s) {
      case A -> b;
    };
    int f = switch (s) {
      case A -> b;
    } + 1;
    int g = switch (s) {
      case A -> b;
    }
        + 1;
    int h = switch (s) {
      case A -> b;
    } +
        1;
    int i = q ? switch (s) {
      case A -> b;
    } : 1;
    int j = q ? 1 : switch (s) {
      case A -> b;
    };
    int k = q ? switch (s) {
      case A -> b;
    }
        : 1;
    int l = 1 + switch (s) {
      case A -> b;
    } + 1;
    int m = 1 * switch (s) {
      case A -> b;
    } + 1;
    int n = 1 + switch (s) {
      case A -> b;
    } * 1;
    q = switch (s) {
      case A -> b;
    };
    q[switch (s) {
      case A -> b;
    }] = 1;
    q = new int[switch (s) {
      case A -> b;
    }];
    q = new int[] {switch (s) {
      case A -> b;
    }};
    q = new int[] {switch (s) {
      case A -> b;
    }, 1};
    q = new int[] {1, switch (s) {
      case A -> b;
    }, };
    x(1, switch (s) {
      case A -> b;
    });
    new X(switch (s) {
      case A -> b;
    }, 1);
    q = () -> switch (s) {
      case A -> b;
    };
    x(() -> switch (s) {
      case A -> b;
    });
    x(p -> switch (s) {
      case A -> b;
    }, 1);
    if (switch (s) {
      case A -> b;
    }) {
      x();
    }
    while (switch (s) {
      case A -> b;
    }) {
      x();
    }
    do {
      x();
    } while (switch (s) {
      case A -> b;
    });
    for (int o = switch (s) {
      case A -> b;
    }; switch (s) {
      case A -> b;
    }; x(switch (s) {
      case A -> b;
    })) {
      x();
    }
    for (int o : switch (s) {
      case A -> b;
    }) {
      x();
    }
    synchronized (switch (s) {
      case A -> b;
    }) {
      x();
    }
    try (A o = switch (s) {
      case A -> b;
    }) {
      x();
    }
    try (A o = switch (s) {
      case A -> b;
    }; A r = switch (s) {
      case A -> b;
    }) {
      x();
    }
    throw switch (s) {
      case A -> b;
    };
    assert switch (s) {
      case A -> b;
    } : 1;
    assert q : switch (s) {
      case A -> b;
    };
    boolean t = switch (s) {
      case A -> b;
    } instanceof A;
    int u = switch (s) {
      case A -> b;
    }, v = switch (s) {
      case A -> b;
    };
    yield switch (s) {
      case A -> b;
    };
    switch (switch (s) {
      case A -> b;
    }) {
      default:
    }
    q = switch (s) {
      case A -> switch (s) {
        case A -> b;
      }; case B -> 1;
    };
    q = (r = switch (s) {
      case A -> b;
    });
    q = (1 + switch (s) {
      case A -> b;
    });
    q = ((A) switch (s) {
      case A -> b;
    });
    q = (() -> switch (s) {
      case A -> b;
    });
    q = switch (s) {
      case A -> b;
    } == 1;
    q = switch (s) {
      case A -> b;
    } /* c */;
    q = (switch (s) {
      case A -> b; });
    q = 1 + (switch (s) {
      case A -> b;
    }) + 1;
    return switch (s) {
      case A -> b;
    }; }

  @A(switch (s) {
    case A -> b;
  }) int z;
}
