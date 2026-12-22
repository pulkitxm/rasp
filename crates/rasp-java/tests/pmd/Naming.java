package org.Example.naming;

import java.util.function.BiFunction;
import java.util.function.Function;
import org.junit.Test;

class lowerCase<T, E extends Exception, @Deprecated Item, A extends java.util.List<java.util.List<String>>> {
    int Field_Name;
    int dollar$field, other$field[];

    <Result> Result generic(Result Value, final int FINAL_PARAM, int... Rest_Args) {
        int Local_One = 1, local_two[] = {2}, fine = 3;
        final int CONSTANT_LIKE = 4;
        var Inferred_One = 5;
        for (int I = 0, J_J = 1; I < 3; I++) {
            Local_One += I + J_J;
        }
        for (String Each_One : new String[0]) {
            Each_One.trim();
        }
        try (java.io.StringReader Resource_One = new java.io.StringReader("")) {
            Resource_One.read();
        } catch (java.io.IOException Caught_One) {
            throw new IllegalStateException(Caught_One);
        }
        Function<Integer, Integer> f = Lambda_One -> Lambda_One;
        BiFunction<Integer, Integer, Integer> g = (Integer Typed_One, final Integer Typed_Two) -> Typed_One;
        BiFunction<Integer, Integer, Integer> h = (var Var_One, var Var_Two) -> Var_One;
        Object o = f;
        if (o instanceof String Bound_One) {
            return null;
        }
        return Value;
    }

    static void Static_Method() {
    }

    native void Native_Method();

    void Instance_Method() {
    }

    @Override
    public String toString() {
        return "";
    }

    @Test
    public void Junit_Four() {
    }

    void with$dollar(int param$eter) {
    }

    lowerCase(int Ctor_Param) {
    }
}

class helper_class {
    static int one;

    private helper_class() {
    }

    static void two() {
        one++;
    }
}

abstract class abstract_class {
    abstract void Abstract_Method();
}

interface bad_interface {
    void Interface_Method();
}

enum bad_enum {
    ONE_VALUE, two_value, three$value;
}

@interface bad_annotation {
    String Element_Name() default "";
}

record bad_record(int Component_One, String component$two) {
    record Inner$Record() {
    }
}

class Junit3Case extends junit.framework.TestCase {
    public void testlower() {
    }

    public void testUpper() {
    }

    public void test_under() {
    }
}

class NamedBadly {
    @Test
    public void works() {
    }
}

class ITWorks_fine {
    @org.junit.Test
    public void works() {
    }
}

class UTF_École<É> {
    void été(int É) {
    }
}
