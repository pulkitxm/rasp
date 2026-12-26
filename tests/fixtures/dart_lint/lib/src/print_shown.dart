import 'print_own.dart' show other;
import 'print_own.dart' hide print;
import 'print_own.dart' as own;

void m() {
  print(1);
  own.print(1);
}
