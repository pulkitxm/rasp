class T {
Object s = "\u0009\u200b";
Object s = "\u0009 a";
Object s = "\u200b a";
Object s = "\u0009\u0010";
Object s = "\u0009\u0010 a";
Object s = "\u0009\n";
Object s = "\u200b\u200b";
Object s = "\u200b\u03bc";
Object s = "\u0009\u03bc";
Object s = "a \\\u03bc";
Object s = "\\u0009\u03bc";
Object s = "\uuuu0009";
Object s = "\u0009\u00a0";
Object s = "\u0009" + "\u03bc";
Object s = "\u000B";
Object s = "\\u03bc";
Object s = "\\\\u03bc";
Object s = "\u03bc" ; // c
Object s = "\u03bc" // c
;
Object s = "\u03bc" /* c */;
Object s = "\u03bc" /* c */ + "a";
Object s = "\u03bc" + "a"; // c
Object s = "\u03bc" + "a"; /* c */
Object s = "\u03bc"; /* c */ int b;
Object s = "\u03bc"; /* c
 */
Object s = "\u03bc" + "a" // c
;
Object s = f("\u03bc", // c
 1);
Object s = f("\u03bc" // c
 , 1);
Object s = f("\u03bc", 1 // c
);
Object s = f(1, // c
 "\u03bc");
Object s = f("\u03bc", "\u03bc" // c
);
Object s = "\u03bc" + // c
 "\u03bc";
Object s = "\u03bc"
; // c
Object s = a ? "\u03bc" : 2 // c
;
Object s = a ? "\u03bc" // c
 : 2;
Object s = "\u03bc".a() // c
;
Object s = "\u03bc". // c
 a();
Object s = ("\u03bc") // c
;
Object s = { "\u03bc" }; // c
Object s = { "\u03bc" // c
 };
Object s = { "\u03bc", // c
 };
Object s = { "\u03bc",
 // c
 };
Object s = "\u03bc" + a // c
 + b;
Object s = "\u03bc" + a + b // c
 + d;
Object s = f(a + "\u03bc") // c
 + d;
Object s = f(a + "\u03bc" // c
);
Object s = f("\u03bc" + g(a // c
));
Object s = "\u03bc"; /** c */
Object s = "\u03bc" + /* c */ a;
Object s = "\u03bc" + "// c";
Object s = """
 \u03bc // c
 """;
Object s = """
 \u03bc
 """; // c
Object s = "\u03bc" + "a"; /* c */ // d
Object s = "\u03bc" + a; /* c */ int z;
}
