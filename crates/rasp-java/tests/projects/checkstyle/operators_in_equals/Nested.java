class Nested {
    boolean a, b, c, d;
    class D1 { public boolean equals(Object o) { class Q { boolean z() { return a && b && c && d; } } return a; } }
    class D2 { public boolean equals(Object o) { class Q { public boolean equals(Object p) { return a; } boolean z() { return a && b && c && d; } } return a && b && c && d; } }
    class D3 { public boolean equals(Object o) { class Q { boolean z() { return a; } } return a && b && c && d; } boolean y() { return a && b && c && d; } }
    class D4 { boolean y() { new Object() { public boolean equals(Object p) { return a && b && c && d; } }; return a && b && c && d; } }
    class D5 { D5() { boolean q = a && b && c && d; } public boolean equals(Object o) { new Object() { { boolean z = a && b && c && d; } }; return a && b && c && d; } { boolean w = a && b && c && d; } }
}
