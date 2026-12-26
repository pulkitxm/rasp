package example;

import java.util.List;

class Statements {
    static {
    }

    {
    }

    void braces(List<String> list, int a, boolean b) {
        if (b) a++;
        if (b) {
            a++;
        } else a--;
        if (b)
            a++;
        else if (a > 1)
            a--;
        else
            switch (a) {
                case 1:
                    break;
                default:
                    a = 2;
            }
        if (b) synchronized (this) {
            a++;
        }
        while (b) a++;
        while (b);
        do a++; while (b);
        do { a++; } while (b);
        for (;;) a++;
        for (String s : list) a++;
        for (String s : list);
        for (int i = 0; i < 3; i++);
        for (; a < 3;) {
            a++;
        }
        for (; a < 3; a++) {
            b = !b;
        }
        for (;;) {
            b = !b;
        }
    }

    void empty(List<String> list, int a, boolean b, java.io.Closeable c) throws Exception {
        if (b) {
        }
        if (b) {
            // comment
        } else {
        }
        if (b);
        else;
        if (b) {
            a++;
        } else if (a > 2) {
        }
        while (b) {
        }
        do {
        } while (b);
        for (int i = 0; i < 2; i++) {
        }
        for (String s : list) {
        }
        for (String ignored : list) {
        }
        for (String unusedOne : list) {
        }
        for (var _ : list) {
        }
        switch (a) {
        }
        synchronized (this) {
        }
        {
        }
        {
            {
            }
        }
        try {
        } finally {
        }
        try {
            a++;
        } finally {
            // nothing
        }
        try {
        } catch (Exception e) {
            throw e;
        }
        try (java.io.Closeable d = c) {
        }
        try (java.io.Closeable ignored = c) {
        }
        try (java.io.Closeable d = c; java.io.Closeable e = d) {
        }
        try (java.io.Closeable ignored = c; java.io.Closeable e = c) {
        }
        try (c) {
        }
        try (this.field) {
        }
        try (java.io.Closeable _ = c) {
        }
        switch (a) {
            case 1: {
            }
            default:
                ;
        }
        label: {
        }
    }

    java.io.Closeable field;
}
