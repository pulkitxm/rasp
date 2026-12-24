package flow;

import java.util.Collection;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

abstract class Flow {
    int total;

    void ends(int a1) {
        switch (a1) {
            case 0:
                total++;
            case 1:
                return;
            case 2:
                throw new IllegalStateException();
            case 3:
                break;
            case 4:
            case 5:
                total--;
                // falls through
            case 6:
                total = 1;
                /* fall-thru */
            case 7:
                total = 2;
                // fallthroughs
            case 8:
                total = 3;
                // no break
            default:
                total = 4;
        }
    }

    void branches(int a2, boolean b2) {
        switch (a2) {
            case 0:
                if (b2) {
                    return;
                }
            case 1:
                if (b2) {
                    return;
                } else {
                    break;
                }
            case 2:
                if (b2) {
                    total = 1;
                } else {
                    return;
                }
            case 3:
                if (b2) {
                    return;
                } else {
                    total = 2;
                }
            case 4:
                if (b2 && total > 1) {
                    return;
                } else if (b2 || total > 2) {
                    return;
                } else {
                    return;
                }
            case 5: {
                return;
            }
            case 6: {
                total = 3;
            }
            case 7:
        }
    }

    void loops(int a3, boolean b3) {
        outer:
        while (b3) {
            switch (a3) {
                case 0:
                    continue;
                case 1:
                    continue outer;
                case 2:
                    break outer;
                case 3:
                    while (true) {
                        total++;
                    }
                case 4:
                    for (;;) {
                        return;
                    }
                case 5:
                    do {
                        return;
                    } while (b3);
                case 6:
                    for (int i3 = 0; i3 < 3; i3++) {
                        if (b3) {
                            break;
                        }
                        return;
                    }
                case 7:
                    for (int j3 : new int[3]) {
                        return;
                    }
                case 8:
                    label:
                    {
                        if (b3) {
                            break label;
                        }
                        return;
                    }
                case 9:
                    label2:
                    {
                        return;
                    }
                default:
            }
        }
    }

    void guarded(int a4, boolean b4) {
        switch (a4) {
            case 0:
                try {
                    return;
                } finally {
                    total++;
                }
            case 1:
                try {
                    total++;
                    return;
                } catch (RuntimeException e4) {
                    throw e4;
                }
            case 2:
                try {
                    return;
                } catch (RuntimeException f4) {
                    total = 1;
                }
            case 3:
                try {
                    total = 2;
                } catch (RuntimeException g4) {
                    return;
                }
            case 4:
                try {
                    total = 3;
                } finally {
                    return;
                }
            case 5:
                synchronized (this) {
                    return;
                }
            case 6:
                try (AutoCloseable h4 = null) {
                    return;
                } catch (Exception k4) {
                    return;
                } finally {
                    ends(1);
                }
            case 7:
                try {
                    ends(2);
                    return;
                } catch (IllegalStateException m4) {
                    return;
                } catch (RuntimeException n4) {
                    ends(3);
                }
            default:
        }
    }

    void nested(int a5, int b5) {
        switch (a5) {
            case 0:
                switch (b5) {
                    case 1:
                        return;
                    default:
                        return;
                }
            case 1:
                switch (b5) {
                    case 1:
                        return;
                }
            case 2:
                switch (b5) {
                    case 1:
                        break;
                    default:
                        return;
                }
            case 3:
                switch (b5) {
                    case 1 -> {
                        return;
                    }
                    default -> {
                        return;
                    }
                }
            case 4:
                switch (b5) {
                    case 1 -> total = 1;
                    default -> total = 2;
                }
            case 5:
                Runnable r5 = () -> {
                    return;
                };
            case 6:
                new Object() {
                    void inner() {
                        return;
                    }
                };
            case 7:
                assert b5 > 1 : "no";
            case 8:
                int c5 = switch (b5) {
                    case 1:
                        yield 1;
                    case 2:
                        total = 1;
                    default:
                        yield 2;
                };
            default:
        }
    }

    static void without() {
        switch (1) {
            case 0:
                System.exit(1);
            case 1:
                try {
                    throw new IllegalStateException();
                } finally {
                    System.exit(2);
                }
            case 2:
                if (System.nanoTime() > 1) {
                    return;
                } else {
                    System.exit(3);
                }
            case 3:
                System.exit(4);
        }
    }

    List<String> plain() {
        return null;
    }

    int[] array(boolean b6) {
        return b6 ? new int[0] : (int[]) null;
    }

    Object[] byLocal(boolean b7) {
        Object[] d7 = null;
        return d7;
    }

    Map<String, String> replaced(boolean b8) {
        Map<String, String> d8 = null;
        if (b8) {
            d8 = new HashMap<>();
        }
        return d8;
    }

