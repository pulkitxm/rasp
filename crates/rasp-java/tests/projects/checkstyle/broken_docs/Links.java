class Links {
    /**
     * Text.
     * <b class="x"/></b>
     */
    int f0;

    /**
     * Text.
     * <b class=x/></b>
     */
    int f1;

    /**
     * Text.
     * <b class="x"/>t
     */
    int f2;

    /**
     * Text.
     * <br class="x"/>
     */
    int f3;

    /**
     * Text.
     * <a href=""x/>t</a>
     */
    int f4;

    /**
     * Text.
     * <a href="x"y z="1">t</a>
     */
    int f5;

    /**
     * Text.
     * <a href="x y"z>t</a>
     */
    int f6;

    /**
     * Text.
     * <a href="x y"">t</a>
     */
    int f7;

    /**
     * Text.
     * <a href="x"</a>
     */
    int f8;

    /**
     * Text.
     * <a href=""</a>
     */
    int f9;

    /**
     * Text.
     * <a href=""x</a>
     */
    int f10;

    /**
     * Text.
     * <a href="x"}>t</a>
     */
    int f11;

    /**
     * Text.
     * {@code a} <a href=""x"}">t</a>
     */
    int f12;

    /**
     * Text.
     * {@link #a <a href=""x">t</a>}
     */
    int f13;

    /**
     * Text.
     * <a href="a"'b'>t</a>
     */
    int f14;

    /**
     * Text.
     * <a href='a'"b">t</a>
     */
    int f15;

    /**
     * Text.
     * <a href='a b'"b">t</a>
     */
    int f16;

    /**
     * Text.
     * <a href="a"=b>t</a>
     */
    int f17;

    /**
     * Text.
     * <a href="a"
     * b="c">t</a>
     */
    int f18;

    /**
     * Text.
     * {@link #a)b}
     */
    int f19;

    /**
     * Text.
     * {@link #a) b}
     */
    int f20;

    /**
     * Text.
     * {@link #a)(int)}
     */
    int f21;

    /**
     * Text.
     * {@link #a%b}
     */
    int f22;

    /**
     * Text.
     * {@link #a%}
     */
    int f23;

    /**
     * Text.
     * {@link #a%%}
     */
    int f24;

    /**
     * Text.
     * {@link #a() ) b}
     */
    int f25;

    /**
     * Text.
     * {@link #a())}
     */
    int f26;

    /**
     * Text.
     * {@link #a()) x}
     */
    int f27;

    /**
     * Text.
     * {@link A)}
     */
    int f28;

    /**
     * Text.
     * {@link A) x}
     */
    int f29;

    /**
     * Text.
     * {@link A.b)}
     */
    int f30;

    /**
     * Text.
     * {@link A#b;}
     */
    int f31;

    /**
     * Text.
     * {@link A#b:c}
     */
    int f32;

    /**
     * Text.
     * {@link A#b-c}
     */
    int f33;

    /**
     * Text.
     * {@link A#b'}
     */
    int f34;

    /**
     * Text.
     * {@link A#b!}
     */
    int f35;

    /**
     * Text.
     * {@link A#b=c}
     */
    int f36;

    /**
     * Text.
     * {@link A#b[]}
     */
    int f37;

    /**
     * Text.
     * {@link A[]}
     */
    int f38;

    /**
     * Text.
     * {@link #a]
     * x}
     */
    int f39;

    /**
     * Text.
     * {@link #a"b"}
     */
    int f40;

    /**
     * Text.
     * {@link #a@b}
     */
    int f41;

    /**
     * Text.
     * {@link #a\\b}
     */
    int f42;

    /**
     * Text.
     * {@link #a|b}
     */
    int f43;

    /**
     * Text.
     * {@link #a+b}
     */
    int f44;

    /**
     * Text.
     * {@link #a&b}
     */
    int f45;

    /**
     * Text.
     * {@link #a;} and </p>
     */
    int f46;

    /**
     * Text.
     * {@link #a,}
     */
    int f47;

    /**
     * Text.
     * {@link #a/b}
     */
    int f48;

    /**
     * Text.
     * {@link #a>}
     */
    int f49;

    /**
     * Text.
     * {@link #a?}
     */
    int f50;

    /**
     * Text.
     * {@link #a{}
     */
    int f51;

    /**
     * Text.
     * {@link #a{b}}
     */
    int f52;

    /**
     * Text.
     * {@link #a#b}
     */
    int f53;

    /**
     * Text.
     * @see #a)
     */
    int f54;

    /**
     * Text.
     * @see #a) x
     */
    int f55;

    /**
     * Text.
     * @see #a) x
     * @see #b
     */
    int f56;

    /**
     * Text.
     * @see #a)
     * @return x
     */
    int f57;

    /**
     * Text.
     * @see #a)
     * text
     */
    int f58;

    /**
     * Text.
     * @see #a)
     *
     * @return x
     */
    int f59;

    /**
     * Text.
     * @see #a) 
     * @return x
     */
    int f60;

    /**
     * Text.
     * @see #a;
     * @return x
     */
    int f61;

    /**
     * Text.
     * @see A;
     * @return x
     */
    int f62;

    /**
     * Text.
     * @see A)
     * @return x
     */
    int f63;

    /**
     * Text.
     * @see A)
     */
    int f64;

    /**
     * Text.
     * @see #a();
     * @return x
     */
    int f65;

    /**
     * Text.
     * @see #a()) x
     * @return x
     */
    int f66;

    /**
     * Text.
     * @see #a(),
     * @return x
     */
    int f67;

    /**
     * Text.
     * @see A.b.
     * @return x
     */
    int f68;

    /**
     * Text.
     * @see A#b.
     * @return x
     */
    int f69;

    /**
     * Text.
     * @see A#b:
     * @return x
     */
    int f70;

    /**
     * Text.
     * @see #a);
     * @return x
     */
    int f71;

    /**
     * Text.
     * @see "a")
     * @return x
     */
    int f72;

    /**
     * Text.
     * @see #a)b
     * @return x
     */
    int f73;

    /**
     * Text.
     * @see #a)
     */
    int f74;

    /**
     * Text.
     * {@linkplain #a;}
     * @return x
     */
    int f75;

    /**
     * Text.
     * {@inheritDoc #a;}
     * @return x
     */
    int f76;

    /**
     * Text.
     * {@inheritDoc A;}
     * @return x
     */
    int f77;

    /**
     * Text.
     * {@inheritDoc;}
     * @return x
     */
    int f78;
}
