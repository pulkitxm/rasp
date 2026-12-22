public class Bar implements Comparable<Bar> {  // poor - missing equals() and hashCode()
    public int compareTo(Bar other) {
        // some comparison
    }
}

public class Baz implements Comparable<Baz> {  // poor - missing hashCode()
    public int compareTo(Baz other) {
        // some comparison
    }
    public boolean equals(Object o) {
        if (o == null || getClass() != o.getClass()) {
            return false;
        }
        return compareTo((Baz) o) == 0;
    }
}

public class Foo implements Comparable<Foo> {  // correct
    public int compareTo(Foo other) {
        // some comparison
    }
    public boolean equals(Object o) {
        if (o == null || getClass() != o.getClass()) {
            return false;
        }
        return compareTo((Foo) o) == 0;
    }
    public int hashCode() {
        // return hash code
    }
}
