package example;

import java.lang.annotation.Retention;

@SuppressWarnings("PMD.ControlStatementBraces")
class Suppressed {
    int a$; // NOPMD
    int b$; // some text NOPMD here
    int c$; /* NOPMD */
    int d$; // nopmd

    void run(int a) {
        if (a > 1) a++;
        int Bad_one; // NOPMD
        @SuppressWarnings("PMD") int Bad_two = 1;
        @SuppressWarnings({"unused", "PMD.LocalVariableNamingConventions"}) int Bad_three = 1;
        @SuppressWarnings(value = {"all"}) int Bad_four = 1;
        @SuppressWarnings("PMD." + "LocalVariableNamingConventions") int Bad_five = 1;
        @SuppressWarnings("PMD.Other") int Bad_six = 1;
        @SuppressWarnings("unused") int Bad_seven = 1;
        @SuppressWarnings("LocalVariableNamingConventions") int Bad_eight = 1, Bad_nine = 2;
        @SuppressWarnings("PMD") int Bad_ten = 1, Bad_eleven = 2;
        for (@SuppressWarnings("all") int I_I = 0; I_I < 1; I_I++) {
            int I_J = 2;
        }
    }

    @java.lang.SuppressWarnings("PMD.FormalParameterNamingConventions")
    void params(int Bad_one) {
        int Bad_two;
    }

    void param(@SuppressWarnings("PMD") int Bad_one, int Bad_two) {
        a$ = 1;
    }

    @SuppressWarnings("all")
    enum Kind$ {
        A$
    }

    enum Other$ {
        @SuppressWarnings("all") A$, B$
    }

    static final String NAME = "PMD.AvoidDollarSigns";

    void multi(boolean b) {
        if (b) // NOPMD
            b = false;
        if (b)
            b = false; // NOPMD
        while (b) // NOPMD - text
            b = false;
        while (b)
            b = false; // NOPMD - text
    }
}

class Later$ {
    /** Dangling. */

    /** Text. */
    int a;
}
