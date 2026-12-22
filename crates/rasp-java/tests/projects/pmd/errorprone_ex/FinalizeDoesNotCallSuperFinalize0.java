class FinalizeDoesNotCallSuperFinalizeX { protected void finalize() {
    something();
    // neglected to call super.finalize()
} }
