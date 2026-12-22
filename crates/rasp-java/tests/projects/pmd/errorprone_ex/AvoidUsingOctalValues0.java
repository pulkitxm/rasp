class AvoidUsingOctalValuesX { void q() { // Bad: These look like decimal but are actually octal
int timeout = 060;     // Actually 48 in decimal, not 60!
int count = 012;       // Actually 10 in decimal, not 12!

// Good: Use decimal literals
int timeout = 60;      // Clear decimal value
int count = 12;        // Clear decimal value

// Good: Use explicit prefixes for other bases
int hexValue = 0xFF;   // Clearly hexadecimal
int binaryValue = 0b1010; // Clearly binary (Java 7+) } }
