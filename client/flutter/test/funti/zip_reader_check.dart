import '../../lib/funti/zip_reader.dart';

void check(bool value) {
  if (!value) throw StateError('ZIP page check');
}

Future<void> main() async {
  check(zipSupported('{"funti_zip_list":true}'));
  for (final data in [null, '{}', 'broken', '{"funti_zip_list":"true"}']) {
    check(!zipSupported(data));
  }
  check(FuntiZipPage.parse('[0,[]]', 0)?.total == 0);
  for (final data in [
    '[]',
    'invalid',
    '[10001,[]]',
    '[2,[]]',
    '[1,[["x",-1]]]',
    '[1,[["x",0],["y",0]]]',
    '[1,[["",0]]]'
  ]) {
    check(FuntiZipPage.parse(data, 0) == null);
  }
  final sent = <int>[];
  final reader = FuntiZipReader((id, path, offset) async {
    sent.add(id);
  });
  check(!reader.available('a.zip'));
  reader.reset(enabled: true);
  check(reader.available('a.ZIP') && !reader.available('a.zip.exe'));
  final old = reader.session;
  final first = reader.load(old, 'a.ZIP', 0);
  check(await reader.load(old, 'a.ZIP', 0) == null);
  reader.reset(enabled: true);
  check(await first == null && await reader.load(old, 'a.ZIP', 0) == null);
  final second = reader.load(reader.session, 'a.ZIP', 1);
  reader.receive({'id': sent.first, 'page': '[0,[]]'});
  reader.receive({'id': sent.last, 'page': r'[2,[["Фото/1\n.jpg",15]]]'});
  check((await second)?.rows.single == ('Фото/1�.jpg', 15));
  final third = reader.load(reader.session, 'a.zip', 0);
  reader.cancel();
  check(await third == null);
}
