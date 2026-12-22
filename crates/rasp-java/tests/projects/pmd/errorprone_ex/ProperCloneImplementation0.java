class Foo{
    public Object clone(){
        return new Foo(); // This is bad
    }
}
