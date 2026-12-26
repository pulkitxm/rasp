package cases;

/** Assignments to a part of a new object. */
public class NewTargets {
  void assign() {
    new Pair().left = 0;
        new Pair().left = 0;
    new Pair().next().left = 0;
    new Pair() {
    }.left = 0;
        new Pair() {
        }.left = 0;
    new int[1][0] = 2;
    new Pair().left += 2;
    new Pair().left++;
    (new Pair()).left = 0;
    int a = new Pair().left;
  }
}
