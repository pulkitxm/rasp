extension Core on DateTime {
  DateTime subtract(Duration duration) => this;
  DateTime other() => this;
  void use(Duration duration) {
    this.subtract(duration);
    this.other();
  }
}

extension Elements<T> on List<T> {
  int first() => 1;
  int middle() => 1;
  void use() {
    this.first;
    this.middle();
  }
}
