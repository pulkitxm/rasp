class InstantiationToGetClassX { void q() { // replace this
Class c = new String().getClass();

// with this:
Class c = String.class; } }
