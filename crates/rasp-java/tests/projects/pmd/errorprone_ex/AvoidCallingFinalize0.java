class AvoidCallingFinalizeX { void foo() {
    Bar b = new Bar();
    b.finalize();
} }
