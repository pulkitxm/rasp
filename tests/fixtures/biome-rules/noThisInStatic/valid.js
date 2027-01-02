/* should not generate diagnostics */
function foo() { this }
() => { this }
class C { constructor() { this } }
class D { foo() { this } }
class A { static foo() { function foo() { this } } }

class Base {
    static create(name) {
        return new this(name);
    }

    static field = new this();

    static {
        new this();
    }
}

class Sub extends Base {}
Sub.create("Alice");
