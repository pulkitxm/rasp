package branches;

class Branches {
    boolean x;
    boolean y;

    boolean plain(int a) {
        if (a == 1) {
            return true;
        } else {
            return false;
        }
    }

    boolean negated(int a) {
        if (a == 1)
            return false;
        else
            return true;
    }

    boolean same(int a) {
        if (a == 1) {
            return true;
        }
        return true;
    }

    boolean sameFalse(int a) {
        if (a == 1) {
            return false;
        }
        return false;
    }

    boolean thenLiteral(int a) {
        if (a == 1) {
            return true;
        }
        return a > 2;
    }

    boolean thenFalse(int a) {
        if (a == 1) {
            return false;
        }
        return a > 2 && x;
    }

    boolean thenFalseOr(int a) {
        if (a == 1) {
            return false;
        }
        return a > 2 || x;
    }

    boolean elseTrue(int a) {
        if (x && y) {
            return a > 2;
        }
        return true;
    }

    boolean elseTrueShift(Object o) {
        if (o instanceof String) {
            return o != null;
        }
        return true;
    }

    boolean elseFalse(Object o) {
        if (o instanceof String) {
            return !x;
        } else {
            return false;
        }
    }

    boolean conditions(int a) {
        if (x || y) {
            return !x;
        }
        return false;
    }

    boolean assigned(int a) {
        if (x = y) {
            return true;
        }
        return a == 1;
    }

    boolean parenthesized(int a) {
        if (!(x || y)) {
            return (false);
        }
        return (a == 1 || x);
    }

    boolean deMorgan(Object o) {
        if (x && (o instanceof String)) {
            return false;
        }
        return a(1);
    }

    boolean deMorgan2(Object o) {
        if (x && o instanceof String) {
            return false;
        }
        return a(1);
    }

    boolean a(int a) {
        if (x) {
            return !y;
        }
        return y;
    }

    boolean complement(int a) {
        if (x) {
            return a == 1;
        }
        return a != 1;
    }

    boolean less(int a) {
        if (x) {
            return a < 1;
        }
        return a >= 1;
    }

    boolean parens(int a) {
        if (x) {
            return !(y && x);
        }
        return y && x;
    }

    boolean inSwitch(int a) {
        switch (a) {
            case 1:
                if (x) {
                    return true;
                }
                return false;
            default:
                if (x) {
                    return true;
                }
        }
        return false;
    }

    boolean chain(int a) {
        if (x) {
            return a(1);
        } else if (y) {
            return true;
        }
        return false;
    }

    boolean notAlone(int a) {
        if (x) {
            a++;
            return true;
        }
        return false;
    }

    boolean blocks(int a) {
        if (x) {
            {
                return true;
            }
        }
        {
            return false;
        }
    }

    Object typed(int a) {
        if (x) {
            return true;
        }
        return "a";
    }

    int number() {
        if (x) {
            return 1;
        }
        return 0;
    }

    boolean cast(Object o) {
        if (x) {
            return (boolean) o;
        }
        return false;
    }

    boolean ternary(Object o) {
        if (x) {
            return true;
        }
        return x ? y : x;
    }
}
