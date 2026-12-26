package example;

import java.util.List;
import java.util.Map;

class Semicolons {
    ;
    int a;;

    void one() {
        ;
        int b = 1;;
        for (;;) {
            ;
        }
    }

    enum First { A, B; }
    enum Second { A, B;; }
    enum Third { ; }
    enum Fourth { ;; int x; }
    enum Fifth { A(1) { ; }, B(2),; Fifth(int i) { }; }
    enum Sixth { }

    class Inner {
    };

    interface Shape {
        void area();;
    }

    @interface Mark {
        int value();;
    }

    void two(int a) {
        switch (a) {
            case 1:
                ;
            default:
                {
                    ;
                }
        }
    }
};

;
enum Top { };
