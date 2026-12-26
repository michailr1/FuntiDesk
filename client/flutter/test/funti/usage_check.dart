import '../../lib/funti/file_rules.dart';

void main() {
  final usage = FuntiUsage(true)
    ..add(r'Фото\2024\a.jpg', 10)
    ..add('Фото/b.jpg', 30)
    ..add('c', 35)
    ..add('a', 35);
  final rows = usage.largest();
  if (usage.total != 110 || usage.files != 4 ||
      rows.first.key != 'Фото/' || rows.first.value != 40 ||
      rows[1].key != 'a' || rows.last.key != 'c') {
    throw StateError('aggregation or ordering');
  }
  final unix = FuntiUsage(false)..add(r'a\b', 0);
  if (unix.largest().single.key != r'a\b' || unix.total != 0) {
    throw StateError('unix');
  }
  for (var i = 1; i <= 100; i++) {
    unix.add('$i', i);
  }
  if (unix.largest().length != 10 || unix.largest().last.value != 91 ||
      unix.total != 5050) throw StateError('top 10');
}
