class AvoidLosingExceptionInformationX { public void bar() {
    try {
        // do something
    } catch (SomeException se) {
        se.getMessage();
    }
} }
