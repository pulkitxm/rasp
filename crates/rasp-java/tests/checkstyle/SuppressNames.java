class SuppressNames {
class T0 {
long y = 1l;
@SuppressWarnings("all") long a = 1l;
long z = 1l;
}
class T1 {
long y = 1l;
@SuppressWarnings("ALL") long a = 1l;
long z = 1l;
}
class T2 {
long y = 1l;
@SuppressWarnings("All") long a = 1l;
long z = 1l;
}
class T3 {
long y = 1l;
@SuppressWarnings({"UpperEll"}) long a = 1l;
long z = 1l;
}
class T4 {
long y = 1l;
@SuppressWarnings({"upperell"}) long a = 1l;
long z = 1l;
}
class T5 {
long y = 1l;
@SuppressWarnings({"checkstyle:upperell"}) long a = 1l;
long z = 1l;
}
class T6 {
long y = 1l;
@SuppressWarnings({"checkstyle:UPPERELL"}) long a = 1l;
long z = 1l;
}
class T7 {
long y = 1l;
@SuppressWarnings({"checkstyle:all"}) long a = 1l;
long z = 1l;
}
class T8 {
long y = 1l;
@SuppressWarnings({"UpperEllCheck"}) long a = 1l;
long z = 1l;
}
class T9 {
long y = 1l;
@SuppressWarnings({"checkstyle:UpperEllCheck"}) long a = 1l;
long z = 1l;
}
class T10 {
long y = 1l;
@SuppressWarnings({"checkstyle:upperellcheck"}) long a = 1l;
long z = 1l;
}
class T11 {
long y = 1l;
@SuppressWarnings({"checkstyle: UpperEll"}) long a = 1l;
long z = 1l;
}
class T12 {
long y = 1l;
@SuppressWarnings({" UpperEll"}) long a = 1l;
long z = 1l;
}
class T13 {
long y = 1l;
@SuppressWarnings({"UpperEll "}) long a = 1l;
long z = 1l;
}
class T14 {
long y = 1l;
@SuppressWarnings({"Checkstyle:UpperEll"}) long a = 1l;
long z = 1l;
}
class T15 {
long y = 1l;
@SuppressWarnings({"Upper" + "Ell"}) long a = 1l;
long z = 1l;
}
class T16 {
long y = 1l;
@SuppressWarnings(value = "UpperEll") long a = 1l;
long z = 1l;
}
class T17 {
long y = 1l;
@SuppressWarnings(value = {"a", "UpperEll",}) long a = 1l;
long z = 1l;
}
class T18 {
long y = 1l;
@SuppressWarnings(UpperEll) long a = 1l;
long z = 1l;
}
class T19 {
long y = 1l;
@SuppressWarnings(X.UpperEll) long a = 1l;
long z = 1l;
}
class T20 {
long y = 1l;
@SuppressWarnings({("UpperEll")}) long a = 1l;
long z = 1l;
}
class T21 {
long y = 1l;
@SuppressWarnings(("UpperEll")) long a = 1l;
long z = 1l;
}
class T22 {
long y = 1l;
@SuppressWarnings({("a" + "UpperEll")}) long a = 1l;
long z = 1l;
}
class T23 {
long y = 1l;
@SuppressWarnings(true ? "UpperEll" : "all") long a = 1l;
long z = 1l;
}
class T24 {
long y = 1l;
@SuppressWarnings("Upper\u0045ll") long a = 1l;
long z = 1l;
}
class T25 {
long y = 1l;
@SuppressWarnings("com.puppycrawl.tools.checkstyle.checks.UpperEllCheck") long a = 1l;
long z = 1l;
}
class T26 {
long y = 1l;
@SuppressWarnings("""
UpperEll""") long a = 1l;
long z = 1l;
}
class T27 {
long y = 1l;
@SuppressWarnings("""
UpperEll
""") long a = 1l;
long z = 1l;
}
class T28 {
long y = 1l;
@SuppressWarnings({X.A, "UpperEll"}) long a = 1l;
long z = 1l;
}
class T29 {
long y = 1l;
@SuppressWarnings({X.A}) long a = 1l;
long z = 1l;
}
class T30 {
long y = 1l;
@SuppressWarnings({}) long a = 1l;
long z = 1l;
}
class T31 {
long y = 1l;
@SuppressWarnings() long a = 1l;
long z = 1l;
}
class T32 {
long y = 1l;
@SuppressWarnings("checkstyle") long a = 1l;
long z = 1l;
}
class T33 {
long y = 1l;
@SuppressWarnings("upperel") long a = 1l;
long z = 1l;
}
class T34 {
long y = 1l;
@SuppressWarnings("checkstyle:UpperEll,FallThrough") long a = 1l;
long z = 1l;
}
class T35 {
long y = 1l;
@SuppressWarnings("UpperEll,all") long a = 1l;
long z = 1l;
}
class T36 {
long y = 1l;
@SuppressWarnings(X.UPPER) long a = 1l;
long z = 1l;
}
class T37 {
long y = 1l;
@SuppressWarnings("x." + X.A) long a = 1l;
long z = 1l;
}
class T38 {
long y = 1l;
@SuppressWarnings(X.A + "UpperEll") long a = 1l;
long z = 1l;
}
class T39 {
long y = 1l;
@SuppressWarnings("UpperEll" + X.A) long a = 1l;
long z = 1l;
}
class T40 {
long y = 1l;
@SuppressWarnings long a = 1l;
long z = 1l;
}
class T41 {
long y = 1l;
@java.lang.SuppressWarnings("UpperEll") long a = 1l;
long z = 1l;
}
class T42 {
long y = 1l;
@lombok.SuppressWarnings("UpperEll") long a = 1l;
long z = 1l;
}
}
