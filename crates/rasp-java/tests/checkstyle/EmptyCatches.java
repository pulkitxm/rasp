class B {
  void a() {
    try { a(); } catch (E e) { /* */ // x
    }
    try { a(); } catch (E e) { // x
    }
    try { a(); } catch (E e) { //
      // x
    }
    try { a(); } catch (E e) { /* - */
    }
    try { a(); } catch (E e) { // -
    }
    try { a(); } catch (E e) { // é
    }
    try { a(); } catch (E e) { /*
      x */
    }
    try { a(); } catch (E e) { /**/
    }
    try { a(); } catch (E e) { /***/
    }
    try { a(); } catch (E e) { /// 
    }
    try { a(); } catch (E e) { ///
      /// x
    }
    try { a(); } catch (E e) { ; }
    try { a(); } catch (E expected) { }
    try { a(); } catch (E e) {
      // _
    }
  }
}
