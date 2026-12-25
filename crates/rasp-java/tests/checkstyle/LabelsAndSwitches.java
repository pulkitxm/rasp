class LabelsAndSwitches {
  void m0() {
    l:
    {
    {
        one();
    }
    }
  }

  void m1() {
    l:
    {
    one();
    }
  }

  void m2() {
    l:
    {
    two: one();
    }
  }

  void m3() {
    l:
    {
      {
        one();
      }
    }
  }

  void m4() {
    l:
    {
      one();
    }
  }

  void m5() {
    l:
    {
      two: one();
    }
  }

  void m6() {
    l:
    {
        {
        one();
        }
    }
  }

  void m7() {
    l:
    {
        one();
    }
  }

  void m8() {
    l:
    {
        two: one();
    }
  }

  void m9() {
    l:
    {
          {
        one();
          }
    }
  }

  void m10() {
    l:
    {
          one();
    }
  }

  void m11() {
    l:
    {
          two: one();
    }
  }

  void m12() {
    l: {
    {
        one();
    }
    }
  }

  void m13() {
    l: {
    one();
    }
  }

  void m14() {
    l: {
    two: one();
    }
  }

  void m15() {
    l: {
      {
        one();
      }
    }
  }

  void m16() {
    l: {
      one();
    }
  }

  void m17() {
    l: {
      two: one();
    }
  }

  void m18() {
    l: {
        {
        one();
        }
    }
  }

  void m19() {
    l: {
        one();
    }
  }

  void m20() {
    l: {
        two: one();
    }
  }

  void m21() {
    l: {
          {
        one();
          }
    }
  }

  void m22() {
    l: {
          one();
    }
  }

  void m23() {
    l: {
          two: one();
    }
  }

  void m24() {
    l:
      {
    {
        one();
    }
    }
  }

  void m25() {
    l:
      {
    one();
    }
  }

  void m26() {
    l:
      {
    two: one();
    }
  }

  void m27() {
    l:
      {
      {
        one();
      }
    }
  }

  void m28() {
    l:
      {
      one();
    }
  }

  void m29() {
    l:
      {
      two: one();
    }
  }

  void m30() {
    l:
      {
        {
        one();
        }
    }
  }

  void m31() {
    l:
      {
        one();
    }
  }

  void m32() {
    l:
      {
        two: one();
    }
  }

  void m33() {
    l:
      {
          {
        one();
          }
    }
  }

  void m34() {
    l:
      {
          one();
    }
  }

  void m35() {
    l:
      {
          two: one();
    }
  }

  void m36() {
    l:
    {
        one();
    }
  }

  void m37() {
    l:
      {
        one();
      }
  }

  void m38() {
    l:
        {
        one();
        }
  }

  void m39() {
    int x = switch (one)
    {
        case 1 -> one();
        default -> two();
    };
  }

  void m40() {
    one(switch (one)
    {
        case 1 -> one();
        default -> two();
    });
  }

  void m41() {
    return switch (one)
    {
        case 1 -> one();
        default -> two();
    };
  }

  void m42() {
    two = one.two(switch (one)
    {
        case 1 -> one();
        default -> two();
    });
  }

  void m43() {
    int x = switch (one)
      {
        case 1 -> one();
        default -> two();
      };
  }

  void m44() {
    one(switch (one)
      {
        case 1 -> one();
        default -> two();
      });
  }

  void m45() {
    return switch (one)
      {
        case 1 -> one();
        default -> two();
      };
  }

  void m46() {
    two = one.two(switch (one)
      {
        case 1 -> one();
        default -> two();
      });
  }

  void m47() {
    int x = switch (one)
        {
        case 1 -> one();
        default -> two();
        };
  }

  void m48() {
    one(switch (one)
        {
        case 1 -> one();
        default -> two();
        });
  }

  void m49() {
    return switch (one)
        {
        case 1 -> one();
        default -> two();
        };
  }

  void m50() {
    two = one.two(switch (one)
        {
        case 1 -> one();
        default -> two();
        });
  }
}