    Map<String, String> always(boolean b9) {
        Map<String, String> d9 = null;
        if (b9) {
            d9 = new HashMap<>();
        } else {
            d9 = Map.of();
        }
        return d9;
    }

    Collection<String> parameter(Collection<String> d10) {
        d10 = null;
        return d10;
    }

    Collection<String> maybe(Collection<String> d11, boolean b11) {
        if (b11) {
            d11 = null;
        }
        return d11;
    }

    Collection<String> looped(int a12) {
        Collection<String> d12 = List.of();
        for (int i12 = 0; i12 < a12; i12++) {
            if (i12 == 3) {
                return d12;
            }
            d12 = null;
        }
        d12 = List.of();
        return d12;
    }

    Collection<String> caught() {
        Collection<String> d13 = null;
        try {
            d13 = plain();
        } catch (RuntimeException e13) {
            return d13;
        } finally {
            total++;
        }
        return d13;
    }

    Collection<String> shortcut(boolean b14) {
        Collection<String> d14 = null;
        if (b14 && (d14 = plain()) != null) {
            return d14;
        }
        return List.of();
    }

    Collection<String> shortcut2(boolean b15) {
        Collection<String> d15 = null;
        if (b15 || (d15 = plain()) != null) {
            return d15;
        }
        return d15;
    }

    Collection<String> shortcut3(boolean b16, boolean c16) {
        Collection<String> d16 = null;
        if (b16 && c16 && (d16 = plain()) != null) {
            return d16;
        } else {
            return d16;
        }
    }

    Collection<String> shortcut4(boolean b17, boolean c17) {
        Collection<String> d17 = null;
        if ((b17 && (d17 = plain()) != null) || c17) {
            return d17;
        } else {
            return d17;
        }
    }

    Collection<String> shortcut5(boolean b18, boolean c18) {
        Collection<String> d18 = null;
        if ((b18 || (d18 = plain()) != null) && c18) {
            return d18;
        } else {
            return d18;
        }
    }

    Collection<String> dead() {
        Collection<String> d19 = null;
        if (true || (d19 = plain()) != null) {
            return d19;
        }
        if (false && (d19 = plain()) != null) {
            return d19;
        }
        return d19;
    }

    Collection<String> assigned() {
        Collection<String> d20;
        return d20 = null;
    }

    Collection<String> switched(int a21) {
        return switch (a21) {
            case 1 -> List.of();
            case 2 -> null;
            default -> {
                yield List.of();
            }
        };
    }

    Collection<String> yielding(int a22) {
        return switch (a22) {
            case 1:
                yield List.of();
            default:
                yield null;
        };
    }

    Runnable lambda() {
        java.util.function.Supplier<List<String>> s23 = () -> {
            return null;
        };
        return null;
    }

    Collection<String> labelled(boolean b24) {
        Collection<String> d24 = null;
        out:
        {
            if (b24) {
                break out;
            }
            d24 = List.of();
        }
        return d24;
    }

    Collection<String> continued(int a25) {
        Collection<String> d25 = List.of();
        next:
        for (int i25 = 0; i25 < a25; i25++) {
            for (int j25 = 0; j25 < a25; j25++) {
                if (j25 == i25) {
                    d25 = null;
                    continue next;
                }
                d25 = List.of();
            }
            d25 = List.of();
        }
        return d25;
    }

    Collection<String> asserted(boolean b26) {
        Collection<String> d26 = null;
        assert (d26 = List.of()) != null;
        return d26;
    }

    Collection<String> doubled(boolean b27) {
        Collection<String> d27 = List.of();
        do {
            if (b27) {
                return d27;
            }
            d27 = null;
        } while (d27 != null);
        return List.of();
    }

    Collection<String> finals(boolean b28) {
        Collection<String> d28 = null;
        try {
            if (b28) {
                return d28;
            }
            d28 = List.of();
        } finally {
            total++;
        }
        return d28;
    }

    Collection<String> blank(boolean b29) {
        Collection<String> d29;
        if (b29) {
            d29 = null;
        } else {
            throw new IllegalStateException();
        }
        return d29;
    }

    Object @Deprecated [] annotated() {
        return null;
    }

    Collection<String> branchOf(int a30) {
        Collection<String> d30 = null;
        switch (a30) {
            case 1:
                d30 = List.of();
                break;
            case 2:
                return d30;
            default:
                d30 = List.of();
        }
        return d30;
    }

    @SuppressWarnings("fallthrough")
    void announced(int a31) {
        switch (a31) {
            case 0:
                total = 1;
            default:
        }
    }

    Collection<String> chained(int a32) {
        Collection<String> d32 = null;
        if (a32 == 0) {
            d32 = List.of();
        } else if (a32 == 1) {
            d32 = List.of("1");
        } else if (a32 == 2) {
            return d32;
        } else {
            throw new IllegalStateException();
        }
        return d32;
    }
}
